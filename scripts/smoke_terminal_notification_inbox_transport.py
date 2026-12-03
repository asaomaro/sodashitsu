"""Exercise the ordinary local inbox across an isolated transparent Unix tap."""
from contextlib import ExitStack
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time

from smoke_notification_state import begin_report, browser
from smoke_terminal_agent_fork import LocalTap
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer
from smoke_terminal_notification_inbox import OPEN, drawn, focus
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_navigation import received, started
from smoke_terminal_viewer import fixture, login, management_tap
from smoke_terminal_waiting_decisions import DecisionReply
from smoke_terminal_waiting_notices import ready_tab
from smoke_terminal_zoom import send_when_ready
from smoke_web_preview_registration import pane


def inbox_requests(tap):
    return [(peer, row) for peer, row in tap.physical_commands
            if row.get('method') == 'notification_inbox_subscribe']


def main(soda, cli):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix='soda-inbox-transport-') as directory, ExitStack() as stack:
        root = Path(directory)
        alpha, beta, receipts = (root / name for name in ('alpha', 'beta', 'receipts'))
        for path in (alpha, beta, receipts):
            path.mkdir(mode=0o700)
        program = root / 'inner'
        program.write_text(INNER)
        program.chmod(0o700)
        env = {'PATH': '/usr/bin:/bin', 'HOME': directory, 'LANG': 'C.UTF-8',
               'TERM': 'xterm-256color', 'XDG_STATE_HOME': directory,
               'SODA_FIXTURE_RECEIPTS': str(receipts)}
        state = root / 'state'
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        author, target = pane(stack, url, token, alpha)
        _, other = pane(stack, url, token, beta)
        _, displayed = ready_tab(url, cookie, other['workspace_id'], beta, program)
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': displayed})
        _, probe = browser(stack, url, cookie)
        begin_report(cli, alpha, author, target, True, False)
        notice = probe('current', target)['notice']['notice_id']
        tap = stack.enter_context(management_tap(url, lambda origin: LocalTap(origin, state, root / 'proxy')))
        tap.capture_local_session = True
        with outer(soda, ['--state-dir', str(root / 'proxy')], root / 'viewer.pid', root, env,
                   dimensions=(90, 24)) as (terminal, attrs):
            os.write(terminal.fd, b'\n')
            start = started(terminal, marker(displayed))
            send_when_ready(terminal, receipts / displayed, b'A')
            os.write(terminal.fd, OPEN)
            end = drawn(terminal, start, 1)
            fixture.until(lambda: bool(inbox_requests(tap)) and tap.local_session is not None)
            old_peer, old_request = inbox_requests(tap)[-1]
            assert old_peer != tap.lease_peer and tap.lease_peer in tap.connections
            # A disconnected selection cannot receive a decision or Enter.
            before = probe('state', {})
            tap.connections[old_peer].shutdown(socket.SHUT_RDWR)
            os.write(terminal.fd, b'd\r\x1b[200~leak\x1b[201~')
            end = terminal.until(b'Reconnecting to the same tab', end)
            end = terminal.until(marker(displayed), end)
            assert probe('state', {}) == before and received(receipts / displayed) == b'A'
            os.write(terminal.fd, OPEN)
            end = drawn(terminal, end, 1)
            fixture.until(lambda: len(inbox_requests(tap)) >= 2)
            new_peer, new_request = inbox_requests(tap)[-1]
            assert new_peer != old_peer
            assert new_request['params']['watch_id'] != old_request['params']['watch_id']
            assert tap.lease_peer in tap.connections

            # Block confirmation while input and a paste arrive during restoration.
            gate = tap.hold_confirmation(target['pane_id'])
            first = len(tap.commands)
            os.write(terminal.fd, b'\r')
            assert gate.held.wait(5)
            try:
                os.write(terminal.fd, b'BEFORE_ACK\r\x1b[200~PASTE\x1b[201~')
                time.sleep(.15)
                assert not any(row.get('method') == 'pane_input' for row in tap.commands[first:])
            finally:
                gate.release.set()
            end = terminal.until(f"input {target['pane_id'][:8]}".encode(), end)
            fixture.until(lambda: focus(url, cookie) == target['pane_id'])
            terminal.until(b'\x1b[?25h', end)
            os.write(terminal.fd, b'printf safe > after-inbox-confirm\r')
            fixture.until((alpha / 'after-inbox-confirm').exists)
            assert received(receipts / displayed) == b'A'
            print('ok reconnect replaced inbox watch and fenced input before target confirmation', flush=True)
            leave(terminal, start, attrs)

        # A fresh ordinary TUI gives a fresh lease and a current waiting row.
        from smoke_agent_extra_detection import output
        output(author, target, ':\n')
        fixture.until(lambda: probe('current', target)['notice'] is None)
        begin_report(cli, alpha, author, target, False, False)
        notice = probe('current', target)['notice']['notice_id']
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': displayed})
        tap.local_session = None
        with outer(soda, ['--state-dir', str(root / 'proxy')], root / 'second.pid', root, env,
                   dimensions=(90, 24)) as (terminal, attrs):
            os.write(terminal.fd, b'\n')
            start = started(terminal, marker(displayed))
            send_when_ready(terminal, receipts / displayed, b'B')
            os.write(terminal.fd, OPEN)
            end = drawn(terminal, start, 1)
            fixture.until(lambda: tap.local_session is not None)
            gate = DecisionReply(tap.commands)
            tap.gate = gate
            try:
                os.write(terminal.fd, b'd')
                assert gate.held.wait(5)
                end = terminal.until(b'Outcome unknown', end)
                fixture.until(lambda: any(row['notice_id'] == notice and row['status'] == 'deferred'
                                          for row in probe('state', {})['notices']))
                os.write(terminal.fd, b'rdr')
                time.sleep(.15)
                writes = [row for row in tap.commands[gate.first:] if row.get('method') == 'notification_update']
                assert len(writes) == 1 and writes[0]['params']['notice_id'] == notice
            finally:
                gate.release.set()
            assert gate.sent.wait(5)
            end = terminal.until(b'd defer r/Delete resolve Enter open Esc close', len(terminal.data))
            os.write(terminal.fd, b'\x1b')
            terminal.until(marker(displayed), end)
            leave(terminal, start, attrs)

        tap.local_session = None
        with outer(soda, ['--state-dir', str(root / 'proxy')], root / 'third.pid', root, env,
                   dimensions=(90, 24)) as (terminal, attrs):
            os.write(terminal.fd, b'\n')
            start = started(terminal, marker(displayed))
            send_when_ready(terminal, receipts / displayed, b'C')
            os.write(terminal.fd, OPEN)
            end = drawn(terminal, start, 1)
            fixture.until(lambda: tap.local_session is not None)
            # Explicitly revoke the real issued session while the bootstrap lease is open.
            assert tap.lease_peer in tap.connections
            session_cookie = 'soda_rust_session=' + tap.local_session
            first = len(tap.commands)
            before_logout = probe('state', {})
            peer = inbox_requests(tap)[-1][0]
            assert fixture.http(url, 'POST', '/api/v1/logout', cookie=session_cookie)[0] == 200
            os.write(terminal.fd, b'r\r')
            fixture.until(lambda: peer in tap.closed_connections)
            terminal.until(b'VIEWER_STATUS_', end)
            attempted = [row for row in tap.commands[first:] if row.get('method') == 'notification_update']
            # A request may have been sent before the revocation reaches the
            # client. The independent authenticated observer checks acceptance.
            assert probe('state', {}) == before_logout
            assert probe('current', target)['notice']['notice_id'] == notice
            assert received(receipts / displayed) == b'ABC'
            print(f'ok logout closed the local connection; {len(attempted)} in-flight writes made no decision; independent login active', flush=True)


if __name__ == '__main__':
    paths = [str(Path(value).resolve(strict=True)) for value in sys.argv[1:3]]
    if '--isolated' in sys.argv[3:]:
        subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
        main(*paths)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
                        '--kill-child', '--mount-proc', '--propagation', 'private', sys.executable,
                        str(Path(__file__).resolve()), *paths, '--isolated'], check=True)
