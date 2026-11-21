"""Run the distribution CLI against the isolated real OpenSSH A and B."""
import hashlib
import json
from contextlib import contextmanager
from pathlib import Path
import subprocess
import sys
import threading
import uuid

from native_ws import WebSocket
from smoke_agent_conversation import open_scope
from smoke_agent_export import CHUNK, SESSION, emit_report, report
from smoke_agent_history import configure_project, observe_retired_scope
from smoke_agent_import import read_receipt, session_pair, stop_servers
from smoke_agent_install import history, read_history
import smoke_machine_ssh as ssh


MEMORIES = {
    'MEMORY.md': b'x' * CHUNK,
    'handoff-note.md': '確定した作業メモ\n'.encode(),
}

class UploadTrace:
    """Count real CLI messages forwarded by A after the selected B upgrade."""

    def __init__(self):
        self.lock = threading.Lock()
        self.channels = {}
        self.requests = []

    def observe(self, direction, kind, channel, payload):
        if direction != 'a':
            return
        with self.lock:
            if kind == 9 and json.loads(payload)['kind'] == 'ws':
                self.channels[channel] = [False, bytearray()]
            elif kind == 11 and channel in self.channels:
                self.read(channel, payload)

    def read(self, channel, data):
        state = self.channels[channel]
        buffer = state[1]
        buffer.extend(data)
        if not state[0]:
            end = buffer.find(b'\r\n\r\n')
            if end == -1:
                assert len(buffer) <= 16384
                return
            assert buffer[:4] == b'GET '
            del buffer[:end + 4]
            state[0] = True
        while len(buffer) >= 2:
            opcode = buffer[0] & 15
            masked = bool(buffer[1] & 128)
            size = buffer[1] & 127
            start = 2
            if size >= 126:
                start += 2 if size == 126 else 8
                if len(buffer) < start:
                    return
                size = int.from_bytes(buffer[2:start], 'big')
            content = start + (4 if masked else 0)
            assert size <= 1024 * 1024
            if len(buffer) < content + size:
                return
            if opcode == 1:
                raw = bytes(buffer[content:content + size])
                if masked:
                    key = buffer[start:content]
                    raw = bytes(byte ^ key[index % 4] for index, byte in enumerate(raw))
                frame = json.loads(raw)
                method = frame.get('method', '')
                if method.startswith('work_import_'):
                    self.requests.append((method, frame['params'].get('memory')))
            del buffer[:content + size]

    def observed(self):
        with self.lock:
            return list(self.requests)


@contextmanager
def traced(pair):
    trace = UploadTrace()
    assert pair.peer.frame_hook is None
    pair.peer.frame_hook = trace.observe
    try:
        yield trace
    finally:
        pair.peer.frame_hook = None


def prepare(pair, cli, engine, large=False):
    _, data, source = report(pair.aterm, pair.home_a, pair.project_a, cli,
                             pair.apane, pair.arun, pair.awork, 'HANDOFF', engine=engine)
    memories = {}
    if engine == 'claude':
        memories = MEMORIES
        for name, contents in memories.items():
            (source.parent / 'memory' / name).write_bytes(contents)
    if large:
        row = (json.dumps({'type': 'assistant', 'sessionId': SESSION, 'message': {
            'role': 'assistant', 'content': 'response ' + 'x' * CHUNK,
        }}) + '\n').encode()
        data += row * 65
        source.write_bytes(data + b'{"unfinished":')
    assert len(data) > CHUNK
    return data, source, source.read_bytes(), memories


def start(pair, cli):
    argv = [
        str(cli), 'work', 'handoff', '--url', pair.url,
        '--workspace', pair.awork, '--pane', pair.apane, '--run', pair.arun,
        '--machine', pair.scope['machine_id'], '--target-workspace', pair.bwork,
    ]
    env = {'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8',
           'SODA_SESSION': pair.cookie.split('=', 1)[1]}
    return subprocess.Popen(argv, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                            env=env, cwd=pair.project_a)


def output(process, code):
    stdout, stderr = collect(process)
    assert process.returncode == code, (process.returncode, stdout, stderr)
    assert not stderr and len(stdout.splitlines()) == 1, (stdout, stderr)
    result = json.loads(stdout)
    assert 'receipt_id' in result, result
    return result


def collect(process):
    try:
        return process.communicate(timeout=28)
    except subprocess.TimeoutExpired:
        process.kill()
        process.communicate(timeout=3)
        raise


def check_receipt(pair, value, engine):
    assert value['workspace_id'] == pair.bwork
    assert value['machine_id'] == pair.scope['machine_id']
    assert value['kind'] == engine and value['session_id'] == SESSION
    assert value['project_dir'] == str(pair.project_b)
    identifier = value['receipt_id']
    assert str(uuid.UUID(identifier)) == identifier
    directory = f'.soda/agent-memory/{pair.apane}/handoff-{identifier}'
    assert value['directory'] == directory
    return {'id': identifier, 'directory': directory}


def check_archive(pair, receipt, data, memories):
    archive = pair.project_b / receipt['directory']
    original = (archive / 'transcript.jsonl').read_bytes()
    assert original == data
    assert hashlib.sha256(original).digest() == hashlib.sha256(data).digest()
    assert {child.name for child in archive.iterdir()} == {
        'transcript.jsonl', 'SODASHITSU-HANDOFF.md', *memories,
    }
    for name, expected in memories.items():
        assert (archive / name).read_bytes() == expected
    note = (archive / 'SODASHITSU-HANDOFF.md').read_text()
    assert SESSION in note and str(pair.project_b) in note
    assert not (pair.project_a / '.soda/agent-memory').exists()


def ordinary(cli):
    with session_pair() as pair:
        for engine in ('claude', 'codex'):
            data, source, original, memories = prepare(pair, cli, engine, large=engine == 'claude')
            assert history(pair.home_a, engine) == [source]
            assert not history(pair.home_b, engine)
            with traced(pair) as trace:
                result = output(start(pair, cli), 0)
            requests = trace.observed()
            assert [method for method, _ in requests if method != 'work_import_chunk'] == [
                'work_import_start', 'work_import_finish', 'work_import_install',
            ]
            parts = [memory for method, memory in requests if method == 'work_import_chunk']
            assert parts == [None] * ((len(data) + CHUNK - 1) // CHUNK) + list(memories), requests
            if engine == 'claude':
                assert len(parts) > 64, 'the real transfer must cross a one-second part window'
            assert result['status'] == 'installed' and 'incomplete_tail' in result['warnings'], result
            receipt = check_receipt(pair, result, engine)
            check_archive(pair, receipt, data, memories)
            read_receipt(pair.url, pair.cookie, pair.scope, pair.bwork, receipt)
            native = read_history(pair, pair.remote, engine, 240, True)
            assert result['native_path'] == str(native)
            expected = [json.loads(line) for line in data.splitlines()]
            if engine == 'claude':
                expected[0]['cwd'] = str(pair.project_b)
                assert result['resume_argv'][:3] == ['claude', '--resume', SESSION]
            else:
                expected[0]['payload']['cwd'] = str(pair.project_b)
                assert result['resume_argv'][:5] == ['codex', 'resume', SESSION, '-C', str(pair.project_b)]
            native_bytes = native.read_bytes()
            assert [json.loads(line) for line in native_bytes.splitlines()] == expected
            assert str(pair.project_b / receipt['directory'] / 'SODASHITSU-HANDOFF.md') in result['resume_argv'][-1]
            another = output(start(pair, cli), 0)
            assert another['status'] == 'existing' and another['resume_argv'] is None
            assert another['native_path'] is None and another['receipt_id'] != receipt['id']
            duplicate = check_receipt(pair, another, engine)
            check_archive(pair, duplicate, data, memories)
            assert history(pair.home_b, engine) == [native] and native.read_bytes() == native_bytes
            assert source.read_bytes() == original and history(pair.home_a, engine) == [source]
        stop_servers(pair, None)
        print('ok handoff CLI: Claude and Codex bytes, ordered memories, cwd, fixed argv and existing history')


def unavailable(cli):
    with session_pair(b_environment={'CLAUDE_CODE_PROJECT_DIR_NAME': '../outside'}) as pair:
        engine = 'claude'
        data, source, original, memories = prepare(pair, cli, engine)
        result = output(start(pair, cli), 0)
        assert result['status'] == 'unavailable' and result['native_path'] is None
        assert result['resume_argv'] is None
        receipt = check_receipt(pair, result, engine)
        check_archive(pair, receipt, data, memories)
        assert not history(pair.home_b, engine)
        assert source.read_bytes() == original and history(pair.home_a, engine) == [source]
        stop_servers(pair, None)
        print('ok handoff CLI: archive-only result with the verified receipt and no native history')


def mutate_source(pair, cli, restart=False):
    if restart:
        status_path = f'/api/v1/panes/{pair.apane}/status'
        socket = WebSocket(pair.url, pair.cookie.split('=', 1)[1])
        try:
            code, _, reply = ssh.http(pair.url, 'POST', f'/api/v1/panes/{pair.apane}/stop',
                                      cookie=pair.cookie, extra_headers={
                                          'Soda-Connection-Id': socket.connection,
                                          'Soda-Run-Id': pair.arun,
                                      })
        finally:
            socket.socket.close()
        assert code == 200, (code, reply)
        code, _, reply = ssh.http(pair.url, 'POST', f'/api/v1/panes/{pair.apane}/start',
                                  cookie=pair.cookie)
        assert code == 200, (code, reply)
        code, _, pane = ssh.http(pair.url, 'GET', status_path, cookie=pair.cookie)
        assert code == 200 and pane['run_id'] and pane['run_id'] != pair.arun, (code, pane)
        return

    session = str(uuid.uuid4())
    emit_report(pair.aterm, pair.project_a, cli, pair.apane, pair.arun, 'claude', session)

    def registered():
        code, _, reply = ssh.http(pair.url, 'POST', '/api/v1/agents/reported', {
            'workspace_id': pair.awork, 'pane_id': pair.apane, 'run_id': pair.arun,
        }, pair.cookie)
        return code == 200 and (reply.get('agent') or {}).get('session_id') == session

    ssh.until(registered, 5)


def archives(pair):
    return list((pair.project_b / '.soda/agent-memory' / pair.apane).glob('handoff-*'))


def changed_before_export_reply(cli, backend):
    with session_pair(a_backend=backend) as pair:
        prepare(pair, cli, 'claude')
        control = pair.a_control
        (control / 'arm').touch()
        ssh.until(lambda: (control / 'armed').exists(), 5)
        with traced(pair) as trace:
            child = start(pair, cli)
            try:
                ssh.until(lambda: (control / 'validated').exists(), 5)
                mutate_source(pair, cli)
            finally:
                (control / 'release').touch()
            stdout, stderr = collect(child)
        assert child.returncode == 1 and not stdout, (child.returncode, stdout, stderr)
        assert json.loads(stderr)['error']['message'] == 'export_start: agent_changed', stderr
        assert trace.observed() == []
        assert not archives(pair) and not history(pair.home_b, 'claude')
        stop_servers(pair, None)
        print('ok handoff CLI: A report changed before the export reply; B received no upload')


def interrupted(cli, backend, case):
    opened_archive = case in ('archive-reply', 'install-reply', 'project-instance-change')
    placed = case == 'install-reply'
    cut = case in ('disconnect-before', 'connection-change')
    with session_pair(backend, 'handoff') as pair:
        data, source, original, memories = prepare(pair, cli, 'claude')
        (pair.root / 'handoff-case').write_text(case)
        (pair.root / 'arm').touch()
        ssh.until(lambda: (pair.root / 'armed').exists(), 5)
        with traced(pair) as trace:
            child = start(pair, cli)
            try:
                ssh.until(lambda: (pair.root / 'validated').exists(), 6)
                assert len(archives(pair)) == int(opened_archive)
                assert len(history(pair.home_b, 'claude')) == int(placed)
                if cut:
                    pair.peer.transports[-1].close()
                    if case != 'connection-change':
                        ssh.until(lambda: (pair.root / 'physical-ended').exists(), 6)
                elif case == 'project-change':
                    replacement = pair.root / 'new-project'
                    replacement.mkdir(mode=0o700)
                    configure_project(pair.burl, pair.btoken, pair.bwork, replacement)
                elif case == 'project-instance-change':
                    original_project = pair.project_b.rename(pair.root / 'old-project')
                    pair.project_b.mkdir(mode=0o700)
                    assert not pair.project_b.samefile(original_project)
                    (original_project / '.soda').rename(pair.project_b / '.soda')
                elif case in ('source-change', 'source-run'):
                    mutate_source(pair, cli, restart=case == 'source-run')
            finally:
                (pair.root / 'release').touch()
            result = output(child, 1)
        ssh.until(lambda: (pair.root / 'settled').exists(), 6)
        receipt = check_receipt(pair, result, 'claude')
        methods = [method for method, _ in trace.observed()]
        assert methods.count('work_import_start') == 1, methods
        if case in ('source-change', 'source-run'):
            assert methods.count('work_import_chunk') == 1, methods
        assert methods.count('work_import_finish') == int(
            opened_archive or case in ('disconnect-before', 'project-change')
        ), methods
        assert methods.count('work_import_install') == int(placed or case == 'project-instance-change'), methods
        if placed:
            expected = ('import_install', 'confirmed', 'unknown')
        elif case == 'project-instance-change':
            expected = ('import_install', 'confirmed', 'rejected')
        elif case in ('disconnect-before', 'archive-reply'):
            expected = ('import_finish', 'unknown', 'not_requested')
        elif case == 'project-change':
            expected = ('import_finish', 'rejected', 'not_requested')
        elif case == 'connection-change':
            expected = ('import_chunk', 'not_requested', 'not_requested')
        else:
            expected = ('export_read', 'not_requested', 'not_requested')
        observed = tuple(result[key] for key in ('stage', 'archive_status', 'install_status'))
        assert observed == expected, result
        if case in ('source-change', 'source-run', 'project-instance-change'):
            assert result['error'] == {'code': 'agent_changed'}, result
        assert result['status'] == 'failed'
        assert len(archives(pair)) == int(opened_archive)
        assert source.read_bytes() == original and history(pair.home_a, 'claude') == [source]
        if cut:
            renewed, _ = open_scope(pair.url, pair.cookie, pair.instance, pair.scope['connection_id'])
            try:
                observe_retired_scope(pair.url, pair.cookie, pair.scope)
                read_history(pair, renewed, 'claude', 250, False)
            finally:
                renewed.socket.close()
        elif opened_archive:
            assert pair.peer.executions == 1
            assert pair.peer.transports[0].is_active()
            checked, scope = open_scope(pair.url, pair.cookie, pair.instance)
            try:
                assert scope['connection_id'] == pair.scope['connection_id']
                read_history(pair, checked, 'claude', 250, placed)
                check_archive(pair, receipt, data, memories)
                read_receipt(pair.url, pair.cookie, scope, pair.bwork, receipt)
            finally:
                checked.socket.close()
        else:
            assert not (pair.project_b / receipt['directory']).exists()
            assert not history(pair.home_b, 'claude')
        stop_servers(pair, backend)
        print(f'ok handoff CLI: {case}; archive={int(opened_archive)}, history={int(placed)}, no replay')


if __name__ == '__main__':
    ssh.binary = str(Path(sys.argv[1]).resolve(strict=True))
    cli = Path(sys.argv[2]).resolve(strict=True)
    ordinary(cli)
    unavailable(cli)
    if len(sys.argv) == 4:
        backend = str(Path(sys.argv[3]).resolve(strict=True))
        changed_before_export_reply(cli, backend)
        for selected in ('disconnect-before', 'archive-reply', 'install-reply',
                         'project-change', 'project-instance-change', 'source-change',
                         'source-run', 'connection-change'):
            interrupted(cli, backend, selected)
