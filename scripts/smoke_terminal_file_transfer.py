#!/usr/bin/python3
"""Exercise file sending through ordinary soda, private state and real PTYs.

SODA_FILE_IDENTITY_ONLY checks only the initial Send files screen, for the
saved old binary negative control. It deliberately does not claim acceptance.
"""
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import select
import shlex
import struct
import subprocess
import sys
import tempfile
import threading
import time

from smoke_terminal_agent_graph import DIMENSIONS, capture_failure, form_key
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_input import BEGIN_PASTE, END_PASTE, create_pane
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_navigation import started
from smoke_terminal_viewer import fixture, login, resize, screen
import smoke_machine_ssh as ssh
from smoke_terminal_remote_git import Relay, RelayManager
from native_ws import buffered_text_frames

EDITOR = b'Enter: add / Ctrl+D: delete / Tab: inspect / Ctrl+R: results / Esc: cancel'
CONFIRM = b'y: send / Backspace: edit / Esc: cancel'
LIMIT = 256 * 1024 * 1024


def pump_until(terminal, predicate, timeout=20):
    deadline = time.monotonic() + timeout
    while not predicate():
        remaining = deadline - time.monotonic()
        assert remaining > 0, 'timed out waiting for recorded input'
        if select.select([terminal.fd], [], [], min(.1, remaining))[0]:
            terminal.receive(min(.1, remaining), b'file transfer output')


def form(terminal, key, footer):
    after = form_key(terminal, key)
    return terminal.until(footer, after, timeout=20)


def initial_input_ready(terminal, record, pane, after):
    # Observe the marker and its style terminator before probing. ESC[0m is not
    # the frame tail or its ACK; receipt of the R probe proves input readiness.
    shown = terminal.until(marker(pane), after)
    end = terminal.until(b'\x1b[0m', shown)
    lines = screen(terminal.data[:end], DIMENSIONS)['lines']
    assert any(marker(pane).decode() in line for line in lines), lines
    receipt = record / 'received'
    before = receipt.read_bytes()
    for attempt in range(8):
        os.write(terminal.fd, b'R')
        deadline = time.monotonic() + .30
        while receipt.read_bytes() == before and time.monotonic() < deadline:
            remaining = deadline - time.monotonic()
            if remaining > 0 and select.select([terminal.fd], [], [], min(.05, remaining))[0]:
                terminal.receive(min(.05, remaining), b'initial input readiness')
        if receipt.read_bytes() != before:
            assert receipt.read_bytes() == before + b'R'
            return
    raise AssertionError('initial pane did not receive readiness probe')


def source_files(root):
    source = root / 'source'
    source.mkdir()
    first, second = source / 'first', source / 'second'
    first.mkdir()
    second.mkdir()
    paths = [first / "空 'one.txt", second / "空 'one.txt"]
    payloads = [b'first\x00bytes\n', b'']
    for path, payload in zip(paths, payloads, strict=True):
        path.write_bytes(payload)
    return paths, payloads


def inner_program(root, *, bracketed=False):
    program = root / 'inner'
    setup = '(record / "pid").write_text(str(os.getpid()))\ntty.setraw(0)'
    if bracketed:
        setup += '\nos.write(1, b"\\x1b[?2004h")'
    program.write_text(INNER.replace('tty.setraw(0)', setup))
    program.chmod(0o700)
    return program


def permission_case(soda, root):
    state, receipts = root / 'state', root / 'receipts'
    receipts.mkdir()
    program = inner_program(root)
    valid, unreadable = root / 'valid', root / 'unreadable'
    valid.write_bytes(b'valid')
    unreadable.write_bytes(b'private')
    unreadable.chmod(0)
    env = {'HOME': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8',
           'TERM': 'xterm-256color', 'SODA_FIXTURE_RECEIPTS': str(receipts)}
    try:
        with fixture.server(state, env, root) as (_, url, token):
            cookie = login(url, token)
            pane, run = create_pane(url, cookie, root, program)
            record = receipts / pane
            fixture.until((record / 'received').is_file)
            with outer('/usr/bin/setpriv', ['--bounding-set=-dac_override,-dac_read_search', soda,
                                           '--state-dir', str(state)], root / 'viewer.pid', root, env,
                       dimensions=DIMENSIONS) as (terminal, attrs), capture_failure(terminal, 'file-permission'):
                os.write(terminal.fd, b'\n')
                baseline = started(terminal, marker(pane))
                initial_input_ready(terminal, record, pane, baseline)
                viewer = int((root / 'viewer.pid').read_text())
                status = Path(f'/proc/{viewer}/status').read_text().splitlines()
                caps = {line.split(':', 1)[0]: int(line.split()[1], 16) for line in status if line.startswith(('CapEff:', 'CapBnd:'))}
                assert all(caps[name] & ((1 << 1) | (1 << 2)) == 0 for name in ('CapEff', 'CapBnd'))
                before = (record / 'received').read_bytes()
                pid = (record / 'pid').read_text()
                form(terminal, b'\x02f', EDITOR)
                for path in (valid, unreadable):
                    form(terminal, str(path).encode(), EDITOR)
                    form(terminal, b'\r', EDITOR)
                after = form_key(terminal, b'\t')
                failure = terminal.until(b'File inspection failed or cancelled', after, timeout=20)
                terminal.until(EDITOR, failure)
                assert not (state / 'dropped-files').exists()
                assert (record / 'received').read_bytes() == before
                form(terminal, b'\x1b', marker(pane))
                initial_input_ready(terminal, record, pane, failure)
                assert (record / 'received').read_bytes() == before + b'R'
                assert pane_run(url, cookie, pane) == run and (record / 'pid').read_text() == pid
                leave(terminal, baseline, attrs)
    finally:
        unreadable.chmod(0o600)
    print('ok unreadable regular file rejected before upload with DAC capabilities removed', flush=True)


def budget_case(soda, root):
    deep = root
    for index in range(6):
        deep /= str(index) + ('d' * 189)
        deep.mkdir()
    state, receipts = deep / 'state', root / 'receipts'
    receipts.mkdir()
    paths = [root / f'budget-{index}' for index in range(8)]
    for index, path in enumerate(paths):
        path.write_bytes(f'budget-{index}'.encode())
    program = inner_program(root, bracketed=True)
    env = {'HOME': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8',
           'TERM': 'xterm-256color', 'SODA_FIXTURE_RECEIPTS': str(receipts)}
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        record = receipts / pane
        fixture.until((record / 'received').is_file)
        with outer(soda, ['--state-dir', str(state)], root / 'viewer.pid', root, env,
                   dimensions=DIMENSIONS) as (terminal, attrs), capture_failure(terminal, 'file-budget'):
            os.write(terminal.fd, b'\n')
            baseline = started(terminal, marker(pane))
            initial_input_ready(terminal, record, pane, baseline)
            receipt = record / 'received'
            before, pid = receipt.read_bytes(), (record / 'pid').read_text()
            form(terminal, b'\x02f', EDITOR)
            for path in paths:
                form(terminal, str(path).encode(), EDITOR)
                form(terminal, b'\r', EDITOR)
            form(terminal, b'\t', CONFIRM)
            after = form_key(terminal, b'y')
            terminal.until(b'Files: 8 saved', after, timeout=20)
            directory = state / 'dropped-files'
            saved = []
            for path in paths:
                matches = list(directory.glob(f'soda-drop-*/{path.name}'))
                assert len(matches) == 1 and matches[0].read_bytes() == path.read_bytes()
                saved.append(str(matches[0]))
            components = ["'" + path.replace("'", "'\\''") + "'" for path in saved]
            prefix = []
            for item in components:
                candidate = ' '.join(prefix + [item]) + ' '
                if len(candidate.encode()) + len(BEGIN_PASTE) + len(END_PASTE) > 8192:
                    break
                prefix.append(item)
            assert 0 < len(prefix) < 8
            expected = BEGIN_PASTE + (' '.join(prefix) + ' ').encode() + END_PASTE
            pump_until(terminal, lambda: receipt.read_bytes() == before + expected)
            form(terminal, b'\x02f', EDITOR)
            after = form_key(terminal, b'\x12')
            terminal.until(b'File results / Esc: back', after)
            last_row = terminal.until(b'\x1b[9;1H', after)
            end = terminal.until(b'saved, unpasted', last_row)
            lines = screen(terminal.data[:end], DIMENSIONS)['lines']
            assert sum('saved, pasted' in line for line in lines) == len(prefix), lines
            assert sum('saved, unpasted' in line for line in lines) == 8 - len(prefix), lines
            form(terminal, b'\x1b', EDITOR)
            after = form_key(terminal, b'\x1b')
            terminal.until(marker(pane), after)
            initial_input_ready(terminal, record, pane, after)
            assert receipt.read_bytes() == before + expected + b'R'
            os.write(terminal.fd, b'AFTER')
            pump_until(terminal, lambda: receipt.read_bytes() == before + expected + b'RAFTER')
            assert pane_run(url, cookie, pane) == run and (record / 'pid').read_text() == pid
            leave(terminal, baseline, attrs)
    print('ok 8192 byte input budget pasted only complete saved prefix', flush=True)


def boundary_files(root):
    directory = root / 'boundary'
    directory.mkdir()
    large, one, two = directory / 'large', directory / 'one', directory / 'two'
    with large.open('wb') as output:
        output.truncate(LIMIT - 1)
        for offset, value in [(0, b'begin'), ((LIMIT - 1) // 2, b'middle'),
                              (LIMIT - 1 - 3, b'end')]:
            output.seek(offset)
            output.write(value)
    one.write_bytes(b'1')
    two.write_bytes(b'12')
    return large, one, two


def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as source:
        while chunk := source.read(1024 * 1024):
            value.update(chunk)
    return value.hexdigest()


def reject_over_limit(terminal, record, state, pane, large, two):
    receipt = record / 'received'
    before = receipt.read_bytes()
    directory = state / 'dropped-files'
    existing = set(directory.iterdir()) if directory.exists() else set()
    form(terminal, b'\x02f', EDITOR)
    for path in (large, two):
        form(terminal, str(path).encode(), EDITOR)
        form(terminal, b'\r', EDITOR)
    after = form_key(terminal, b'\t')
    failed = terminal.until(b'File inspection failed or cancelled', after, timeout=20)
    end = terminal.until(EDITOR, failed, timeout=20)
    lines = screen(terminal.data[:end], DIMENSIONS)['lines']
    assert any('File inspection failed or cancelled' in line for line in lines), lines
    assert receipt.read_bytes() == before
    assert (set(directory.iterdir()) if directory.exists() else set()) == existing
    form(terminal, b'\x1b', marker(pane))
    assert receipt.read_bytes() == before


def boundary_case(terminal, record, state, url, cookie, pane, run, root):
    large, one, two = boundary_files(root)
    # Hash the source before starting the deadline-bound UI transfer.
    expected = [(p.stat().st_size, digest(p)) for p in (large, one)]
    reject_over_limit(terminal, record, state, pane, large, two)
    transfer(terminal, record, [large, one], expected, state, url, cookie, pane, run,
             boundary=True)
    print('ok 256 MiB total boundary: two saved files matched size and streamed SHA-256', flush=True)


def editor_edges(terminal, record, pane, path, state):
    receipt = record / 'received'
    before = receipt.read_bytes()
    directory = state / 'dropped-files'
    prior = set(directory.iterdir()) if directory.exists() else set()
    end = form(terminal, b'\x02fOPEN_LEAK', EDITOR)
    assert not any('OPEN_LEAK' in line for line in screen(terminal.data[:end], DIMENSIONS)['lines'])
    assert receipt.read_bytes() == before
    after = len(terminal.data)
    resize(terminal.fd, 31, 7)
    terminal.until(b'Enlarge terminal / Esc: cancel', after)
    after = form_key(terminal, b'\x1b')
    terminal.until(marker(pane), after)
    after = len(terminal.data)
    resize(terminal.fd, *DIMENSIONS)
    terminal.until(marker(pane), after)
    after = form_key(terminal, b'\x02f')
    terminal.until(EDITOR, after)
    # Split a bracketed paste across separate writes; the form owns mouse
    # input and the trailing character in the same read as cancellation.
    encoded = str(path).encode()
    after = form_key(terminal, b'\x1b[200~' + encoded[:len(encoded) // 2])
    until = time.monotonic() + .15
    while (remaining := until - time.monotonic()) > 0:
        if select.select([terminal.fd], [], [], remaining)[0]:
            terminal.receive(min(.05, remaining), b'split paste')
    os.write(terminal.fd, encoded[len(encoded) // 2:] + b'\x1b[201~')
    terminal.until(EDITOR, after)
    form(terminal, b'\r', EDITOR)
    form(terminal, b'\t', CONFIRM)
    end = form(terminal, b'yTAIL', CONFIRM)
    assert any('1 files' in line for line in screen(terminal.data[:end], DIMENSIONS)['lines'])
    assert receipt.read_bytes() == before
    assert (set(directory.iterdir()) if directory.exists() else set()) == prior
    after = form_key(terminal, b'\x1b[M !!\x1b[<64;10;5M\x1b[27uX')
    terminal.until(marker(pane), after)
    assert receipt.read_bytes() == before
    initial_input_ready(terminal, record, pane, after)
    before = receipt.read_bytes()
    os.write(terminal.fd, b'EDGE')
    pump_until(terminal, lambda: receipt.read_bytes() == before + b'EDGE')


def preflight_cases(terminal, record, pane, state, root, valid):
    receipt = record / 'received'
    before = receipt.read_bytes()
    directory = state / 'dropped-files'
    prior = set(directory.iterdir()) if directory.exists() else set()
    fifo = root / 'fifo'
    os.mkfifo(fifo)
    for invalid in (root / 'missing', root, fifo):
        form(terminal, b'\x02f', EDITOR)
        for path in (valid, invalid):
            form(terminal, str(path).encode(), EDITOR)
            form(terminal, b'\r', EDITOR)
        after = form_key(terminal, b'\t')
        failed = terminal.until(b'File inspection failed or cancelled', after, timeout=20)
        terminal.until(EDITOR, failed)
        assert receipt.read_bytes() == before
        assert (set(directory.iterdir()) if directory.exists() else set()) == prior
        form(terminal, b'\x1b', marker(pane))
    form(terminal, b'\x02f', EDITOR)
    for _ in range(9):
        form(terminal, str(valid).encode(), EDITOR)
        end = form(terminal, b'\r', EDITOR)
    lines = screen(terminal.data[:end], DIMENSIONS)['lines']
    assert any('At most eight files' in line for line in lines), lines
    form(terminal, b'\x1b', marker(pane))
    assert receipt.read_bytes() == before
    assert (set(directory.iterdir()) if directory.exists() else set()) == prior
    # Eight are accepted and pasted as eight complete, distinct saved paths.
    form(terminal, b'\x02f', EDITOR)
    for _ in range(8):
        form(terminal, str(valid).encode(), EDITOR)
        form(terminal, b'\r', EDITOR)
    end = form(terminal, b'\t', CONFIRM)
    assert any('8 files' in line for line in screen(terminal.data[:end], DIMENSIONS)['lines'])
    after = form_key(terminal, b'y')
    terminal.until(b'Files: 8 saved', after, timeout=20)
    pump_until(terminal, lambda: len(receipt.read_bytes()) > len(before))
    data = receipt.read_bytes()[len(before):].decode()
    saved = shlex.split(data)
    assert len(saved) == len(set(saved)) == 8
    assert data == ' '.join("'" + path.replace("'", "'\\''") + "'" for path in saved) + ' '
    for path in saved:
        target = Path(path)
        assert target.is_relative_to(directory) and target.read_bytes() == valid.read_bytes()


def transfer(terminal, record, paths, payloads, state, url, cookie, pane, run, *, boundary=False):
    receipt = record / 'received'
    before = receipt.read_bytes()
    pid = (record / 'pid').read_text()
    os.write(terminal.fd, b'BEFORE')
    pump_until(terminal, lambda: receipt.read_bytes() == before + b'BEFORE')
    before += b'BEFORE'
    end = form(terminal, b'\x02f', EDITOR)
    lines = screen(terminal.data[:end], DIMENSIONS)['lines']
    assert any('Send files' in line for line in lines), lines
    if os.environ.get('SODA_FILE_IDENTITY_ONLY') == '1':
        form(terminal, b'\x1b', marker(pane))
        print('identity-only: Send files screen observed; full transfer was not tested', flush=True)
        return
    # Add and remove a duplicate using the selected list row, then add the
    # second file. The remaining list still has the intended original order.
    for path in (paths[0], paths[0]):
        form(terminal, str(path).encode(), EDITOR)
        form(terminal, b'\r', EDITOR)
    form(terminal, b'\x1b[A', EDITOR)
    form(terminal, b'\x04', EDITOR)
    form(terminal, str(paths[1]).encode(), EDITOR)
    form(terminal, b'\r', EDITOR)
    end = form(terminal, b'\t', CONFIRM)
    lines = screen(terminal.data[:end], DIMENSIONS)['lines']
    assert any('2 files' in line for line in lines), lines
    form(terminal, b'\x7f', EDITOR)
    end = form(terminal, b'\t', CONFIRM)
    lines = screen(terminal.data[:end], DIMENSIONS)['lines']
    assert any('2 files' in line for line in lines), lines
    started_at = time.monotonic()
    after = form_key(terminal, b'y')
    terminal.until(b'Files: 2 saved', after, timeout=25)
    if boundary:
        print(f'256 MiB transfer completed in {time.monotonic() - started_at:.3f} seconds', flush=True)
    pump_until(terminal, lambda: len(receipt.read_bytes()) > len(before))
    data = receipt.read_bytes()
    assert data.startswith(before) and b'\n' not in data[len(before):] and b'\r' not in data[len(before):], data
    pasted = data[len(before):].decode()
    saved = shlex.split(pasted)
    assert len(saved) == 2 and saved[0] != saved[1], saved
    expected = ' '.join("'" + path.replace("'", "'\\''") + "'" for path in saved) + ' '
    assert pasted == expected, (pasted, expected)
    for path, payload in zip(saved, payloads, strict=True):
        saved_path = Path(path)
        assert saved_path.is_absolute() and saved_path.is_relative_to(state / 'dropped-files'), path
        assert saved_path.is_file(), path
        if boundary:
            assert (saved_path.stat().st_size, digest(saved_path)) == payload, path
        else:
            assert saved_path.read_bytes() == payload, path
    os.write(terminal.fd, b'AFTER')
    pump_until(terminal, lambda: receipt.read_bytes() == data + b'AFTER')
    assert pane_run(url, cookie, pane) == run and (record / 'pid').read_text() == pid
    form(terminal, b'\x02f', EDITOR)
    form(terminal, b'\x12', b'File results / Esc: back')
    form(terminal, b'\x1b', EDITOR)
    form(terminal, b'\x1b', marker(pane))


def one_entry(soda, root, explicit):
    state = root / ('state' if explicit else 'sodashitsu-rust')
    receipts = root / 'receipts'
    receipts.mkdir()
    paths, payloads = source_files(root)
    program = inner_program(root)
    env = {'HOME': str(root), 'XDG_STATE_HOME': str(root), 'PATH': '/usr/bin:/bin',
           'LANG': 'C.UTF-8', 'TERM': 'xterm-256color', 'SODA_FIXTURE_RECEIPTS': str(receipts)}
    with fixture.server(state, env, root) as (_, url, token):
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        record = receipts / pane
        fixture.until((record / 'received').is_file)
        # No-argument entry uses its standard XDG location.
        if not explicit:
            # The fixture server is already running at this exact standard location.
            assert state == root / 'sodashitsu-rust'
        args = ['--state-dir', str(state)] if explicit else []
        with outer(soda, args, root / 'viewer.pid', root, env, dimensions=DIMENSIONS) as (terminal, attrs), capture_failure(terminal, 'file-transfer'):
            os.write(terminal.fd, b'\n')
            baseline = started(terminal, marker(pane))
            initial_input_ready(terminal, record, pane, baseline)
            if explicit and os.environ.get('SODA_FILE_BOUNDS_ONLY') != '1':
                editor_edges(terminal, record, pane, paths[0], state)
                preflight_cases(terminal, record, pane, state, root, paths[0])
            if os.environ.get('SODA_FILE_BOUNDS_ONLY') != '1':
                transfer(terminal, record, paths, payloads, state, url, cookie, pane, run)
            if explicit and os.environ.get('SODA_FILE_IDENTITY_ONLY') != '1':
                boundary_case(terminal, record, state, url, cookie, pane, run, root)
            leave(terminal, baseline, attrs)
    if os.environ.get('SODA_FILE_IDENTITY_ONLY') != '1':
        print('ok ordinary entry, two saved files and same-run input', flush=True)


class NoFileRelay(Relay):
    def frames(self, direction, data):
        frames = super().frames(direction, data)
        if direction != 'b':
            return frames
        result = []
        for kind, channel, payload, raw in frames:
            if kind == 3:
                hello = json.loads(payload)
                capability = 'dropped-file-upload-v1'
                assert hello['capabilities'].count(capability) == 1
                hello['capabilities'].remove(capability)
                payload = json.dumps(hello, separators=(',', ':')).encode()
                raw = raw[:8] + struct.pack('>I', len(payload)) + raw[12:36] + payload
                self.capability_rewritten = True
            result.append((kind, channel, payload, raw))
        return result


class NoFileRelayManager(RelayManager):
    def new_connection(self):
        relay = NoFileRelay()
        self.connections.append(relay)
        self.current = relay
        return relay


class CommitHoldRelay(Relay):
    """Hold the completing mux frame for the second small-file commit reply."""
    def __init__(self):
        super().__init__()
        self.observe_requests = {}
        self.observe_replies = {}
        self.ws_channels = set()
        self.commit_ids = set()
        self.commits_seen = 0
        self.trigger = None
        self.gate_lock = threading.Lock()
        self.held = threading.Event()
        self.allow = threading.Event()
        self.held_packets = []

    def frames(self, direction, data):
        frames = super().frames(direction, data)
        for kind, channel, payload, raw in frames:
            if kind != 11:
                continue
            if direction == 'a':
                buf = self.observe_requests.setdefault(channel, bytearray())
                buf.extend(payload)
                if channel not in self.ws_channels:
                    end = buf.find(b'\r\n\r\n')
                    if end < 0:
                        assert len(buf) < 16384
                        continue
                    if not bytes(buf).startswith(b'GET /api/v1/ws '):
                        self.observe_requests.pop(channel, None)
                        continue
                    del buf[:end + 4]
                    self.ws_channels.add(channel)
                for packet in buffered_text_frames(buf):
                    if packet.get('method') == 'dropped_file_commit':
                        self.commits_seen += 1
                        if self.commits_seen == 2:
                            self.commit_ids.add((channel, packet['id']))
            elif channel in self.ws_channels:
                buf = self.observe_replies.setdefault(channel, bytearray())
                buf.extend(payload)
                if not getattr(self, '_headers_done', set()).__contains__(channel):
                    end = buf.find(b'\r\n\r\n')
                    if end < 0:
                        assert len(buf) < 16384
                        continue
                    del buf[:end + 4]
                    if not hasattr(self, '_headers_done'):
                        self._headers_done = set()
                    self._headers_done.add(channel)
                for packet in buffered_text_frames(buf):
                    if (channel, packet.get('id')) in self.commit_ids:
                        assert 'result' in packet and 'error' not in packet
                        self.trigger = (channel, payload)
        return frames

    def feed(self, data):
        packets = super().feed(data)
        with self.gate_lock:
            outgoing = []
            for raw in packets:
                if self.trigger == (raw[12:28], raw[36:]):
                    self.trigger = None
                    self.held.set()
                if self.held.is_set() and (not self.allow.is_set() or self.held_packets):
                    self.held_packets.append(raw)
                    assert sum(map(len, self.held_packets)) < 1024 * 1024
                else:
                    outgoing.append(raw)
            return outgoing

    def poll(self):
        with self.gate_lock:
            if self.allow.is_set() and self.held_packets:
                packets, self.held_packets = self.held_packets, []
                return packets
        return super().poll()


class CommitHoldManager(RelayManager):
    def new_connection(self):
        relay = CommitHoldRelay()
        self.connections.append(relay)
        self.current = relay
        return relay


def remote_entry(soda, root, *, omit_capability=False, hold_commit=False):
    ssh.binary = soda
    astate, bstate, receipts = root / 'A', root / 'B', root / 'receipts'
    bstate.mkdir(mode=0o700)
    receipts.mkdir()
    paths, payloads = source_files(root)
    program = inner_program(root)
    env = {'HOME': str(root), 'TMPDIR': str(root), 'PATH': '/usr/bin:/bin',
           'LANG': 'C.UTF-8', 'TERM': 'xterm-256color', 'SODA_FIXTURE_RECEIPTS': str(receipts)}
    with ExitStack() as stack:
        _, burl, btoken = stack.enter_context(ssh.server(bstate, env, root))
        bcookie = login(burl, btoken)
        remote, run = create_pane(burl, bcookie, root, program)
        fixture.until((receipts / remote / 'received').is_file)
        instance = json.loads((bstate / 'bridge.json').read_text())['server_instance_id']
        # OpenSSH 9.6p1 sets TCP_NODELAY even for no-PTY sessions: session.c
        # calls packet_set_interactive, and packet.c calls set_nodelay.
        relay = NoFileRelayManager() if omit_capability else (CommitHoldManager() if hold_commit else None)
        peer = ssh.Peer(root, bstate, instance, tcp_nodelay=True, frame_relay=relay)
        stack.callback(peer.close)
        if hold_commit:
            stack.callback(lambda: [link.allow.set() for link in relay.connections])
        catalog = json.loads(ssh.catalog(astate, bstate))
        aenv = ssh.ssh_environment(root, env, peer)
        _, aurl, atoken = stack.enter_context(ssh.server(astate, aenv, root))
        acookie = login(aurl, atoken)
        local, _ = create_pane(aurl, acookie, root, program)
        fixture.until((receipts / local / 'received').is_file)
        ssh.until(lambda: any(trace.roundtrip for trace in peer.traces) or peer.errors, 22)
        assert not peer.errors
        code, _, view = ssh.http(aurl, 'GET', '/api/v1/machines', cookie=acookie)
        assert code == 200 and len(view['machines']) == 1
        assert view['machines'][0]['id'] == catalog['machines'][0]['id']
        assert view['machines'][0]['status'] == 'online'
        with outer(soda, ['--state-dir', str(astate)], root / 'remote.pid', root, aenv,
                   dimensions=DIMENSIONS) as (terminal, attrs), capture_failure(terminal, 'ssh-file-transfer'):
            os.write(terminal.fd, b'\n')
            baseline = started(terminal, marker(local))
            local_receipt = receipts / local / 'received'
            initial_input_ready(terminal, receipts / local, local, baseline)
            local_before = local_receipt.read_bytes()
            for key, expected in [(b'\x02m', b'Machine / arrows select'),
                                  (b'\x1b[B', b'> private native B'),
                                  (b'\r', b'Workspace / arrows select'),
                                  (b'\r', b'Tab / arrows select'),
                                  (b'\r', b'Pane / arrows select'),
                                  (b'\r', marker(remote))]:
                after = form_key(terminal, key)
                terminal.until(expected, after, timeout=20)
            initial_input_ready(terminal, receipts / remote, remote, after)
            if hold_commit:
                from terminal_file_transfer_state import process_start, reader_pid
                remote_record = receipts / remote
                receipt = remote_record / 'received'
                before, pid = receipt.read_bytes(), (remote_record / 'pid').read_text()
                form(terminal, b'\x02f', EDITOR)
                for path in paths:
                    form(terminal, str(path).encode(), EDITOR)
                    form(terminal, b'\r', EDITOR)
                form(terminal, b'\t', CONFIRM)
                viewer = int((root / 'remote.pid').read_text())
                source_identity = reader_pid(viewer)
                assert source_identity is not None
                source, source_start = source_identity
                after = form_key(terminal, b'y')
                pump_until(terminal, lambda: any(link.held.is_set() for link in relay.connections), timeout=20)
                [link] = [link for link in relay.connections if link.held.is_set()]
                saved = []
                for path, expected in zip(paths, payloads, strict=True):
                    matches = [candidate for candidate in (bstate / 'dropped-files').glob('soda-drop-*/*')
                               if candidate.is_file() and candidate.name != '.soda-drop' and candidate.read_bytes() == expected]
                    assert len(matches) == 1
                    saved.append(matches[0])
                def source_retired():
                    if process_start(source) != source_start:
                        return True
                    try:
                        return any(row.startswith('State:') and row.split()[1] == 'Z'
                                   for row in Path(f'/proc/{source}/status').read_text().splitlines())
                    except FileNotFoundError:
                        return True
                pump_until(terminal, source_retired)
                assert receipt.read_bytes() == before
                os.write(terminal.fd, b'QUEUED')
                link.allow.set()
                terminal.until(b'Files: 2 saved', after, timeout=20)
                quoted = (' '.join("'" + str(path).replace("'", "'\\''") + "'" for path in saved) + ' ').encode()
                pump_until(terminal, lambda: receipt.read_bytes() == before + quoted + b'QUEUED')
                assert pane_run(burl, bcookie, remote) == run and (remote_record / 'pid').read_text() == pid
            elif omit_capability:
                assert any(link.capability_rewritten for link in relay.connections)
                remote_receipt = receipts / remote / 'received'
                before = remote_receipt.read_bytes()
                after = form_key(terminal, b'\x02f')
                terminal.until(b'File transfer unavailable on this machine', after, timeout=20)
                assert remote_receipt.read_bytes() == before
                assert not (astate / 'dropped-files').exists()
                assert not (bstate / 'dropped-files').exists()
                os.write(terminal.fd, b'B')
                pump_until(terminal, lambda: remote_receipt.read_bytes() == before + b'B')
            elif os.environ.get('SODA_FILE_BOUNDS_ONLY') != '1':
                transfer(terminal, receipts / remote, paths, payloads, bstate, burl, bcookie, remote, run)
            if not omit_capability and not hold_commit:
                boundary_case(terminal, receipts / remote, bstate, burl, bcookie, remote, run, root)
            assert local_receipt.read_bytes() == local_before
            assert not peer.errors
            leave(terminal, baseline, attrs)
            if hold_commit:
                pump_until(terminal, lambda: process_start(source) != source_start, timeout=5)
    if hold_commit:
        print('ok SSH final commit reply held after source EOF, then both paths and queued input arrived', flush=True)
    elif omit_capability:
        print('ok unsupported SSH rejected transfer without saving and kept B input available', flush=True)
    else:
        print('ok registered SSH entry saved both files on B and kept A input unchanged', flush=True)


def main(soda, cli):
    fixture.binary = soda
    subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
    with tempfile.TemporaryDirectory(prefix='soda-tui-files-') as directory:
        root = Path(directory)
        # Default state directory is XDG_STATE_HOME/sodashitsu-rust.
        if os.environ.get('SODA_FILE_BOUNDS_ONLY') != '1':
            one_entry(soda, root, False)
        if os.environ.get('SODA_FILE_IDENTITY_ONLY') != '1':
            other = root / 'explicit'
            other.mkdir()
            one_entry(soda, other, True)
            if os.environ.get('SODA_FILE_BOUNDS_ONLY') != '1':
                permission = root / 'permission'
                permission.mkdir()
                permission_case(soda, permission)
                budget = root / 'budget'
                budget.mkdir()
                budget_case(soda, budget)
            remote = root / 'remote'
            remote.mkdir()
            remote_entry(soda, remote)
            if os.environ.get('SODA_FILE_BOUNDS_ONLY') != '1':
                unsupported = root / 'unsupported'
                unsupported.mkdir()
                remote_entry(soda, unsupported, omit_capability=True)
                delayed = root / 'commit-held'
                delayed.mkdir()
                remote_entry(soda, delayed, hold_commit=True)


if __name__ == '__main__':
    soda, cli = (str(Path(arg).resolve(strict=True)) for arg in sys.argv[1:3])
    if len(sys.argv) == 4 and sys.argv[3] == '--isolated':
        main(soda, cli)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
                        '--kill-child', '--mount-proc', '--propagation', 'private',
                        sys.executable, str(Path(__file__).resolve()), soda, cli, '--isolated'], check=True)
