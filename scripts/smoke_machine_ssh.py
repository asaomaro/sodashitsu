"""Private actual A -> system OpenSSH -> soda bridge -> actual B acceptance.

The SSH server is a test-only authenticated relay. It never fabricates Hello,
OS peer credentials, realms, HTTP replies, or process completion.
"""
from pathlib import Path
import http.client as http_client
import contextlib, json, os, select, selectors, signal, socket, struct
import subprocess, sys, tempfile, threading, time, uuid
if os.environ.get('SODA_TEST_PYTHONPATH'):
    sys.path.insert(0, os.environ['SODA_TEST_PYTHONPATH'])
import paramiko
from native_ws import WebSocket
binary = ''
cli_binary = None

def line(stream):
    result = bytearray()
    with selectors.DefaultSelector() as wait:
        wait.register(stream, selectors.EVENT_READ)
        deadline = time.monotonic() + 10
        while len(result) < 4096:
            assert wait.select(max(0, deadline - time.monotonic())), 'private ready deadline'
            byte = os.read(stream.fileno(), 1)
            assert byte, 'private ready EOF'
            result.extend(byte)
            if byte == b'\n':
                return json.loads(result)
    raise AssertionError('private ready limit')

def until(predicate, timeout=8):
    deadline = time.monotonic() + timeout
    while not predicate():
        assert time.monotonic() < deadline, 'private fixture deadline'
        time.sleep(.01)

def http(url, method, path, body=None, cookie=None, extra_headers=None):
    from urllib.parse import urlsplit
    target = urlsplit(url)
    connection = http_client.HTTPConnection(target.hostname, target.port, timeout=5)
    headers = {'Content-Type': 'application/json'} if body is not None else {}
    if cookie:
        headers['Cookie'] = cookie
    if extra_headers:
        headers.update(extra_headers)
    try:
        connection.request(method, path, json.dumps(body) if body is not None else None, headers)
        reply = connection.getresponse()
        raw = reply.read(4 * 1024 * 1024 + 1)
        assert len(raw) <= 4 * 1024 * 1024
        if reply.status == 101 and not raw:
            return reply.status, dict(reply.getheaders()), None
        return reply.status, dict(reply.getheaders()), json.loads(raw)
    finally:
        connection.close()

def cli_command(url, cookie, args, error=None):
    result = subprocess.run(
        [cli_binary, *args, '--url', url],
        env={'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8', 'SODA_SESSION': cookie.split('=', 1)[1]},
        capture_output=True, text=True, timeout=13, check=False,
    )
    if error is not None:
        assert result.returncode != 0 and not result.stdout, 'expected exact CLI failure'
        assert json.loads(result.stderr)['error']['name'] == error
        return
    assert result.returncode == 0 and not result.stderr, 'actual authenticated CLI failed'
    return json.loads(result.stdout)


def check_cli_reads(url, cookie, machine, pane, run):
    local = cli_command(url, cookie, ['state'])
    assert pane in json.dumps(local) and 'local duplicate UUID fixture' in json.dumps(local)
    target = ['--machine', machine]
    remote = cli_command(url, cookie, ['state', *target])
    assert pane in json.dumps(remote) and 'local duplicate UUID fixture' not in json.dumps(remote)
    for verb in ('info', 'status'):
        value = cli_command(url, cookie, ['pane', verb, pane, *target])
        assert (value['pane_id'], value['run_id']) == (pane, run)
    cli_command(url, cookie, ['state', '--machine', str(uuid.uuid4())], 'MachineNotFound')


def check_cli_management(url, token, peer):
    status, headers, _ = http(url, 'POST', '/api/v1/login', {'token': token})
    assert status == 200
    auth = headers['set-cookie'].split(';')[0]

    def command(*args, error=None):
        return cli_command(url, auth, ['machine', *args], error)

    def row(machine):
        for value in command('list')['machines']:
            if value['id'] == machine:
                return value

    def update(*args):
        operation = str(uuid.uuid4())
        current = command('list')
        reference = ['--runtime-id', current['runtime_id'], '--operation-id', operation]
        request = [*args, *reference, '--expected-revision', current['revision']]
        accepted = command(*request)
        assert accepted['operation_id'] == operation and accepted['status'] == 'accepted'
        last = None

        def settled():
            nonlocal last
            last = command('status', *reference)
            assert last['runtime_id'] == accepted['runtime_id']
            assert last['operation_id'] == operation and last['machine_id'] == accepted['machine_id']
            return last['status'] in {'succeeded', 'failed', 'cancelled', 'unknown'}

        until(settled, 18)
        assert last['status'] == 'succeeded' and last['error'] is None, (args[0], last)
        if args[0] == 'rename':
            assert command(*request) == last, 'same intent must adopt the original receipt after revision advances'
        return last['machine_id'], reference

    assert not command('list')['machines']
    settings = ['--target', 'fixture', '--remote-state-dir', str(peer.state)]
    machine, reference = update('add', '--label', 'added through CLI', *settings)
    command('cancel', *reference, error='MachineChanged')
    first = row(machine)
    assert first['status'] == 'online' and first['peer_instance_id'] == peer.instance
    update('rename', machine, '--label', 'renamed through CLI')
    renamed = row(machine)
    assert renamed['label'] == 'renamed through CLI' and renamed['connection_id'] == first['connection_id']
    update('replace', machine, '--label', 'replaced through CLI', '--target', 'fixture-alt',
           '--remote-state-dir', str(peer.state))
    replaced = row(machine)
    assert replaced['target'] == 'fixture-alt' and replaced['label'] == 'replaced through CLI'
    assert replaced['connection_id'] != first['connection_id'] and replaced['status'] == 'online'
    update('disable', machine)
    assert row(machine)['status'] == 'disabled' and not row(machine)['enabled']
    cli_command(url, auth, ['state', '--machine', machine], 'MachineUnavailable')
    update('enable', machine)
    enabled = row(machine)
    assert enabled['status'] == 'online' and enabled['connection_id'] != replaced['connection_id']
    update('reconnect', machine)
    reconnected = row(machine)
    assert reconnected['status'] == 'online' and reconnected['connection_id'] != enabled['connection_id']
    update('remove', machine)
    assert not command('list')['machines']


def check_management(url, token, boot, instance):
    code, ah, _ = http(url, 'POST', '/api/v1/login', {'token': token})
    assert code == 200
    first_cookie = ah['set-cookie'].split(';')[0]
    code, _, view = http(url, 'GET', '/api/v1/machines', cookie=first_cookie)
    assert code == 200 and view['runtime_id'] == boot and len(view['machines']) == 1
    row = view['machines'][0]
    assert row['status'] == 'online' and row['peer_instance_id'] == instance
    assert row['last_response_ms'] > 0
    req = {'machine_id': row['id'], 'expected_generation': row['profile_generation']}
    code, _, opened = http(url, 'POST', '/api/v1/machines/open', req, first_cookie)
    assert code == 200 and opened['peer_instance_id'] == instance
    assert opened['connection_id'] == row['connection_id']
    assert opened['runtime_id'] == boot and opened['machine_id'] == row['id']
    assert set(opened) == {'scope_id', 'runtime_id', 'machine_id', 'profile_generation', 'peer_instance_id', 'connection_id', 'capabilities'}
    assert opened['capabilities'][:2] == ['workspace-v1', 'terminal-v1']
    code, _, repeated = http(url, 'POST', '/api/v1/machines/open', req, first_cookie)
    assert code == 200 and repeated['scope_id'] == opened['scope_id']
    code, ah, _ = http(url, 'POST', '/api/v1/login', {'token': token})
    assert code == 200
    second_cookie = ah['set-cookie'].split(';')[0]
    code, _, separate = http(url, 'POST', '/api/v1/machines/open', req, second_cookie)
    assert code == 200 and separate['scope_id'] != opened['scope_id']
    code, _, _ = http(url, 'POST', '/api/v1/machines/open', req)
    assert code == 401
    code, _, _ = http(url, 'POST', '/api/v1/machines/open', dict(req, expected_generation=str(uuid.uuid4())), first_cookie)
    assert code == 409

    return first_cookie, second_cookie, opened['scope_id'], separate['scope_id'], opened['connection_id']


def check_http_proxy(url, first_cookie, second_cookie, scope, connection, remote_url, remote_cookie, root, original_pane):
    prefix = f'/api/v1/machine-channels/{scope}'
    pin = {'Soda-Machine-Connection-Id': connection}
    stale = {'Soda-Machine-Connection-Id': str(uuid.uuid4())}
    code, _, _ = http(url, 'GET', prefix + '/api/v1/state', cookie=first_cookie)
    assert code == 400, 'scope requires its expected physical connection'
    code, _, _ = http(url, 'GET', prefix + '/api/v1/state', cookie=first_cookie, extra_headers=stale)
    assert code == 409, 'stale physical binding was accepted'
    code, _, _ = http(url, 'POST', prefix + '/api/v1/workspaces',
                       {'cwd': str(root), 'shell': '/bin/cat'}, first_cookie, stale)
    assert code == 409, 'stale request attempted a workspace change'

    code, headers, state = http(url, 'GET', prefix + '/api/v1/state', cookie=first_cookie, extra_headers=pin)
    assert code == 200, (code, state.get('error'))
    assert original_pane in json.dumps(state), 'scoped state omitted the remote pane'
    assert headers['cache-control'] == 'no-store'
    assert not any(name.lower() in {'set-cookie', 'location', 'access-control-allow-origin'} for name in headers)
    code, _, local = http(url, 'GET', '/api/v1/state', cookie=first_cookie)
    # Both servers have the same pane ID, with independent persisted content.
    assert code == 200 and original_pane in json.dumps(local)
    assert 'local duplicate UUID fixture' in json.dumps(local)
    assert 'local duplicate UUID fixture' not in json.dumps(state)
    code, _, result = http(url, 'GET', prefix + '/api/v1/session', cookie=first_cookie, extra_headers=pin)
    assert code == 200 and result == {'authenticated': True}
    code, _, created = http(url, 'POST', prefix + '/api/v1/workspaces',
        {'cwd': str(root), 'shell': '/bin/cat'}, first_cookie, pin)
    assert code == 201 and created['pane_id']
    created_pane = created['pane_id']
    code, _, remote = http(remote_url, 'GET', f'/api/v1/panes/{created_pane}/status', cookie=remote_cookie)
    assert code == 200 and remote['run_id']
    code, _, local_after = http(url, 'GET', '/api/v1/state', cookie=first_cookie)
    assert code == 200 and created_pane not in json.dumps(local_after)
    missing = '/api/v1/panes/' + str(uuid.uuid4()) + '/status'
    code, _, direct_error = http(remote_url, 'GET', missing, cookie=remote_cookie)
    forwarded_code, _, forwarded_error = http(url, 'GET', prefix + missing, cookie=first_cookie, extra_headers=pin)
    assert code == forwarded_code == 404 and forwarded_error == direct_error
    code, _, _ = http(url, 'GET', prefix + '/api/v1/state', cookie=second_cookie, extra_headers=pin)
    assert code == 401
    for tail in ('/api/v1/machines', '/api/v1/extensions', '/api/v1/displays'):
        code, _, _ = http(url, 'GET', prefix + tail, cookie=first_cookie, extra_headers=pin)
        assert code == 404
    code, _, _ = http(url, 'GET', prefix + '/api/v1/%73tate', cookie=first_cookie, extra_headers=pin)
    assert code == 400

def check_websocket(url, cookie, scope, connection, remote_run, pane):
    token = cookie.split('=', 1)[1]
    prefix = f'/api/v1/machine-channels/{scope}'
    ws = WebSocket(url, token, path=prefix + f'/ws/{connection}')
    local = WebSocket(url, token)
    try:
        assert ws.connection != local.connection
        ws.send(9, b'bounded-native-pong')
        pong = None
        for _ in range(10):
            opcode, payload = ws.frame()
            if opcode == 10:
                pong = payload
                break
        assert pong == b'bounded-native-pong'
        try:
            state = json.dumps(ws.state())
        except (OSError, AssertionError, KeyError) as exc:
            raise AssertionError('large scoped state_read failed') from exc
        assert len(state.encode()) > 1024 * 1024 and pane in state
        assert 'local duplicate UUID fixture' not in state
        result, _, _ = http(url, 'POST', prefix + '/api/v1/workspace-operations',
                            {'op': 'rename_pane', 'pane_id': pane, 'label': 'native large state change'}, cookie,
                            {'Soda-Machine-Connection-Id': connection})
        assert result == 200
        for _ in range(30):
            event = ws.event()
            if event.get('event') == 'state_changed' and 'native large state change' in json.dumps(event):
                assert len(json.dumps(event).encode()) > 1024 * 1024
                break
        else:
            raise AssertionError('large scoped state_changed failed')
        assert 'local duplicate UUID fixture' in json.dumps(local.state())
        ws.subscribe(pane, remote_run)
        for _ in range(60):
            if ws.view is not None:
                break
            ws.event()
        assert ws.view is not None
        assert ws.input(pane, remote_run, b'native-machine-only-pty\n')
        for _ in range(80):
            if 'native-machine-only-pty' in ws.text():
                break
            ws.event()
        assert 'native-machine-only-pty' in ws.text()

        resize = prefix + f'/api/v1/panes/{pane}/resize'
        size = {'cols': 77, 'rows': 19, 'pixel_width': 0, 'pixel_height': 0}
        known = {'Soda-Connection-Id': ws.connection, 'Soda-Run-Id': remote_run, 'Soda-Machine-Connection-Id': connection}
        code, _, _ = http(url, 'POST', resize, size, cookie, known)
        assert code == 200
        code, _, _ = http(url, 'POST', resize, size, cookie, dict(known, **{'Soda-Connection-Id': local.connection}))
        assert code == 401
        code, _, _ = http(url, 'POST', resize, size, cookie, dict(known, **{'Soda-Run-Id': str(uuid.uuid4())}))
        assert code == 409
        ws.close()
        local.close()
    finally:
        ws.socket.close()
        local.socket.close()


def check_websocket_admission(url, first_cookie, second_cookie, scope, connection):
    path = f'/api/v1/machine-channels/{scope}/ws'
    headers = {
        'Connection': 'Upgrade', 'Upgrade': 'websocket',
        'Sec-WebSocket-Version': '13', 'Sec-WebSocket-Key': 'MDEyMzQ1Njc4OWFiY2RlZg==',
        'Sec-WebSocket-Protocol': 'soda.v1',
    }
    current = path + f'/{connection}'
    status, _, _ = http(url, 'GET', current, cookie=second_cookie, extra_headers=headers)
    assert status == 401
    other_protocol = dict(headers, **{'Sec-WebSocket-Protocol': 'different'})
    status, _, _ = http(url, 'GET', current, cookie=first_cookie, extra_headers=other_protocol)
    assert status == 400
    status, _, result = http(url, 'GET', path, cookie=first_cookie, extra_headers=headers)
    assert status == 400 and result == {'error': {'code': 'machine_invalid'}}
    wrong = path + f'/{uuid.uuid4()}'
    status, _, result = http(url, 'GET', wrong, cookie=first_cookie, extra_headers=headers)
    assert status == 409 and result == {'error': {'code': 'machine_changed'}}, (status, result)


def check_websocket_logout(url, first_cookie, second_cookie, first_scope, second_scope, connection, pane, run):
    def socket_for(cookie, scope):
        path = f'/api/v1/machine-channels/{scope}/ws/{connection}'
        return WebSocket(url, cookie.split('=', 1)[1], path=path)
    old = socket_for(first_cookie, first_scope)
    survivor = socket_for(second_cookie, second_scope)
    try:
        assert pane in json.dumps(old.state()) and pane in json.dumps(survivor.state())
        assert old.connection != survivor.connection
        denied, _, _ = http(url, 'POST',
            f'/api/v1/machine-channels/{first_scope}/api/v1/panes/{pane}/resize',
            {'cols': 77, 'rows': 19, 'pixel_width': 0, 'pixel_height': 0}, first_cookie,
            {'Soda-Connection-Id': survivor.connection, 'Soda-Run-Id': run, 'Soda-Machine-Connection-Id': connection})
        assert denied == 401
        status, _, reply = http(url, 'POST', '/api/v1/logout', cookie=first_cookie)
        assert status == 200 and reply['authenticated'] is False
        closed = False
        try:
            for _ in range(20):
                opcode, _ = old.frame()
                if opcode == 8:
                    closed = True
                    break
        except ConnectionResetError:
            closed = True
        except AssertionError as error:
            assert str(error) == 'unexpected websocket EOF'
            closed = True
        assert closed, 'logout must end its active scoped websocket'
        assert pane in json.dumps(survivor.state()), 'other owner websocket remains current'
        survivor.close()
    finally:
        old.socket.close()
        survivor.socket.close()


def check_metadata(url, cookie, scope, remote_url, remote_cookie, root, pane, trace):
    token = cookie.split('=', 1)[1]
    assert trace.summary_opened == 0, 'no summary IO without a subscriber'
    one = WebSocket(url, token)
    two = WebSocket(url, token)
    def packet(ws, kind, require=lambda value: True):
        for _ in range(40):
            value = ws.event()
            if value.get('event') == 'machines_changed' and value.get('kind') == kind and require(value):
                return value
        raise AssertionError('machine metadata packet expected')
    try:
        assert one.request(30, 'machines_subscribe')['result']['subscribed']
        initial = packet(one, 'catalog')
        assert len(initial['catalog']['machines']) == 1
        row = initial['catalog']['machines'][0]
        summary = packet(one, 'summary')
        assert summary['machine_id'] == row['id']
        assert summary['connection_id'] == row['connection_id']
        assert summary['summary']['version'] == 1
        assert len(summary['summary']['workspaces']) >= 1
        for workspace in summary['summary']['workspaces']:
            assert set(workspace) == {'workspace_id', 'label', 'label_truncated', 'tab_count', 'pane_count'}
        assert one.request(31, 'machines_subscribe')['result']['subscribed']
        assert two.request(30, 'machines_subscribe')['result']['subscribed']
        assert packet(two, 'summary')['summary'] == summary['summary']
        assert trace.summary_opened == 1

        created_code, _, created = http(remote_url, 'POST', '/api/v1/workspaces',
            {'cwd': str(root), 'shell': '/bin/cat'}, remote_cookie)
        assert created_code == 201
        created_id = created['workspace_id']
        contains = lambda value: any(w['workspace_id'] == created_id for w in value['summary']['workspaces'])
        assert contains(packet(one, 'summary', contains))
        assert contains(packet(two, 'summary', contains))
        assert one.request(32, 'machines_unsubscribe')['result']['unsubscribed']
        assert trace.summary_closed == 0
        assert two.request(32, 'machines_unsubscribe')['result']['unsubscribed']
        until(lambda: trace.summary_closed == 1 and trace.summary_channel_ends == 1)
        assert trace.summary_opened == 1

        scoped = WebSocket(url, token, path=f'/api/v1/machine-channels/{scope}/ws/{summary["connection_id"]}')
        try:
            scoped.send(1, json.dumps({'id': 33, 'method': 'machines_subscribe'}).encode())
            scoped.closed()
        finally:
            scoped.socket.close()
        assert trace.summary_opened == 1, 'no metadata recursion on a B realm'

        assert one.request(34, 'machines_subscribe')['result']['subscribed']
        reopened = packet(one, 'summary', contains)
        assert reopened['connection_id'] == summary['connection_id']
        assert trace.summary_opened == 2 and len(trace.summary_channel_ids) == 2
        assert one.request(35, 'machines_unsubscribe')['result']['unsubscribed']
        until(lambda: trace.summary_closed == 2 and trace.summary_channel_ends == 2)
        one.close()
        two.close()
    finally:
        one.socket.close()
        two.socket.close()


@contextlib.contextmanager
def server(state, env, cwd, *, before_spawn=None):
    had_auth = (state / 'auth.json').exists()
    if before_spawn is not None:
        before_spawn()
    process = subprocess.Popen([binary, 'serve', '--state-dir', str(state)],
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        bufsize=0, env=env, cwd=cwd)
    try:
        ready = line(process.stdout)
        assert ready['event'] == 'ready'
        token = None
        if not had_auth:
            issued = line(process.stderr)
            assert issued['event'] == 'token_created'
            token = issued['token']
        yield process, ready['url'], token
    finally:
        if process.poll() is None:
            process.terminate()
        try:
            process.wait(timeout=15)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)
        for stream in (process.stdout, process.stderr):
            stream.close()

def process_start(pid):
    try:
        value = Path(f'/proc/{pid}/stat').read_text()
    except FileNotFoundError:
        return None
    return value.rsplit(')', 1)[1].split()[19]

def stop_a(process, connected=False):
    children = set()
    for task in Path(f'/proc/{process.pid}/task').iterdir():
        with contextlib.suppress(FileNotFoundError):
            children.update((task / 'children').read_text().split())
    identities = {}
    for pid in children:
        start = process_start(pid)
        if start is not None:
            identities[pid] = start
    if connected:
        assert len(identities) == 1, 'expected one live SSH child before A shutdown'
        pid, start = next(iter(identities.items()))
        assert os.path.samefile(f'/proc/{pid}/exe', '/usr/bin/ssh')
        assert process_start(pid) == start, 'SSH process identity changed before A shutdown'
    process.send_signal(signal.SIGTERM)
    assert process.wait(timeout=15) == 0, 'actual A graceful stop'
    assert process.stderr.read() == b'', 'A fixed diagnostics only'
    assert all(process_start(pid) != start for pid, start in identities.items()), 'A returned before child reap'

class Trace:
    def __init__(self, peer):
        self.peer = peer
        self.buffers = {'a': bytearray(), 'b': bytearray()}
        self.nonce = None
        self.pending = set()
        self.hello = False
        self.roundtrip = False
        self.summary_opened = 0
        self.summary_closed = 0
        self.summary_realms = set()
        self.summary_closing = {}
        self.summary_channels = set()
        self.summary_channel_ids = set()
        self.summary_channel_ends = 0
        self.operator_channels_opened = 0
    def add(self, direction, data):
        buffer = self.buffers[direction]
        buffer.extend(data)
        assert len(buffer) <= 65536, 'passive trace budget'
        while len(buffer) >= 36:
            header = buffer[:36]
            assert header[:4] == b'SDB1' and header[5:8] == bytes(3)
            length = struct.unpack('>I', header[8:12])[0]
            assert length <= 16384
            if len(buffer) < 36 + length:
                return
            payload = bytes(buffer[36:36 + length])
            del buffer[:36 + length]
            kind, channel = header[4], bytes(header[12:28])
            frame_hook = self.peer.frame_hook
            if frame_hook is not None:
                frame_hook(direction, kind, channel, payload)
            if direction == 'a' and kind == 1:
                value = json.loads(payload)
                assert value == {'version': 1, 'state_dir': str(self.peer.state)}
                self.nonce = channel
            elif direction == 'b' and kind == 3:
                value = json.loads(payload)
                assert channel == self.nonce
                assert value['server_instance_id'] == self.peer.expected_instance()
                assert value['version'] == value['api_version'] == 1
                assert value['capabilities'][:2] == ['workspace-v1', 'terminal-v1']
                self.hello = True
            elif direction == 'a' and kind == 4:
                if json.loads(payload)['role'] == 'summary':
                    self.summary_opened += 1
            elif direction == 'b' and kind == 5:
                ready = json.loads(payload)
                if ready['role'] == 'summary':
                    self.summary_realms.add(ready['realm_id'])
            elif direction == 'a' and kind == 7:
                request = json.loads(payload)
                if request['realm_id'] in self.summary_realms:
                    self.summary_closing[request['request_id']] = request['realm_id']
            elif direction == 'b' and kind == 8:
                response = json.loads(payload)
                realm = self.summary_closing.pop(response['request_id'], None)
                if realm:
                    assert response['realm_id'] == realm
                    self.summary_closed += 1
                    self.summary_realms.remove(realm)
            elif direction == 'a' and kind == 9:
                request = json.loads(payload)
                if request['kind'] == 'operator-requests':
                    self.operator_channels_opened += 1
                if request['realm_id'] in self.summary_realms:
                    self.summary_channels.add(channel)
                    self.summary_channel_ids.add(channel)
            elif kind == 15 and channel in self.summary_channels:
                self.summary_channel_ends += 1
                self.summary_channels.remove(channel)
            elif direction == 'b' and kind == 16:
                self.pending.add(json.loads(payload)['id'])
                assert len(self.pending) <= 16
            elif direction == 'a' and kind == 17:
                value = json.loads(payload)
                assert channel == self.nonce
                if value['id'] in self.pending:
                    self.pending.remove(value['id'])
                    self.roundtrip = True

class Peer:
    def __init__(self, root, state, instance, *, bridge_argv=None, frame_relay=None, tcp_nodelay=False):
        self.root, self.state, self.instance = root, state, instance
        self.bridge_argv = bridge_argv
        self.frame_relay = frame_relay
        self.tcp_nodelay = tcp_nodelay
        self.identity = paramiko.RSAKey.generate(2048)
        self.host = paramiko.RSAKey.generate(2048)
        self.identity_path = root / 'identity'
        self.identity.write_private_key_file(str(self.identity_path))
        os.chmod(self.identity_path, 0o600)
        self.listener = socket.socket()
        self.listener.bind(('127.0.0.1', 0))
        self.listener.listen(4)
        self.listener.settimeout(.2)
        self.port = self.listener.getsockname()[1]
        self.known = root / 'known_hosts'
        self.config = root / 'ssh_config'
        self.known.write_text(f'[127.0.0.1]:{self.port} {self.host.get_name()} {self.host.get_base64()}\n')
        self.config.write_text(f'Host fixture fixture-alt\n HostName 127.0.0.1\n Port {self.port}\n User fixture\n IdentityFile {self.identity_path}\n IdentitiesOnly yes\n IdentityAgent none\n UserKnownHostsFile {self.known}\n GlobalKnownHostsFile /dev/null\n ProxyCommand none\n BatchMode yes\n')
        for path in (self.known, self.config):
            os.chmod(path, 0o600)
        self.stop = threading.Event()
        self.executions, self.rejected, self.done = 0, 0, 0
        self.traces, self.errors, self.transports, self.processes, self.jobs = [], [], [], [], []
        self.frame_hook = None
        self.thread = threading.Thread(target=self.accept, daemon=True)
        self.thread.start()
    def expected_instance(self):
        return self.instance
    def accept(self):
        while not self.stop.is_set():
            try:
                sock, _ = self.listener.accept()
                if self.tcp_nodelay or os.environ.get('SODA_TEST_TCP_NODELAY') == '1':
                    sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
                    assert sock.getsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY) == 1
            except socket.timeout:
                continue
            except AssertionError as error:
                self.errors.append(f'TCP_NODELAY was not enabled: {error}')
                sock.close()
                break
            except OSError:
                break
            job = threading.Thread(target=self.serve, args=(sock,), daemon=True)
            self.jobs.append(job)
            job.start()
    def serve(self, sock):
        peer, ready = self, threading.Event()
        class Authentication(paramiko.ServerInterface):
            def get_allowed_auths(self, user):
                return 'publickey'
            def check_auth_publickey(self, user, key):
                return paramiko.AUTH_SUCCESSFUL if user == 'fixture' and key == peer.identity else paramiko.AUTH_FAILED
            def check_channel_request(self, kind, channel):
                return paramiko.OPEN_SUCCEEDED if kind == 'session' else paramiko.OPEN_FAILED_ADMINISTRATIVELY_PROHIBITED
            def check_channel_exec_request(self, channel, command):
                if command != b'soda bridge':
                    return False
                peer.executions += 1
                ready.set()
                return True
        transport = paramiko.Transport(sock)
        self.transports.append(transport)
        transport.add_server_key(self.host)
        cli = None
        relay = None
        stage = 'start SSH relay'
        try:
            try:
                transport.start_server(server=Authentication())
                channel = transport.accept(5)
            except (EOFError, paramiko.SSHException):
                self.rejected += 1
                return
            if channel is None:
                self.rejected += 1
                return
            assert ready.wait(5), 'fixed remote command deadline'
            relay = self.frame_relay.new_connection() if self.frame_relay else None
            env = {'HOME': str(self.root), 'TMPDIR': str(self.root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
            argv = self.bridge_argv() if self.bridge_argv else [binary, 'bridge']
            cli = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                stderr=subprocess.PIPE, bufsize=0, cwd=self.root, env=env)
            self.processes.append(cli)
            trace = Trace(self)
            self.traces.append(trace)
            def incoming():
                try:
                    while True:
                        data = channel.recv(16384)
                        if not data:
                            break
                        trace.add('a', data)
                        if relay:
                            relay.observe_input(data)
                        remaining = memoryview(data)
                        while remaining:
                            remaining = remaining[os.write(cli.stdin.fileno(), remaining):]
                except (BrokenPipeError, OSError, EOFError):
                    pass
                except BaseException:
                    self.errors.append('private input relay failed')
                finally:
                    with contextlib.suppress(OSError):
                        cli.stdin.close()
            writer = threading.Thread(target=incoming, daemon=True)
            writer.start()
            stage = 'forward remote output'
            while True:
                if relay:
                    for packet in relay.poll():
                        if not channel.closed:
                            channel.sendall(packet)
                    if not select.select([cli.stdout], [], [], .02)[0]:
                        continue
                data = os.read(cli.stdout.fileno(), 16384)
                if not data:
                    break
                trace.add('b', data)
                packets = relay.feed(data) if relay else [data]
                for packet in packets:
                    if not channel.closed:
                        channel.sendall(packet)
            stage = 'check bridge exit'
            assert cli.wait(timeout=8) == 0, 'actual native bridge CLI exit'
            assert cli.stderr.read() == b'', 'bridge fixed diagnostics only'
            stage = 'finish SSH relay'
            if not channel.closed:
                channel.send_exit_status(0)
                channel.shutdown_write()
            transport.close()
            writer.join(timeout=5)
            assert not writer.is_alive(), 'actual input relay join'
            self.done += 1
        except BaseException as error:
            if not self.stop.is_set():
                self.errors.append(f'private SSH relay {stage}: {type(error).__name__}')
        finally:
            transport.close()
            if cli:
                if cli.poll() is None:
                    cli.terminate()
                try:
                    cli.wait(timeout=8)
                except subprocess.TimeoutExpired:
                    cli.kill()
                    cli.wait(timeout=5)
                for stream in (cli.stdin, cli.stdout, cli.stderr):
                    if not stream.closed:
                        stream.close()
    def close(self):
        self.stop.set()
        self.listener.close()
        for transport in self.transports:
            transport.close()
        self.thread.join(timeout=3)
        for job in self.jobs:
            job.join(timeout=10)
        assert not self.thread.is_alive() and all(not job.is_alive() for job in self.jobs), 'private SSH fixture join'
        assert all(p.poll() is not None for p in self.processes), 'private bridge CLI cleanup'

def catalog(state, remote):
    state.mkdir(mode=0o700)
    value = {'version': 1, 'revision': str(uuid.uuid4()), 'machines': [{
        'id': str(uuid.uuid4()), 'label': 'private native B', 'target': 'fixture',
        'remote_state_dir': str(remote), 'enabled': True}]}
    path = state / 'machines.json'
    path.write_text(json.dumps(value, ensure_ascii=False))
    os.chmod(path, 0o600)
    return path.read_bytes()

def ssh_environment(root, env, peer):
    bindir = root / 'bin'
    bindir.mkdir(mode=0o700)
    wrapper = bindir / 'ssh'
    # OpenSSH does not use HOME to choose its default config. The private
    # wrapper adds -F and then execs the actual system OpenSSH unchanged.
    wrapper.write_text('#!/bin/sh\nexec /usr/bin/ssh -F "$SODA_TEST_SSH_CONFIG" "$@"\n')
    os.chmod(wrapper, 0o700)
    aenv = dict(env, PATH=str(bindir) + ':/usr/bin:/bin', SODA_TEST_SSH_CONFIG=str(peer.config))
    return aenv


if __name__ == '__main__':
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    cli_binary = str(Path(sys.argv[2]).resolve(strict=True)) if len(sys.argv) == 3 else None
    with tempfile.TemporaryDirectory(prefix='soda-native-ssh-process-') as temporary:
        root = Path(temporary)
        os.chmod(root, 0o700)
        env = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
        bstate = root / ('B 状態 ' + 'あ' * 40 + ' $(inert)')
        bstate.mkdir(mode=0o700)
        bsession = bstate / 'session.json'
        bsession.write_text(json.dumps({'schema_version': 1, 'snapshot': {
            'saved_ms': 1, 'workspaces': [], 'focus': None,
            'groups': [{'id': str(uuid.uuid4()), 'label': 'g' * 16384, 'collapsed': False} for _ in range(72)],
        }}))
        os.chmod(bsession, 0o600)
        with server(bstate, env, root) as (b, burl, token):
            status, headers, _ = http(burl, 'POST', '/api/v1/login', {'token': token})
            assert status == 200
            cookie = headers['set-cookie'].split(';')[0]
            status, _, workspace = http(burl, 'POST', '/api/v1/workspaces', {'cwd': str(root), 'shell': '/bin/cat'}, cookie)
            assert status == 201
            pane = workspace['pane_id']
            status, _, previous = http(burl, 'GET', f'/api/v1/panes/{pane}/status', cookie=cookie)
            assert status == 200 and previous['run_id']
            instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
            peer = Peer(root, bstate, instance)
            try:
                aenv = ssh_environment(root, env, peer)
                astate = root / 'A'
                saved = catalog(astate, bstate)
                duplicate = json.loads((bstate / 'session.json').read_text())
                duplicate['snapshot']['workspaces'][0]['label'] = 'local duplicate UUID fixture'
                local_session = astate / 'session.json'
                local_session.write_text(json.dumps(duplicate))
                os.chmod(local_session, 0o600)
                with server(astate, aenv, root) as (a, aurl, atoken):
                    aboot = json.loads((astate / 'bridge.json').read_text())['server_instance_id']
                    until(lambda: any(t.roundtrip for t in peer.traces) or peer.errors, 22)
                    assert not peer.errors and len(peer.traces) == 1 and peer.traces[0].hello and peer.traces[0].roundtrip
                    assert peer.executions == 1
                    first_cookie, second_cookie, scope, second_scope, connection = check_management(aurl, atoken, aboot, instance)
                    check_http_proxy(aurl, first_cookie, second_cookie, scope, connection, burl, cookie, root, pane)
                    check_websocket_admission(aurl, first_cookie, second_cookie, scope, connection)
                    check_websocket(aurl, first_cookie, scope, connection, previous['run_id'], pane)
                    check_websocket_logout(aurl, first_cookie, second_cookie, scope, second_scope, connection, pane, previous['run_id'])
                    check_metadata(aurl, second_cookie, second_scope, burl, cookie, root, pane, peer.traces[0])
                    if cli_binary:
                        expected_machine = json.loads(saved)['machines'][0]['id']
                        check_cli_reads(aurl, second_cookie, expected_machine, pane, previous['run_id'])
                    stop_a(a, connected=True)
                until(lambda: peer.done == 1 or peer.errors)
                assert not peer.errors, peer.errors
                assert not (astate / 'bridge.json').exists() and (astate / 'machines.json').read_bytes() == saved
                with server(astate, aenv, root) as (a, _, _):
                    assert json.loads((astate / 'bridge.json').read_text())['server_instance_id'] != aboot
                    until(lambda: len(peer.traces) == 2 and peer.traces[1].hello or peer.errors)
                    assert not peer.errors and peer.traces[1].hello
                    stop_a(a, connected=True)
                until(lambda: peer.done == 2 or peer.errors)
                assert not peer.errors and peer.executions == 2
                assert (astate / 'machines.json').read_bytes() == saved
                if cli_binary:
                    with server(root / 'A-cli', aenv, root) as (a, aurl, atoken):
                        check_cli_management(aurl, atoken, peer)
                        stop_a(a)
                    until(lambda: peer.done == peer.executions or peer.errors, 18)
                    assert not peer.errors
                # A host-key rejection must never execute even the fixed bridge command.
                accepted_links = peer.executions
                assert len(peer.processes) == accepted_links
                peer.known.write_text('')
                reject_state = root / 'A-reject'
                catalog(reject_state, bstate)
                with server(reject_state, aenv, root) as (a, _, _):
                    until(lambda: peer.rejected >= 1 or peer.errors)
                    assert not peer.errors and peer.executions == accepted_links and len(peer.processes) == accepted_links
                    stop_a(a)
                status, _, after = http(burl, 'GET', f'/api/v1/panes/{pane}/status', cookie=cookie)
                assert status == 200 and after['run_id'] == previous['run_id'], 'A disconnect must preserve actual B PTY'
                assert not (root / 'MUST_NOT_RUN').exists()
            finally:
                peer.close()
            b.send_signal(signal.SIGTERM)
            assert b.wait(timeout=15) == 0 and b.stderr.read() == b''
        assert not (bstate / 'bridge.json').exists()
        print(json.dumps({'scope': 'actual A/system OpenSSH/native stdio bridge/actual B; Linux, kernel peer, scoped HTTP and WS',
            'a_server_processes': 3 + bool(cli_binary), 'b_server_processes': 1,
            'native_bridge_processes': accepted_links, 'authenticated_links': accepted_links,
            'actual_cli_management_and_scoped_reads': bool(cli_binary),
            'hostkey_rejection_cases': 1, 'actual_hello_and_ping_pong': True, 'a_stop_joins_ssh_children': True,
            'native_restart_preserves_profile_ids': True, 'b_pty_run_preserved': True, 'private_home_config_keys_known_hosts': True,
            'actual_management_scope_open': True, 'actual_scoped_http': True, 'actual_stale_http_connection_rejected': True, 'same_uuid_isolated': True, 'actual_scoped_ws': True, 'actual_unpinned_and_mismatched_ws_rejected': True, 'actual_large_native_ws_state': True, 'logout_other_owner_preserved': True, 'foreign_b_realm_input_denied': True, 'actual_summary_demand_and_changes': True, 'actual_second_uid_process_tested': False}))
