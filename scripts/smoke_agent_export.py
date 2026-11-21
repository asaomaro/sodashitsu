"""Exercise a current agent snapshot through normal WS and isolated OpenSSH."""
import base64
from contextlib import ExitStack
import hashlib
import json
from pathlib import Path
import shlex
import sys
import tempfile
import threading
import time
import uuid

from machine_question_fixture import workspace
from smoke_agent_conversation import closed_without_reply, login, open_scope
import smoke_machine_ssh as ssh


SESSION = '11111111-1111-4111-8111-111111111111'
CHUNK = 65536
BEGIN = 'work_export_start'
READ = 'work_export_read'
NOTE = 'keep tests focused'


def report(term, home, cwd, cli, pane, run, project, label, engine='claude'):
    if engine == 'claude':
        records = home / '.claude/projects/fixture'
        memory = records / 'memory'
        memory.mkdir(mode=0o700, parents=True)
        (memory / 'MEMORY.md').write_text(NOTE)
        (memory / 'SODASHITSU-HANDOFF.md').write_text('do not include')
        record = records / f'{SESSION}.jsonl'
        rows = [{'sessionId': SESSION, 'cwd': str(cwd), 'message': {
            'role': 'user', 'content': f'ISOLATED_EXPORT_{label}' + 'x' * CHUNK,
        }}]
    else:
        codex = home / '.codex'
        records = codex / 'sessions/2026/11/20'
        records.mkdir(mode=0o700, parents=True)
        memory = codex / 'memories'
        memory.mkdir(mode=0o700)
        (memory / 'SECRET.md').write_text('other projects are outside this export')
        record = records / f'rollout-2026-11-20T00-00-00-{SESSION}.jsonl'
        rows = [
            {'type': 'session_meta', 'payload': {'id': SESSION, 'cwd': str(cwd),
             'originator': 'codex-tui', 'source': 'cli'}},
            {'type': 'response_item', 'payload': {'type': 'message', 'role': 'user',
             'content': [{'type': 'input_text', 'text': 'remote task ' + 'y' * CHUNK}]}},
        ]
    data = ''.join(json.dumps(row) + '\n' for row in rows).encode()
    record.write_bytes(data + b'{"unfinished":')
    emit_report(term, cwd, cli, pane, run, engine, SESSION)
    target = {'workspace_id': project, 'pane_id': pane, 'run_id': run,
              'kind': engine, 'session_id': SESSION}
    message_id = 20

    def appeared():
        nonlocal message_id
        reply = term.request(message_id, 'agent_conversation', target)
        message_id += 1
        if 'result' in reply:
            assert reply['result']['session_id'] == SESSION and reply['result']['kind'] == engine
            return True
        assert reply.get('error', {}).get('code') in ('agent_not_found', 'agent_changed'), reply
        time.sleep(.12)
        return False

    ssh.until(appeared, 4)
    return target, data, record


def emit_report(term, cwd, cli, pane, run, engine, session):
    event = cwd / 'session-event.json'
    event.write_text(json.dumps({'hook_event_name': 'SessionStart', 'session_id': session,
                                 'source': 'startup'}))
    runner = cwd / (str(uuid.uuid4()) + '.sh')
    runner.write_text(
        '#!/bin/sh\n'
        f'/bin/cat {shlex.quote(str(event))} | {shlex.quote(str(cli))} agent report-hook --engine {engine}\n'
    )
    runner.chmod(0o700)
    command = f'./{runner.name}\n'.encode()
    assert term.input(pane, run, command)['accepted_bytes'] == len(command)


def snapshot(socket, request_id, target, expected):
    result = socket.request(request_id, BEGIN, target)
    assert 'result' in result, result.get('error')
    item = result['result']
    meta = item['meta']
    assert meta['kind'] == target['kind'] and meta['session_id'] == SESSION
    assert meta['source_pane_id'] == target['pane_id']
    assert meta['bytes'] == len(expected)
    assert meta['sha256'] == hashlib.sha256(expected).hexdigest()
    if target['kind'] == 'claude':
        assert meta['warnings'] == ['incomplete_tail']
        assert meta['memories'] == [{'name': 'MEMORY.md', 'bytes': len(NOTE)}]
    else:
        assert meta['warnings'] == ['incomplete_tail', 'codex_global_memory_excluded']
        assert meta['memories'] == []
    return item['id']


def parts(socket, first, id_, expected, expect_note=True):
    output = bytearray()
    message = first
    while True:
        reply = socket.request(message, READ, {'id': id_, 'offset': len(output)})
        assert 'result' in reply, reply.get('error')
        result = reply['result']
        chunk = base64.b64decode(result['data'], validate=True)
        assert 0 < len(chunk) <= CHUNK
        assert result['done'] == (len(output) + len(chunk) == len(expected))
        output.extend(chunk)
        message += 1
        if result['done']:
            break
    assert output == expected
    note = socket.request(message, READ, {'id': id_, 'offset': 0, 'memory': 'MEMORY.md'})
    if expect_note:
        assert base64.b64decode(note['result']['data'], validate=True).decode() == NOTE
    else:
        assert note['error']['code'] == 'agent_not_found'
    empty = socket.request(message + 1, READ, {'id': id_, 'offset': len(output)})
    assert empty['result'] == {'data': '', 'done': True}
    return message + 2


def main():
    ssh.binary = str(Path(sys.argv[1]).resolve(strict=True))
    cli = Path(sys.argv[2]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix='soda-native-agent-export-') as temp, ExitStack() as stack:
        root = Path(temp)
        home_a, home_b, cwd_a, cwd_b = [root / name for name in ('home-A', 'home-B', 'cwd-A', 'cwd-B')]
        for path in (home_a, home_b, cwd_a, cwd_b):
            path.mkdir(mode=0o700)
        env = {'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
        bstate = root / 'B'
        b, burl, btoken = stack.enter_context(ssh.server(bstate, dict(env, HOME=str(home_b)), cwd_b))
        bterm, bpane, brun, bwork = workspace(stack, burl, btoken, cwd_b)
        btarget, bdata, _ = report(bterm, home_b, cwd_b, cli, bpane, brun, bwork, 'B')
        instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        astate = root / 'A'
        ssh.catalog(astate, bstate)
        aenv = ssh.ssh_environment(root, dict(env, HOME=str(home_a)), peer)
        a, url, token = stack.enter_context(ssh.server(astate, aenv, cwd_a))
        aterm, apane, arun, awork = workspace(stack, url, token, cwd_a)
        atarget, adata, arecord = report(aterm, home_a, cwd_a, cli, apane, arun, awork, 'A')
        cookie = login(url, token)
        current, scope = open_scope(url, cookie, instance)
        stack.callback(current.socket.close)

        assert aterm.request(50, BEGIN, btarget)['error']['code'] == 'agent_not_found'
        assert current.request(51, BEGIN, atarget)['error']['code'] == 'agent_not_found'
        aid = snapshot(aterm, 52, atarget, adata)
        bid = snapshot(current, 53, btarget, bdata)
        assert aid != bid
        arecord.write_bytes(b'changed after snapshot')
        parts(aterm, 54, aid, adata)
        pending = parts(current, 60, bid, bdata)
        assert current.request(pending, READ, {'id': aid, 'offset': 0})['error']['code'] == 'agent_not_found'

        caught, release = threading.Event(), threading.Event()
        marker = base64.b64encode(bdata[:CHUNK])[:40]

        def hold(direction, kind, _channel, payload):
            if direction == 'b' and kind == 11 and marker in payload and not caught.is_set():
                caught.set()
                assert release.wait(8), 'isolated export reply was not released'

        peer.frame_hook = hold
        try:
            current.send(1, json.dumps({'id': pending + 1, 'method': READ,
                                       'params': {'id': bid, 'offset': 0}}).encode())
            assert caught.wait(8), 'B prepared real export bytes'
            peer.transports[-1].close()
        finally:
            release.set()
            peer.frame_hook = None
        closed_without_reply(current, pending + 1)

        fresh, generation = open_scope(url, cookie, instance, scope['connection_id'])
        stack.callback(fresh.socket.close)
        assert generation['connection_id'] != scope['connection_id']
        assert fresh.request(80, READ, {'id': bid, 'offset': 0})['error']['code'] == 'agent_not_found'
        newest = snapshot(fresh, 81, btarget, bdata)
        assert newest != bid
        parts(fresh, 82, newest, bdata)

        codex_target, codex_data, _ = report(bterm, home_b, cwd_b, cli, bpane, brun, bwork,
                                              'B', engine='codex')
        codex_id = snapshot(fresh, 90, codex_target, codex_data)
        assert codex_id != newest
        parts(fresh, 91, codex_id, codex_data, expect_note=False)

        assert not peer.errors and peer.executions >= 2
        ssh.stop_a(a)
        ssh.until(lambda: peer.done == peer.executions or peer.errors)
        assert not peer.errors
        ssh.stop_a(b)
        print('ok isolated OpenSSH: A/B Claude and B Codex snapshots, complete bytes and SHA-256, stale chunk and old ID rejected')


if __name__ == '__main__':
    main()
