#!/usr/bin/env python3
"""Observe a release server launching and owning a real interactive PTY."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path
import tempfile
import time
import uuid

from smoke_operator_requests import PATH, call, configure, login, server, setup_screen


ENGINE = r"""#!/bin/sh
printf '%s\n' "$PWD" "$SODA_PANE_ID" "$SODA_PANE_RUN_ID" "$$" "$#" "${SODA_TOKEN-unset}" "${SODA_SESSION-unset}" "$TERM" > .launch-marker
if test -t 0 && test -t 1; then printf 'tty\n' >> .launch-marker; fi
/bin/mv .launch-marker launch-marker
exec /bin/cat
"""


def until(read):
    deadline = time.monotonic() + 6
    while True:
        value = read()
        if value is not None:
            return value
        assert time.monotonic() < deadline, 'timed out waiting for operator launch'
        time.sleep(.01)


def exercise(root):
    bin_dir = root / 'bin'
    bin_dir.mkdir(mode=0o700)
    fixed = bin_dir / 'codex'
    fixed.write_text(ENGINE)
    fixed.chmod(0o700)
    path = str(bin_dir)
    project = root / 'project'
    project.mkdir(mode=0o700)
    daemon_env = {'SODA_TOKEN': 'unused-test-token', 'SODA_SESSION': 'unused-test-session', 'TERM': 'dumb'}
    with server(root, search_path=path, child_test_environment=daemon_env) as (url, token), ExitStack() as stack:
        owner = login(url, token)
        actor = login(url, token)
        origin, screen = [setup_screen(stack, url, cookie) for cookie in (owner, actor)]
        _, source, _ = call(url, '/api/v1/workspaces', {'cwd': str(project), 'shell': '/bin/cat'},
                            cookie=owner, expected=201)
        workspace, pane = source['workspace_id'], source['pane_id']
        _, before, _ = call(url, f'/api/v1/panes/{pane}/status', cookie=owner)
        configure(url, owner, origin, workspace, project)
        target = {'workspace_id': workspace, 'pane_id': pane, 'run_id': before['run_id']}
        listing = {'action': 'list', 'workspace_id': workspace}

        def operate(data, cookie=owner, ws=None, expected=200):
            return call(url, PATH, data, cookie=cookie, expected=expected,
                        connection=ws.connection if ws else None)[1]

        def request(kind):
            pending = operate(dict(target, action='create', kind=kind,
                                   operation_id=str(uuid.uuid4())))['request']
            claimed = operate({'action': 'claim', 'request_id': pending['request_id']}, actor, screen)
            return {'action': 'launch', 'request_id': pending['request_id'], 'claim': claimed['claim']}

        def settled(request_id):
            status, reply, _ = call(url, PATH, listing, cookie=owner, expected=None)
            if status == 409:
                assert reply['error']['code'] == 'work_changed'
                return None
            assert status == 200
            for row in reply['requests']:
                if row['request_id'] == request_id and row['state'] != 'starting':
                    return row
            return None

        launch = request('codex')
        assert operate(launch, owner, origin, 404)['error']['code'] == 'work_not_found'
        assert operate(dict(launch, args=['unexpected']), actor, screen, 400)['error']
        with ThreadPoolExecutor(max_workers=2) as pool:
            jobs = [pool.submit(operate, launch, actor, screen) for _ in range(2)]
            replies = [job.result(timeout=7) for job in jobs]
        assert all('claim' not in reply and reply['request']['state'] in ('starting', 'launched')
                   for reply in replies)
        receipt = until(lambda: settled(launch['request_id']))
        assert receipt['state'] == 'launched', receipt
        assert operate(launch, actor, screen)['request'] == receipt
        location = receipt['location']
        assert location['workspace_id'] == workspace and location['pane_id'] != pane
        assert location['run_id'] != before['run_id']
        marker = project / 'launch-marker'
        observed = until(lambda: marker.read_text().splitlines() if marker.exists() else None)
        _, child, _ = call(url, f"/api/v1/panes/{location['pane_id']}/status", cookie=owner)
        assert child['status'] == 'running' and child['run_id'] == location['run_id']
        assert observed == [str(project), location['pane_id'], location['run_id'], str(child['pid']),
                            '0', 'unset', 'unset', 'xterm-256color', 'tty']
        _, after, _ = call(url, f'/api/v1/panes/{pane}/status', cookie=owner)
        assert before['run_id'] == after['run_id'] and before['pid'] == after['pid']
        session_file = root / 'state/session.json'
        saved = session_file.read_bytes()
        assert launch['claim'].encode() not in saved
        missing = request('claude')
        assert operate(missing, actor, screen)['request']['state'] == 'starting'
        assert until(lambda: settled(missing['request_id']))['failure'] == 'engine_unavailable'
        assert session_file.read_bytes() == saved
        marker.unlink()

    assert not (Path('/proc') / str(child['pid'])).exists()
    with server(root, search_path=path) as (url, token):
        assert token is None
        _, pane_status, _ = call(url, f"/api/v1/panes/{location['pane_id']}/status", cookie=owner)
        assert pane_status['status'] == 'not_running' and pane_status['run_id'] is None
        _, requests, _ = call(url, PATH, listing, cookie=owner)
        assert requests == {'version': 1, 'requests': []}
        assert not marker.exists()


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='soda-operator-launch-') as temporary:
        exercise(Path(temporary))
    print('native operator launch smoke passed: actual PTY, one launch, fixed executable, released child and clean restart')
