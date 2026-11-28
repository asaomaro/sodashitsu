#!/usr/bin/env python3
"""Exercise terminal-file transfers on an isolated TLS server and real shell PTY.

The client streams or deliberately withholds body reads. It does not model a
browser download; browser acceptance belongs to the Chromium test.
"""
from pathlib import Path
from native_ws import WebSocket
import hashlib
import http.client
import json
import os
import selectors
import socket
import ssl
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request

assert len(sys.argv) == 3, 'expected soda and sodactl binaries'
soda, ctl = (str(Path(p).resolve()) for p in sys.argv[1:])
env = {k: v for k, v in os.environ.items() if k not in ('SODA_TOKEN', 'SODA_SESSION')}
process = None
connections = []

def openssl(root, *args):
    result = subprocess.run(['openssl', *args], cwd=root, capture_output=True, timeout=10)
    assert result.returncode == 0, 'isolated certificate creation failed'

def ready_line(stream):
    with selectors.DefaultSelector() as selector:
        selector.register(stream, selectors.EVENT_READ)
        assert selector.select(10), 'server readiness timed out'
        line = stream.readline()
        assert line, 'server exited before readiness'
        return json.loads(line)

def session_for(url, ca, token):
    child = dict(env, SODA_TOKEN=token)
    result = subprocess.run([ctl, 'login', '--url', url, '--ca-file', str(ca)], env=child,
                            capture_output=True, text=True, timeout=12)
    assert result.returncode == 0, 'fixture login failed'
    session = result.stdout.strip()
    assert len(session) == 43
    return session

def partial(response):
    count = 0
    try:
        while True:
            chunk = response.read(65536)
            if not chunk:
                break
            count += len(chunk)
    except (OSError, ssl.SSLError, http.client.HTTPException):
        pass
    return count

try:
    with tempfile.TemporaryDirectory(prefix='soda-terminal-files-tls-') as temporary:
        root = Path(temporary)
        state = root / 'state'
        openssl(root, 'req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:P-256',
                '-nodes', '-days', '2', '-subj', '/CN=Fixture CA', '-keyout', 'ca.key', '-out', 'ca.pem')
        openssl(root, 'req', '-new', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:P-256',
                '-nodes', '-subj', '/CN=localhost', '-keyout', 'server.key', '-out', 'server.csr')
        (root / 'extensions').write_text('subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n')
        openssl(root, 'x509', '-req', '-in', 'server.csr', '-CA', 'ca.pem', '-CAkey', 'ca.key',
                '-CAcreateserial', '-days', '2', '-extfile', 'extensions', '-out', 'server.pem')
        process = subprocess.Popen([soda, 'serve', '--state-dir', str(state), '--listen', '0.0.0.0:0',
                                    '--tls-cert', str(root / 'server.pem'), '--tls-key', str(root / 'server.key'),
                                    '--tls-host', 'localhost'], stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                   text=True, env=env)
        ready = ready_line(process.stdout)
        assert ready['event'] == 'ready'
        url = ready['url']
        endpoint = urllib.parse.urlsplit(url)
        assert endpoint.scheme == 'https' and endpoint.hostname == 'localhost'
        token = ready_line(process.stderr)['token']
        context = ssl.create_default_context(cafile=str(root / 'ca.pem'))
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), urllib.request.HTTPSHandler(context=context))
        session = session_for(url, root / 'ca.pem', token)
        ws = WebSocket(url, session, context)
        def request(method, path, payload=None, expected=200):
            headers = {'Cookie': 'soda_rust_session=' + session}
            if path.endswith('/stop'):
                headers['Soda-Connection-Id'] = ws.connection
                headers['Soda-Run-Id'] = run
            if payload is not None:
                headers['Content-Type'] = 'application/json'
                headers['Soda-Connection-Id'] = ws.connection
                data = json.dumps(payload).encode()
            else:
                data = None
            req = urllib.request.Request(url + path, data=data, headers=headers, method=method)
            try:
                with opener.open(req, timeout=8) as reply:
                    raw = reply.read()
                    assert reply.status == expected, (path, reply.status, expected)
                    return json.loads(raw) if raw else None
            except urllib.error.HTTPError as error:
                assert error.code == expected, (path, error.code, expected)
                raw = error.read()
                return json.loads(raw) if raw else None
        created = request('POST', '/api/v1/workspaces', {'cwd': str(root), 'shell': '/bin/sh'}, 201)
        pane, workspace = created['pane_id'], created['workspace_id']
        run = request('GET', '/api/v1/panes/' + pane)['run_id']
        ws.subscribe(pane, run)
        marker = b"printf '%s%s\\n' TLS_FILE_ PTY_READY\n"
        assert ws.input(pane, run, marker)['accepted_bytes'] == len(marker)
        until = time.monotonic() + 5
        while 'TLS_FILE_PTY_READY' not in ws.text():
            assert time.monotonic() < until, 'shell marker missing'
            ws.event()
        target = {'workspace_id': workspace, 'pane_id': pane, 'run_id': run}
        def prepare(name):
            candidate = {'kind': 'path', 'value': str(root / name)}
            resolved = request('POST', '/api/v1/terminal-files/resolve',
                               {'target': target, 'candidates': [candidate], 'files': None})['results'][0]
            assert resolved['kind'] == 'file', resolved
            return request('POST', '/api/v1/terminal-files/prepare',
                           {'target': target, 'candidate': candidate, 'path': resolved['path'],
                            'revision': resolved['revision'], 'purpose': 'download', 'locality': 'remote'}, 201)['action_id']
        def action(kind, action_id):
            return request('POST', '/api/v1/terminal-files/' + kind, {'target': target, 'action_id': action_id})
        def transfer(action_id):
            raw = socket.create_connection((endpoint.hostname, endpoint.port), timeout=5)
            raw.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
            sock = context.wrap_socket(raw, server_hostname=endpoint.hostname)
            sock.settimeout(8)
            connections.append(sock)
            message = (f'GET /api/v1/terminal-files/download/{action_id} HTTP/1.1\r\n'
                       f'Host: {endpoint.netloc}\r\nCookie: soda_rust_session={session}\r\n'
                       'Sec-Fetch-Site: same-origin\r\nConnection: close\r\n\r\n')
            sock.sendall(message.encode())
            response = http.client.HTTPResponse(sock)
            response.begin()
            assert response.status == 200, response.status
            assert response.getheader('Content-Type') == 'application/octet-stream'
            assert response.getheader('Content-Disposition').startswith('attachment;')
            assert response.getheader('Content-Security-Policy') == "sandbox; default-src 'none'"
            return sock, response
        def sent(action_id):
            until = time.monotonic() + 5
            while True:
                value = action('status', action_id)
                if value['state'] == 'sent':
                    return
                assert value['state'] == 'accepted', value
                assert time.monotonic() < until, 'transport did not report sent'
                time.sleep(.01)
        data = (b'isolated TLS download\n' * 4096) + b'end'
        (root / 'sample.html').write_bytes(data)
        action_id = prepare('sample.html')
        sock, response = transfer(action_id)
        assert int(response.getheader('Content-Length')) == len(data)
        digest = hashlib.sha256()
        while chunk := response.read(65536):
            digest.update(chunk)
        assert digest.digest() == hashlib.sha256(data).digest()
        response.close(); sock.close(); sent(action_id)
        (root / 'empty').write_bytes(b'')
        action_id = prepare('empty')
        sock, response = transfer(action_id)
        assert response.getheader('Content-Length') == '0' and response.read() == b''
        response.close(); sock.close(); sent(action_id)
        print('TLS fixed and empty body: bytes, headers, final sent observed', flush=True)
        with (root / 'large.bin').open('wb') as file:
            file.truncate(64 * 1024 * 1024)
        action_id = prepare('large.bin')
        sock, response = transfer(action_id)
        result = action('cancel', action_id)
        assert result['state'] == 'interrupted', result
        assert partial(response) < 64 * 1024 * 1024
        response.close(); sock.close()
        assert action('status', action_id)['state'] == 'interrupted'
        print('TLS backpressure: explicit cancel interrupted the response', flush=True)
        action_id = prepare('large.bin')
        sock, response = transfer(action_id)
        ws.close()
        assert partial(response) < 64 * 1024 * 1024
        response.close(); sock.close()
        ws = WebSocket(url, session, context)
        denied = request('POST', '/api/v1/terminal-files/status', {'target': target, 'action_id': action_id}, 404)
        assert denied['error']['code'] == 'not_found'
        print('TLS backpressure: owner WebSocket closure interrupted old transfer', flush=True)
        action_id = prepare('large.bin')
        sock, response = transfer(action_id)
        stopped = request('POST', '/api/v1/panes/' + pane + '/stop')
        assert stopped['stopped'] and stopped['exit']['leader_reaped']
        assert partial(response) < 64 * 1024 * 1024
        response.close(); sock.close()
        request('POST', '/api/v1/panes/' + pane + '/start')
        new_run = request('GET', '/api/v1/panes/' + pane)['run_id']
        assert new_run and new_run != run
        run = new_run
        target['run_id'] = run
        ws.subscribe(pane, run)
        print('TLS backpressure: pane run stop interrupted transfer and replacement run started', flush=True)
        action_id = prepare('large.bin')
        sock, response = transfer(action_id)
        process.terminate()
        _, stderr = process.communicate(timeout=12)
        assert process.returncode == 0, (process.returncode, stderr)
        assert partial(response) < 64 * 1024 * 1024
        response.close(); sock.close()
        ws.socket.close()
        print('TLS backpressure: server stop returned and interrupted accepted transfer', flush=True)
        print('terminal-file TLS process smoke passed', flush=True)
finally:
    for sock in connections:
        try:
            sock.close()
        except OSError:
            pass
    if process is not None and process.poll() is None:
        process.kill()
        process.communicate(timeout=5)

# A real OpenSSH channel with the owned B process paused before its response.
# This is separate from the TLS test above; no response is fabricated.
def header_wait_cancel():
    from contextlib import ExitStack
    import signal
    import threading
    import smoke_machine_ssh as ssh
    from machine_question_fixture import workspace

    ssh.binary = soda
    with tempfile.TemporaryDirectory(prefix='soda-terminal-files-header-') as temporary, ExitStack() as stack:
        root = Path(temporary)
        os.chmod(root, 0o700)
        adir, bdir = root / 'pty-a', root / 'pty-b'
        adir.mkdir(mode=0o700); bdir.mkdir(mode=0o700)
        isolated = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
        bstate = root / 'B'
        b, burl, btoken = stack.enter_context(ssh.server(bstate, isolated, bdir))
        bterminal, pane, run, workspace_id = workspace(stack, burl, btoken, bdir)
        instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        opened = threading.Event()
        channels = []
        def observe(direction, kind, channel, payload):
            if direction == 'a' and kind == 9:
                value = json.loads(payload)
                if value.get('kind') == 'terminal-file-download':
                    channels.append(channel)
                    opened.set()
        peer.frame_hook = observe
        astate = root / 'A'
        machine = json.loads(ssh.catalog(astate, bstate))['machines'][0]['id']
        a, aurl, atoken = stack.enter_context(ssh.server(astate, ssh.ssh_environment(root, isolated, peer), adir))
        status, headers, _ = ssh.http(aurl, 'POST', '/api/v1/login', {'token': atoken})
        assert status == 200
        cookie = headers['set-cookie'].split(';', 1)[0]
        ssh.until(lambda: any(trace.roundtrip for trace in peer.traces) or peer.errors, 24)
        assert not peer.errors
        status, _, listing = ssh.http(aurl, 'GET', '/api/v1/machines', cookie=cookie)
        assert status == 200
        row = next(item for item in listing['machines'] if item['id'] == machine)
        status, _, pin = ssh.http(aurl, 'POST', '/api/v1/machines/open',
                                  {'machine_id': machine, 'expected_generation': row['profile_generation']}, cookie)
        assert status == 200
        scope, physical = pin['scope_id'], pin['connection_id']
        prefix = f'/api/v1/machine-channels/{scope}'
        remote = WebSocket(aurl, cookie.split('=', 1)[1], path=prefix + f'/ws/{physical}')
        stack.callback(remote.socket.close)
        (bdir / 'target.txt').write_bytes(b'private header wait fixture')
        target = {'workspace_id': workspace_id, 'pane_id': pane, 'run_id': run}
        candidate = {'kind': 'path', 'value': str(bdir / 'target.txt')}
        relay_headers = {'Soda-Machine-Connection-Id': physical, 'Soda-Connection-Id': remote.connection}
        status, _, value = ssh.http(aurl, 'POST', prefix + '/api/v1/terminal-files/resolve',
                                    {'target': target, 'candidates': [candidate], 'files': None}, cookie, relay_headers)
        assert status == 200 and value['results'][0]['kind'] == 'file'
        found = value['results'][0]
        status, _, prepared = ssh.http(aurl, 'POST', prefix + '/api/v1/terminal-files/prepare',
                                       {'target': target, 'candidate': candidate, 'path': found['path'],
                                        'revision': found['revision'], 'purpose': 'download', 'locality': 'remote'},
                                       cookie, relay_headers)
        assert status == 201
        action_id = prepared['action_id']
        endpoint = urllib.parse.urlsplit(aurl)
        result = {}
        def get():
            connection = http.client.HTTPConnection(endpoint.hostname, endpoint.port, timeout=12)
            try:
                connection.request('GET', f'{prefix}/terminal-file-download/{physical}/{action_id}', headers={'Cookie': cookie})
                reply = connection.getresponse()
                result['status'] = reply.status
                result['body'] = reply.read(1025)
            except Exception as error:
                result['error'] = type(error).__name__
            finally:
                connection.close()
        paused = False
        try:
            os.kill(b.pid, signal.SIGSTOP)
            paused = True
            worker = threading.Thread(target=get, name='owned-header-wait')
            worker.start()
            assert opened.wait(5), 'dedicated channel open was not sent'
            start = time.monotonic()
            connection = http.client.HTTPConnection(endpoint.hostname, endpoint.port, timeout=12)
            payload = json.dumps({'target': target, 'action_id': action_id})
            try:
                connection.request('POST', prefix + '/api/v1/terminal-files/cancel', payload,
                                   {'Cookie': cookie, 'Content-Type': 'application/json', **relay_headers})
                response = connection.getresponse()
                raw = response.read(1025)
                cancel_status = response.status
            finally:
                connection.close()
            elapsed = time.monotonic() - start
            assert elapsed < 10.5, f'cancel exceeded handler deadline: {elapsed:.3f}s'
            assert cancel_status in (200, 503, 504), cancel_status
            cancel = json.loads(raw)
            if cancel_status == 200:
                assert cancel['state'] == 'unknown' and cancel['transport'] is None, cancel
            worker.join(timeout=8)
            assert not worker.is_alive() and result.get('status') != 200, result
            assert len(channels) == 1, 'download channel was reopened'
            print(f'OpenSSH header wait: unverified cancel HTTP {cancel_status} result {cancel} in {elapsed:.2f}s; GET not successful', flush=True)
        finally:
            if paused:
                os.kill(b.pid, signal.SIGCONT)
                paused = False
        remote.socket.close(); bterminal.socket.close()
        ssh.stop_a(a)
        ssh.until(lambda: peer.done == peer.executions or peer.errors, 15)
        assert not peer.errors
        ssh.stop_a(b)
        print('OpenSSH header wait: owned target resumed and all processes drained', flush=True)

header_wait_cancel()
