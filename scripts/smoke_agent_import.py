"""Move current sessions between real A and B, with isolated OpenSSH."""
import base64
from contextlib import ExitStack, contextmanager
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import threading
from types import SimpleNamespace

from machine_question_fixture import workspace
from smoke_agent_conversation import closed_without_reply, login, open_scope
from smoke_agent_export import BEGIN, CHUNK, NOTE, READ, SESSION, report
from smoke_agent_history import configure_project, instrumented_backend, observe_retired_scope
import smoke_machine_ssh as ssh


START = 'work_import_start'
CHUNK_METHOD = 'work_import_chunk'
FINISH = 'work_import_finish'
INPUT_BYTES = 88 * 1024


def start_and_copy(a, b, target, source, workspace_id, project, first,
                   before_first_part=None):
    offered = a.request(first, BEGIN, target)
    assert 'result' in offered, offered.get('error')
    snapshot = offered['result']
    meta = snapshot['meta']
    digest = hashlib.sha256(source).hexdigest()
    assert meta['sha256'] == digest and meta['bytes'] == len(source)
    received = b.request(first + 1, START, {
        'workspace_id': workspace_id, 'expected_folder': str(project), 'meta': meta,
    })
    assert 'result' in received, received.get('error')
    receipt = received['result']
    id_ = receipt['id']
    assert receipt['directory'] == f".soda/agent-memory/{target['pane_id']}/handoff-{id_}"
    assert not (project / receipt['directory']).exists()
    request_id = first + 2
    resources = [(None, len(source)), *[(row['name'], row['bytes']) for row in meta['memories']]]
    for name, size in resources:
        offset = 0
        while offset < size:
            position = {'offset': offset}
            if name:
                position['memory'] = name
            response = a.request(request_id, READ, dict(position, id=snapshot['id']))
            assert 'result' in response, response.get('error')
            part = response['result']
            decoded = base64.b64decode(part['data'], validate=True)
            params = dict(position, id=id_, data=part['data'])
            if before_first_part is not None and name is None and offset == 0:
                before_first_part(b, params)
            result = b.request(request_id, CHUNK_METHOD, params, maximum=INPUT_BYTES)
            assert 'result' in result, result.get('error')
            assert len(decoded) == min(CHUNK, size - offset)
            offset += len(decoded)
            assert result['result']['offset'] == offset
            assert part['done'] == (offset == size)
            request_id += 1
    receipt['request_id'] = request_id
    receipt['meta'] = meta
    return receipt


def observe_archive(remote, receipt, project_a, project_b, data, engine):
    finished = remote.request(receipt['request_id'], FINISH, {'id': receipt['id']})
    assert finished.get('result') == {'directory': receipt['directory']}, finished
    directory = receipt['directory']
    target = project_b / directory
    assert not (project_a / '.soda/agent-memory').exists()
    transcript = (target / 'transcript.jsonl').read_bytes()
    assert transcript == data
    assert hashlib.sha256(transcript).hexdigest() == hashlib.sha256(data).hexdigest()
    note = (target / 'SODASHITSU-HANDOFF.md').read_text()
    assert str(project_b) in note and SESSION in note and engine in note
    memory = target / 'MEMORY.md'
    if engine == 'claude':
        assert memory.read_text() == NOTE
    else:
        assert not memory.exists()
    assert all(not entry.name.startswith('.soda-tmp-') for entry in target.parent.iterdir())


def read_receipt(url, cookie, scope, workspace_id, receipt):
    prefix = f"/api/v1/machine-channels/{scope['scope_id']}/api/v1/files"
    headers = {'soda-machine-connection-id': scope['connection_id']}
    status, _, opened = ssh.http(url, 'POST', prefix + '/scope',
                                 {'workspace_id': workspace_id}, cookie, headers)
    assert status == 200, opened
    status, _, result = ssh.http(url, 'POST', prefix + '/read', {
        'scope_id': opened['scope_id'], 'path': receipt['directory'] + '/SODASHITSU-HANDOFF.md',
    }, cookie, headers)
    assert status == 200 and receipt['id'] in result['text'], result


def observe_relay_limits(url, cookie, instance, peer, source_socket, target, source,
                         bwork, project_a, project_b):
    # Observe actual plaintext mux packets under the real SSH link.
    for retry in (False, True):
        channel_id = None
        ended = threading.Event()
        upstream = bytearray()

        def trace(direction, kind, channel, payload):
            nonlocal channel_id
            if direction == 'a' and kind == 9 and json.loads(payload)['kind'] == 'ws':
                channel_id = channel
            elif channel == channel_id and kind == 15:
                ended.set()
            elif direction == 'a' and kind == 11 and channel == channel_id:
                upstream.extend(payload)

        def invalid_before_first_part(socket, params):
            assert params['offset'] == 0 and params['data'].endswith('==')
            assert len(base64.b64decode(params['data'], validate=True)) == CHUNK
            upstream.clear()
            bad = dict(params, data=params['data'][:-4] + '/x==')
            rejected = socket.request(299, CHUNK_METHOD, bad, maximum=INPUT_BYTES)
            assert rejected.get('error') == {'code': 'invalid_request'}, rejected
            assert not upstream, 'the invalid chunk reached the physical B WebSocket'
            # Queue both directions before consuming either reply. A's local
            # error and the physical B ping response share the same writer.
            socket.send(1, json.dumps({'id': 297, 'method': CHUNK_METHOD,
                                       'params': bad}).encode(), maximum=INPUT_BYTES)
            socket.send(1, json.dumps({'id': 296, 'method': 'ping'}).encode())
            replies = {}
            while len(replies) != 2:
                reply = socket.event()
                assert reply.get('id') in (None, 296, 297), reply
                if reply.get('id') is not None:
                    replies[reply['id']] = reply
            assert replies[297]['error'] == {'code': 'invalid_request'}
            assert 'result' in replies[296]


        peer.frame_hook = trace
        try:
            terminal, scope = open_scope(url, cookie, instance)
            # The valid request proves the observer sees the selected B channel.
            ping = terminal.request(298, 'ping')
            assert 'result' in ping, ping
            assert channel_id and upstream and upstream[:3] == b'GET', 'real B channel reached'
            if retry:
                receipt = start_and_copy(source_socket, terminal, target, source, bwork,
                                         project_b, 110, invalid_before_first_part)
                observe_archive(terminal, receipt, project_a, project_b, source, target['kind'])
                read_receipt(url, cookie, scope, bwork, receipt)
                terminal.socket.close()
                continue
            upstream.clear()
            request = {'id': 299, 'method': 'ping',
                       'params': {'data': base64.b64encode(b'x' * CHUNK).decode()}}
            message = json.dumps(request).encode()
            assert CHUNK < len(message) < INPUT_BYTES
            terminal.send(1, message, maximum=INPUT_BYTES)
            closed_without_reply(terminal, request['id'])
            assert ended.wait(5), 'B WS channel did not close'
            assert not upstream or (len(upstream) <= 16 and upstream[0] & 0x0f == 8), \
                'oversized invalid request reached the B WebSocket'
        finally:
            peer.frame_hook = None


def disconnect_at_publication(root, url, cookie, instance, cycle, remote, scope, peer,
                              bwork, project_b, saved):
    (root / 'arm').touch()
    ssh.until(lambda: (root / 'armed').is_file())
    parent = project_b / saved['directory']
    count = len(list(parent.parent.glob('handoff-*')))
    pending = cycle['request_id']
    remote.send(1, json.dumps({'id': pending, 'method': FINISH,
                               'params': {'id': cycle['id']}}).encode())
    ssh.until(lambda: (root / 'validated').is_file(), 5)
    assert not (project_b / cycle['directory']).exists()
    try:
        peer.transports[-1].close()
        closed_without_reply(remote, pending)
        ssh.until(lambda: (root / 'physical-ended').is_file(), 5)
    finally:
        (root / 'release').touch()
    ssh.until(lambda: (root / 'settled').is_file(), 5)

    renewed, next_scope = open_scope(url, cookie, instance, scope['connection_id'])
    try:
        assert next_scope['connection_id'] != scope['connection_id']
        observe_retired_scope(url, cookie, scope)
        old = renewed.request(299, FINISH, {'id': cycle['id']})
        assert old.get('error') == {'code': 'agent_not_found'}, old
        assert not (project_b / cycle['directory']).exists()
        assert len(list(parent.parent.glob('handoff-*'))) == count
        assert not any(path.name.startswith('.soda-tmp-') for path in parent.parent.iterdir())
        read_receipt(url, cookie, next_scope, bwork, saved)
    finally:
        renewed.socket.close()


@contextmanager
def session_pair(backend=None, fixture='import', b_environment=None, a_backend=None):
    with tempfile.TemporaryDirectory(prefix='soda-native-agent-import-') as temp, ExitStack() as stack:
        root = Path(temp)
        home_a, home_b, project_a, project_b = [root / name for name in
                                               ('home-A', 'home-B', 'project-A', 'project-B')]
        for directory in (home_a, home_b, project_a, project_b):
            directory.mkdir(mode=0o700)
        env = {'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8', 'TMPDIR': str(root)}
        env_b = dict(env, HOME=str(home_b))
        if b_environment:
            env_b.update(b_environment)
        bstate = root / 'B'
        context = (instrumented_backend(backend, root, env_b, project_b, fixture) if backend else
                   ssh.server(bstate, env_b, project_b))
        b, burl, btoken = stack.enter_context(context)
        _, _, _, bwork = workspace(stack, burl, btoken, project_b)
        configure_project(burl, btoken, bwork, project_b)
        instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        astate = root / 'A'
        ssh.catalog(astate, bstate)
        aenv = ssh.ssh_environment(root, dict(env, HOME=str(home_a)), peer)
        a_control = None
        if a_backend:
            a_control = root / 'a-control'
            a_control.mkdir(mode=0o700)
            a_context = instrumented_backend(a_backend, a_control, aenv, project_a, 'handoff_source')
        else:
            a_context = ssh.server(astate, aenv, project_a)
        a, url, token = stack.enter_context(a_context)
        aterm, apane, arun, awork = workspace(stack, url, token, project_a)
        configure_project(url, token, awork, project_a)
        cookie = login(url, token)
        remote, scope = open_scope(url, cookie, instance)
        stack.callback(remote.socket.close)
        yield SimpleNamespace(
            root=root, home_a=home_a, home_b=home_b, project_a=project_a,
            project_b=project_b, a=a, b=b, url=url, burl=burl, btoken=btoken,
            cookie=cookie, instance=instance, peer=peer, aterm=aterm,
            apane=apane, arun=arun, awork=awork, bwork=bwork, remote=remote, scope=scope,
            a_control=a_control,
        )


def run(cli, backend=None):
    with session_pair(backend) as pair:
        for index, engine in enumerate(['claude'] if backend else ['claude', 'codex']):
            target, data, _ = report(pair.aterm, pair.home_a, pair.project_a, cli,
                                     pair.apane, pair.arun, pair.awork, 'A', engine=engine)
            receipt = start_and_copy(pair.aterm, pair.remote, target, data, pair.bwork,
                                     pair.project_b, 80 + index * 10)
            observe_archive(pair.remote, receipt, pair.project_a, pair.project_b, data, engine)
            read_receipt(pair.url, pair.cookie, pair.scope, pair.bwork, receipt)

        if backend:
            cycle = start_and_copy(pair.aterm, pair.remote, target, data, pair.bwork,
                                   pair.project_b, 90)
            disconnect_at_publication(pair.root, pair.url, pair.cookie, pair.instance, cycle,
                                      pair.remote, pair.scope, pair.peer, pair.bwork,
                                      pair.project_b, receipt)
        else:
            observe_relay_limits(pair.url, pair.cookie, pair.instance, pair.peer, pair.aterm,
                                 target, data, pair.bwork, pair.project_a, pair.project_b)
        stop_servers(pair, backend)
        if not backend:
            print('ok isolated OpenSSH: A Claude/Codex -> B archive, real bytes/notes, method-limited 64KiB input and same-receipt retry')
        else:
            assert pair.peer.executions >= 2
            print('ok isolated OpenSSH: B verified every byte, physical disconnect before publication, old receipt rejected')


def stop_servers(pair, backend):
    assert not pair.peer.errors
    if pair.a_control:
        (pair.a_control / 'stop').touch()
        ssh.until(lambda: pair.a.poll() is not None)
    else:
        ssh.stop_a(pair.a)
    ssh.until(lambda: pair.peer.done == pair.peer.executions or pair.peer.errors)
    assert not pair.peer.errors
    if not backend:
        ssh.stop_a(pair.b)


if __name__ == '__main__':
    ssh.binary = str(Path(sys.argv[1]).resolve(strict=True))
    sodactl = Path(sys.argv[2]).resolve(strict=True)
    run(sodactl)
    run(sodactl, str(Path(sys.argv[3]).resolve(strict=True)))
