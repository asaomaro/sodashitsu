#!/usr/bin/python3
"""Graph-window image ACK and cancelled clipboard against private fixture data.

A fake wl-paste serves only the test PNG. Kitty capability replies are generated
by the outer PTY fixture; no host display or clipboard is accessed.
"""
from contextlib import ExitStack
import base64
import os
from pathlib import Path
import secrets
import select
import subprocess
import sys
import tempfile
import time

from native_ws import WebSocket
from smoke_terminal_agent_fork import LocalTap, LocalTapHandler
from smoke_terminal_agent_graph import (DIMENSIONS, GRAPH_HELP, WINDOW_CLOSE,
                                        capture_failure, choose, graph_frame, identity)
from smoke_terminal_clipboard import CONTROL_V, IMAGES, delay_upload
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_inline_images import KittyProbeOuter, NonceImageGate
from smoke_terminal_input import create_pane
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_navigation import received, started
from smoke_terminal_viewer import (Outer, fixture, login, management_tap, query_session,
                                   suspended_output, wait_for_panel)
from smoke_terminal_zoom import send_when_ready

ROOT = Path(__file__).resolve().parent.parent


class GraphKittyOuter(KittyProbeOuter):
    """Report the hidden cursor set by the ordinary outer wrapper."""
    def record(self, chunk):
        Outer.record(self, chunk)
        if not self.modes_sent and b'\x1b[?2004$p' in self.data:
            self.modes_sent = True
            os.write(self.fd, b'\x1b[?25;2$y\x1b[?1049;2$y\x1b[?2004;2$y')
        probe = self.data.find(b'\x1b_Ga=q,i=1,')
        if not self.kitty_sent and probe >= 0 and self.data.find(b'\x1b\\', probe) >= 0:
            self.kitty_sent = True
            os.write(self.fd, b'\x1b_Gi=1;OK\x1b\\')


class ClipboardTapHandler(LocalTapHandler):
    def request_seen(self, start, headers):
        super().request_seen(start, headers)
        if start.startswith(b'POST /api/v1/panes/') and b'/clipboard-image ' in start:
            self.server.clipboard_requests.append((self.client_address, start))


def clipboard_tap(origin, state, proxy):
    tap = LocalTap(origin, state, proxy)
    tap.clipboard_requests = []
    tap.RequestHandlerClass = ClipboardTapHandler
    return tap


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix='soda-graph-window-media-') as directory, ExitStack() as stack:
        root = Path(directory)
        state, proxy = root / 'state', root / 'proxy'
        alpha, image_project, receipts, tools = (root / n for n in ('alpha', 'image', 'receipts', 'bin'))
        for path in (alpha, image_project, receipts, tools):
            path.mkdir(mode=0o700)
        inner = root / 'inner'
        inner.write_text(INNER)
        inner.chmod(0o700)
        png = root / 'fixture.png'
        png.write_bytes(base64.b64decode(IMAGES['png']))
        helper = tools / 'wl-paste'
        helper.write_text('#!/usr/bin/python3\nimport os, sys\nfrom pathlib import Path\n'
            'assert "SODA_SESSION" not in os.environ\n'
            'if "--list-types" in sys.argv: os.write(1, b"image/png\\n")\n'
            f'else: os.write(1, Path({str(png)!r}).read_bytes())\n')
        helper.chmod(0o700)
        nonce = 'I' + secrets.token_hex(8)
        (image_project / 'nonce').write_text(nonce)
        (image_project / 'color').write_text('blue')
        env = {'PATH': f'{tools}:/usr/bin:/bin', 'HOME': directory, 'TMPDIR': directory,
               'LANG': 'C.UTF-8', 'TERM': 'xterm-kitty', 'SODA_TUI_IMAGES': 'auto',
               'WAYLAND_DISPLAY': 'fixture-only', 'XDG_RUNTIME_DIR': directory,
               'XDG_STATE_HOME': directory, 'SODA_FIXTURE_RECEIPTS': str(receipts)}
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        first, first_run = create_pane(url, cookie, alpha, inner)
        target, target_run = create_pane(url, cookie, image_project,
                                          ROOT / 'scripts/terminal_inline_image_fixture.py')
        fixture.until((receipts / first / 'received').is_file)
        fixture.until((image_project / 'received').is_file)
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': first})
        observer = WebSocket(url, query_session(cookie))
        stack.callback(observer.socket.close)
        observer.subscribe(target, target_run)
        wait_for_panel(observer, nonce + '_AFTER')
        tap = stack.enter_context(management_tap(url, lambda origin: clipboard_tap(origin, state, proxy)))
        pid = root / 'viewer.pid'
        with outer(soda, ['--state-dir', str(proxy)], pid, root, env,
                   dimensions=DIMENSIONS) as (plain, attrs):
            terminal = GraphKittyOuter(plain.fd)
            with capture_failure(terminal, 'window-media'):
                os.write(terminal.fd, b'\n')
                start = started(terminal, marker(first))
                assert terminal.modes_sent and terminal.kitty_sent
                send_when_ready(terminal, receipts / first, b'A')
                _, lines = identity(terminal, (first, target))
                choose(terminal, first, lines)
                offset = len(terminal.data)
                os.write(terminal.fd, b'\r')
                terminal.until(b'Live |', offset)
                terminal.until(marker(first), offset)
                send_when_ready(terminal, receipts / first, b'B')
                # The private helper returns a PNG; verify the actual path that
                # the selected raw PTY received and the exact stored bytes.
                os.write(terminal.fd, CONTROL_V)
                fixture.until(lambda: len(received(receipts / first)) > 2)
                first_expected = received(receipts / first)
                assert first_expected.startswith(b'AB')
                pasted = Path(os.fsdecode(first_expected[2:]))
                assert pasted.parent == state / 'clipboard-images'
                assert pasted.suffix == '.png' and pasted.read_bytes() == png.read_bytes()
                assert (image_project / 'received').read_bytes() == b''
                # Test the actual modified Alt+Escape encoding, then reopen and
                # use modified Ctrl+Enter to move the same run to its tab.
                offset = len(terminal.data)
                os.write(terminal.fd, b'\x1b[27;3u')
                _, lines = graph_frame(terminal, offset)
                choose(terminal, first, lines)
                offset = len(terminal.data)
                os.write(terminal.fd, b'\r')
                terminal.until(b'Live |', offset)
                terminal.until(marker(first), offset)
                send_when_ready(terminal, receipts / first, b'C')
                first_expected += b'C'
                offset = len(terminal.data)
                os.write(terminal.fd, b'\x1b[13;5u')
                heading = terminal.until(f'input {first[:8]}'.encode(), offset)
                terminal.until(marker(first), heading)
                send_when_ready(terminal, receipts / first, b'T')
                first_expected += b'T'
                assert received(receipts / first) == first_expected
                assert pane_run(url, cookie, first) == first_run
                _, lines = identity(terminal, (first, target))
                choose(terminal, target, lines)
                first_command = len(tap.physical_commands)
                gate = NonceImageGate(nonce + '_AFTER', (target, target_run), len(tap.commands))
                tap.gate = gate
                offset = len(terminal.data)
                os.write(terminal.fd, b'\r')
                assert gate.held.wait(10), 'graph window image commit was not held'
                try:
                    subscriptions = [(peer, row) for peer, row in tap.physical_commands[first_command:]
                                     if row.get('method') == 'pane_subscribe'
                                     and row.get('params', {}).get('pane_id') == target]
                    assert len(subscriptions) == 1 and subscriptions[0][1]['params'].get('inline_images') is True
                    peer = subscriptions[0][0]
                    assert gate.projection[:2] == (target, target_run)
                    with suspended_output(pid):
                        while select.select([terminal.fd], [], [], 0)[0]:
                            terminal.receive(.1, b'pre-fault drain')
                        stopped = len(terminal.data)
                        gate.release.set()
                        assert gate.sent.wait(3)
                        os.write(terminal.fd, b'BEFORE_PAINT')
                        assert not select.select([terminal.fd], [], [], .15)[0]
                        assert not any(p == peer and row.get('method') == 'pane_ack'
                                       and (row['params']['pane_id'], row['params']['run_id'],
                                            row['params']['sequence']) == gate.projection
                                       for p, row in tap.physical_commands[first_command:])
                        assert (image_project / 'received').read_bytes() == b''
                        assert received(receipts / first) == first_expected
                    image_at = terminal.until(b'\x1b_Ga=T,', stopped)
                    image_end = terminal.until(b'\x1b\\', image_at)
                    terminal.until(b'\x1b[?25h', image_end)
                    fixture.until(lambda: any(p == peer and row.get('method') == 'pane_ack'
                        and (row['params']['pane_id'], row['params']['run_id'], row['params']['sequence'])
                        == gate.projection for p, row in tap.physical_commands[first_command:]))
                finally:
                    gate.release.set()
                # An independently recorded input proves ownership is active.
                os.write(terminal.fd, b'x')
                fixture.until(lambda: (image_project / 'received').read_bytes() == b'x')
                assert received(receipts / first) == first_expected

                # Hold the real upload response after the private wl-paste helper
                # has produced bytes. Closing the window discards its eventual path.
                upload_first = len(tap.clipboard_requests)
                upload_gate = delay_upload(tap, target)
                before = len(tap.physical_commands)
                os.write(terminal.fd, CONTROL_V)
                assert upload_gate.held.wait(5) and upload_gate.response.startswith(b'HTTP/1.1 201')
                uploads = tap.clipboard_requests[upload_first:]
                assert len(uploads) == 1
                upload_peer, request = uploads[0]
                assert request.startswith(f'POST /api/v1/panes/{target}/clipboard-image '.encode())
                try:
                    offset = len(terminal.data)
                    os.write(terminal.fd, WINDOW_CLOSE + b'CLIPBOARD_TAIL')
                    terminal.until(GRAPH_HELP, offset)
                finally:
                    upload_gate.release.set()
                # Closing the window can cancel the HTTP caller before the
                # held response is sent. Observe the exact request's socket,
                # rather than requiring a response to a vanished client.
                fixture.until(lambda: upload_gate.sent.is_set() or upload_peer in tap.closed_connections,
                              timeout=5)
                if upload_gate.sent.is_set():
                    print('clipboard: late HTTP response sent', flush=True)
                else:
                    assert upload_peer in tap.closed_connections
                    print('clipboard: cancelled caller transport closed', flush=True)
                time.sleep(.2)
                assert (image_project / 'received').read_bytes() == b'x'
                assert received(receipts / first) == first_expected
                assert not any(p == peer and row.get('method') == 'pane_input'
                               for p, row in tap.physical_commands[before:])
                assert pane_run(url, cookie, target) == target_run
                assert pane_run(url, cookie, first) == first_run
                offset = len(terminal.data)
                os.write(terminal.fd, b'\x1b')
                terminal.until(GRAPH_HELP, offset)
                offset = len(terminal.data)
                os.write(terminal.fd, b'\x1b')
                terminal.until(marker(first), offset)
                send_when_ready(terminal, receipts / first, b'Z')
                leave(terminal, start, attrs)
        print('ok graph-window image write before ACK and delayed clipboard cancellation', flush=True)


if __name__ == '__main__':
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    if len(sys.argv) == 3 and sys.argv[2] == '--isolated':
        subprocess.run(['ip', 'link', 'set', 'lo', 'up'], check=True)
        main(binary)
    else:
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--net', '--pid', '--fork',
                        '--kill-child', '--mount-proc', '--propagation', 'private',
                        sys.executable, str(Path(__file__).resolve()), binary, '--isolated'], check=True)
