#!/usr/bin/env python3
"""Verify an isolated release server's operator requests over HTTP and WebSocket."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
import json
import os
from pathlib import Path
import selectors
import signal
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import uuid

from native_ws import WebSocket


BINARY = Path(sys.argv[1]).resolve(strict=True)
PATH = '/api/v1/work/operator-request'
OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))


@contextmanager
def server(root, *, search_path=os.defpath, child_test_environment=None, observe_disconnect=False):
    env = {'HOME': str(root), 'PATH': search_path, 'LANG': 'C.UTF-8'}
    env.update(child_test_environment or {})
    fresh = not (root / 'state/auth.json').exists()
    with subprocess.Popen([BINARY, 'serve', '--state-dir', root / 'state',
                           '--listen', '127.0.0.1:0'], cwd=root, env=env,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
        complete = False
        try:
            ready = record(process.stdout)
            assert ready['event'] == 'ready'
            issued = record(process.stderr) if fresh else None
            assert issued is None or issued['event'] == 'token_created'
            address = ready['url'], issued['token'] if issued else None
            yield (*address, process) if observe_disconnect else address
            complete = True
        finally:
            if process.poll() is None:
                process.terminate()
            try:
                _, stderr = process.communicate(timeout=12)
            except subprocess.TimeoutExpired:
                process.kill()
                process.communicate(timeout=5)
                if complete:
                    raise
            if complete:
                expected = (0, -signal.SIGKILL) if observe_disconnect else (0,)
                assert process.returncode in expected and not stderr, 'isolated server failed to stop'


def record(stream):
    with selectors.DefaultSelector() as selector:
        selector.register(stream, selectors.EVENT_READ)
        assert selector.select(8), 'isolated server did not become ready'
        return json.loads(stream.readline())


def call(url, path, data=None, *, cookie=None, connection=None, run=None, expected=200, method=None):
    headers = {'Content-Type': 'application/json'}
    if cookie:
        headers['Cookie'] = cookie
    if connection:
        headers['Soda-Connection-Id'] = connection
    if run:
        headers['Soda-Run-Id'] = run
    request = urllib.request.Request(url + path, headers=headers, method=method,
                                     data=None if data is None else json.dumps(data).encode())
    try:
        response = OPENER.open(request, timeout=6)
    except urllib.error.HTTPError as error:
        response = error
    with response:
        raw = response.read(48 * 1024 + 1)
        assert len(raw) <= 48 * 1024
        payload = json.loads(raw)
        if expected is not None:
            assert response.status == expected, (path, response.status, expected)
        if path == PATH:
            assert response.headers['Cache-Control'] == 'no-store'
        return response.status, payload, response.headers


def login(url, token):
    _, _, headers = call(url, '/api/v1/login', {'token': token})
    return headers['Set-Cookie'].split(';', 1)[0]


def configure(url, cookie, ws, workspace, path):
    def app(route, data, expected=200):
        return call(url, f'/api/v1/apps/{route}', data, cookie=cookie,
                    connection=ws.connection, expected=expected)[1]

    catalogue = app('catalog', {'workspace_id': workspace})
    operation = str(uuid.uuid4())
    app('change', {'operation_id': operation, 'expected_revision': catalogue['source_revision'],
                   'change': {'kind': 'set_project', 'workspace_id': workspace,
                              'project_dir': str(path)}}, expected=202)
    deadline = time.monotonic() + 5
    while True:
        result = app('operation', {'operation_id': operation})
        if result['status'] == 'succeeded':
            assert result['effect'] == 'applied'
            return
        assert result['status'] not in ('rejected', 'uncertain')
        assert time.monotonic() < deadline, 'project setup timed out'
        time.sleep(.01)


def setup_screen(stack, url, cookie):
    ws = WebSocket(url, cookie.split('=', 1)[1])
    stack.callback(ws.socket.close)
    return ws


def exercise(root):
    project = root / 'project'
    project.mkdir(mode=0o700)
    with server(root) as (url, token), ExitStack() as stack:
        owner = login(url, token)
        viewer = login(url, token)
        ws1, ws2 = [setup_screen(stack, url, cookie) for cookie in (owner, viewer)]
        _, created, _ = call(url, '/api/v1/workspaces',
                             {'cwd': str(project), 'shell': '/bin/cat'}, cookie=owner, expected=201)
        workspace, pane = created['workspace_id'], created['pane_id']
        _, before, _ = call(url, f'/api/v1/panes/{pane}/status', cookie=owner)
        run = before['run_id']
        assert run
        configure(url, owner, ws1, workspace, project)
        session_file = root / 'state' / 'session.json'
        session = session_file.read_bytes()

        target = {'workspace_id': workspace, 'pane_id': pane, 'run_id': run}
        create = dict(target, action='create', operation_id=str(uuid.uuid4()), kind='claude')
        listing = {'workspace_id': workspace, 'action': 'list'}

        def operate(data, cookie=owner, ws=None, expected=200):
            return call(url, PATH, data, cookie=cookie, expected=expected,
                        connection=ws.connection if ws else None)[:2]

        assert operate(listing, None, expected=401)[1] == {
            'error': {'code': 'authentication_required'}}
        pending = operate(create)[1]['request']
        assert pending['state'] == 'pending' and pending == operate(create)[1]['request']
        assert operate(listing, viewer)[1]['requests'] == [pending]
        claim = {'request_id': pending['request_id'], 'action': 'claim'}
        assert operate(claim, owner, ws2, 401)[1]['error']['code'] == 'authentication_required'
        actors = [(owner, ws1), (viewer, ws2)]
        with ThreadPoolExecutor(max_workers=2) as executor:
            outcomes = [future.result() for future in [
                executor.submit(operate, claim, cookie, ws, None) for cookie, ws in actors]]
        statuses = [status for status, _ in outcomes]
        assert sorted(statuses) == [200, 409], statuses
        winner = statuses.index(200)
        report = dict(claim, action='finish', result='launched', claim=outcomes[winner][1]['claim'])
        assert len(report['claim']) == 64
        assert operate(report, *actors[1 - winner], expected=404)[1]['error']['code'] == 'work_not_found'
        assert operate(claim, *actors[winner], expected=409)[1]['error']['code'] == 'work_changed'
        finished = operate(report, *actors[winner])[1]
        assert 'claim' not in finished and finished['request']['state'] == 'launched'

        second = operate(dict(create, operation_id=str(uuid.uuid4())))[1]['request']
        rejected = operate(dict(action='reject', request_id=second['request_id']), viewer, ws2)[1]
        assert rejected['request']['state'] == 'rejected'
        assert session_file.read_bytes() == session and not list(project.iterdir())
        _, after, _ = call(url, f'/api/v1/panes/{pane}/status', cookie=owner)
        assert after['run_id'] == run and after['pid'] == before['pid']
        assert all('claim' not in row for row in operate(listing)[1]['requests'])

        call(url, '/api/v1/logout', cookie=viewer, method='POST')
        assert operate(listing, viewer, expected=401)[1]['error']['code'] == 'authentication_required'
        stopped = operate(dict(create, operation_id=str(uuid.uuid4())))[1]['request']
        call(url, f'/api/v1/panes/{pane}/stop', cookie=owner, method='POST',
             connection=ws1.connection, run=run)
        assert operate(listing)[1]['requests'] == []
        assert operate(dict(action='reject', request_id=stopped['request_id']),
                       owner, ws1, 409)[1]['error']['code'] == 'work_changed'
    with server(root) as (url, initial):
        assert initial is None
        _, result, _ = call(url, PATH, listing, cookie=owner)
        assert result == {'version': 1, 'requests': []}


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='soda-operator-requests-') as temporary:
        exercise(Path(temporary))
    print('native operator requests smoke passed: actual PTY, two native WebSockets, one claim, one finish, reject, volatile ledger')
