#!/usr/bin/env python3
"""Private real-PTY prompt smoke; uses a recording fake, never a provider."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile
import time

from smoke_agent_graph_links import wait_for
from smoke_operator_requests import call, login, server, setup_screen


def make_terminal(root):
    interpreter, launcher, fixture = (root / name for name in ('codex', 'launch', 'recorder.py'))
    shutil.copyfile('/usr/bin/python3', interpreter)
    interpreter.chmod(0o700)
    fixture.write_text(r'''
import os
from pathlib import Path
import select
import sys
import time
import tty

root = Path(sys.argv[1])
tty.setraw(0)
last = None
with (root / 'bytes').open('ab', buffering=0) as captured:
    while True:
        mode = (root / 'mode').read_text() if (root / 'mode').exists() else 'idle'
        if mode != last:
            if mode == 'working':
                os.write(1, ('\x1b[2J\x1b[21;1H  ◦ Working (2s • esc to interrupt)'
                             '\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H').encode())
            else:
                os.write(1, '\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H'.encode())
            last = mode
        if select.select([0], [], [], .02)[0]:
            data = os.read(0, 4096)
            if not data:
                break
            captured.write(data)
''')
    launcher.write_text('#!/bin/sh\nexec ' + shlex.join([str(interpreter), str(fixture), str(root)]) + '\n')
    launcher.chmod(0o700)
    return launcher


def exercise(root, cli):
    launcher = make_terminal(root)
    children = []
    env = {'PATH': os.defpath, 'LANG': 'C.UTF-8'}
    try:
        with server(root, child_test_environment={
            'TMPDIR': str(root), 'CODEX_HOME': str(root / 'codex-config'),
            'CLAUDE_CONFIG_DIR': str(root / 'claude-config'),
            'XDG_CONFIG_HOME': str(root / 'config'), 'XDG_DATA_HOME': str(root / 'data'),
            'XDG_CACHE_HOME': str(root / 'cache'),
        }) as (url, token), ExitStack() as stack:
            cookie = login(url, token)
            env['SODA_SESSION'] = cookie.split('=', 1)[1]
            ws = setup_screen(stack, url, cookie)
            _, created, _ = call(url, '/api/v1/workspaces',
                                 {'cwd': str(root), 'shell': str(launcher)}, cookie=cookie, expected=201)
            pane, workspace = created['pane_id'], created['workspace_id']
            run = call(url, f'/api/v1/panes/{pane}/status', cookie=cookie)[1]['run_id']
            target = {'workspace_id': workspace, 'pane_id': pane, 'run_id': run}
            captured = root / 'bytes'
            wait_for(captured.exists)

            def observed(evidence):
                status, value, _ = call(url, '/api/v1/agents/observe', target,
                                        cookie=cookie, expected=None)
                return status == 200 and (value.get('agent') or {}).get('evidence') == evidence

            def invoke(text, wait=False):
                args = [str(cli), 'agent', 'prompt', pane, '--text', text, '--url', url]
                if wait:
                    args += ['--wait', '--timeout', '10000']
                child = subprocess.Popen(args, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
                children.append(child)
                return child

            def result(child, code):
                out, err = child.communicate(timeout=14)
                assert child.returncode == code and not err and out.count(b'\n') == 1, (child.returncode, out, err)
                return json.loads(out)

            def assert_waiting(child):
                if child.poll() is not None:
                    out, err = child.communicate(timeout=1)
                    raise AssertionError(f'prompt exited early: code={child.returncode}, stdout={out!r}, stderr={err!r}')

            def working_drawn():
                info = call(url, f'/api/v1/panes/{pane}', cookie=cookie)[1]
                return any('Working (2s' in row for row in (info.get('terminal') or {}).get('screen', []))

            def assert_written(value, text):
                assert value['version'] == 1 and value['target']['pane_id'] == pane
                assert value['target']['workspace_id'] == workspace and value['target']['run_id'] == run
                expected = value['expected_bytes']
                assert expected in (len(text.encode()) + 1, len(text.encode()) + 13)
                assert value['write'] == {'outcome': 'written', 'bytes': expected}

            wait_for(lambda: observed('screen_idle'))
            # Leave the composer stable before its protected confirmation.
            time.sleep(1.1)
            text = 'first prompt'
            plain = result(invoke(text), 0)
            assert_written(plain, text)
            assert plain['wait'] == {'status': 'not_requested'}
            wait_for(lambda: captured.read_bytes() == text.encode() + b'\r')

            # Recording does not echo or change the fake composer. The next write
            # is accepted in idle; keep idle after the bytes arrive before activity.
            time.sleep(1.1)
            text2 = 'second prompt'
            waiting = invoke(text2, wait=True)
            expected_bytes = (text + '\r' + text2 + '\r').encode()
            wait_for(lambda: captured.read_bytes() == expected_bytes)
            time.sleep(1.5)
            assert_waiting(waiting)
            (root / 'mode').write_text('working')
            wait_for(working_drawn)
            time.sleep(.8)  # Allow the independent CLI observer to see activity.
            assert_waiting(waiting)
            (root / 'mode').write_text('idle')
            reached = result(waiting, 0)
            assert_written(reached, text2)
            assert reached['wait']['status'] == 'reached'
            assert reached['wait']['observation']['agent']['state'] == 'idle'
            assert reached['wait']['observation']['agent']['id'] == reached['target']['agent_id']
            assert captured.read_bytes() == expected_bytes

            # A new wait retains the written receipt even if its run disappears.
            time.sleep(1.1)
            text3 = 'third prompt'
            waiting = invoke(text3, wait=True)
            expected_bytes += (text3 + '\r').encode()
            wait_for(lambda: captured.read_bytes() == expected_bytes)
            time.sleep(1.5)
            assert_waiting(waiting)
            call(url, f'/api/v1/panes/{pane}/stop', cookie=cookie,
                 connection=ws.connection, run=run, method='POST')
            call(url, f'/api/v1/panes/{pane}/start', cookie=cookie, method='POST')
            changed = result(waiting, 1)
            assert_written(changed, text3)
            assert changed['wait'] == {'status': 'failed', 'error': 'AgentRunChanged'}
            assert captured.read_bytes() == expected_bytes
    finally:
        for child in children:
            if child.poll() is None:
                child.kill()
                child.communicate(timeout=5)


if __name__ == '__main__':
    assert len(sys.argv) == 3, 'pass absolute soda and sodactl binaries'
    cli = Path(sys.argv[2]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix='soda-agent-prompt-') as temporary:
        exercise(Path(temporary), cli)
    print('ok agent prompt: real PTY receipt, activity wait and changed run', flush=True)
