#!/usr/bin/env python3
"""Actual private server/cookie/owned PTY/VT observation, never a real model CLI."""
from pathlib import Path
from agent_read_cli_fixture import read as agent_read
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

assert len(sys.argv) in (2, 3)
binary = Path(sys.argv[1]).resolve()
graph_read = len(sys.argv) == 3 and sys.argv[2] == '--graph-read'
cli = Path(sys.argv[2]).resolve(strict=True) if len(sys.argv) == 3 and not graph_read else None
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

        first = native()  # Cookie only: no websocket/input grant for observation.
        if cli:
            time.sleep(.26)
            printed = agent_read(cli, url, cookie, 'get', workspace, pane, run)
            assert printed['agent'] == first['agent']
            assert printed['run_id'] == run and printed['expires_at'] - printed['observed_at'] == 5000
            assert agent_read(cli, url, cookie, 'get', workspace, pane, '0000', expected=2) == 'InputError'
            assert 'pid' not in printed and str(root) not in json.dumps(printed)
        live = WebSocket(url, cookie.split('=', 1)[1])
        if graph_read:
            other, _ = request('/api/v1/workspaces', {'cwd': str(project), 'shell': '/bin/sh'}, 201)
            assert other['workspace_id'] != workspace

        def graph_pane():
            reply = live.request(41, 'graph_read')
            expected = live.state()['snapshot']['workspaces']
            graph = reply['result']['workspaces']
            assert [group['workspace_id'] for group in graph] == [group['id'] for group in expected]
            assert len(graph) == 2
            for group, source in zip(graph, expected):
                assert group['label'] == source['label'] and group['group_id'] == source['group_id']
                assert [tab['tab_id'] for tab in group['tabs']] == [tab['id'] for tab in source['tabs']]
                for tab, source_tab in zip(group['tabs'], source['tabs']):
                    assert [row['pane_id'] for row in tab['panes']] == [row['id'] for row in source_tab['panes']]
            assert str(root) not in json.dumps(graph) and 'pid' not in json.dumps(graph)
            return next(row for group in graph for tab in group['tabs'] for row in tab['panes']
                        if row['pane_id'] == pane)

        if graph_read:
            assert graph_pane() == {
                'pane_id': pane, 'label': None, 'kind': 'terminal', 'run_id': run, 'agent': None, 'subagents': None,
            }
            assert live.request(42, 'graph_read', {'workspace_id': workspace})['error']['code'] == 'invalid_request'
        glyphs = '\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H'
        live.input(pane, run, glyphs.encode())
        deadline = time.monotonic() + 4
        while True:
            info, _ = request(f'/api/v1/panes/{pane}')
            if 'for shortcuts' in json.dumps(info, ensure_ascii=False):
                break
            assert time.monotonic() < deadline, 'private PTY output did not reach actual VT'
            time.sleep(.01)
        time.sleep(.26)
        inferred = observe()
        assert inferred['agent']['id'] == first['agent']['id']
        assert inferred['agent']['state'] == 'idle' and inferred['agent']['evidence'] == 'screen_idle'
        assert request('/api/v1/agents/observe', {
            'workspace_id': workspace, 'pane_id': pane, 'run_id': run, 'pid': 1,
        }, 400)[0] == {'error': {'code': 'agent_invalid'}}
        request(f'/api/v1/panes/{pane}/stop', method='POST', grant=live.connection, run=run)
        assert observe()['status'] == 'not_running'
        if graph_read:
            assert graph_pane()['run_id'] is None
        old_run = run
        request(f'/api/v1/panes/{pane}/start', method='POST')
        assert observe(409)['error']['code'] == 'agent_changed'
        if cli:
            assert agent_read(cli, url, cookie, 'get', workspace, pane, old_run, expected=1) == 'AgentRunChanged'
        status, _ = request(f'/api/v1/panes/{pane}/status')
        run = status['run_id']
        assert run != old_run
        if graph_read:
            row = graph_pane()
            assert row['run_id'] == run and row['agent'] is None and row['subagents'] is None
        fresh = native()
        assert fresh['agent']['id'] != first['agent']['id'] and fresh['agent']['state'] == 'unknown'
        request(f'/api/v1/panes/{pane}/stop', method='POST', grant=live.connection, run=run)
        live.close()
        stop(process)
        process, url = start(root / 'state', env)
        restored, _ = request('/api/v1/state')
        assert restored['snapshot']['workspaces'][0]['id'] == workspace
        assert observe(409)['error']['code'] == 'agent_changed'
        if cli:
            request('/api/v1/logout', method='POST')
            assert agent_read(cli, url, cookie, 'get', workspace, pane, run, expected=3) == 'AuthenticationError'
        stop(process)
    print('native agent runtime smoke passed: actual cookie/owned PTY/VT, bounded private DTO, fixed errors, stop/restart and joined shutdown')
    if graph_read:
        print('ok local graph: ordered workspaces and tabs, current PTY run, stop and restart, and strict arguments',
              flush=True)
    if cli:
        print('ok sodactl agent get: actual Codex foreground, exact run, invalid selection and real revoked session', flush=True)
finally:
    for process in processes:
        if process.poll() is None:
            process.kill()
            process.communicate(timeout=5)
