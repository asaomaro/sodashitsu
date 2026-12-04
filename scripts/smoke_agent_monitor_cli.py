#!/usr/bin/env python3
"""Actual private server/cookie/owned PTY/VT observation, never a real model CLI."""
from pathlib import Path
from native_ws import WebSocket
import json
import os
import selectors
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import uuid

assert len(sys.argv) == 3
binary = Path(sys.argv[1]).resolve(strict=True)
cli = Path(sys.argv[2]).resolve(strict=True)
processes = []


def line(stream):
    with selectors.DefaultSelector() as selector:
        selector.register(stream, selectors.EVENT_READ)
        assert selector.select(10), 'private agent server ready timeout'
        raw = stream.readline()
        assert raw, 'private agent server exited before ready'
        return json.loads(raw)


def start(state, env):
    process = subprocess.Popen(
        [str(binary), 'serve', '--state-dir', str(state), '--listen', '127.0.0.1:0'],
        cwd=env['HOME'], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    processes.append(process)
    ready = line(process.stdout)
    assert ready['event'] == 'ready' and ready['api_version'] == 1
    return process, ready['url']


def stop(process):
    process.terminate()
    process.communicate(timeout=12)
    assert process.returncode == 0, 'private agent server did not join its resources'


try:
    with tempfile.TemporaryDirectory(prefix='soda-agent-runtime-process-') as temporary:
        root = Path(temporary)
        home = root / 'home'
        home.mkdir()
        project = root / 'project'
        project.mkdir()
        program = root / 'codex'
        shutil.copyfile('/bin/cat', program)
        program.chmod(0o700)
        shell = root / 'screen-fixture'
        shell.write_text(f"#!/bin/sh\n/usr/bin/stty -echo -icanon\nexec '{program}'\n")
        shell.chmod(0o700)
        env = {
            'HOME': str(home), 'PATH': os.defpath, 'LANG': 'C.UTF-8',
            'CODEX_HOME': str(root / 'codex-config'),
            'CLAUDE_CONFIG_DIR': str(root / 'claude-config'),
            'XDG_CONFIG_HOME': str(root / 'config'),
            'XDG_DATA_HOME': str(root / 'data'),
            'XDG_CACHE_HOME': str(root / 'cache'),
        }
        process, url = start(root / 'state', env)
        issued = line(process.stderr)
        assert issued['event'] == 'token_created'
        token = issued['token']
        cookie = None
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

        def request(path, payload=None, expected=200, method=None, grant=None, run=None):
            headers = {}
            if cookie:
                headers['Cookie'] = cookie
            if grant:
                headers['Soda-Connection-Id'] = grant
            if run:
                headers['Soda-Run-Id'] = run
            data = None
            if payload is not None:
                data = json.dumps(payload, ensure_ascii=False, separators=(',', ':')).encode()
                headers['Content-Type'] = 'application/json'
            req = urllib.request.Request(url + path, data=data, headers=headers,
                                         method=method or ('POST' if payload is not None else 'GET'))
            try:
                response = opener.open(req, timeout=7)
            except urllib.error.HTTPError as failure:
                response = failure
            with response:
                assert response.status == expected, 'unexpected private agent HTTP status'
                assert response.headers['Cache-Control'] == 'no-store'
                raw = response.read(4 * 1024 * 1024 + 1)
                assert len(raw) <= 4 * 1024 * 1024
                if path.startswith('/api/v1/agents/'):
                    assert len(raw) <= 4096
                return json.loads(raw), response.headers

        assert request('/api/v1/agents/unknown', {}, 401)[0] == {'error': {'code': 'authentication_required'}}
        _, headers = request('/api/v1/login', {'token': token})
        cookie = headers['Set-Cookie'].split(';', 1)[0]
        created, _ = request('/api/v1/workspaces', {'cwd': str(project), 'shell': str(shell)}, 201)
        workspace = created['workspace_id']
        state, _ = request('/api/v1/state')
        pane = state['snapshot']['workspaces'][0]['tabs'][0]['panes'][0]['id']
        status, _ = request(f'/api/v1/panes/{pane}/status')
        run = status['run_id']

        def observe(expected=200, target_run=None):
            target = {'workspace_id': workspace, 'pane_id': pane, 'run_id': target_run or run}
            value, _ = request('/api/v1/agents/observe', target, expected)
            if expected == 200:
                assert set(value) == {'version', 'workspace_id', 'pane_id', 'run_id', 'observed_at', 'expires_at', 'status', 'agent'}
                assert value['version'] == 1
                assert (value['workspace_id'], value['pane_id'], value['run_id']) == (workspace, pane, target['run_id'])
                assert value['expires_at'] - value['observed_at'] == 5000
                assert 0 < value['observed_at'] < value['expires_at'] <= 9007199254740991
                agent = value['agent']
                assert (value['status'] == 'observed') == (agent is not None)
                if agent:
                    assert set(agent) == {'id', 'kind', 'state', 'evidence'}
                    assert str(uuid.UUID(agent['id'])) == agent['id']
                    assert agent['id'] not in (workspace, pane, target['run_id'])
                assert str(root) not in json.dumps(value) and 'pid' not in value
            return value

        def native():
            deadline = time.monotonic() + 4
            while True:
                value = observe()
                if value['agent'] and value['agent']['kind'] == 'codex':
                    return value
                assert time.monotonic() < deadline, 'private native exec was not observed'
                time.sleep(.26)

        first = native()
        assert first['agent']['state'] == 'unknown'
        live = WebSocket(url, cookie.split('=', 1)[1])
        cli_env = {'PATH': os.defpath, 'LANG': 'C.UTF-8',
                   'SODA_SESSION': cookie.split('=', 1)[1]}

        def invoke(*args):
            child = subprocess.Popen([str(cli), 'agent', *args, '--url', url],
                                     env=cli_env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            processes.append(child)
            return child

        def result(child, expected=0, error=None):
            out, err = child.communicate(timeout=12)
            assert child.returncode == expected, (child.returncode, err)
            if expected == 0:
                assert not err and out.count(b'\n') == 1
                return json.loads(out)
            assert not out and err.count(b'\n') == 1
            assert json.loads(err)['error']['name'] == error

        def call(*args, expected=0, error=None):
            return result(invoke(*args), expected, error)

        # Create an ordinary shell and a second terminal which is then stopped.
        other, _ = request('/api/v1/workspaces', {'cwd': str(project), 'shell': '/bin/sh'}, 201)
        stopped, _ = request('/api/v1/workspaces', {'cwd': str(project), 'shell': str(shell)}, 201)
        snap, _ = request('/api/v1/state')
        def pane_for(workspace_id):
            ws = next(w for w in snap['snapshot']['workspaces'] if w['id'] == workspace_id)
            return ws['tabs'][0]['panes'][0]['id']
        shell_pane = pane_for(other['workspace_id'])
        stopped_pane = pane_for(stopped['workspace_id'])
        stopped_status, _ = request(f'/api/v1/panes/{stopped_pane}/status')
        request(f'/api/v1/panes/{stopped_pane}/stop', method='POST',
                grant=live.connection, run=stopped_status['run_id'])

        invalid_env = dict(cli_env, SODA_SESSION='A' * 43)
        denied = subprocess.Popen([str(cli), 'agent', 'list', '--url', url], env=invalid_env,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        processes.append(denied)
        result(denied, 3, 'AuthenticationError')

        listed = call('list')
        assert listed['version'] == 1
        assert [row['pane_id'] for row in listed['agents']] == [pane]
        row = listed['agents'][0]
        assert (row['workspace_id'], row['run_id'], row['agent']['kind']) == (workspace, run, 'codex')
        assert str(uuid.UUID(row['agent']['id'])) == row['agent']['id']
        assert shell_pane not in [row['pane_id'] for row in listed['agents']]
        assert stopped_pane not in [row['pane_id'] for row in listed['agents']]

        # The waiter begins while state is unknown; after it is demonstrably still
        # alive, draw the same idle glyphs as the original runtime smoke.
        pending = invoke('wait', pane, '--until', 'idle', '--timeout', '6000')
        time.sleep(.8)
        assert pending.poll() is None, 'unknown state must not satisfy idle'
        glyphs = '\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H'
        live.input(pane, run, glyphs.encode())
        deadline = time.monotonic() + 4
        while True:
            info, _ = request(f'/api/v1/panes/{pane}')
            if 'for shortcuts' in json.dumps(info, ensure_ascii=False):
                break
            assert time.monotonic() < deadline, 'private PTY output did not reach actual VT'
            time.sleep(.01)
        waited = result(pending)
        assert waited['status'] == 'observed' and waited['agent']['state'] == 'idle'
        assert waited['agent']['id'] == first['agent']['id'] and waited['run_id'] == run
        immediate = call('wait', pane, '--until', 'idle', '--timeout', '3000')
        assert immediate['agent']['kind'] == 'codex' and immediate['agent']['state'] == 'idle'
        assert immediate['run_id'] == run and str(uuid.UUID(immediate['agent']['id'])) == immediate['agent']['id']

        expected_screen = info['terminal']['screen']
        full = call('read', pane)
        assert (full['version'], full['workspace_id'], full['pane_id'], full['run_id']) == (1, workspace, pane, run)
        assert str(uuid.UUID(full['agent_id'])) == full['agent_id']
        assert full['screen'] == expected_screen
        tail = call('read', pane, '--lines', '3')
        assert tail['screen'] == expected_screen[-3:]
        call('wait', pane, '--until', 'working', '--timeout', '800', expected=1, error='AgentWaitTimeout')

        pending = invoke('wait', pane, '--until', 'working', '--timeout', '6000')
        time.sleep(.8)
        assert pending.poll() is None
        request(f'/api/v1/panes/{pane}/stop', method='POST', grant=live.connection, run=run)
        request(f'/api/v1/panes/{pane}/start', method='POST')
        result(pending, 1, 'AgentRunChanged')
        live.close()
        stop(process)
    print('ok agent monitor: real authenticated list/read/wait, terminal and run change', flush=True)
finally:
    for process in processes:
        if process.poll() is None:
            process.kill()
            process.communicate(timeout=5)
