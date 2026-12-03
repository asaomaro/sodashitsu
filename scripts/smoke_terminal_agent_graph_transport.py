#!/usr/bin/python3
"""Fault-injected graph window over the ordinary local TUI's physical transport.

The transparent local tap is a test fixture; observations of input delivery are
made at the two actual child PTYs. Run only with an isolated state and binaries.
"""
from contextlib import ExitStack
import os
import socket
import termios
import threading
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from smoke_terminal_agent_fork import LocalTap
from smoke_terminal_agent_graph import (DIMENSIONS, FORM_HELP, GRAPH_HELP, WINDOW_CLOSE,
    ObserverWebSocket, capture_failure, choose, close_to_current_graph,
    form_with, identity, open_current_form, settings, until_bytes)
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import outer, pane_run
from smoke_terminal_input import BEGIN_PASTE, END_PASTE, create_pane
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_navigation import received, started
from smoke_terminal_viewer import fixture, login, management_tap, query_session, screen
from native_ws import WebSocket
from smoke_terminal_zoom import send_when_ready
from smoke_terminal_waiting_decisions import DecisionReply


class GraphUpdateRequest:
    """Hold a single physical parent's update before the server sees it."""
    def __init__(self):
        self.id = None
        self.held = threading.Event()
        self.release = threading.Event()
        self.replied = threading.Event()

    def takes(self, packet):
        if packet.get('method') == 'graph_links_update':
            self.id = packet['id']
            return True
        return False


class GraphUpdateReply(DecisionReply):
    def __init__(self, tap, peer):
        super().__init__(tap.commands)
        self.tap = tap
        self.connection = peer
        self.physical_first = len(tap.physical_commands)

    def takes(self, packet):
        return any(peer == self.connection and row.get('method') == 'graph_links_update'
                   and row.get('id') == packet.get('id')
                   for peer, row in self.tap.physical_commands[self.physical_first:])


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix='soda-graph-transport-') as directory, ExitStack() as stack:
        root = Path(directory)
        state, proxy, receipts = root / 'state', root / 'proxy', root / 'receipts'
        receipts.mkdir(mode=0o700)
        projects = [root / 'alpha', root / 'beta']
        for project in projects:
            project.mkdir(mode=0o700)
        program = root / 'inner'
        program.write_text(INNER.replace('tty.setraw(0)',
            '(record / "pid").write_text(str(os.getpid()))\ntty.setraw(0)\nos.write(1, b"\\x1b[?2004h\\x1b[?1000h\\x1b[?1006h")'))
        program.chmod(0o700)
        env = {'PATH': '/usr/bin:/bin', 'HOME': directory, 'TMPDIR': directory,
               'LANG': 'C.UTF-8', 'TERM': 'xterm-256color', 'XDG_STATE_HOME': directory,
               'SODA_FIXTURE_RECEIPTS': str(receipts)}
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, projects[0], program)
        target, target_run = create_pane(url, cookie, projects[1], program)
        for pane in (first, target):
            fixture.until((receipts / pane / 'received').is_file)
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': first})
        tap = stack.enter_context(management_tap(url, lambda origin: LocalTap(origin, state, proxy)))
        tap.capture_local_session = True
        with outer(soda, ['--state-dir', str(proxy)], root / 'viewer.pid', root, env,
                   dimensions=DIMENSIONS) as (terminal, attrs), capture_failure(terminal, 'transport'):
            os.write(terminal.fd, b'\n')
            start = started(terminal, marker(first))
            send_when_ready(terminal, receipts / first, b'A')
            _, lines = identity(terminal, (first, target))
            # The held reply belongs to the graph parent's exact physical WS
            # and request id. An independent observer reads the saved revision.
            parents = [(peer, row) for peer, row in tap.physical_commands
                       if row.get('method') == 'graph_screen_read']
            assert parents
            parent_peer = parents[-1][0]
            observer = ObserverWebSocket(url, query_session(cookie))
            stack.callback(observer.socket.close)
            initial = settings(observer, 200)
            assert not initial['paused']
            initial_input = {pane: received(receipts / pane) for pane in (first, target)}
            first_cancel = len(tap.physical_commands)
            open_current_form(terminal, b'p')
            close_to_current_graph(terminal, 'Current active')
            assert settings(observer, 203) == initial
            assert not any(row.get('method') == 'graph_links_update'
                           for _, row in tap.physical_commands[first_cancel:])
            assert all(received(receipts / pane) == value for pane, value in initial_input.items())

            # Hold the actual UI request, then advance its base revision via an
            # independent normal client before forwarding the stale request.
            form = open_current_form(terminal, b'p')
            request_gate = GraphUpdateRequest()
            tap.confirm_gate = request_gate
            first_conflict = len(tap.physical_commands)
            os.write(terminal.fd, b'\r')
            assert request_gate.held.wait(5), 'stale graph update was not held'
            try:
                updates = [(peer, row) for peer, row in tap.physical_commands[first_conflict:]
                           if row.get('method') == 'graph_links_update']
                assert len(updates) == 1 and updates[0][0] == parent_peer
                assert updates[0][1]['id'] == request_gate.id
                assert updates[0][1]['params']['base_revision'] == initial['revision']
                advanced = observer.request(204, 'graph_links_update', {
                    'base_revision': initial['revision'],
                    'operations': [{'op': 'pause_all', 'paused': True}],
                }, maximum=128 * 1024)['result']
                assert advanced['revision'] == initial['revision'] + 1 and advanced['paused']
            finally:
                request_gate.release.set()
            conflict = terminal.until(b'conflict', form, timeout=15)
            completed = form_with(terminal, conflict, b'Confirm resume all')
            lines = screen(terminal.data[:completed], DIMENSIONS)['lines']
            assert any('Current: paused' in line for line in lines)
            assert any('Confirm resume all' in line for line in lines)
            time.sleep(.2)
            assert len([row for _, row in tap.physical_commands[first_conflict:]
                        if row.get('method') == 'graph_links_update']) == 1
            assert settings(observer, 205) == advanced
            assert all(received(receipts / pane) == value for pane, value in initial_input.items())
            restored = observer.request(206, 'graph_links_update', {
                'base_revision': advanced['revision'],
                'operations': [{'op': 'pause_all', 'paused': False}],
            }, maximum=128 * 1024)['result']
            assert not restored['paused'] and restored['revision'] == advanced['revision'] + 1
            close_to_current_graph(terminal, 'Current active')
            initial = settings(observer, 207)
            assert initial == restored
            form = open_current_form(terminal, b'p')
            gate_update = GraphUpdateReply(tap, parent_peer)
            tap.gate = gate_update
            try:
                os.write(terminal.fd, b'\r')
                assert gate_update.held.wait(5), 'graph update reply was not held'
                fixture.until(lambda: settings(observer, 201)['paused'])
                terminal.until(b'unknown', form, timeout=30)
                # Finish the legitimate settings readback and its redraw fence
                # before forwarding the stale update response.
                deadline = time.monotonic() + 8
                cursor = form
                while True:
                    remaining = deadline - time.monotonic()
                    assert remaining > 0, 'current paused form was not painted'
                    completed = terminal.until(FORM_HELP, cursor, timeout=remaining)
                    lines = screen(terminal.data[:completed], DIMENSIONS)['lines']
                    if (any('Current: paused' in line for line in lines)
                            and any('Confirm resume all' in line for line in lines)):
                        break
                    cursor = completed
                os.write(terminal.fd, b'rr')
                time.sleep(.2)
                writes = [(peer, row) for peer, row in tap.physical_commands[gate_update.physical_first:]
                          if row.get('method') == 'graph_links_update']
                assert len(writes) == 1 and writes[0][0] == parent_peer
                saved = settings(observer, 202)
                assert saved['paused'] and saved['revision'] == initial['revision'] + 1
                assert saved['links'] == initial['links']
            finally:
                gate_update.release.set()
            assert gate_update.sent.wait(5)
            lines = close_to_current_graph(terminal, 'Current paused')
            lines = choose(terminal, target, lines)
            before = {p: received(receipts / p) for p in (first, target)}
            gate = tap.hold_confirmation(target)
            offset = len(terminal.data)
            first_command = len(tap.physical_commands)
            # The tail belongs to the same outer-PTY read as the opening key.
            os.write(terminal.fd, b'\rOPEN_TAIL')
            assert gate.held.wait(5), 'window pane_confirm was not observed'
            try:
                os.write(terminal.fd, b'BEFORE_CONFIRM' + BEGIN_PASTE + b'EARLY' + END_PASTE)
                # A bounded observation interval lets both PTY readers drain;
                # no heading or server subscription is used as a readiness fence.
                time.sleep(.2)
                assert all(received(receipts / p) == before[p] for p in before)
                requests = [(peer, row) for peer, row in tap.physical_commands[first_command:]
                            if row.get('method') == 'pane_confirm' and row.get('id') == gate.id]
                assert len(requests) == 1
                child_peer = requests[0][0]
                assert not any(peer == child_peer and row.get('method') == 'pane_input'
                               for peer, row in tap.physical_commands[first_command:])
            finally:
                gate.release.set()
            assert gate.replied.wait(5)
            terminal.until(b'Live |', offset)
            terminal.until(marker(target), offset)
            send_when_ready(terminal, receipts / target, b'B')
            assert received(receipts / first) == before[first]
            assert received(receipts / target) == before[target] + b'B'
            # A split bracketed paste and an old SGR release must not leak into
            # either pane when the window closes. The close key and tail are one write.
            target_before = received(receipts / target)
            offset = len(terminal.data)
            os.write(terminal.fd, WINDOW_CLOSE + b'CLOSE_TAIL' + BEGIN_PASTE + b'PARTIAL')
            terminal.until(GRAPH_HELP, offset)
            os.write(terminal.fd, b'REMAINDER' + END_PASTE + b'\x1b[<0;5;5m')
            time.sleep(.2)
            assert received(receipts / first) == before[first]
            assert received(receipts / target) == target_before
            assert pane_run(url, cookie, first) == first_run
            assert pane_run(url, cookie, target) == target_run
            # Reopen a fresh physical window and cut precisely that child WS.
            offset = len(terminal.data)
            os.write(terminal.fd, b'\r')
            terminal.until(b'Live |', offset)
            terminal.until(marker(target), offset)
            send_when_ready(terminal, receipts / target, b'C')
            child_requests = [(peer, row) for peer, row in tap.physical_commands
                              if row.get('method') == 'pane_confirm'
                              and row.get('params', {}).get('pane_id') == target]
            assert len(child_requests) >= 2
            child_peer = child_requests[-1][0]
            assert child_peer != tap.lease_peer and child_peer in tap.connections
            before_cut = {p: received(receipts / p) for p in (first, target)}
            offset = len(terminal.data)
            tap.connections[child_peer].shutdown(socket.SHUT_RDWR)
            os.write(terminal.fd, b'CUT_INPUT' + BEGIN_PASTE + b'CUT_PASTE' + END_PASTE)
            fixture.until(lambda: child_peer in tap.closed_connections)
            terminal.until(GRAPH_HELP, offset)
            time.sleep(.2)
            assert all(received(receipts / p) == before_cut[p] for p in before_cut)

            # Another normal session must still reach this exact run after the cut.
            independent_cookie = login(url, token)
            independent = WebSocket(url, query_session(independent_cookie))
            stack.callback(independent.socket.close)
            independent.subscribe(target, target_run)
            assert independent.input(target, target_run, b'INDEPENDENT')['accepted_bytes'] == 11
            until_bytes(receipts / target / 'received', before_cut[target] + b'INDEPENDENT')
            assert pane_run(url, cookie, target) == target_run

            # Revoke the actual parent session last, while the graph is open.
            fixture.until(lambda: tap.local_session is not None and tap.lease_peer in tap.connections)
            first_logout = len(tap.physical_commands)
            session_cookie = 'soda_rust_session=' + tap.local_session
            assert fixture.http(url, 'POST', '/api/v1/logout', cookie=session_cookie)[0] == 200
            end = terminal.until(b'VIEWER_STATUS_', len(terminal.data))
            assert termios.tcgetattr(terminal.fd) == attrs
            assert not any(row.get('method') == 'pane_stop'
                           for _, row in tap.physical_commands[first_logout:])
            assert pane_run(url, independent_cookie, first) == first_run
            assert pane_run(url, independent_cookie, target) == target_run
            after = received(receipts / target)
            assert independent.input(target, target_run, b'AFTER_LOGOUT')['accepted_bytes'] == 12
            until_bytes(receipts / target / 'received', after + b'AFTER_LOGOUT')
            os.write(terminal.fd, b'shell\n')
            terminal.until(b'RESTORED_READ_shell', end)
        print('ok graph window confirmation and transition input boundaries', flush=True)


if __name__ == '__main__':
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    if len(sys.argv) == 3 and sys.argv[2] == '--isolated':
        subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
        main(binary)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
                        '--kill-child', '--mount-proc', '--propagation', 'private',
                        sys.executable, str(Path(__file__).resolve()), binary, '--isolated'], check=True)
