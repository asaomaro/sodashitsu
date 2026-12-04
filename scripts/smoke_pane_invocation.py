#!/usr/bin/env python3
"""Exercise the local status command in two actual owned terminal processes."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path
from agent_read_cli_fixture import read as agent_read
from native_ws import WebSocket
import json
import os
import selectors
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import uuid

assert sys.argv[3:] in (
    [], ['--agent-reports'], ['--subagent-reports'], ['--work-binding'], ['--work-memory'], ['--work-memory-cli'], ['--agent-usage'], ['--pane-display'],
)
normal_work_cli = sys.argv[3:] == ['--work-memory-cli']
if normal_work_cli:
    sys.argv[3:] = ['--work-memory']
SODA, SODACTL = map(lambda path: Path(path).resolve(strict=True), sys.argv[1:3])
PANE, RUN, SOCKET, CAPABILITY = ('SODA_PANE_ID', 'SODA_PANE_RUN_ID',
                               'SODA_PANE_SOCKET', 'SODA_PANE_CAPABILITY')
PROBE = """import json, os, pathlib, signal, subprocess, sys, termios

tty = sys.stdin.fileno()
settings = termios.tcgetattr(tty)
settings[3] &= ~termios.ECHO
termios.tcsetattr(tty, termios.TCSANOW, settings)
pathlib.Path('ready').touch()
streams = {}
for line in sys.stdin:
    action = json.loads(line)
    temp = pathlib.Path('result.tmp')
    if action == {'ping': True}:
        temp.write_text('{"pong":true}')
        temp.replace('result.json')
        continue
    argv = [sys.argv[1], 'pane', 'status', '--current']
    hook = action.get('hook')
    payload = None
    if hook is not None:
        argv = [sys.argv[1], 'agent', 'report-hook', '--engine', action['engine']]
        payload = json.dumps(hook)
    if 'display' in action:
        argv = [sys.argv[1], 'display', *action['display']]
        payload = action.get('stdin')
    env = os.environ.copy()
    clean = 'SODA_TOKEN' not in env and 'SODA_SESSION' not in env
    env.update(action.get('env', {}))
    if 'stream_start' in action:
        key = action['stream_start']
        with pathlib.Path(key + '.stream').open('wb') as out, pathlib.Path(key + '.err').open('wb') as err:
            streams[key] = subprocess.Popen(argv, env=env, stdin=subprocess.DEVNULL, stdout=out, stderr=err)
        temp.write_text(json.dumps({'stream': key}))
        temp.replace('result.json')
        continue
    if 'stream_stop' in action:
        child = streams.pop(action['stream_stop'])
        child.send_signal(signal.SIGINT)
        temp.write_text(json.dumps({'stream_exit': child.wait(timeout=4)}))
        temp.replace('result.json')
        continue
    result = subprocess.run(argv + action.get('args', []), env=env,
                            input=payload, capture_output=True, text=True, timeout=5)
    secret = env.get('SODA_PANE_CAPABILITY')
    if secret and (secret in result.stdout or secret in result.stderr):
        raise RuntimeError('local CLI exposed capability')
    temp.write_text(json.dumps({'code': result.returncode, 'out': result.stdout,
                                'err': result.stderr, 'generic_auth_absent': clean}))
    temp.replace('result.json')
"""


def wait_for_result(path):
    deadline = time.monotonic() + 5
    while not path.exists():
        assert time.monotonic() < deadline, 'owned PTY did not produce its probe outcome'
        time.sleep(.01)


def record(stream):
    with selectors.DefaultSelector() as poll:
        poll.register(stream, selectors.EVENT_READ)
        assert poll.select(8), 'native server did not report readiness'
        return json.loads(stream.readline())


def connect(name):
    peer = socket.socket(socket.AF_UNIX)
    try:
        peer.settimeout(3.5)
        peer.connect('\0' + name)
        return peer
    except BaseException:
        peer.close()
        raise


def packet(scope, operation='status'):
    return json.dumps({'version': 1, 'pane_id': scope[PANE], 'run_id': scope[RUN],
                       'operation': operation, 'capability': scope[CAPABILITY]}).encode() + b'\n'


def request_socket(scope, operation='status'):
    with connect(scope[SOCKET]) as peer:
        peer.sendall(packet(scope, operation))
        with peer.makefile('rb') as reader:
            return json.loads(reader.read(1025))


def raw_scope(info):
    entries = Path(f"/proc/{info['pid']}/environ").read_bytes().split(b'\0')
    env = dict(entry.split(b'=', 1) for entry in entries if b'=' in entry)
    result = {key: env[key.encode()].decode() for key in (PANE, RUN, SOCKET, CAPABILITY)}
    assert b'SODA_TOKEN' not in env and b'SODA_SESSION' not in env
    return result


def run(root, verify_reports, verify_children, verify_binding, verify_memory, verify_usage, verify_display):
    env = {'HOME': str(root), 'PATH': os.defpath, 'LANG': 'C.UTF-8',
           'SODA_TOKEN': 'fixture-token-not-for-children',
           'SODA_SESSION': 'fixture-session-not-for-children',
           SOCKET: 'fixture-preexisting-socket', PANE: 'fixture-preexisting-pane',
           RUN: 'fixture-preexisting-run', CAPABILITY: 'fixture-preexisting-capability'}
    state = root / 'state'
    program = root / 'fixture'
    program.write_text(f"#!/bin/sh\nexec /usr/bin/python3 '{root / 'probe.py'}' '{SODACTL}'\n")
    program.chmod(0o700)
    (root / 'probe.py').write_text(PROBE)
    cookie = None
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def start(stack):
        process = stack.enter_context(subprocess.Popen(
            [SODA, 'serve', '--state-dir', state, '--listen', '127.0.0.1:0'],
            cwd=root, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env))
        def reap():
            if process.poll() is None:
                process.kill()
                process.communicate(timeout=5)
        stack.callback(reap)
        ready = record(process.stdout)
        assert ready['event'] == 'ready'
        return process, ready['url']

    def stop(process):
        process.terminate()
        _, errors = process.communicate(timeout=12)
        assert process.returncode == 0 and not errors, 'private server did not finish shutdown'

    def http(path, method='GET', body=None, expected=200, scope=None, raw=False):
        headers = {'Cookie': cookie} if cookie else {}
        if scope:
            headers['Soda-Connection-Id'] = scope[0]
            if scope[1] is not None:
                headers['Soda-Run-Id'] = scope[1]
        if body is not None:
            headers['Content-Type'] = 'application/json'
        request = urllib.request.Request(url + path, data=None if body is None else json.dumps(body).encode(),
                                         headers=headers, method=method)
        try:
            response = opener.open(request, timeout=4)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            assert response.status in (expected if isinstance(expected, tuple) else (expected,)), 'unexpected status in private server fixture'
            payload = response.read(4 * 1024 * 1024 + 1)
            return (payload if raw else json.loads(payload)), response.headers

    def info(pane):
        return http(f'/api/v1/panes/{pane}/status')[0]

    def probe(ws, pane, run_id, directory, action):
        result = directory / 'result.json'
        result.unlink(missing_ok=True)
        ws.input(pane, run_id, json.dumps(action).encode() + b'\n')
        wait_for_result(result)
        return json.loads(result.read_bytes())

    def positive(result, pane, run_id):
        assert result['code'] == 0 and result['generic_auth_absent'] and not result['err']
        assert json.loads(result['out']) == {
            'version': 1, 'result': {'status': 'running', 'pane_id': pane, 'run_id': run_id}}

    def reported(workspace, pane, run, status, agent=None):
        value, headers = http('/api/v1/agents/reported', 'POST',
                              {'workspace_id': workspace, 'pane_id': pane, 'run_id': run})
        assert headers['Cache-Control'] == 'no-store'
        assert value == {'version': 1, 'workspace_id': workspace, 'pane_id': pane,
                         'run_id': run, 'status': status, 'agent': agent}

    def usage(workspace, pane, run, expected=200):
        value, headers = http('/api/v1/agents/usage', 'POST',
                              {'workspace_id': workspace, 'pane_id': pane, 'run_id': run}, expected)
        assert headers['Cache-Control'] == 'no-store'
        return value

    def hook(ws, pane, run_id, directory, engine, id, *, source=None, env=None):
        event = {'hook_event_name': 'SessionEnd' if source is None else 'SessionStart',
                 'session_id': id, 'cwd': str(root), 'transcript_path': '/ignored-fixture'}
        if source is not None:
            event['source'] = source
        else:
            event['reason'] = 'other'
        send_hook(ws, pane, run_id, directory, engine, event, env)

    def send_hook(ws, pane, run_id, directory, engine, event, env=None):
        result = probe(ws, pane, run_id, directory,
                       {'hook': event, 'engine': engine, 'env': env or {}})
        assert result == {'code': 0, 'out': '', 'err': '', 'generic_auth_absent': True}

    def activity_hook(ws, pane, run_id, directory, scope, engine, event, state, *, stale_run=None):
        # Observe the actual CLI wire request and actual server reply at the socket.
        # The CLI still runs inside the owned PTY with its own capability.
        proxy = 'sodashitsu-pane-' + str(uuid.uuid4())
        with socket.socket(socket.AF_UNIX) as listen, ThreadPoolExecutor(max_workers=1) as worker:
            listen.bind('\0' + proxy)
            listen.listen(1)
            listen.settimeout(5)

            def exchange():
                client, _ = listen.accept()
                with client, connect(scope[SOCKET]) as server:
                    client.settimeout(2)
                    with client.makefile('rb') as framed:
                        request = framed.readline(1025)
                    message = json.loads(request)
                    assert message == {
                        'version': 1, 'operation': 'agent_report',
                        'pane_id': pane, 'run_id': stale_run or run_id,
                        'capability': scope[CAPABILITY],
                        'event': {
                            'type': 'input_activity', 'engine': engine,
                            'session_id': event['session_id'], 'state': state,
                        },
                    }, 'hook wire request carries unexpected fields'
                    server.sendall(request)
                    with server.makefile('rb') as framed:
                        response = framed.readline(1025)
                    client.sendall(response)
                    return json.loads(response)

            observed = worker.submit(exchange)
            override = {SOCKET: proxy}
            if stale_run:
                override[RUN] = stale_run
            send_hook(ws, pane, run_id, directory, engine, event, override)
            response = observed.result(timeout=5)
            if stale_run:
                assert response == {'version': 1, 'error': {'code': 'stale_pane'}}
            else:
                assert response == {'version': 1, 'result': {
                    'pane_id': pane, 'run_id': run_id, 'accepted': True,
                }}

    def child_hook(ws, pane, run_id, directory, parent, child, *, kind=None, env=None):
        event = {'hook_event_name': 'SubagentStart' if kind else 'SubagentStop',
                 'session_id': parent, 'agent_id': child, 'agent_type': kind or 'Explore',
                 'cwd': str(directory), 'transcript_path': '/ignored-parent'}
        if kind is None:
            event.update(stop_hook_active=False, agent_transcript_path='/ignored-child',
                         last_assistant_message='ignored child text')
        send_hook(ws, pane, run_id, directory, 'claude', event, env)

    def children(workspace, pane, run, expected=None):
        value, headers = http('/api/v1/agents/subagents', 'POST',
                              {'workspace_id': workspace, 'pane_id': pane, 'run_id': run})
        assert headers['Cache-Control'] == 'no-store'
        assert value == {'version': 1, 'workspace_id': workspace, 'pane_id': pane,
                         'run_id': run, 'status': 'unreported' if expected is None else 'reported',
                         'count': None if expected is None else len(expected),
                         'agents': [{'agent_id': id, 'agent_type': kind} for id, kind in expected or []],
                         'list_truncated': False, 'count_incomplete': False}

    def report_cycle(ws, directory, engine, ws_id, pane, run_id):
        first = engine + '_first'
        fresh = engine + '_fresh'
        reported(ws_id, pane, run_id, 'unreported')
        for source in ('startup', 'resume'):
            hook(ws, pane, run_id, directory, engine, first, source=source)
            reported(ws_id, pane, run_id, 'reported',
                     {'engine': engine, 'session_id': first, 'source': source})
        hook(ws, pane, run_id, directory, engine, fresh, source='clear')
        hook(ws, pane, run_id, directory, engine, first)
        reported(ws_id, pane, run_id, 'reported',
                 {'engine': engine, 'session_id': fresh, 'source': 'clear'})
        hook(ws, pane, run_id, directory, engine, fresh)
        reported(ws_id, pane, run_id, 'ended')

    def configure_project(ws, workspace, project):
        scope = (ws.connection, None)
        current, _ = http('/api/v1/apps/catalog', 'POST', {'workspace_id': workspace}, scope=scope)
        operation = str(uuid.uuid4())
        http('/api/v1/apps/change', 'POST', {
             'operation_id': operation, 'expected_revision': current['source_revision'],
             'change': {'kind': 'set_project', 'workspace_id': workspace, 'project_dir': str(project)},
             }, expected=202, scope=scope)
        deadline = time.monotonic() + 4
        while True:
            result, _ = http('/api/v1/apps/operation', 'POST', {'operation_id': operation}, scope=scope)
            if result['status'] in ('succeeded', 'rejected', 'uncertain'):
                assert result['status'] == 'succeeded' and result['effect'] == 'applied'
                return
            assert time.monotonic() < deadline, 'test PJ setup did not settle'
            time.sleep(.01)

    def work_http(path, method, body, expected=200):
        if not normal_work_cli:
            return http(path, method, body, expected=expected)
        action = body['action']
        args = [str(SODACTL), 'workspace']
        if path.endswith('/binding'):
            if action == 'read': args += ['binding', 'status']
            elif action == 'prepare':
                if body['intent'] == 'memory': args += ['memory', 'context', '--binding-revision', body['expected_revision']]
                else: args += ['binding', 'prepare', body['intent'], '--expect-revision', body['expected_revision'] or 'none']
            else: args += ['binding', action, '--confirm', body['context_id'], '--expect-revision', body['expected_revision'] or 'none']
            if 'target_workspace_id' in body: args += ['--target-workspace', body['target_workspace_id']]
        else:
            args += ['memory', action]
            if 'name' in body: args += [body['name']]
            args += ['--context', body['context_id'], '--binding-revision', body['binding_revision']]
            if action == 'write': args += ['--expect-version', body['expected_version'] or 'new']
        args += ['--url', url, '--workspace', body['workspace_id'], '--pane', body['pane_id'], '--run', body['run_id']]
        result = subprocess.run(args, env={**env, 'SODA_SESSION':cookie.split('=',1)[1]}, input=body.get('text','').encode(), capture_output=True, timeout=5)
        statuses = expected if isinstance(expected,tuple) else (expected,)
        if result.returncode == 0:
            assert 200 in statuses and not result.stderr, (args[2:5],result.stderr)
            value = json.loads(result.stdout)
            phase = 'committed' if action in ('set','clear','write') else 'prepared' if action == 'prepare' else 'observed'
            assert value['phase'] == phase
            return value['result'], {}
        assert not result.stdout and result.returncode == 1, (result.returncode,result.stderr)
        error = json.loads(result.stderr)
        error_status = {'work_changed':409,'work_stale':409,'work_not_found':404,'work_unsupported':409,'work_memory_limit':413}.get(error['code'])
        assert error['phase'] == 'rejected' and error_status in statuses, error
        assert error['known']['pane_id'] == body['pane_id']
        code = error['code']
        assert code in ('work_changed','work_stale','work_not_found','work_unsupported','work_memory_limit'), error
        return {'error':{'code':code}}, {}

    def binding(workspace, pane, run_id, status, *, action='read', revision=None, target=None,
                expected_revision=None, expected=200):
        body = {'action': action, 'workspace_id': workspace, 'pane_id': pane, 'run_id': run_id,
                'connection_id': None}
        if action in ('set', 'clear'):
            body['expected_revision'] = expected_revision
            if action == 'set':
                body['target_workspace_id'] = target
            prepare = dict(body, action='prepare', intent=action)
            prepared, headers = work_http('/api/v1/work/binding', 'POST', prepare, expected=expected)
            if not normal_work_cli: assert headers['Cache-Control'] == 'no-store'
            if expected != 200:
                return prepared
            body['context_id'] = prepared['context_id']
        value, headers = work_http('/api/v1/work/binding', 'POST', body, expected=expected)
        if not normal_work_cli: assert headers['Cache-Control'] == 'no-store'
        if expected != 200:
            return value
        if action == 'set':
            revision = value['revision']
            assert str(uuid.UUID(revision)) == revision and uuid.UUID(revision).int != 0
        assert value['version'] == 1 and value['action'] == action
        assert value['workspace_id'] == workspace and value['pane_id'] == pane
        assert value['run_id'] == run_id and value['connection_id'] is None
        assert value['status'] == status and value['revision'] == revision
        if status == 'bound':
            assert value['target_workspace_id'] == target
        return revision

    def memory(workspace, pane, run_id, revision, action, expected=200, **fields):
        scope = dict(workspace_id=workspace, pane_id=pane, run_id=run_id, connection_id=None)
        prepare = dict(scope, action='prepare', intent='memory', expected_revision=revision)
        # Preparation may reject an already stale binding before the memory request.
        prepared, headers = work_http('/api/v1/work/binding', 'POST', prepare, expected=(200, expected))
        if not normal_work_cli: assert headers['Cache-Control'] == 'no-store'
        if expected != 200 and 'context_id' not in prepared:
            return prepared
        body = dict(scope, context_id=prepared['context_id'], binding_revision=revision, action=action, **fields)
        value, headers = work_http('/api/v1/work/memory', 'POST', body, expected=expected)
        if not normal_work_cli: assert headers['Cache-Control'] == 'no-store'
        if expected == 200:
            assert value['version'] == 1 and value['binding_revision'] == revision
            assert value['action'] == action and 'directory' not in value
        return value

    def display_cli(ws, pane, run, directory, *args, stdin=None, expected=0, env=None):
        result = probe(ws, pane, run, directory, {'display': args, 'stdin': stdin, 'env': env or {}})
        assert result['code'] == expected and result['generic_auth_absent'], result
        assert bool(result['out']) != bool(result['err'])
        return json.loads(result['out'] or result['err'])

    def display_setup(ws, pane, run, directory, second, second_run, second_dir, scope):
        def cli(*args, **options):
            return display_cli(ws, pane, run, directory, *args, **options)

        assert 'text' in cli('--features')['features']
        assert cli('list')['displays'] == []
        (directory / 'content.md').write_text('**from file**')
        old = cli('set', 'status', '--format', 'markdown', '--file', 'content.md')['display']
        current = cli('set', 'status', '--kind', 'band', '--size', '40',
                      '--title', 'Pipe', '--collapsed', stdin='from pipe')['display']
        assert current['id'] == old['id'] and current['version'] != old['version']
        assert current['owner'] == {'scope': 'pane', 'run_id': run}
        assert current['pane_id'] == pane and current['kind'] == 'band' and current['size'] == 40
        assert 'content' not in current and current['collapsed']
        other = display_cli(ws, second, second_run, second_dir,
                            'set', 'status', '--text', 'independent')['display']
        assert other['pane_id'] == second and other['id'] != current['id']
        assert cli('list')['displays'] == [current]
        reserved = cli('set', '--all', '--text', 'a literal name')
        assert cli('close', '--', '--all')['closed'] == ['--all']
        ended = cli('wait', '--after', str(reserved['cursor']), '--timeout-ms', '1000', '--', '--all')
        assert ended['event']['id'] == reserved['display']['id'] and ended['event']['name'] == '--all'
        assert cli('list')['displays'] == [current]
        assert cli('close', 'status')['closed'] == ['status']
        assert cli('list')['displays'] == []
        assert display_cli(ws, second, second_run, second_dir, 'list')['displays'] == [other]
        assert 'error' in cli('set', 'script', '--format', 'script-html', '--text', 'x', expected=1)

        for invalid, code in [
            ({**scope, PANE: second, RUN: second_run}, 'unauthorized'),
            ({**scope, CAPABILITY: '0' * 64}, 'unauthorized'),
            ({**scope, RUN: str(uuid.uuid4())}, 'stale_pane'),
        ]:
            # No second body was sent. The reply must be a rejection, never an acknowledgement.
            assert request_socket(invalid, 'display.set')['error']['code'] == code

        with connect(scope[SOCKET]) as peer, peer.makefile('rb') as reader:
            peer.sendall(packet(scope, 'display.set'))
            assert json.loads(reader.readline(1025))['result']['run_id'] == run
            peer.sendall(json.dumps({'paneId': pane, 'name': 'injected', 'kind': 'panel',
                                     'format': 'text', 'content': 'invalid'}).encode() + b'\n')
            assert json.loads(reader.readline(1025))['error']['code'] == 'invalid_request'

        with ExitStack() as readers:
            for _ in range(4):
                peer = readers.enter_context(connect(scope[SOCKET]))
                reader = readers.enter_context(peer.makefile('rb'))
                peer.sendall(packet(scope, 'display.set'))
                assert json.loads(reader.readline(1025))['result']['run_id'] == run
            assert request_socket(scope, 'display.set')['error']['code'] == 'busy'
            assert cli('list')['displays'] == []

        proxy = 'sodashitsu-pane-' + str(uuid.uuid4())
        with socket.socket(socket.AF_UNIX) as listen, ThreadPoolExecutor(max_workers=1) as worker:
            listen.bind('\0' + proxy)
            listen.listen(1)
            listen.settimeout(5)

            def lose_receipt():
                client, _ = listen.accept()
                with client, client.makefile('rb') as incoming, connect(scope[SOCKET]) as server, server.makefile('rb') as result:
                    client.settimeout(5)
                    header = incoming.readline(1025)
                    assert json.loads(header)['operation'] == 'display.set'
                    server.sendall(header)
                    ack = result.readline(1025)
                    assert json.loads(ack)['result']['run_id'] == run
                    client.sendall(ack)
                    server.sendall(incoming.readline(1025))
                    return json.loads(result.readline(8192))['result']['display']

            committed = worker.submit(lose_receipt)
            assert cli('set', 'receipt', '--text', 'accepted once',
                       expected=1, env={SOCKET: proxy})['error']['message'] == 'outcome_unknown'
            committed = committed.result(timeout=5)
            listen.settimeout(.15)
            try:
                retry, _ = listen.accept()
            except TimeoutError:
                pass
            else:
                retry.close()
                raise AssertionError('CLI retried after losing an accepted display receipt')
        assert cli('list')['displays'] == [committed]
        return committed

    def display_metadata(ws, expected):
        while True:
            event = ws.event()
            if event.get('event') == 'displays_changed':
                ws.send(1, json.dumps({'id': 0, 'method': 'display_ack', 'params': {
                    'subscription': event['subscription'], 'message_id': event['message_id'],
                }}).encode())
                displays = event['displays']
                if expected(displays) if callable(expected) else displays == expected:
                    return displays

    def display_interactions(ws, viewer, subscription, pane, run, directory, scope, committed):
        def cli(*args, **options):
            return display_cli(ws, pane, run, directory, *args, **options)

        def target(item):
            return {key: item[key] for key in ('pane_id', 'id', 'version')}

        def ready(item):
            result = viewer.request(3, 'display_frame', {**target(item), 'state': 'ready',
                                    'subscription': subscription})
            assert result['result'] == {'registered': True}

        def click(item, value):
            response, _ = http('/api/v1/displays/action', 'POST',
                               {**target(item), 'operation_id': str(uuid.uuid4()),
                                'action': 'choose', 'data': {'value': value}}, expected=202,
                               scope=(viewer.connection, None))
            assert response['result'] == {'enqueued': True}

        def wait_raw(after, name):
            peer = connect(scope[SOCKET])
            peer.sendall(packet(scope, 'display.wait'))
            with peer.makefile('rb') as reader:
                assert json.loads(reader.readline(1025))['result']['run_id'] == run
            peer.sendall(json.dumps({'after': after, 'names': [name], 'timeout_ms': 3000}).encode() + b'\n')
            return peer

        def preferences(enabled):
            headers = (viewer.connection, None)
            current, _ = http('/api/v1/display-settings/read', 'POST', {}, scope=headers)
            operation = str(uuid.uuid4())
            http('/api/v1/display-settings/change', 'POST',
                 {'operation_id': operation, 'version': current['version'], 'script_html_enabled': enabled},
                 expected=202, scope=headers)
            deadline = time.monotonic() + 3
            while time.monotonic() < deadline:
                state, _ = http('/api/v1/display-settings/read', 'POST', {}, scope=headers)
                if state['script_html_enabled'] == enabled:
                    return
                time.sleep(.01)
            raise AssertionError('display policy did not settle')

        first_cursor = cli('list')['cursor']
        click(committed, 'first')
        first = cli('wait', 'receipt', '--after', str(first_cursor), '--timeout-ms', '1000')
        assert first['status'] == 'event' and first['event']['data'] == {'value': 'first'}
        with wait_raw(first['cursor'], 'receipt'):
            pass
        click(committed, 'second')
        second = cli('wait', 'receipt', '--after', str(first['cursor']), '--timeout-ms', '1000')
        assert second['status'] == 'event' and second['event']['data'] == {'value': 'second'}
        assert second['cursor'] == first['cursor'] + 1
        assert cli('wait', 'receipt', '--after', str(second['cursor']),
                   '--timeout-ms', '1000')['status'] == 'timeout'

        stream = str(uuid.uuid4())
        assert probe(ws, pane, run, directory, {
            'display': ['events', 'receipt', '--after', str(second['cursor'])],
            'stream_start': stream,
        }) == {'stream': stream}
        def stream_rows(minimum):
            deadline = time.monotonic() + 4
            while time.monotonic() < deadline:
                raw = (directory / (stream + '.stream')).read_text()
                complete = [json.loads(line) for line in raw.split('\n')[:-1]]
                if len(complete) >= minimum:
                    return complete
                time.sleep(.01)
            raise AssertionError('display event stream did not emit the expected row')
        row, = stream_rows(1)
        assert (row['type'], row['cursor']) == ('display.ready', second['cursor'])
        click(committed, 'stream action')
        row = stream_rows(2)[1]
        assert (row['type'], row['cursor'], row['data']) == (
            'display.action', second['cursor'] + 1, {'value': 'stream action'})
        assert probe(ws, pane, run, directory, {'stream_stop': stream}) == {'stream_exit': 0}
        assert stream_rows(3)[2] == {'type': 'display.end', 'reason': 'interrupted'}
        assert (directory / (stream + '.err')).read_bytes() == b''

        with ThreadPoolExecutor(max_workers=1) as worker:
            waiting = worker.submit(cli, 'set', 'immediate', '--format', 'html', '--text',
                                    '<button data-soda-action="choose">Pick</button>',
                                    '--wait', '--timeout-ms', '4000')
            items = display_metadata(viewer, lambda items: any(item['name'] == 'immediate' for item in items))
            current = next(item for item in items if item['name'] == 'immediate')
            ready(current)
            click(current, 'first action')
            response = waiting.result(timeout=5)
            assert response['status'] == 'event' and response['event']['data'] == {'value': 'first action'}
            assert response['event']['version'] == current['version']
        assert cli('close', 'immediate')['closed'] == ['immediate']

        assert cli('send', 'script', '--json', '{}', expected=1)['error']['message'] == 'unauthorized'
        preferences(True)
        old = cli('set', 'script', '--format', 'script-html', '--text', '<script></script>')['display']
        display_metadata(viewer, lambda items: old in items)
        ready(old)
        newer = cli('set', 'script', '--format', 'script-html', '--text', '<script>let v = 2;</script>')['display']
        display_metadata(viewer, lambda items: newer in items)
        ready(newer)
        old_target = target(old)
        del old_target['pane_id']
        cursor = cli('list')['cursor']
        with connect(scope[SOCKET]) as peer, peer.makefile('rb') as reader:
            peer.sendall(packet(scope, 'display.wait'))
            assert json.loads(reader.readline(1025))['result']['run_id'] == run
            peer.sendall(json.dumps({'after': cursor, **old_target, 'timeout_ms': 1000}).encode() + b'\n')
            changed = json.loads(reader.readline(8192))['result']
            assert changed == {'status': 'changed', 'cursor': cursor, 'dropped': 0, 'event': None}
        with connect(scope[SOCKET]) as peer, peer.makefile('rb') as reader:
            peer.sendall(packet(scope, 'display.send'))
            assert json.loads(reader.readline(1025))['result']['run_id'] == run
            peer.sendall(json.dumps({'name': 'script', **old_target, 'data': {'value': 'obsolete'}}).encode() + b'\n')
            error = json.loads(reader.readline(8192))
            assert error == {'version': 1, 'error': {'code': 'not_found'}}, error

        assert cli('send', 'script', '--json', '{"max":18446744073709551615}') == {'queued': 1}
        while True:
            message = viewer.event()
            if message.get('event') != 'display_message':
                continue
            assert message['version'] == newer['version'] and message['id'] == newer['id']
            assert json.loads(message['data_json']) == {'max': 18446744073709551615}
            viewer.send(1, json.dumps({'id': 0, 'method': 'display_ack', 'params': {
                'subscription': message['subscription'], 'message_id': message['message_id'],
            }}).encode())
            break

        script_cursor = cli('list')['cursor']
        click(newer, 'private script action')
        preferences(False)
        display_metadata(viewer, [committed])
        closed = cli('wait', 'script', '--after', str(script_cursor), '--timeout-ms', '1000')
        assert closed['event']['type'] == 'display.closed' and closed['event']['reason'] == 'script_disabled'
        assert closed['event']['version'] == newer['version'] and 'data' not in closed['event']

    with ExitStack() as stack:
        server, url = start(stack)
        token = record(server.stderr)
        assert token['event'] == 'token_created'
        _, headers = http('/api/v1/login', 'POST', {'token': token['token']})
        cookie = headers['Set-Cookie'].split(';')[0]
        dirs = [root / label for label in ('A', 'B')]
        for directory in dirs:
            directory.mkdir()
        created_a, created_b = [
            http('/api/v1/workspaces', 'POST',
                 {'cwd': str(directory), 'shell': str(program)}, expected=201)[0]
            for directory in dirs
        ]
        a, b = created_a['pane_id'], created_b['pane_id']
        workspace_a, workspace_b = created_a['workspace_id'], created_b['workspace_id']
        for directory in dirs:
            wait_for_result(directory / 'ready')
        a_info, b_info = info(a), info(b)
        arun, brun = a_info['run_id'], b_info['run_id']
        a_scope = raw_scope(a_info)
        ws = WebSocket(url, cookie.split('=', 1)[1])
        stack.callback(ws.socket.close)
        positive(probe(ws, a, arun, dirs[0], {}), a, arun)
        positive(probe(ws, b, brun, dirs[1], {}), b, brun)
        if verify_reports:
            report_cycle(ws, dirs[0], 'claude', workspace_a, a, arun)
            report_cycle(ws, dirs[1], 'codex', workspace_b, b, brun)
            hook(ws, a, arun, dirs[0], 'claude', 'a_legitimate', source='startup')
            reported(workspace_a, a, arun, 'reported',
                     {'engine': 'claude', 'session_id': 'a_legitimate', 'source': 'startup'})
            hook(ws, a, arun, dirs[0], 'claude', 'wrong_target', source='resume',
                 env={PANE: b, RUN: brun})
            reported(workspace_b, b, brun, 'ended')
            http('/api/v1/agents/reported', 'POST',
                 {'workspace_id': workspace_b, 'pane_id': b, 'run_id': brun,
                  'event': 'start'}, expected=400)
            http('/api/v1/agents/report', 'POST', {}, expected=404)
            reported(workspace_b, b, brun, 'ended')
        if verify_activity:
            activity_hook(ws, a, arun, dirs[0], a_scope, 'claude', {
                'hook_event_name': 'Notification', 'notification_type': 'idle_prompt',
                'session_id': 'a_legitimate', 'message': 'private notification',
                'transcript_path': '/private-transcript',
            }, 'waiting')
            activity_hook(ws, a, arun, dirs[0], a_scope, 'claude', {
                'hook_event_name': 'UserPromptSubmit', 'session_id': 'a_legitimate',
                'prompt': 'private Claude prompt',
            }, 'resumed')
            hook(ws, b, brun, dirs[1], 'codex', 'b_activity', source='resume')
            activity_hook(ws, b, brun, dirs[1], raw_scope(b_info), 'codex', {
                'hook_event_name': 'UserPromptSubmit', 'session_id': 'b_activity',
                'prompt': 'private Codex prompt',
            }, 'resumed')
            http('/api/v1/agents/reported', 'POST', {
                'workspace_id': workspace_a, 'pane_id': a, 'run_id': arun,
                'event': {'type': 'input_activity', 'state': 'waiting',
                          'session_id': 'a_legitimate', 'engine': 'claude'},
            }, expected=400)
            reported(workspace_a, a, arun, 'reported',
                     {'engine': 'claude', 'session_id': 'a_legitimate', 'source': 'startup'})
        if verify_usage:
            assert usage(workspace_a, a, arun)['status'] == 'unavailable'
            assert usage(workspace_b, b, brun)['status'] == 'unreported'
            project_logs = root / '.claude' / 'projects' / 'fixture-pj'
            child_logs = project_logs / 'a_legitimate' / 'subagents'
            child_logs.mkdir(parents=True)
            parent_record = project_logs / 'a_legitimate.jsonl'
            child_record = child_logs / 'agent-helper.jsonl'
            codex_id = '0452ef55-ed70-4f22-9fd7-0c2b457f8f2e'
            codex_dir = root / '.codex' / 'sessions' / '2026' / '11' / '18'
            codex_dir.mkdir(parents=True)
            codex_record = codex_dir / f'rollout-2026-11-18T05-01-02-{codex_id}.jsonl'
            parent_event = {'type': 'assistant', 'sessionId': 'a_legitimate', 'message': {
                'id': 'fixture-private-id', 'model': 'claude-fixture', 'content': 'private prompt',
                'usage': {'input_tokens': 17, 'output_tokens': 3, 'cache_read_input_tokens': 11}}}
            events = {
                parent_record: [parent_event, parent_event],
                child_record: [{'type': 'assistant', 'message': {'id': 'child-message',
                                'usage': {'input_tokens': 4, 'output_tokens': 1}}}],
                codex_record: [
                    {'type': 'session_meta', 'payload': {'id': codex_id}},
                    {'type': 'turn_context', 'payload': {'model': 'codex-fixture'}},
                    {'type': 'event_msg', 'payload': {'type': 'token_count', 'info': {
                        'total_token_usage': {'input_tokens': 100, 'output_tokens': 40,
                                              'total_tokens': 140, 'cached_input_tokens': 10},
                        'last_token_usage': {'total_tokens': 25}, 'model_context_window': 100}}},
                ],
            }
            sample_bytes = {path: ''.join(json.dumps(line) + '\n' for line in lines).encode()
                            for path, lines in events.items()}
            for path, data in sample_bytes.items():
                path.write_bytes(data)
            a_usage = usage(workspace_a, a, arun)
            assert a_usage['usage']['basis'] == 'transcript' and not a_usage['partial']
            assert a_usage['usage']['tokens']['total'] == 36
            assert a_usage['usage']['breakdown']['subagents']['total'] == 5
            assert agent_read(SODACTL, url, cookie, 'usage', workspace_a, a, arun) == a_usage
            assert all(secret not in json.dumps(a_usage) for secret in
                       ('private prompt', 'fixture-private-id', 'a_legitimate', str(root)))
            hook(ws, b, brun, dirs[1], 'codex', codex_id, source='startup')
            b_usage = usage(workspace_b, b, brun)
            assert b_usage['usage']['basis'] == 'cumulative' and not b_usage['partial']
            assert b_usage['usage']['tokens']['total'] == 140
            assert b_usage['usage']['tokens']['input'] == 90
            assert b_usage['usage']['context'] == {'tokens': 25, 'window': 100}
            assert agent_read(SODACTL, url, cookie, 'usage', workspace_b, b, brun) == b_usage
            (project_logs / 'empty_usage.jsonl').write_text(
                json.dumps({'type': 'user', 'private': 'not counted'}) + '\n')
            hook(ws, a, arun, dirs[0], 'claude', 'empty_usage', source='clear')
            assert usage(workspace_a, a, arun)['status'] == 'not_recorded'
            assert usage(workspace_b, b, brun) == b_usage
            assert all(path.read_bytes() == data for path, data in sample_bytes.items())
        if verify_binding:
            project = dirs[1] / 'project'
            project.mkdir()
            configure_project(ws, workspace_b, project)
            binding(workspace_a, a, arun, 'unbound')
            assert not (state / 'work-bindings.json').exists()
            binding_revision = binding(workspace_a, a, arun, 'bound', action='set', target=workspace_b)
            binding(workspace_a, a, arun, 'bound', revision=binding_revision, target=workspace_b)
            assert binding(workspace_a, a, arun, None, action='set', target=workspace_b,
                           expected=409) == {'error': {'code': 'work_changed'}}
            if verify_memory:
                if normal_work_cli:
                    other_project = dirs[0] / 'other-project'
                    other_project.mkdir()
                    configure_project(ws, workspace_a, other_project)
                    switched = binding(workspace_a, a, arun, 'bound', action='set', target=workspace_a, expected_revision=binding_revision)
                    assert switched != binding_revision
                    binding_revision = binding(workspace_a, a, arun, 'bound', action='set', target=workspace_b, expected_revision=switched)
                note = 'MEMORY.md'
                memo = 'first decision\r\n検証\t\n'
                note_path = project / '.soda' / 'agent-memory' / a / note
                assert memory(workspace_a, a, arun, binding_revision, 'list')['entries'] == []
                assert not note_path.parent.exists()
                written = memory(workspace_a, a, arun, binding_revision, 'write',
                                 name=note, text=memo, expected_version=None)
                initial_version = written['content_version']
                assert len(initial_version) == 64 and note_path.read_bytes() == memo.encode()
                assert memory(workspace_a, a, arun, binding_revision, 'write', expected=409,
                              name=note, text='replacement', expected_version=None) == {
                                  'error': {'code': 'work_changed'}}
                memo = 'updated decision\r\n'
                written = memory(workspace_a, a, arun, binding_revision, 'write',
                                 name=note, text=memo, expected_version=initial_version)
                memo_version = written['content_version']
                assert memo_version != initial_version and note_path.read_bytes() == memo.encode()
                if normal_work_cli:
                    # Keep the original confirmations across each actual ABA. A fresh
                    # prepare after the ABA would never exercise the captured proof.
                    source = dict(workspace_id=workspace_a, pane_id=a, run_id=arun,
                                  connection_id=None)
                    for kind in ('conversation', 'target-project'):
                        prepared, _ = work_http('/api/v1/work/binding', 'POST', dict(
                            source, action='prepare', intent='set',
                            expected_revision=binding_revision, target_workspace_id=workspace_b))
                        memory_context, _ = work_http('/api/v1/work/binding', 'POST', dict(
                            source, action='prepare', intent='memory', expected_revision=binding_revision))
                        saved_binding = (state / 'work-bindings.json').read_bytes()
                        saved_note = note_path.read_bytes()
                        if kind == 'conversation':
                            hook(ws, a, arun, dirs[0], 'claude', 'aba_other', source='clear')
                            hook(ws, a, arun, dirs[0], 'claude', 'a_legitimate', source='resume')
                        else:
                            configure_project(ws, workspace_b, other_project)
                            configure_project(ws, workspace_b, project)
                        work_http('/api/v1/work/binding', 'POST', dict(
                            source, action='set', context_id=prepared['context_id'],
                            expected_revision=binding_revision, target_workspace_id=workspace_b), expected=409)
                        work_http('/api/v1/work/memory', 'POST', dict(
                            source, action='write', context_id=memory_context['context_id'],
                            binding_revision=binding_revision, name=note, text='ABA MUST NOT WRITE',
                            expected_version=memo_version), expected=409)
                        assert (state / 'work-bindings.json').read_bytes() == saved_binding, kind
                        assert note_path.read_bytes() == saved_note, kind
                        # Only an explicit new prepare/confirmation can authorize
                        # subsequent work; retain the same memo's version and bytes.
                        binding_revision = binding(workspace_a, a, arun, 'bound', action='set',
                                                   target=workspace_b, expected_revision=binding_revision)
                        assert memory(workspace_a, a, arun, binding_revision, 'read', name=note)['text'] == memo
                        print(f'normal CLI original confirmations rejected after {kind} ABA; binding and memo bytes unchanged', flush=True)
                hook(ws, b, brun, dirs[1], 'claude', 'b_memory', source='startup')
                separate = binding(workspace_b, b, brun, 'bound', action='set', target=workspace_b)
                assert memory(workspace_b, b, brun, separate, 'list')['entries'] == []
                memory(workspace_b, b, brun, separate, 'write',
                       name=note, text='other pane', expected_version=None)
                assert memory(workspace_a, a, arun, binding_revision, 'read', name=note)['text'] == memo
                binding(workspace_b, b, brun, 'unbound', action='clear', expected_revision=separate)
                abandoned = note_path.parents[1] / '.pending' / '.soda-tmp-0123456789abcdef0123456789abcdef'
                abandoned.mkdir(mode=0o700)
                (abandoned / 'data').write_bytes(b'private interrupted preparation')
                (abandoned / 'data').chmod(0o600)
        if verify_children:
            parent = 'a_legitimate'
            child = 'child_a'
            kind = 'fixture:調査'
            child_hook(ws, a, arun, dirs[0], parent, 'unknown_child')
            children(workspace_a, a, arun)
            child_hook(ws, a, arun, dirs[0], parent, child, kind=kind)
            children(workspace_a, a, arun, [(child, kind)])
            printed = agent_read(SODACTL, url, cookie, 'subagents', workspace_a, a, arun)
            assert printed['run_id'] == arun and printed['count'] == 1
            assert printed['agents'] == [{'agent_id': child, 'agent_type': kind}]
            hook(ws, a, arun, dirs[0], 'claude', parent, source='resume')
            children(workspace_a, a, arun, [(child, kind)])
            child_hook(ws, a, arun, dirs[0], parent, child)
            children(workspace_a, a, arun, [])
            child_hook(ws, a, arun, dirs[0], parent, child, kind=kind)
            hook(ws, a, arun, dirs[0], 'claude', 'a_next', source='clear')
            children(workspace_a, a, arun)
            child_hook(ws, a, arun, dirs[0], 'a_next', child, kind=kind)
            child_hook(ws, a, arun, dirs[0], parent, child)
            children(workspace_a, a, arun, [(child, kind)])
            hook(ws, a, arun, dirs[0], 'claude', 'a_next')
            children(workspace_a, a, arun)
            hook(ws, b, brun, dirs[1], 'claude', 'b_parent', source='startup')
            child_hook(ws, a, arun, dirs[0], 'b_parent', 'wrong_pane', kind=kind,
                       env={PANE: b, RUN: brun})
            children(workspace_b, b, brun)
            child_hook(ws, b, brun, dirs[1], 'b_parent', 'own_child', kind=kind)
            children(workspace_b, b, brun, [('own_child', kind)])
        cross = probe(ws, a, arun, dirs[0], {'env': {PANE: b, RUN: brun}})
        assert cross['code'] == 1 and not cross['out']
        assert json.loads(cross['err'])['error']['message'] == 'unauthorized'
        blank = probe(ws, a, arun, dirs[0], {'env': {CAPABILITY: ''}})
        assert blank['code'] == 1 and not blank['out']
        fake = probe(ws, a, arun, dirs[0], {'env': {SOCKET: 'sodashitsu-pane-' + str(uuid.uuid4())}})
        assert fake['code'] == 1 and not fake['out']
        ambiguous = probe(ws, a, arun, dirs[0], {'args': ['--url', url]})
        assert ambiguous['code'] == 2 and not ambiguous['out']
        ordinary_cli = subprocess.run([SODACTL, 'state', '--url', url],
                                      env={**env, 'SODA_SESSION': cookie.split('=', 1)[1]},
                                      capture_output=True, timeout=5)
        assert ordinary_cli.returncode == 0 and json.loads(ordinary_cli.stdout)['schema_version'] == 1
        http('/api/v1/pane-invocation', expected=404)
        assert request_socket(a_scope, operation='input') == {'version': 1, 'error': {'code': 'invalid_request'}}

        with ExitStack() as sockets:
            busy = [sockets.enter_context(connect(a_scope[SOCKET])) for _ in range(16)]
            for peer in busy:
                peer.sendall(b'{')
            queued = sockets.enter_context(connect(a_scope[SOCKET]))
            queued.sendall(packet(a_scope))
            queued.settimeout(.15)
            try:
                queued.recv(1)
            except TimeoutError:
                pass
            else:
                raise AssertionError('a seventeenth request overtook the occupied local slots')
            assert info(b)['run_id'] == brun
            assert probe(ws, b, brun, dirs[1], {'ping': True}) == {'pong': True}
            for peer in busy:
                assert peer.recv(1) == b''
            queued.settimeout(3.5)
            with queued.makefile('rb') as reader:
                assert json.loads(reader.read(1025))['result']['run_id'] == arun
        positive(probe(ws, b, brun, dirs[1], {}), b, brun)

        if verify_display:
            committed = display_setup(ws, a, arun, dirs[0], b, brun, dirs[1], a_scope)
            viewer = WebSocket(url, cookie.split('=', 1)[1])
            stack.callback(viewer.socket.close)
            subscribed = viewer.request(2, 'display_subscribe', {'pane_ids': [a], 'capabilities': {
                'panel': True, 'band': True, 'actions': True, 'script_html': True, 'collapse': True,
            }})
            assert 'result' in subscribed
            display_metadata(viewer, [committed])
            target = {key: committed[key] for key in ('pane_id', 'id', 'version')}
            body, headers = http('/api/v1/displays/content', 'POST', target,
                                 scope=(viewer.connection, None), raw=True)
            assert body == b'accepted once' and headers['Soda-Display-Version'] == committed['version']
            ready = viewer.request(3, 'display_frame', {**target, 'state': 'ready',
                                   'subscription': subscribed['result']['subscription']})
            assert ready['result'] == {'registered': True}
            display_interactions(ws, viewer, subscribed['result']['subscription'],
                                 a, arun, dirs[0], a_scope, committed)
            with connect(a_scope[SOCKET]) as half, half.makefile('rb') as result:
                half.sendall(packet(a_scope, 'display.set'))
                assert json.loads(result.readline(1025))['result']['run_id'] == arun
                half.sendall(b'{"name":"too-late","kind":"panel","format":"text","content":"')
                http(f'/api/v1/panes/{a}/stop', 'POST', scope=(ws.connection, arun))
                try:
                    half.sendall(b'finished after run stopped"}\n')
                except BrokenPipeError:
                    pass
                assert json.loads(result.readline(1025))['error']['code'] == 'stale_pane'
            display_metadata(viewer, [])
            viewer.close()
        else:
            http(f'/api/v1/panes/{a}/stop', 'POST', scope=(ws.connection, arun))
        assert request_socket(a_scope)['error']['code'] == 'stale_pane'
        (dirs[0] / 'ready').unlink()
        http(f'/api/v1/panes/{a}/start', 'POST')
        wait_for_result(dirs[0] / 'ready')
        fresh_info = info(a)
        fresh = fresh_info['run_id']
        assert fresh != arun
        assert request_socket(a_scope)['error']['code'] == 'stale_pane'
        stale = probe(ws, a, fresh, dirs[0], {'env': {RUN: arun}})
        assert stale['code'] == 1 and not stale['out']
        assert json.loads(stale['err'])['error']['message'] == 'stale_pane'
        positive(probe(ws, a, fresh, dirs[0], {}), a, fresh)
        if verify_display:
            assert display_cli(ws, a, fresh, dirs[0], 'list')['displays'] == []
            assert request_socket(a_scope, 'display.set')['error']['code'] == 'stale_pane'
            assert display_cli(ws, b, brun, dirs[1], 'close', '--all')['closed'] == ['status']
        if verify_reports:
            reported(workspace_a, a, fresh, 'unreported')
            hook(ws, a, fresh, dirs[0], 'claude', 'restart_fixture', source='fork')
            reported(workspace_a, a, fresh, 'reported',
                     {'engine': 'claude', 'session_id': 'restart_fixture', 'source': 'fork'})
        if verify_activity:
            activity_hook(ws, a, fresh, dirs[0], raw_scope(fresh_info), 'claude', {
                'hook_event_name': 'Notification', 'notification_type': 'idle_prompt',
                'session_id': 'restart_fixture', 'message': 'current notification',
            }, 'waiting', stale_run=arun)
        if verify_usage:
            assert usage(workspace_a, a, arun, 409)['error']['code'] == 'agent_changed'
            assert usage(workspace_a, a, fresh)['status'] == 'unavailable'
        if verify_children:
            children(workspace_a, a, fresh)
            child_hook(ws, a, fresh, dirs[0], 'restart_fixture', 'old_run_child',
                       kind='Plan', env={RUN: arun})
            children(workspace_a, a, fresh)
            child_hook(ws, a, fresh, dirs[0], 'restart_fixture', 'restart_child', kind='Plan')
            children(workspace_a, a, fresh, [('restart_child', 'Plan')])

        ws.close()
        with connect(a_scope[SOCKET]) as pending:
            pending.sendall(b'{')
            stop(server)
            try:
                assert pending.recv(1) == b''
            except ConnectionResetError:
                pass
        for pid in [a_info['pid'], b_info['pid'], fresh_info['pid']]:
            assert not Path(f'/proc/{pid}').exists(), 'owned PTY survived server shutdown'
        try:
            old = connect(a_scope[SOCKET])
        except ConnectionRefusedError:
            pass
        else:
            old.close()
            raise AssertionError('old abstract endpoint still accepts connections')

        restarted, url = start(stack)
        assert info(a)['status'] == 'not_running'
        assert info(b)['status'] == 'not_running'
        if verify_reports:
            http('/api/v1/agents/reported', 'POST',
                 {'workspace_id': workspace_a, 'pane_id': a, 'run_id': fresh}, expected=409)
            try:
                old = connect(a_scope[SOCKET])
            except ConnectionRefusedError:
                pass
            else:
                old.close()
                raise AssertionError('previous server still accepts the old report socket')
        if verify_children:
            http('/api/v1/agents/subagents', 'POST',
                 {'workspace_id': workspace_a, 'pane_id': a, 'run_id': fresh}, expected=409)
        if verify_binding:
            assert binding(workspace_a, a, fresh, None, expected=409) == {'error': {'code': 'work_changed'}}
            if verify_memory:
                memory(workspace_a, a, fresh, binding_revision, 'read', expected=409, name=note)
        (dirs[0] / 'ready').unlink()
        http(f'/api/v1/panes/{a}/start', 'POST')
        wait_for_result(dirs[0] / 'ready')
        after = info(a)
        assert after['run_id'] not in (fresh, arun)
        assert raw_scope(after)[SOCKET] != a_scope[SOCKET]
        ws = WebSocket(url, cookie.split('=', 1)[1])
        stack.callback(ws.socket.close)
        positive(probe(ws, a, after['run_id'], dirs[0], {}), a, after['run_id'])
        if verify_reports:
            reported(workspace_a, a, after['run_id'], 'unreported')
        if verify_usage:
            assert usage(workspace_a, a, after['run_id'])['status'] == 'unreported'
            assert all(path.read_bytes() == data for path, data in sample_bytes.items())
        if verify_children:
            children(workspace_a, a, after['run_id'])
        if verify_binding:
            recovered = after['run_id']
            binding(workspace_a, a, recovered, 'awaiting_report', revision=binding_revision)
            if verify_memory:
                memory(workspace_a, a, recovered, binding_revision, 'read', expected=409, name=note)
            hook(ws, a, recovered, dirs[0], 'claude', 'a_legitimate', source='resume')
            binding(workspace_a, a, recovered, 'bound', revision=binding_revision, target=workspace_b)
            if verify_memory:
                read = memory(workspace_a, a, recovered, binding_revision, 'read', name=note)
                assert read['text'] == memo and read['content_version'] == memo_version
                memory(workspace_a, a, recovered, binding_revision, 'write',
                       name='after-restart.md', text='recovered', expected_version=None)
                assert memory(workspace_a, a, recovered, binding_revision, 'list')['entries'] == [
                    'MEMORY.md', 'after-restart.md']
                assert (abandoned / 'data').read_bytes() == b'private interrupted preparation'
                hook(ws, a, recovered, dirs[0], 'claude', 'next_memory_parent', source='clear')
                memory(workspace_a, a, recovered, binding_revision, 'read', expected=409, name=note)
                binding_revision = binding(workspace_a, a, recovered, 'bound', action='set',
                                           target=workspace_b, expected_revision=binding_revision)
                read = memory(workspace_a, a, recovered, binding_revision, 'read', name=note)
                assert read['text'] == memo and read['content_version'] == memo_version
            original_project = project.with_name('old-project')
            project.rename(original_project)
            project.mkdir()
            binding(workspace_a, a, recovered, 'stale', revision=binding_revision)
            if verify_memory:
                memory(workspace_a, a, recovered, binding_revision, 'write', expected=409,
                       name=note, text='wrong project', expected_version=memo_version)
                assert not note_path.exists()
                assert (original_project / note_path.relative_to(project)).read_bytes() == memo.encode()
            # Clear may retire a record from an earlier conversation.
            hook(ws, a, recovered, dirs[0], 'claude', 'new_parent', source='clear')
            binding(workspace_a, a, recovered, 'unbound', action='clear', expected_revision=binding_revision)
        ws.close()
        stop(restarted)
        if verify_binding:
            after_clear, url = start(stack)
            (dirs[0] / 'ready').unlink()
            http(f'/api/v1/panes/{a}/start', 'POST')
            wait_for_result(dirs[0] / 'ready')
            cleared_run = info(a)['run_id']
            assert cleared_run != recovered
            binding(workspace_a, a, cleared_run, 'unbound')
            stop(after_clear)


verify_display = sys.argv[3:] == ['--pane-display']
verify_reports = len(sys.argv) == 4 and not verify_display
verify_activity = sys.argv[3:] == ['--agent-reports']
verify_children = sys.argv[3:] == ['--subagent-reports']
verify_memory = sys.argv[3:] == ['--work-memory']
verify_usage = sys.argv[3:] == ['--agent-usage']
verify_binding = verify_memory or sys.argv[3:] == ['--work-binding']
with tempfile.TemporaryDirectory(prefix='soda-pane-local-scope-') as temporary:
    run(Path(temporary), verify_reports, verify_children, verify_binding, verify_memory, verify_usage, verify_display)
print('native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup')
if verify_reports:
    print('native agent report smoke passed: two real panes, official Claude and Codex input, local HTTP, cross-pane denial and normal restart')
if verify_activity:
    print('native input activity smoke passed: real CLI in owned PTYs, Claude waiting and both resume events, private wire and stale run denial')
if verify_children:
    print('native subagent report smoke passed: official child hook input in real PTYs, local counts and parent scope, cross-pane and stale-run denial, restart')
if verify_binding:
    print('native work binding smoke passed: real PTY and CLI, configured project, local authentication, durable revision and clear, physical replacement denial, normal restarts')
if verify_memory:
    print('native work memory smoke passed: actual PTYs and hooks, create, versioned update, independent panes, restart, rebind and physical replacement denial')
if verify_usage:
    print('native agent usage smoke passed: actual PTYs and hooks, two providers, current reports, private numeric replies, read-only logs, old run and restart')
if verify_display:
    print('native pane display smoke passed: real CLI/PTys, two owners, renderer metadata, body admission, stale run and lost receipt')
