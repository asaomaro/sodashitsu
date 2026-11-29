#!/usr/bin/python3
"""Real normal TUI, OpenSSH bridge, same-path private namespaces and Git."""
from contextlib import ExitStack, contextmanager
import hashlib
import fcntl
import json
import os
from pathlib import Path
import select
import shlex
import signal
import struct
import subprocess
import sys
import tempfile
import threading
import time
import uuid

import machine_web_fixture as git_fixture
import smoke_machine_ssh as ssh
from smoke_terminal_default_launch import outer
from smoke_terminal_input import start_probe
from native_ws import WebSocket, buffered_text_frames
from smoke_terminal_viewer import OPEN, resize, screen
import terminal_remote_git_namespace as ns

ROOT = Path(__file__).resolve().parents[1]
CLEAR = b'\x1b[2J'


class Relay:
    """Split complete mux frames; gate only one channel while others flow.

    Input and output have independent partial-frame buffers. Closing the held
    channel drops its queued response, so release cannot resurrect a cancelled
    request. Queue order is unchanged on release. No payload is persisted.
    """
    def __init__(self, *, omit_git=False):
        self.lock = threading.Lock()
        self.buffers = {'a': bytearray(), 'b': bytearray()}
        self.requests = {}
        self.websockets = {}
        self.ws_responses = {}
        self.ws_response_headers = set()
        self.commits = set()
        self.eligible = set()
        self.mode = None
        self.target = None
        self.queued = []
        self.released = False
        self.closed = False
        self.held = threading.Event()
        self.cancelled = threading.Event()
        self.retired = set()
        self.acks = []
        self.bytes_seen = bytearray()
        self.output_sequence = 1
        self.input_sequence = {'a': 1, 'b': 1}
        self.omit_git = omit_git
        self.capability_rewritten = False
        self.git_channels = set()
        self.pane_status_channels = set()

    def arm(self, mode):
        with self.lock:
            assert self.mode is None and mode in ('git', 'welcome')
            self.mode, self.target, self.released, self.closed = mode, None, False, False
            self.queued, self.bytes_seen = [], bytearray()
            self.eligible.clear()
            self.held.clear()
            self.cancelled.clear()

    def release(self):
        with self.lock:
            self.released = True

    def frames(self, direction, data):
        buf = self.buffers[direction]
        buf.extend(data)
        assert len(buf) <= 4 * 1024 * 1024
        result = []
        while len(buf) >= 36:
            assert buf[:4] == b'SDB1' and buf[5:8] == bytes(3)
            length = struct.unpack('>I', buf[8:12])[0]
            assert length <= 16384
            if len(buf) < 36 + length:
                break
            raw = bytes(buf[:36 + length])
            del buf[:36 + length]
            sequence = struct.unpack('>Q', raw[28:36])[0]
            assert sequence == self.input_sequence[direction], 'invalid source mux sequence'
            self.input_sequence[direction] += 1
            result.append((raw[4], raw[12:28], raw[36:], raw))
        return result

    def observe_input(self, data):
        with self.lock:
            for kind, channel, payload, _ in self.frames('a', data):
                if kind == 9 and self.mode:
                    self.eligible.add(channel)
                elif kind == 11:
                    request = self.requests.setdefault(channel, bytearray())
                    if channel in self.websockets:
                        ws = self.websockets[channel]
                        ws.extend(payload)
                        for packet in buffered_text_frames(ws):
                            if packet.get('method') == 'pane_ack':
                                params = packet.get('params', {})
                                stamp = (channel, params.get('pane_id'), params.get('run_id'), params.get('sequence'))
                                if stamp in self.commits:
                                    self.acks.append(params)
                    elif b'\r\n\r\n' not in request:
                        request.extend(payload)
                        assert len(request) <= 16384
                    if b'/api/v1/files/git-' in request:
                        self.git_channels.add(channel)
                    if request.startswith(b'GET /api/v1/panes/') and b'/status ' in request:
                        self.pane_status_channels.add(channel)
                    if self.mode and self.target is None and channel in self.eligible:
                        is_git = self.mode == 'git' and b'/api/v1/files/git-' in request
                        is_ws = self.mode == 'welcome' and b'GET /api/v1/ws' in request
                        if is_git or is_ws:
                            self.target = channel
                    if channel not in self.websockets and request.startswith(b'GET /api/v1/ws') and b'\r\n\r\n' in request:
                        end = request.index(b'\r\n\r\n') + 4
                        ws = self.websockets[channel] = bytearray(request[end:])
                        for packet in buffered_text_frames(ws):
                            if packet.get('method') == 'pane_ack':
                                params = packet.get('params', {})
                                stamp = (channel, params.get('pane_id'), params.get('run_id'), params.get('sequence'))
                                if stamp in self.commits:
                                    self.acks.append(params)
                elif kind in (14, 15):
                    if channel == self.target and not self.released:
                        self.queued.clear()
                        self.closed = True
                        self.retired.add(channel)
                        self.cancelled.set()
                    self.requests.pop(channel, None)
                    self.websockets.pop(channel, None)
                    self.ws_responses.pop(channel, None)
                    self.ws_response_headers.discard(channel)

    def feed(self, data):
        with self.lock:
            out = []
            if self.released:
                if not self.closed:
                    out.extend(self.queued)
                self.queued = []
                self.mode, self.target = None, None
            for kind, channel, payload, raw in self.frames('b', data):
                if kind == 11 and channel in self.websockets:
                    buf = self.ws_responses.setdefault(channel, bytearray())
                    buf.extend(payload)
                    if channel not in self.ws_response_headers:
                        end = buf.find(b'\r\n\r\n')
                        if end >= 0:
                            assert bytes(buf).startswith(b'HTTP/1.1 101')
                            del buf[:end + 4]
                            self.ws_response_headers.add(channel)
                    if channel in self.ws_response_headers:
                        for packet in buffered_text_frames(buf):
                            if packet.get('event') == 'terminal_commit':
                                self.commits.add((channel, packet.get('pane_id'), packet.get('run_id'), packet.get('sequence')))
                if self.omit_git and kind == 3:
                    hello = json.loads(payload)
                    caps = hello['capabilities']
                    assert caps.count('git-read-v1') == 1 and caps[:2] == ['workspace-v1', 'terminal-v1']
                    hello['capabilities'] = [cap for cap in caps if cap != 'git-read-v1']
                    encoded = json.dumps(hello, separators=(',', ':')).encode()
                    raw = raw[:8] + struct.pack('>I', len(encoded)) + raw[12:36] + encoded
                    self.capability_rewritten = True
                if channel in self.retired:
                    if kind == 15:
                        self.retired.remove(channel)
                        out.append(raw)
                    elif kind not in (11, 13):
                        out.append(raw)
                    continue
                if self.mode and channel == self.target and not self.released and not self.closed and kind in (11, 13, 14, 15):
                    self.queued.append(raw)
                    self.bytes_seen.extend(payload)
                    assert sum(map(len, self.queued)) <= 4 * 1024 * 1024
                    if self.mode == 'git' and kind == 11:
                        self.held.set()
                    if self.mode == 'welcome' and b'"welcome"' in self.bytes_seen:
                        self.held.set()
                else:
                    out.append(raw)
            return [self.resequence(raw) for raw in out]

    def resequence(self, raw):
        # SDB1 uses one sequence for the whole direction, not one per
        # channel. Assign it only when a packet actually leaves this private
        # relay, including deferred packets and excluding cancelled packets.
        packet = raw[:28] + struct.pack('>Q', self.output_sequence) + raw[36:]
        self.output_sequence += 1
        return packet

    def poll(self):
        with self.lock:
            if not self.released:
                return []
            out = [] if self.closed else self.queued
            self.queued = []
            self.mode, self.target = None, None
            return [self.resequence(raw) for raw in out]


class RelayManager:
    """Each physical SSH link owns an independent SDB1 sequence space."""
    def __init__(self, *, omit_git=False):
        self.omit_git = omit_git
        self.current = None
        self.connections = []

    def new_connection(self):
        relay = Relay(omit_git=self.omit_git)
        self.connections.append(relay)
        self.current = relay
        return relay

    def __getattr__(self, name):
        if self.current is None:
            raise AttributeError(name)
        return getattr(self.current, name)


class Frames:
    def __init__(self, tty, pid_file, soda, columns, rows, evidence):
        self.tty, self.pid_file, self.soda = tty, pid_file, soda
        self.columns, self.rows, self.evidence = columns, rows, evidence
        self.start = None
        self.pid = None
        self.identity = None
        self.offsets = []

    def bind(self):
        self.pid = int(self.pid_file.read_text())
        self.identity = ns.identity(self.pid)[1]
        pty_number = struct.unpack('I', fcntl.ioctl(self.tty.fd, 0x80045430, bytes(4)))[0]
        self.slave = f'/dev/pts/{pty_number}'
        self.check_identity()

    def check_identity(self):
        assert ns.identity(self.pid)[1] == self.identity
        assert os.path.samefile(f'/proc/{self.pid}/exe', self.soda)
        assert os.path.samefile(f'/proc/{self.pid}/fd/0', self.slave)
        assert os.path.samefile(f'/proc/{self.pid}/fd/1', self.slave)

    def repaint(self):
        self.check_identity()
        os.kill(self.pid, signal.SIGWINCH)

    def complete(self, label, predicate, *, forbidden=(), after=0, timeout=20):
        deadline = time.monotonic() + timeout
        signalled = False
        checked = set()
        while time.monotonic() < deadline:
            data = bytes(self.tty.data)
            starts = []
            pos = 0
            while (pos := data.find(CLEAR, pos)) >= 0:
                starts.append(pos)
                pos += len(CLEAR)
            for a, b in zip(starts, starts[1:]):
                if a < after or a in checked:
                    continue
                checked.add(a)
                frame = data[a:b]
                result = screen(frame, (self.columns, self.rows))
                text = '\n'.join(result['lines'])
                if predicate(text):
                    self.offsets.append({'label': label, 'start': a, 'end': b,
                                         'columns': self.columns, 'rows': self.rows})
                    (self.evidence / (label + '.frame')).write_bytes(frame)
                    (self.evidence / (label + '.json')).write_text(json.dumps(result, indent=2))
                    for bad in forbidden:
                        assert bad not in text, f'{label}: forbidden marker {bad} in current frame'
                    return text
            # Only redraw once a relevant marker has arrived in the unfinished
            # frame. A timeout or EOF is never accepted as frame completion.
            if starts and not signalled:
                partial = data[starts[-1]:]
                try:
                    partial_text = '\n'.join(screen(partial, (self.columns, self.rows))['lines'])
                except (ValueError, subprocess.SubprocessError):
                    partial_text = ''
                if starts[-1] >= after and predicate(partial_text):
                    self.repaint()
                    signalled = True
            delay = min(.25, max(.01, deadline - time.monotonic()))
            if select.select([self.tty.fd], [], [], delay)[0]:
                self.tty.receive(delay, label.encode())
        raise AssertionError(label + ': no completed frame before deadline')


def object_snapshot(repo):
    root = repo / '.git' / 'objects'
    return {str(p.relative_to(root)): (p.stat().st_mode, hashlib.sha256(p.read_bytes()).hexdigest())
            for p in sorted(root.rglob('*')) if p.is_file()}


def snapshot(repo, home):
    return git_fixture.git_snapshot(repo, home), object_snapshot(repo)


def set_project(url, cookie, workspace, project):
    """Existing apps operation, preserving JSON null for an unset project."""
    live = WebSocket(url, cookie.split('=', 1)[1])
    try:
        headers = {'Soda-Connection-Id': live.connection}
        status, _, catalog = ssh.http(url, 'POST', '/api/v1/apps/catalog',
                                      {'workspace_id': workspace}, cookie, headers)
        assert status == 200
        operation = str(uuid.uuid4())
        status, _, _ = ssh.http(url, 'POST', '/api/v1/apps/change', {
            'operation_id': operation, 'expected_revision': catalog['source_revision'],
            'change': {'kind': 'set_project', 'workspace_id': workspace,
                       'project_dir': None if project is None else str(project)},
        }, cookie, headers)
        assert status == 202
        def applied():
            status, _, receipt = ssh.http(url, 'POST', '/api/v1/apps/operation',
                                         {'operation_id': operation}, cookie, headers)
            assert status == 200 and receipt['status'] not in ('rejected', 'uncertain')
            return receipt['status'] == 'succeeded'
        ssh.until(applied)
    finally:
        live.socket.close()


def wrapper(root, name, log, label):
    path = root / name
    command = ['/usr/bin/python3', str(ROOT / 'scripts/terminal_remote_git_pty.py'), str(log), label]
    path.write_text('#!/bin/sh\nexec ' + ' '.join(shlex.quote(arg) for arg in command) + '\n')
    path.chmod(0o700)
    return path


def child_git(pid):
    for task in Path(f'/proc/{pid}/task').iterdir():
        try:
            children = (task / 'children').read_text().split()
        except FileNotFoundError:
            continue
        for item in children:
            child = int(item)
            try:
                if os.path.samefile(f'/proc/{child}/exe', '/usr/bin/git'):
                    return child, ns.identity(child)[1]
            except FileNotFoundError:
                pass
    return None


@contextmanager
def blocked_git(repo):
    config = repo / '.git/config'
    original = config.read_bytes()
    config.unlink()
    os.mkfifo(config, 0o600)
    try:
        yield
    finally:
        config.unlink()
        config.write_bytes(original)


def main(soda, case):
    if case not in ('all', 'owner', 'invalid', 'capability'):
        raise ValueError('case must be all, owner, invalid, or capability')
    evidence_root = Path(os.environ['SODA_TEST_TUI_REMOTE_GIT_LOGDIR'])
    assert evidence_root.is_absolute() and evidence_root.is_dir()
    evidence = evidence_root / ('remote-git-' + os.urandom(12).hex())
    evidence.mkdir(mode=0o700)
    print('remote Git evidence:', evidence, flush=True)
    metadata = {'case': case, 'soda_sha256': hashlib.sha256(soda.read_bytes()).hexdigest(),
                'observer_sha256': hashlib.sha256((ROOT / 'web/scripts/observe-tui.mjs').read_bytes()).hexdigest(),
                'lock_sha256': hashlib.sha256((ROOT / 'web/pnpm-lock.yaml').read_bytes()).hexdigest(),
                'limitations': 'private lease revocation is covered by separate scope fixtures'}
    tty = None
    frames = None
    relay = RelayManager(omit_git=case == 'capability')
    ssh.binary = str(soda)
    try:
        with tempfile.TemporaryDirectory(prefix='soda-remote-git-') as temporary, ExitStack() as stack:
            root = Path(temporary)
            root.chmod(0o700)
            a_repo, b_repo, visible, other = (root / n for n in ('repo-A', 'repo-B', 'same-path', 'other'))
            for path in (a_repo, b_repo, visible, other):
                path.mkdir()
            git_info = git_fixture.prepare_git(a_repo, b_repo, root, other)
            git_fixture.git(b_repo, root, 'tag', 'B_MERGE_REF', git_info['mergeId'])
            # An unrelated B commit must not appear in a partial project's history.
            (b_repo / 'outside-only.txt').write_text('B_OUTSIDE_ONLY\n')
            git_fixture.git(b_repo, root, 'add', 'outside-only.txt')
            git_fixture.git(b_repo, root, 'commit', '-qm', 'OUTSIDE_ONLY_B', '--', 'outside-only.txt')
            staged = 'B_STAGED\n' + ''.join(f'B_DIFF_LINE_{i:03d}\n' for i in range(80))
            (b_repo / 'folder/second.txt').write_text(staged)
            git_fixture.git(b_repo, root, 'add', 'folder/second.txt')
            (b_repo / 'folder/second.txt').write_text(staged + 'B_UNSTAGED\n')
            (b_repo / 'folder/untracked.txt').write_text('B_UNTRACKED_TEXT\n')
            nonrepo, unborn, clean, large = (root / n for n in ('nonrepo', 'unborn', 'clean', 'large'))
            for directory in (nonrepo, unborn, clean, large):
                directory.mkdir()
            for directory in (unborn, clean, large):
                git_fixture.git(directory, root, 'init', '-q', '-b', 'main')
            for directory in (clean, large):
                (directory / 'tracked.txt').write_text('CLEAN_BASE\n')
                git_fixture.git(directory, root, 'add', 'tracked.txt')
                git_fixture.git(directory, root, 'commit', '-qm', 'CLEAN_COMMIT')
            (large / 'oversize.txt').write_bytes(b'x' * (512 * 1024 + 1))
            before = (snapshot(a_repo, root), snapshot(b_repo, root))
            auxiliary_before = (object_snapshot(unborn), snapshot(clean, root), snapshot(large, root))
            a_log, b_log = root / 'A-received', root / 'B-received'
            a_program = wrapper(root, 'pty-A', a_log, 'LOCAL_A')
            b_program = wrapper(root, 'pty-B', b_log, 'REMOTE_B')
            env = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8'}
            astate, bstate = root / 'state-A', root / 'state-B'
            bstate.mkdir(mode=0o700)
            bproc, binfo, burl, btoken = stack.enter_context(ns.server(soda, b_repo, visible, bstate, root, env, 'B'))
            bcookie = ssh.http(burl, 'POST', '/api/v1/login', {'token': btoken})[1]['set-cookie'].split(';')[0]
            code, _, created = ssh.http(burl, 'POST', '/api/v1/workspaces',
                {'cwd': str(root), 'shell': str(b_program)}, cookie=bcookie)
            assert code == 201
            pane, workspace = created['pane_id'], created['workspace_id']
            git_fixture.set_project(burl, bcookie, workspace, visible / 'folder')
            code, _, current = ssh.http(burl, 'GET', f'/api/v1/panes/{pane}/status', cookie=bcookie)
            assert code == 200 and current['status'] == 'running'
            brun = current['run_id']
            ssh.until(lambda: b_log.exists(), 10)
            instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
            peer = ssh.Peer(root, bstate, instance,
                            bridge_argv=lambda: ns.bridge_argv(soda, binfo), frame_relay=relay)
            stack.callback(peer.close)
            catalog = json.loads(ssh.catalog(astate, bstate))
            document = json.loads((bstate / 'session.json').read_text())
            local = next(w for w in document['snapshot']['workspaces'] if w['id'] == workspace)
            local['project_dir'] = str(visible / 'folder')
            local_pane = next(p for t in local['tabs'] for p in t['panes'] if p['id'] == pane)
            local_pane['content']['shell'] = str(a_program)
            (astate / 'session.json').write_text(json.dumps(document))
            os.chmod(astate / 'session.json', 0o600)
            aenv = ssh.ssh_environment(root, env, peer)
            aproc, ainfo, aurl, atoken = stack.enter_context(ns.server(soda, a_repo, visible, astate, root, aenv, 'A'))
            for info, expected in ((ainfo, b'A_ONLY'), (binfo, b'B_STAGED')):
                ns.verify(info['pid'], info['starttime'], soda, info['namespace'])
                command = ['/usr/bin/nsenter', '--target', str(info['pid']), '--user', '--mount',
                           '--preserve-credentials', '/usr/bin/python3', '-c',
                           'import pathlib,sys;sys.stdout.buffer.write(pathlib.Path(sys.argv[1]).read_bytes())',
                           str(visible / 'folder/second.txt')]
                observed = subprocess.run(command, capture_output=True, check=True, timeout=5).stdout
                assert expected in observed, 'same visible path resolved to wrong repository'
            acookie = ssh.http(aurl, 'POST', '/api/v1/login', {'token': atoken})[1]['set-cookie'].split(';')[0]
            code, _, acurrent = ssh.http(aurl, 'GET', f'/api/v1/panes/{pane}/status', cookie=acookie)
            if code == 200 and acurrent.get('status') != 'running':
                assert ssh.http(aurl, 'POST', f'/api/v1/panes/{pane}/start', cookie=acookie)[0] == 200
                code, _, acurrent = ssh.http(aurl, 'GET', f'/api/v1/panes/{pane}/status', cookie=acookie)
            assert code == 200 and acurrent['run_id'] != brun
            ssh.until(lambda: a_log.exists() and any(t.roundtrip for t in peer.traces) or peer.errors, 24)
            assert not peer.errors
            ns.verify(binfo['pid'], binfo['starttime'], soda, binfo['namespace'])
            def bridge_ready():
                if not peer.processes:
                    return False
                pid = peer.processes[-1].pid
                try:
                    return (os.path.samefile(f'/proc/{pid}/exe', soda) and
                            all(os.readlink(f'/proc/{pid}/ns/{kind}') == value
                                for kind, value in binfo['namespace'].items()))
                except FileNotFoundError:
                    return False
            ssh.until(bridge_ready, 10)
            metadata.update({'pane': pane, 'workspace': workspace, 'local_run': acurrent['run_id'],
                             'remote_run': brun, 'A_server': ainfo, 'B_server': binfo,
                             'A_wrapper_pid': aproc.pid, 'B_wrapper_pid': bproc.pid,
                             'bridge_pid': peer.processes[-1].pid, 'project': str(visible / 'folder'),
                             'machine': catalog['machines'][0]['id'], 'git': git_info})
            tty_env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'TMPDIR': str(root),
                       'LANG': 'C.UTF-8', 'TERM': 'xterm-256color'}
            tty, _ = stack.enter_context(outer(str(soda), ['--state-dir', str(astate)],
                                             root / 'tui.pid', root, tty_env))
            os.write(tty.fd, b'\n')
            at = start_probe(tty)
            tty.until(OPEN, at)
            tty.until(b'LOCAL_A_PTY_READY', at, timeout=20)
            resize(tty.fd, 132, 40)
            frames = Frames(tty, root / 'tui.pid', soda, 132, 40, evidence)
            ssh.until(lambda: (root / 'tui.pid').exists(), 10)
            frames.bind()
            def key(data, marker):
                at = len(tty.data)
                os.write(tty.fd, data)
                tty.until(marker, at, timeout=20)
            key(b'\x02m', b'Machine / arrows select')
            key(b'\x1b[B', b'> private native B')
            key(b'\r', b'Workspace / arrows select')
            key(b'\r', b'Tab / arrows select')
            key(b'\r', b'Pane / arrows select')
            key(b'\r', b'REMOTE_B_PTY_READY')
            a_before, b_before = a_log.read_bytes(), b_log.read_bytes()
            if case == 'capability':
                assert relay.capability_rewritten, 'private Hello capability was not rewritten'
                calls_before = len(relay.git_channels)
                status_before = len(relay.pane_status_channels)
                at = len(tty.data)
                os.write(tty.fd, b'\x02G')
                frames.complete('capability-unavailable', lambda s: 'Git unavailable on this machine' in s, after=at)
                assert len(relay.git_channels) == calls_before, 'capability-absent scope sent Git POST'
                assert len(relay.pane_status_channels) == status_before, 'capability-absent scope sent Git status GET'
                os.write(tty.fd, b'CAP_FRESH')
                ssh.until(lambda: b'CAP_FRESH' in b_log.read_bytes()[len(b_before):], 10)
                assert b_log.read_bytes()[len(b_before):] == b'CAP_FRESH' and a_log.read_bytes() == a_before
                metadata['capability'] = {'hello_rewritten': True, 'remote_git_post_count': 0, 'remote_status_get_count': 0,
                                          'local_post_observation': 'covered by private Unix listener unit fixture'}
                assert snapshot(a_repo, root) == before[0] and snapshot(b_repo, root) == before[1]
                metadata['frames'] = frames.offsets
                metadata['result'] = 'ok'
                return
            at = len(tty.data)
            os.write(tty.fd, b'\x02G')
            result = frames.complete('history-owner', lambda s: 'SIDE_B' in s or 'ROOT_A' in s, after=at)
            assert 'ROOT_A' not in result, 'owner mismatch: local A Git appeared in B frame'
            assert 'SIDE_B' in result and 'OUTSIDE_ONLY_B' not in result
            if case == 'all':
                assert 'MERGE_B' in result and 'B_MERGE_REF' in result and git_info['mergeId'] in result
                # Scroll the history horizontally to expose both full parents.
                for index in range(7):
                    at = len(tty.data)
                    os.write(tty.fd, b'\x1b[C')
                    result = frames.complete('history-pan-' + str(index), lambda s: 'Git' in s, after=at)
                assert all(parent in result for parent in git_info['mergeParents']), 'merge parents absent from displayed history'
                for index in range(7):
                    at = len(tty.data)
                    os.write(tty.fd, b'\x1b[D')
                    frames.complete('history-unpan-' + str(index), lambda s: 'Git' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'\r')
                frames.complete('commit-diff', lambda s: '+SIDE_B' in s, after=at,
                                forbidden=('A_ONLY', 'B_OUTSIDE_ONLY'))
                at = len(tty.data)
                os.write(tty.fd, b'\x1b')
                frames.complete('history-return', lambda s: 'SIDE_B' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'c')
                frames.complete('changes', lambda s: 'second.txt' in s, after=at,
                                forbidden=('outside.txt',))
                at = len(tty.data)
                os.write(tty.fd, b'\r')
                frames.complete('unstaged-diff', lambda s: 'B_UNSTAGED' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b's')
                frames.complete('staged-mode', lambda s: 's staged' in s and 'second.txt' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'\r')
                frames.complete('staged-diff', lambda s: 'B_STAGED' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'\x1b[6~')
                frames.complete('diff-page-down', lambda s: 'B_DIFF_LINE_003' in s and 'B_STAGED' not in s, after=at)
                os.write(tty.fd, b'X\x1b[200~VIEW_PASTE_NEVER\x1b[201~\x1b[<65;20;10M')
                assert a_log.read_bytes() == a_before and b_log.read_bytes() == b_before
                at = len(tty.data)
                os.write(tty.fd, b'\x1b')
                frames.complete('changes-return', lambda s: 'second.txt' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'\x1b[B')
                frames.complete('untracked-selected', lambda s: '> ?? untracked.txt' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b's')  # Untracked content belongs to unstaged mode.
                frames.complete('unstaged-mode', lambda s: 's unstaged' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'\r')
                frames.complete('untracked-content', lambda s: 'B_UNTRACKED_TEXT' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'\x1b')
                frames.complete('untracked-return', lambda s: 'untracked.txt' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'a')
                frames.complete('whole-diff', lambda s: 'B_UNSTAGED' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'\x1b')
                frames.complete('whole-diff-return', lambda s: 'second.txt' in s, after=at)
                relay.arm('welcome')
                ack_start = len(relay.acks)
                os.write(tty.fd, b'\x1b')
                assert relay.held.wait(15), 'return WS welcome not held'
                held_input = b'RETURN_OLD\x1b[200~RETURN_PASTE\x1b[201~\x1b[6~\x1b[<65;20;10M'
                assert os.write(tty.fd, held_input) == len(held_input)
                assert a_log.read_bytes() == a_before and b_log.read_bytes() == b_before
                relay.release()
                frames.complete('return-current', lambda s: 'REMOTE_B_PTY_READY' in s and pane[:8] in s,
                                after=at, timeout=20)
                ssh.until(lambda: any(x.get('pane_id') == pane and x.get('run_id') == brun
                                      for x in relay.acks[ack_start:]), 15)
                metadata['return_projection_acks'] = [x for x in relay.acks[ack_start:]
                    if x.get('pane_id') == pane and x.get('run_id') == brun]
                os.write(tty.fd, b'RETURN_FRESH')
                ssh.until(lambda: b'RETURN_FRESH' in b_log.read_bytes()[len(b_before):], 10)
                assert b_log.read_bytes()[len(b_before):] == b'RETURN_FRESH'
                assert a_log.read_bytes() == a_before
                code, _, run = ssh.http(burl, 'GET', f'/api/v1/panes/{pane}/status', cookie=bcookie)
                assert code == 200 and run['run_id'] == brun
                metadata['input_isolation'] = {'local_delta_hex': a_log.read_bytes()[len(a_before):].hex(),
                    'remote_delta_hex': b_log.read_bytes()[len(b_before):].hex(), 'run': brun}
            if case == 'all':
                at = len(tty.data)
                os.write(tty.fd, b'\x02G')
                frames.complete('history-before-cancel', lambda s: 'SIDE_B' in s, after=at)
                with blocked_git(b_repo):
                    at = len(tty.data)
                    os.write(tty.fd, b'\r')
                    frames.complete('git-loading', lambda s: 'Loading' in s, after=at)
                    child = [None]
                    def found_git():
                        child[0] = child_git(binfo['pid'])
                        return child[0] is not None
                    ssh.until(found_git, 5)
                    at = len(tty.data)
                    os.write(tty.fd, b'\x1b')
                    frames.complete('cancel-return', lambda s: 'SIDE_B' in s, after=at)
                    def reaped():
                        try:
                            return ns.identity(child[0][0])[1] != child[0][1]
                        except FileNotFoundError:
                            return True
                    ssh.until(reaped, 7)
                    metadata['cancelled_git'] = {'pid': child[0][0], 'starttime': child[0][1]}
                at = len(tty.data)
                os.write(tty.fd, b'\r')
                frames.complete('after-cancel-diff', lambda s: '+SIDE_B' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'\x1b')
                frames.complete('after-cancel-history', lambda s: 'SIDE_B' in s, after=at)
                with blocked_git(b_repo):
                    at = len(tty.data)
                    timeout_started = time.monotonic()
                    os.write(tty.fd, b'\r')
                    frames.complete('timeout-loading', lambda s: 'Loading' in s, after=at)
                    child = [None]
                    def timeout_child():
                        child[0] = child_git(binfo['pid'])
                        return child[0] is not None
                    ssh.until(timeout_child, 5)
                    timeout_frame = frames.complete('git-timeout',
                        lambda s: 'file_timeout' in s or 'Git request: Unavailable' in s, after=at, timeout=18)
                    elapsed = time.monotonic() - timeout_started
                    assert elapsed >= 6, 'Git deadline indication arrived before the blocked deadline'
                    metadata['git_deadline'] = {'elapsed_seconds': elapsed,
                        'display': 'file_timeout' if 'file_timeout' in timeout_frame else 'Unavailable'}
                    def timeout_reaped():
                        try:
                            return ns.identity(child[0][0])[1] != child[0][1]
                        except FileNotFoundError:
                            return True
                    ssh.until(timeout_reaped, 7)
                at = len(tty.data)
                os.write(tty.fd, b'\x1b')
                frames.complete('timeout-history', lambda s: 'SIDE_B' in s, after=at)
            if case in ('all', 'invalid'):
                # N2: previously displayed content, with no request pending.
                at = len(tty.data)
                git_fixture.set_project(burl, bcookie, workspace, visible)
                frames.complete('project-invalidated', lambda s: 'Project or connection changed' in s,
                                forbidden=('SIDE_B', 'ROOT_B', 'MAIN_B', 'MERGE_B', 'B_MERGE_REF'), after=at)
            if case == 'all':
                # Return to the pane, restore the B partial project, then hold
                # only one actual Git response while the management WS runs.
                at = len(tty.data)
                os.write(tty.fd, b'\x1b')
                tty.until(b'REMOTE_B_PTY_READY', at, timeout=20)
                def open_project(project, label, expected):
                    set_project(burl, bcookie, workspace, project)
                    at = len(tty.data)
                    os.write(tty.fd, b'\x02G')
                    frames.complete(label, lambda s: expected in s, after=at)
                def close_project():
                    at = len(tty.data)
                    os.write(tty.fd, b'\x1b')
                    tty.until(b'REMOTE_B_PTY_READY', at, timeout=20)
                open_project(None, 'project-unset', 'No project folder configured')
                close_project()
                open_project(nonrepo, 'project-not-repository', 'Not a Git repository')
                close_project()
                open_project(unborn, 'project-empty-history', 'No commits')
                at = len(tty.data)
                os.write(tty.fd, b'c')
                frames.complete('project-empty-changes', lambda s: 'No changes' in s, after=at)
                close_project()
                open_project(clean, 'project-clean-history', 'CLEAN_COMMIT')
                at = len(tty.data)
                os.write(tty.fd, b'c')
                frames.complete('project-clean-changes', lambda s: 'No changes' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'a')
                frames.complete('project-empty-diff', lambda s: 'Empty diff' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'\x1b')
                frames.complete('project-clean-list', lambda s: 's unstaged' in s and 'Empty diff' not in s, after=at)
                close_project()
                open_project(large, 'project-limit-history', 'CLEAN_COMMIT')
                at = len(tty.data)
                os.write(tty.fd, b'c')
                frames.complete('project-limit-file', lambda s: '?? oversize.txt' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'\r')
                frames.complete('project-limit-rejected', lambda s: 'git_limit' in s or 'input_limit' in s, after=at)
                at = len(tty.data)
                os.write(tty.fd, b'\x1b')
                frames.complete('project-limit-list', lambda s: 'oversize.txt' in s, after=at)
                close_project()
                git_fixture.set_project(burl, bcookie, workspace, visible / 'folder')
                at = len(tty.data)
                os.write(tty.fd, b'\x02G')
                frames.complete('delayed-history', lambda s: 'SIDE_B' in s, after=at)
                relay.arm('git')
                at = len(tty.data)
                os.write(tty.fd, b'\r')
                assert relay.held.wait(15), 'actual Git response was not held'
                frames.complete('delayed-loading', lambda s: 'Loading' in s, after=at)
                at = len(tty.data)
                git_fixture.set_project(burl, bcookie, workspace, visible)
                frames.complete('delayed-invalidated', lambda s: 'Project or connection changed' in s,
                                forbidden=('SIDE_B', 'ROOT_B', 'MAIN_B', 'MERGE_B', 'B_MERGE_REF'), after=at)
                # A cancelled channel is never replayed into a replacement;
                # otherwise release the original held bytes in order.
                relay.release()
                at = len(tty.data)
                frames.repaint()
                frames.complete('delayed-after-release', lambda s: 'Project or connection changed' in s,
                                forbidden=('SIDE_B', 'ROOT_B', 'MAIN_B', 'MERGE_B', 'B_MERGE_REF'), after=at)
                metadata['delayed_git'] = {'cancelled': relay.cancelled.is_set()}
                at = len(tty.data)
                os.write(tty.fd, b'\x1b')
                tty.until(b'REMOTE_B_PTY_READY', at, timeout=20)
                git_fixture.set_project(burl, bcookie, workspace, visible / 'folder')
                at = len(tty.data)
                os.write(tty.fd, b'\x02G')
                frames.complete('run-change-history', lambda s: 'SIDE_B' in s, after=at)
                old_transport = len(peer.traces)
                at = len(tty.data)
                peer.transports[-1].close()
                ssh.until(lambda: len(peer.traces) > old_transport and peer.traces[-1].roundtrip, 24)
                disconnected = frames.complete('physical-reconnect',
                    lambda s: 'REMOTE_B_PTY_READY' in s or 'connection unavailable' in s or 'machine changed' in s,
                    forbidden=('SIDE_B', 'ROOT_B', 'MAIN_B', 'MERGE_B', 'B_MERGE_REF'), after=at, timeout=25)
                if 'REMOTE_B_PTY_READY' not in disconnected:
                    key(b'\x02m', b'Machine / arrows select')
                    key(b'\x1b[B', b'> private native B')
                    key(b'\r', b'Workspace / arrows select')
                    key(b'\r', b'Tab / arrows select')
                    key(b'\r', b'Pane / arrows select')
                    key(b'\r', b'REMOTE_B_PTY_READY')
                at = len(tty.data)
                os.write(tty.fd, b'\x02G')
                frames.complete('reconnected-history', lambda s: 'SIDE_B' in s, after=at)
                supervisor = WebSocket(burl, bcookie.split('=', 1)[1])
                stack.callback(supervisor.socket.close)
                supervisor.subscribe(pane, brun)
                while supervisor.view is None:
                    supervisor.event()
                status, _, _ = ssh.http(burl, 'POST', f'/api/v1/panes/{pane}/stop', cookie=bcookie,
                    extra_headers={'Soda-Connection-Id': supervisor.connection, 'Soda-Run-Id': brun})
                assert status == 200
                assert ssh.http(burl, 'POST', f'/api/v1/panes/{pane}/start', cookie=bcookie)[0] == 200
                status, _, replacement = ssh.http(burl, 'GET', f'/api/v1/panes/{pane}/status', cookie=bcookie)
                assert status == 200 and replacement['run_id'] != brun
                at = len(tty.data)
                os.write(tty.fd, b'r')
                frames.complete('run-changed', lambda s: 'Run changed' in s,
                                forbidden=('SIDE_B', 'ROOT_B', 'MAIN_B', 'MERGE_B', 'B_MERGE_REF'), after=at)
                metadata['replacement_run'] = replacement['run_id']
                replacement_before = b_log.read_bytes()
                at = len(tty.data)
                os.write(tty.fd, b'RUN_STALE\x1b[200~RUN_PASTE\x1b[201~')
                frames.repaint()
                frames.complete('run-change-input-isolated', lambda s: 'Run changed' in s,
                                forbidden=('SIDE_B', 'ROOT_B', 'MAIN_B', 'MERGE_B', 'B_MERGE_REF'), after=at)
                assert b_log.read_bytes() == replacement_before, 'new run received stale Git input'
            assert snapshot(a_repo, root) == before[0], 'A Git repository changed'
            assert snapshot(b_repo, root) == before[1], 'B Git repository changed'
            assert (object_snapshot(unborn), snapshot(clean, root), snapshot(large, root)) == auxiliary_before, 'auxiliary Git repository changed'
            metadata['frames'] = frames.offsets
            metadata['result'] = 'ok'
            print('PASS real TUI, SSH, same-path Git and private PTYs', flush=True)
    except BaseException as error:
        metadata['failure'] = str(error)
        raise
    finally:
        if tty is not None:
            (evidence / 'terminal.tty').write_bytes(tty.data)
        if frames is not None:
            metadata['frames'] = frames.offsets
        metadata['relay_connections'] = [
            {'input_sequences': link.input_sequence, 'output_sequence': link.output_sequence,
             'capability_rewritten': link.capability_rewritten, 'git_channels': len(link.git_channels)}
            for link in relay.connections]
        (evidence / 'observations.json').write_text(json.dumps(metadata, indent=2) + '\n')


if __name__ == '__main__':
    main(Path(sys.argv[1]).resolve(strict=True), sys.argv[2])
