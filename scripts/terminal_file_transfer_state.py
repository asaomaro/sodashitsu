#!/usr/bin/python3
"""Real ordinary TUI file-transfer settlement and ownership, with private gates."""
from contextlib import ExitStack
import fcntl
import json
import os
from pathlib import Path
from native_ws import WebSocket
import re
import select
import shlex
import signal
import socket
import subprocess
import struct
import sys
import tempfile
import termios
import threading
import time

from smoke_terminal_agent_fork import LocalTap, LocalTapHandler
from smoke_terminal_agent_graph import DIMENSIONS, capture_failure, form_key
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_file_transfer import (CONFIRM, EDITOR, form, initial_input_ready,
                                          inner_program, pump_until)
from smoke_terminal_input import create_pane, restored
from smoke_terminal_pane_split import marker
from smoke_terminal_tab_navigation import started
from smoke_terminal_viewer import fixture, login, management_tap, screen


class HttpGate:
    def __init__(self, pane, nth):
        self.request = f'POST /api/v1/panes/{pane}/dropped-file '.encode()
        self.nth = nth
        self.seen = 0
        self.held = threading.Event()
        self.release = threading.Event()
        self.sent = threading.Event()
        self.cut = False
        self.response = None


class FileTap(LocalTap):
    def __init__(self, origin, state, proxy):
        super().__init__(origin, state, proxy)
        self.RequestHandlerClass = FileHandler
        self.file_gate = None
        self.file_lock = threading.Lock()
        self.file_posts = []

    def hold_save(self, pane, nth=2):
        assert self.file_gate is None and self.http_gate is None
        self.file_gate = HttpGate(pane, nth)
        return self.file_gate


class FileHandler(LocalTapHandler):
    def request_seen(self, start, headers):
        with self.server.file_lock:
            if start.startswith(b'POST /api/v1/panes/') and b'/dropped-file ' in start:
                self.server.file_posts.append(start)
            gate = self.server.file_gate
            if gate and start.startswith(gate.request):
                gate.seen += 1
                if gate.seen == gate.nth:
                    self.server.http_gate = gate
                    self.server.file_gate = None

    def relay(self, local, upstream, websocket, requests, status_gate):
        if status_gate is None:
            return super().relay(local, upstream, websocket, requests, status_gate)
        assert not websocket
        response = bytearray()
        deadline = time.monotonic() + 30
        while True:
            left = deadline - time.monotonic()
            assert left > 0, 'save response never completed'
            ready, _, _ = select.select([local, upstream], [], [], left)
            assert ready
            for sock in ready:
                data = sock.recv(65536)
                if not data:
                    return
                if sock is local:
                    upstream.sendall(data)
                else:
                    response.extend(data)
                    assert len(response) < 65536
                    end = response.find(b'\r\n\r\n')
                    if end < 0:
                        continue
                    head = bytes(response[:end]).split(b'\r\n')
                    assert head[0].startswith(b'HTTP/1.1 201 '), head[0]
                    lengths = [int(line.split(b':', 1)[1]) for line in head[1:]
                               if line.lower().startswith(b'content-length:')]
                    assert len(lengths) == 1
                    if len(response) < end + 4 + lengths[0]:
                        continue
                    assert len(response) == end + 4 + lengths[0]
                    status_gate.response = bytes(response)
                    status_gate.held.set()
                    if not status_gate.release.wait(35) or status_gate.cut:
                        return
                    local.sendall(response)
                    status_gate.sent.set()
                    return


def process_start(pid):
    try:
        stat = Path(f'/proc/{pid}/stat').read_text()
        return int(stat[stat.rfind(')') + 2:].split()[19])
    except FileNotFoundError:
        return None


def reader_pid(viewer):
    children = Path(f'/proc/{viewer}/task/{viewer}/children').read_text().split()
    for child in children:
        path = Path('/proc') / child / 'cmdline'
        try:
            if b'--internal-file-source-v1\0' in path.read_bytes():
                exe = os.stat(f'/proc/{child}/exe')
                viewer_exe = os.stat(f'/proc/{viewer}/exe')
                assert (exe.st_dev, exe.st_ino) == (viewer_exe.st_dev, viewer_exe.st_ino)
                return int(child), process_start(child)
        except FileNotFoundError:
            pass
    return None


def saved_response(gate, state, payload):
    assert gate.response and gate.response.startswith(b'HTTP/1.1 201 ')
    body = json.loads(gate.response.split(b'\r\n\r\n', 1)[1])
    path = Path(body['path'])
    assert path.is_absolute() and path.is_relative_to(state / 'dropped-files')
    assert path.read_bytes() == payload
    return path


def add_paths(terminal, paths):
    form(terminal, b'\x02f', EDITOR)
    for path in paths:
        form(terminal, str(path).encode(), EDITOR)
        form(terminal, b'\r', EDITOR)
    form(terminal, b'\t', CONFIRM)


def result_lines(terminal, final_path):
    form(terminal, b'\x02f', EDITOR)
    after = form_key(terminal, b'\x12')
    terminal.until(b'File results / Esc: back', after)
    last = f'not sent: {final_path}'.encode()
    assert len(last) + 2 <= DIMENSIONS[0], 'result fixture path must fit on one line'
    end = terminal.until(last, after)
    return screen(terminal.data[:end], DIMENSIONS)['lines']


def quoted(paths):
    return (' '.join("'" + str(p).replace("'", "'\\''") + "'" for p in paths) + ' ').encode()


def assert_stays(terminal, receipt, expected, seconds=1):
    deadline = time.monotonic() + seconds
    while (remaining := deadline - time.monotonic()) > 0:
        assert receipt.read_bytes() == expected
        if select.select([terminal.fd], [], [], min(.1, remaining))[0]:
            terminal.receive(min(.1, remaining), b'input quiet period')
    assert receipt.read_bytes() == expected


def restore_after_loss(terminal, baseline, attrs):
    deadline = time.monotonic() + .5
    while b'VIEWER_STATUS_' not in terminal.data[baseline:] and time.monotonic() < deadline:
        remaining = deadline - time.monotonic()
        if remaining > 0 and select.select([terminal.fd], [], [], min(.05, remaining))[0]:
            terminal.receive(min(.05, remaining), b'viewer status')
    if b'VIEWER_STATUS_' not in terminal.data[baseline:]:
        os.write(terminal.fd, b'\x02q')
    status_end = terminal.until(b'VIEWER_STATUS_', baseline, timeout=15)
    end = terminal.until(b'\r\n', status_end)
    match = re.search(rb'VIEWER_STATUS_(\d+)\r+\n', terminal.data[baseline:end])
    assert match, 'missing viewer exit status'
    status = int(match[1])
    restored(terminal, baseline, attrs, status, owned=True)
    return status


def exercise(soda, root, mode):
    state, proxy, receipts = root / 'state', root / 'proxy', root / 'receipts'
    receipts.mkdir()
    paths = [root / f'source-{i}' for i in range(3)]
    for i, path in enumerate(paths):
        path.write_bytes(f'private-{i}'.encode())
    program = inner_program(root)
    env = {'HOME': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8',
           'TERM': 'xterm-256color', 'SODA_FIXTURE_RECEIPTS': str(receipts)}
    with ExitStack() as stack:
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, root, program)
        second = None
        second_before = None
        second_run = None
        if mode in ('switch', 'ack_switch', 'ack_switch_lost'):
            response = edit(url, cookie, {'op': 'split_pane', 'pane_id': pane, 'direction': 'right',
                                         'ratio': .5, 'cwd': str(root), 'shell': str(program)})
            second = response['pane_id']
            edit(url, cookie, {'op': 'focus_pane', 'pane_id': pane})
            fixture.until((receipts / second / 'received').is_file)
            second_before = (receipts / second / 'received').read_bytes()
            second_run = pane_run(url, cookie, second)
        receipt = receipts / pane / 'received'
        fixture.until(receipt.is_file)
        tap = stack.enter_context(management_tap(url, lambda origin: FileTap(origin, state, proxy)))
        if mode == 'lease':
            tap.capture_local_session = True
        viewer_path = root / 'viewer.pid'
        terminal, attrs = stack.enter_context(outer(soda, ['--state-dir', str(proxy)], viewer_path,
                                                     root, env, dimensions=DIMENSIONS))
        stack.enter_context(capture_failure(terminal, f'file-state-{mode}'))
        os.write(terminal.fd, b'\n')
        baseline = started(terminal, marker(pane))
        initial_input_ready(terminal, receipts / pane, pane, baseline)
        before = receipt.read_bytes()
        pane_pid = (receipts / pane / 'pid').read_text()
        selected = paths if mode == 'cut' else paths[:2]
        add_paths(terminal, selected)
        viewer = int(viewer_path.read_text())
        identity = reader_pid(viewer)
        assert identity is not None, 'inspected file source child is missing'
        source, source_start = identity
        assert source_start is not None
        if mode == 'source_cancel':
            def kill_private_source():
                if process_start(source) == source_start:
                    try:
                        os.kill(source, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
            stack.callback(kill_private_source)
            os.kill(source, signal.SIGSTOP)
            def stopped():
                return process_start(source) == source_start and any(
                    line.startswith('State:') and line.split()[1] == 'T'
                    for line in Path(f'/proc/{source}/status').read_text().splitlines())
            pump_until(terminal, stopped)
            first_command = len(tap.commands)
            first_post = len(tap.file_posts)
            probe = os.open(f'/proc/{source}/fd/0', os.O_RDONLY | os.O_NONBLOCK)
            try:
                def pending_bytes():
                    return struct.unpack('i', fcntl.ioctl(probe, termios.FIONREAD, bytes(4)))[0]
                assert pending_bytes() == 0
                after = form_key(terminal, b'y')
                terminal.until(b'Preparing', after)
                pump_until(terminal, lambda: pending_bytes() > 0)
            finally:
                os.close(probe)
            os.write(terminal.fd, b'QUEUED')
            form_key(terminal, b'\x02f')
            terminal.until(b'Files:', after, timeout=20)
            pump_until(terminal, lambda: receipt.read_bytes() == before + b'QUEUED')
            assert not (state / 'dropped-files').exists()
            assert not any(row.get('method', '').startswith('dropped_file_') for row in tap.commands[first_command:])
            assert len(tap.file_posts) == first_post
            os.write(terminal.fd, b'AFTER')
            pump_until(terminal, lambda: receipt.read_bytes() == before + b'QUEUEDAFTER')
            assert pane_run(url, cookie, pane) == run and (receipts / pane / 'pid').read_text() == pane_pid
            leave(terminal, baseline, attrs)
            pump_until(terminal, lambda: process_start(source) != source_start, timeout=5)
            print('ok private file transfer state: source_cancel', flush=True)
            return
        gate = None
        if mode not in ('ack', 'ack_switch', 'ack_switch_lost'):
            gate = tap.hold_save(pane, nth=1 if mode == 'release' else 2)
            stack.callback(gate.release.set)
        else:
            gate = tap.hold_input_reply(cut=mode in ('ack', 'ack_switch_lost'))
            stack.callback(gate.release.set)
        after = form_key(terminal, b'y')
        pump_until(terminal, gate.held.is_set, timeout=20)
        if mode in ('ack_switch', 'ack_switch_lost'):
            pump_until(terminal, lambda: len(receipt.read_bytes()) > len(before))
            data = receipt.read_bytes()
            assert data.startswith(before) and len(shlex.split(data[len(before):].decode())) == 2
            os.write(terminal.fd, b'QUEUED')
            offset = form_key(terminal, b'\x02\t')
            other = receipts / second / 'received'
            assert_stays(terminal, receipt, data)
            assert_stays(terminal, other, second_before)
            gate.release.set()
            if mode == 'ack_switch_lost':
                terminal.until(b'unknown', after, timeout=15)
                assert_stays(terminal, receipt, data)
                assert_stays(terminal, other, second_before)
                assert restore_after_loss(terminal, baseline, attrs) == 1
                assert pane_run(url, cookie, pane) == run and (receipts / pane / 'pid').read_text() == pane_pid
                assert pane_run(url, cookie, second) == second_run
                pump_until(terminal, lambda: process_start(source) != source_start, timeout=5)
                print('ok private file transfer state: ack_switch_lost', flush=True)
                return
            terminal.until(marker(second), offset, timeout=20)
            assert other.read_bytes() == second_before
            initial_input_ready(terminal, receipts / second, second, offset)
            assert other.read_bytes() == second_before + b'R'
            os.write(terminal.fd, b'NEW')
            pump_until(terminal, lambda: other.read_bytes() == second_before + b'RNEW')
            assert_stays(terminal, receipt, data)
            assert_stays(terminal, other, second_before + b'RNEW')
            assert pane_run(url, cookie, second) == second_run
        elif mode == 'ack':
            pump_until(terminal, lambda: len(receipt.read_bytes()) > len(before))
            data = receipt.read_bytes()
            assert data.startswith(before) and len(shlex.split(data[len(before):].decode())) == 2
            gate.release.set()
            # A lost paste ACK may close the viewer. Both a visible result and
            # a typed exit report are valid places to expose unknown input.
            terminal.until(b'unknown', after, timeout=15)
            assert_stays(terminal, receipt, data)
            # Give a natural exit time to report its status. If the viewer is
            # still running, explicitly leave it through its normal key.
            restore_after_loss(terminal, baseline, attrs)
            assert pane_run(url, cookie, pane) == run and (receipts / pane / 'pid').read_text() == pane_pid
            pump_until(terminal, lambda: process_start(source) != source_start, timeout=5)
            print('ok private file transfer state: ack', flush=True)
            return
        if mode == 'ack_switch':
            assert pane_run(url, cookie, pane) == run and (receipts / pane / 'pid').read_text() == pane_pid
            leave(terminal, baseline, attrs)
            pump_until(terminal, lambda: process_start(source) != source_start, timeout=5)
            print('ok private file transfer state: ack_switch', flush=True)
            return
        if mode == 'release':
            saved_response(gate, state, paths[0].read_bytes())
            assert process_start(source) == source_start
            proc_status = Path(f'/proc/{source}/status').read_text()
            assert not any(line.startswith('State:') and 'Z' in line for line in proc_status.splitlines())
            first = gate
            gate = tap.hold_save(pane, nth=1)
            stack.callback(gate.release.set)
            first.release.set()
            pump_until(terminal, gate.held.is_set, timeout=20)
        saved_response(gate, state, paths[1].read_bytes())
        assert receipt.read_bytes() == before
        # EOF may leave a zombie until the next inspection or viewer exit.
        # Linux do_exit calls exit_files before exit_notify sets EXIT_ZOMBIE;
        # this single-threaded child does not share its files table. WSL2's
        # matching kernel source: https://raw.githubusercontent.com/microsoft/WSL2-Linux-Kernel/linux-msft-wsl-6.6.87.2/kernel/exit.c
        def no_reader_fds():
            proc = Path(f'/proc/{source}')
            try:
                if process_start(source) != source_start:
                    return True
                status = (proc / 'status').read_text()
                return any(line.startswith('State:') and line.split()[1] == 'Z'
                           for line in status.splitlines())
            except FileNotFoundError:
                return True
        if mode != 'cut':
            pump_until(terminal, no_reader_fds)
        os.write(terminal.fd, b'QUEUED')
        if mode == 'release':
            gate.release.set()
            terminal.until(b'Files: 2 saved', after, timeout=20)
            pump_until(terminal, lambda: b'QUEUED' in receipt.read_bytes())
            sent = receipt.read_bytes()[len(before):]
            assert sent.endswith(b'QUEUED')
            parsed = shlex.split(sent[:-len(b'QUEUED')].decode())
            assert len(parsed) == 2 and sent == quoted(parsed) + b'QUEUED'
            assert [Path(p).read_bytes() for p in parsed] == [p.read_bytes() for p in paths[:2]]
        elif mode == 'cut':
            gate.cut = True
            gate.release.set()
            terminal.until(b'Files:', after, timeout=20)
            try:
                pump_until(terminal, lambda: receipt.read_bytes().endswith(b'QUEUED'))
            except AssertionError as error:
                raise AssertionError(f'queued input did not arrive; receipt={receipt.read_bytes()!r}') from error
            data = receipt.read_bytes()[len(before):]
            assert data.endswith(b'QUEUED')
            parsed = shlex.split(data[:-len(b'QUEUED')].decode())
            assert len(parsed) == 1 and data == quoted(parsed) + b'QUEUED'
            assert Path(parsed[0]).read_bytes() == paths[0].read_bytes()
            lines = result_lines(terminal, paths[2])
            assert any('saved, pasted' in line for line in lines), lines
            assert any('save unknown' in line for line in lines), lines
            assert any('not sent' in line for line in lines), lines
            assert_stays(terminal, receipt, before + data)
            form(terminal, b'\x1b', EDITOR)
            form(terminal, b'\x1b', marker(pane))
        elif mode in ('cancel', 'deadline'):
            if mode == 'cancel':
                form_key(terminal, b'\x02f')
            terminal.until(b'Files:', after, timeout=25)
            pump_until(terminal, lambda: receipt.read_bytes() == before + b'QUEUED')
            gate.release.set()
            assert receipt.read_bytes() == before + b'QUEUED'
        elif mode == 'switch':
            observer = WebSocket(url, cookie.split('=', 1)[1])
            stack.callback(observer.socket.close)
            observer.subscribe(pane, run)
            assert observer.input(pane, run, b'OTHER')['accepted_bytes'] == 5
            pump_until(terminal, lambda: receipt.read_bytes() == before + b'OTHER')
            offset = form_key(terminal, b'\x02\t')
            terminal.until(marker(second), offset, timeout=20)
            other = receipts / second / 'received'
            assert other.read_bytes() == second_before
            initial_input_ready(terminal, receipts / second, second, offset)
            assert other.read_bytes() == second_before + b'R'
            old = other.read_bytes()
            os.write(terminal.fd, b'NEW')
            pump_until(terminal, lambda: other.read_bytes() == old + b'NEW')
            gate.release.set()
            assert_stays(terminal, receipt, before + b'OTHER')
            assert_stays(terminal, other, second_before + b'RNEW')
            assert pane_run(url, cookie, second) == second_run
        elif mode == 'restart':
            supervisor = WebSocket(url, cookie.split('=', 1)[1])
            stack.callback(supervisor.socket.close)
            supervisor.subscribe(pane, run)
            status, _, _ = fixture.http(url, 'POST', f'/api/v1/panes/{pane}/stop', cookie=cookie,
                                        extra_headers={'Soda-Connection-Id': supervisor.connection,
                                                       'Soda-Run-Id': run})
            assert status == 200
            assert fixture.http(url, 'POST', f'/api/v1/panes/{pane}/start', cookie=cookie)[0] == 200
            new_run = pane_run(url, cookie, pane)
            assert new_run != run
            pump_until(terminal, lambda: (receipts / pane / 'pid').read_text() != pane_pid)
            new_pid = (receipts / pane / 'pid').read_text()
            result_end = terminal.until(b"selected pane's run ended", after, timeout=20)
            visible = bytes(terminal.data[after:result_end])
            assert b'1 saved' in visible and b'1 unknown' in visible and b'1 unpasted' in visible, visible
            terminal.until(b'VIEWER_STATUS_', baseline, timeout=20)
            assert restore_after_loss(terminal, baseline, attrs) == 0
            gate.release.set()
            assert receipt.read_bytes() == before
            fixture.until(lambda: process_start(source) != source_start, timeout=5)
            fresh, fresh_attrs = stack.enter_context(outer(soda, ['--state-dir', str(proxy)],
                                                           root / 'viewer-restart.pid', root, env,
                                                           dimensions=DIMENSIONS))
            stack.enter_context(capture_failure(fresh, 'file-state-restart-fresh'))
            os.write(fresh.fd, b'\n')
            fresh_baseline = started(fresh, marker(pane))
            assert receipt.read_bytes() == before
            initial_input_ready(fresh, receipts / pane, pane, fresh_baseline)
            assert receipt.read_bytes() == before + b'R'
            os.write(fresh.fd, b'NEW')
            pump_until(fresh, lambda: receipt.read_bytes() == before + b'RNEW')
            assert_stays(fresh, receipt, before + b'RNEW')
            assert pane_run(url, cookie, pane) == new_run and (receipts / pane / 'pid').read_text() == new_pid
            leave(fresh, fresh_baseline, fresh_attrs)
            print('ok private file transfer state: restart', flush=True)
            return
        elif mode == 'lease':
            pump_until(terminal, lambda: tap.local_session is not None and tap.lease_peer in tap.connections)
            tap.connections[tap.lease_peer].shutdown(socket.SHUT_RDWR)
            unknown_end = terminal.until(b'unknown', after, timeout=20)
            visible = bytes(terminal.data[after:unknown_end])
            assert b'1 saved' in visible and b'1 unknown' in visible, visible
            gate.release.set()
            assert_stays(terminal, receipt, before)
            restore_after_loss(terminal, baseline, attrs)
            assert pane_run(url, cookie, pane) == run and (receipts / pane / 'pid').read_text() == pane_pid
            pump_until(terminal, lambda: process_start(source) != source_start, timeout=5)
            print('ok private file transfer state: lease', flush=True)
            return
        assert pane_run(url, cookie, pane) == run and (receipts / pane / 'pid').read_text() == pane_pid
        leave(terminal, baseline, attrs)
        pump_until(terminal, lambda: process_start(source) != source_start, timeout=5)
    print(f'ok private file transfer state: {mode}', flush=True)


def main(soda):
    fixture.binary = soda
    subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
    selected = os.environ.get('SODA_FILE_STATE_CASE', 'all')
    modes = ('release', 'cut', 'cancel', 'deadline', 'ack', 'switch', 'ack_switch', 'ack_switch_lost', 'source_cancel', 'restart', 'lease')
    assert selected == 'all' or selected in modes
    for mode in modes if selected == 'all' else (selected,):
        with tempfile.TemporaryDirectory(prefix=f'soda-file-state-{mode}-') as directory:
            exercise(soda, Path(directory), mode)


if __name__ == '__main__':
    soda, cli = (str(Path(arg).resolve(strict=True)) for arg in sys.argv[1:3])
    if len(sys.argv) == 4 and sys.argv[3] == '--isolated':
        main(soda)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
                        '--kill-child', '--mount-proc', '--propagation', 'private',
                        sys.executable, str(Path(__file__).resolve()), soda, cli, '--isolated'], check=True)
