#!/usr/bin/env python3
"""Exercise local session history and resume on isolated real TTYs."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import sys
import tempfile
import time

from smoke_agent_history import setup, configure_project, SESSION
from smoke_operator_requests import server, login, call
from smoke_terminal_default_launch import outer
from smoke_terminal_tab_navigation import started, document
from smoke_terminal_viewer import resize

soda = str(Path(sys.argv[1]).resolve(strict=True))
Path(sys.argv[2]).resolve(strict=True)
CODEX = '11111111-1111-4111-8111-111111111111'


def build(root):
    base, prior, project, env = setup(root, 'T4')
    home = root / 'home-T4'
    records = home / '.codex/sessions/2026/11/20'
    records.mkdir(parents=True)
    entries = [
        {'type': 'session_meta', 'payload': {'id': CODEX, 'cwd': str(prior)}},
        {'type': 'response_item', 'payload': {'role': 'user', 'content': [
            {'type': 'input_text', 'text': 'T4_CODEX_TITLE'}]}},
    ]
    (records / f'rollout-2026-11-20T00-00-00-{CODEX}.jsonl').write_text(
        ''.join(json.dumps(entry) + '\n' for entry in entries))
    executable = r"""#!/usr/bin/python3
import json, os, sys
from pathlib import Path
with Path('resume-receipt.jsonl').open('a') as output:
    output.write(json.dumps({'cwd': os.getcwd(), 'args': sys.argv[1:],
                             'pane': os.environ['SODA_PANE_ID'], 'run': os.environ['SODA_PANE_RUN_ID']}) + '\n')
for line in sys.stdin:
    print('T4_CHILD_RECEIVED:' + line.rstrip(), flush=True)
"""
    for engine in ('claude', 'codex'):
        path = home / 'bin' / engine
        path.write_text(executable)
        path.chmod(0o700)
    return base, prior, project, env


def send(tty, key, marker):
    before = len(tty.data)
    os.write(tty.fd, key)
    try:
        return tty.until(marker, before, timeout=15)
    except AssertionError as error:
        raise AssertionError((bytes(key), bytes(marker), bytes(tty.data[-8000:]))) from error


def until_value(fn, description):
    deadline = time.monotonic() + 15
    while True:
        value = fn()
        if value:
            return value
        assert time.monotonic() < deadline, description
        time.sleep(.05)


def status(url, cookie, pane):
    return call(url, f'/api/v1/panes/{pane}/status', cookie=cookie)[1]


def scenario(engine, project_selected):
    with tempfile.TemporaryDirectory(prefix='soda-resume-tty-') as directory, ExitStack() as stack:
        root = Path(directory)
        base, prior, project, env = build(root)
        url, token = stack.enter_context(server(root, search_path=env['PATH'], child_test_environment=env))
        cookie = login(url, token)
        created = call(url, '/api/v1/workspaces', {'cwd': str(base), 'shell': '/bin/sh'},
                       cookie=cookie, expected=201)[1]
        origin, workspace = created['pane_id'], created['workspace_id']
        source = status(url, cookie, origin)['run_id']
        assert source
        if project_selected:
            configure_project(url, token, workspace, project)
        viewer_env = {'PATH': env['PATH'], 'HOME': env['HOME'], 'LANG': 'C.UTF-8',
                      'TERM': 'xterm-256color', 'XDG_STATE_HOME': str(root)}
        tty, _ = stack.enter_context(outer(soda, ['--state-dir', str(root / 'state')],
                                           root / 'viewer.pid', root, viewer_env))
        os.write(tty.fd, b'\n')
        at = started(tty, b'$')
        resize(tty.fd, 132, 40)
        at = tty.until(('input ' + origin[:8]).encode(), at)
        at = tty.until(b'\x1b[?25h', at)
        send(tty, b"printf 'T4_BEFORE_%s\\n' READY\r", b'T4_BEFORE_READY')
        # Cancel before selecting, then prove the origin still accepts input.
        at = send(tty, b'\x02H', b'Session history')
        tty.until(b'ISOLATED_HISTORY_T4', at)
        tty.until(b'T4_CODEX_TITLE', at)
        at = send(tty, b'\x1b', b'input ' + origin[:8].encode())
        tty.until(b'\x1b[?25h', at)
        try:
            send(tty, b"printf 'T4_ORIGIN_%s\\n' READY\r", b'T4_ORIGIN_READY')
        except AssertionError:
            print('origin status:', status(url, cookie, origin), flush=True)
            print('current focus:', document(url, cookie).get('focus'), flush=True)
            raise
        at = send(tty, b'\x02H', b'Session history')
        tty.until(b'ISOLATED_HISTORY_T4', at)
        tty.until(b'T4_CODEX_TITLE', at)
        # Determine the selected line from the current redraw, not the earlier frame.
        frame = bytes(tty.data[at:])
        chosen = b'> ' + engine.encode() + b'  '
        if chosen not in frame:
            at = send(tty, b'\x1b[B', chosen)
        else:
            tty.until(chosen, at)
        os.write(tty.fd, b' ')
        work = project if project_selected else base
        marker = work / 'resume-receipt.jsonl'
        def receipt():
            if not marker.exists(): return None
            rows = marker.read_text().splitlines()
            return [json.loads(row) for row in rows] if rows else None
        rows = until_value(receipt, 'engine startup receipt')
        assert len(rows) == 1, rows
        child = rows[0]
        expected = ['--resume', SESSION] if engine == 'claude' else ['resume', CODEX, '--cd', str(work)]
        assert child == {'cwd': str(work), 'args': expected,
                         'pane': child['pane'], 'run': child['run']}, child
        assert child['pane'] != origin and child['run'] != source
        assert status(url, cookie, child['pane'])['run_id'] == child['run']
        assert status(url, cookie, origin)['run_id'] == source
        at = tty.until(b'input ' + child['pane'][:8].encode(), at, timeout=20)
        tty.until(b'\x1b[?25h', at, timeout=15)
        send(tty, b'T4_CHILD_INPUT\r', b'T4_CHILD_RECEIVED:T4_CHILD_INPUT')
        current = document(url, cookie)
        assert (current.get('focus') or {}).get('pane_id') == child['pane'], current.get('focus')
        at = send(tty, b'\x02p', b'input ' + origin[:8].encode())
        tty.until(b'\x1b[?25h', at, timeout=15)
        until_value(lambda: (document(url, cookie).get('focus') or {}).get('pane_id') == origin,
                    'origin focus')
        send(tty, b"printf 'T4_ORIGIN_%s\\n' AFTER\r", b'T4_ORIGIN_AFTER')
        assert len(receipt()) == 1
        assert not (prior / 'resume-receipt.jsonl').exists()
        print('ok', engine, 'project' if project_selected else 'base', child, flush=True)


if __name__ == '__main__':
    scenario('claude', True)
    scenario('codex', False)
