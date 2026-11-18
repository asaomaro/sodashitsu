#!/usr/bin/env python3
"""Exercise the local status command in two actual owned terminal processes."""
from contextlib import ExitStack
from pathlib import Path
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

SODA, SODACTL = map(lambda path: Path(path).resolve(strict=True), sys.argv[1:])
PANE, RUN, SOCKET, CAPABILITY = ('SODA_PANE_ID', 'SODA_PANE_RUN_ID',
                               'SODA_PANE_SOCKET', 'SODA_PANE_CAPABILITY')
PROBE = """import json, os, pathlib, subprocess, sys, termios

tty = sys.stdin.fileno()
settings = termios.tcgetattr(tty)
settings[3] &= ~termios.ECHO
termios.tcsetattr(tty, termios.TCSANOW, settings)
pathlib.Path('ready').touch()
for line in sys.stdin:
    action = json.loads(line)
    temp = pathlib.Path('result.tmp')
    if action == {'ping': True}:
        temp.write_text('{"pong":true}')
        temp.replace('result.json')
        continue
    argv = [sys.argv[1], 'pane', 'status', '--current']
    env = os.environ.copy()
    clean = 'SODA_TOKEN' not in env and 'SODA_SESSION' not in env
    env.update(action.get('env', {}))
    result = subprocess.run(argv + action.get('args', []), env=env,
                            capture_output=True, text=True, timeout=5)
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


def run(root):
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

    def http(path, method='GET', body=None, expected=200, scope=None):
        headers = {'Cookie': cookie} if cookie else {}
        if scope:
            headers.update({'Soda-Connection-Id': scope[0], 'Soda-Run-Id': scope[1]})
        if body is not None:
            headers['Content-Type'] = 'application/json'
        request = urllib.request.Request(url + path, data=None if body is None else json.dumps(body).encode(),
                                         headers=headers, method=method)
        try:
            response = opener.open(request, timeout=4)
        except urllib.error.HTTPError as error:
            response = error
        with response:
            assert response.status == expected, 'unexpected status in private server fixture'
            return json.loads(response.read(4 * 1024 * 1024 + 1)), response.headers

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

    with ExitStack() as stack:
        server, url = start(stack)
        token = record(server.stderr)
        assert token['event'] == 'token_created'
        _, headers = http('/api/v1/login', 'POST', {'token': token['token']})
        cookie = headers['Set-Cookie'].split(';')[0]
        dirs = [root / label for label in ('A', 'B')]
        for directory in dirs:
            directory.mkdir()
        a, b = [http('/api/v1/workspaces', 'POST',
                     {'cwd': str(directory), 'shell': str(program)}, expected=201)[0]['pane_id']
                for directory in dirs]
        for directory in dirs:
            wait_for_result(directory / 'ready')
        a_info, b_info = info(a), info(b)
        arun, brun = a_info['run_id'], b_info['run_id']
        a_scope = raw_scope(a_info)
        ws = WebSocket(url, cookie.split('=', 1)[1])
        stack.callback(ws.socket.close)
        positive(probe(ws, a, arun, dirs[0], {}), a, arun)
        positive(probe(ws, b, brun, dirs[1], {}), b, brun)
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
        (dirs[0] / 'ready').unlink()
        http(f'/api/v1/panes/{a}/start', 'POST')
        wait_for_result(dirs[0] / 'ready')
        after = info(a)
        assert after['run_id'] not in (fresh, arun)
        assert raw_scope(after)[SOCKET] != a_scope[SOCKET]
        ws = WebSocket(url, cookie.split('=', 1)[1])
        stack.callback(ws.socket.close)
        positive(probe(ws, a, after['run_id'], dirs[0], {}), a, after['run_id'])
        ws.close()
        stop(restarted)


with tempfile.TemporaryDirectory(prefix='soda-pane-local-scope-') as temporary:
    run(Path(temporary))
print('native pane invocation smoke passed: actual PTYs and CLI, scoped authentication, 16 local slots, normal HTTP/PTY, restart and cleanup')
