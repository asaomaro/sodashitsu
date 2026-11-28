#!/usr/bin/python3
"""Observe image commits and actual Kitty/Xterm pixels in isolated X11.

Requires absolute SODA_TEST_KITTY, SODA_TEST_XTERM, SODA_TEST_XVFB and
SODA_TEST_TUI_IMAGES_LOGDIR. The log directory survives failed assertions.
The explicit HTTP pane/tab cases record nonce-bearing commits and ACKs. The
ordinary soda entry uses the private Unix connection, so its ACK is not directly
observed here; its actual pixels and PTY input are checked independently.
SODA_TEST_TUI_IMAGES_ACK_ONLY=1 limits this test driver to the TTY ACK fault
case, for negative-control and restored-positive verification.
"""
from contextlib import ExitStack
import base64
import ctypes as c
import json
import re
import select
import struct
import zlib
import os
from pathlib import Path
import secrets
import subprocess
import sys
import tempfile
import time

from native_ws import WebSocket
from smoke_desktop_agent_sixel import color_count
from smoke_desktop_webview_ime import run_isolated_ime
from smoke_terminal_clipboard import terminate, x11
from smoke_terminal_input import create_pane
from smoke_terminal_cycle import edit
from smoke_terminal_reconnect import reconnect_tap
from smoke_terminal_viewer import (CommitGate, Outer, fixture, login, outer, query_session,
                                   suspended_output, wait_for_panel)

ROOT = Path(__file__).resolve().parents[1]


def terminal_environment(display, home, **extra):
    # Never pass credentials, multiplexers, or Sodashitsu settings from the
    # invoking session to either the emulator or the product under test.
    env = {'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8', 'HOME': str(home),
           'DISPLAY': display['DISPLAY'], 'XAUTHORITY': display['XAUTHORITY'],
           'LIBGL_ALWAYS_SOFTWARE': '1'}
    for name in ('TERMINFO', 'XAPPLRESDIR', 'LD_LIBRARY_PATH'):
        if name in os.environ:
            env[name] = os.environ[name]
    env.update(extra)
    return env


def required_path(name, directory=False):
    value = Path(os.environ[name])
    assert value.is_absolute() and (value.is_dir() if directory else value.is_file()), (name, value)
    return value


def capture(path):
    import gi
    gi.require_version('Gdk', '3.0')
    from gi.repository import Gdk
    root = Gdk.get_default_root_window()
    image = Gdk.pixbuf_get_from_window(root, 0, 0, root.get_width(), root.get_height())
    assert image is not None
    image.savev(str(path), 'png', [], [])
    return image


class NonceImageGate(CommitGate):
    def __init__(self, marker, target, first_request):
        super().__init__(marker, False, False, first_request)
        self.target = target

    def takes(self, packet):
        if (packet.get('pane_id'), packet.get('run_id')) != self.target:
            return False
        return super().takes(packet) and bool(packet.get('graphics', {}).get('assets'))


class KittyProbeOuter(Outer):
    """Reply only to this fixture's actual terminal capability queries."""
    def __init__(self, fd):
        super().__init__(fd)
        self.modes_sent = False
        self.kitty_sent = False

    def record(self, chunk):
        super().record(chunk)
        if not self.modes_sent and b'\x1b[?2004$p' in self.data:
            self.modes_sent = True
            os.write(self.fd, b'\x1b[?25;1$y\x1b[?1049;2$y\x1b[?2004;2$y')
        probe = self.data.find(b'\x1b_Ga=q,i=1,')
        if not self.kitty_sent and probe >= 0 and self.data.find(b'\x1b\\', probe) >= 0:
            self.kitty_sent = True
            os.write(self.fd, b'\x1b_Gi=1;OK\x1b\\')


def tty_ack_fault(soda, root, evidence, url, operator):
    """A stopped TTY must delay ACK for the actual graphics-bearing frame."""
    project = root / 'tty-ack-fault'
    project.mkdir()
    nonce = 'I' + secrets.token_hex(8)
    (project / 'nonce').write_text(nonce)
    (project / 'color').write_text('blue')
    cookie = login(url, operator)
    pane, run = create_pane(url, cookie, project, ROOT / 'scripts/terminal_inline_image_fixture.py')
    trace = None
    with ExitStack() as stack:
        supervisor = WebSocket(url, query_session(cookie))
        stack.callback(supervisor.socket.close)
        supervisor.subscribe(pane, run)
        wait_for_panel(supervisor, nonce + '_AFTER')
        tap = stack.enter_context(reconnect_tap(url))
        gate = NonceImageGate(nonce + '_AFTER', (pane, run), len(tap.commands))
        tap.gate = gate
        pid_path = root / 'tty-ack-fault.pid'
        try:
            with outer(str(soda), tap.url, pane, login(url, operator), pid_path,
                       interactive=True, extra_env={'TERM': 'xterm-kitty', 'SODA_TUI_IMAGES': 'auto'},
                       trace_factory=KittyProbeOuter) as (trace, _attrs):
                trace.until(b'\x1b[?2004$p')
                probe = trace.until(b'\x1b_Ga=q,i=1,')
                trace.until(b'\x1b\\', probe)
                assert trace.modes_sent and trace.kitty_sent
                assert gate.held.wait(10), 'nonce image commit not held'
                assert any(item.get('method') == 'pane_subscribe' and
                           item['params'].get('inline_images') is True and
                           item['params'].get('pane_id') == pane for item in tap.commands)
                with suspended_output(pid_path):
                    # Drain everything produced before the output stop.
                    while select.select([trace.fd], [], [], 0)[0]:
                        trace.receive(.1, b'pre-fault drain')
                    stopped_at = len(trace.data)
                    gate.release.set()
                    assert gate.sent.wait(3), 'held image commit was not sent'
                    assert not select.select([trace.fd], [], [], .15)[0], 'TTY output continued while stopped'
                    assert len(trace.data) == stopped_at and not tap.acked(gate), 'image ACK preceded TTY write'
                image_at = trace.until(b'\x1b_Ga=T,', stopped_at)
                image_end = trace.until(b'\x1b\\', image_at)
                cursor_end = trace.until(b'\x1b[?25h', image_end)
                assert stopped_at < image_at < image_end < cursor_end
                fixture.until(lambda: tap.acked(gate), timeout=3)
                os.write(trace.fd, b'\x02q')
                trace.until(b'VIEWER_STATUS_0', cursor_end)
                (evidence / 'tty-ack-fault.json').write_text(json.dumps({
                    'pane': pane, 'run': run, 'nonce': nonce, 'sequence': gate.projection[2],
                    'stopped_at': stopped_at, 'image_at': image_at, 'image_end': image_end,
                    'cursor_end': cursor_end, 'commands': tap.commands}, indent=2))
        finally:
            (evidence / 'tty-ack-fault-commands.json').write_text(json.dumps(tap.commands, indent=2))
            if trace is not None:
                (evidence / 'tty-ack-fault.tty').write_bytes(trace.data)


def red_png():
    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    raw = b''.join(b'\0' + bytes((255, 0, 0)) * 16 for _ in range(16))
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 16, 16, 8, 2, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b''))


def caller_wrapper(root, terminal, command):
    # This process retains the actual outer TTY and its primary buffer while
    # the child temporarily owns the alternate buffer.
    primary = (b'\x1b_Ga=T,f=100,t=d,i=2,c=4,r=2;' + base64.b64encode(red_png()) + b'\x1b\\'
               if terminal == 'kitty' else
               b'\x1bPq#3;2;100;0;0#3' + b'!64~-' * 8 + b'\x1b\\')
    wrapper = root / ('wrapper-' + terminal)
    wrapper.write_text("#!/usr/bin/python3\n" +
        "import os, subprocess, time\nfrom pathlib import Path\n" +
        f"root=Path({str(root)!r})\n" +
        f"os.write(1, b'\\x1b[2J\\x1b[3;3H' + {primary!r} + b'\\x1b[10;1H\\x1b[38;2;0;255;0mCALLER-{secrets.token_hex(8)}\\x1b[0m\\x1b[12;1H')\n" +
        "(root/'caller-ready').touch()\n" +
        "while not (root/'caller-go').exists(): time.sleep(.02)\n" +
        f"result=subprocess.run({command!r})\n" +
        "(root/'caller-exit').write_text(str(result.returncode))\n" +
        "while True: time.sleep(1)\n")
    wrapper.chmod(0o700)
    return wrapper


def focus_window(title):
    found = [None]
    def lookup():
        result = subprocess.run(['xwininfo', '-root', '-tree'], capture_output=True, text=True, check=True)
        match = re.search(r'(?m)^\s*(0x[0-9a-f]+) "' + re.escape(title) + r'"', result.stdout)
        if match:
            found[0] = int(match.group(1), 16)
        return found[0] is not None
    fixture.until(lookup, timeout=10)
    x = c.CDLL('libX11.so.6')
    x.XOpenDisplay.argtypes, x.XOpenDisplay.restype = [c.c_char_p], c.c_void_p
    x.XSetInputFocus.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_ulong]
    x.XSync.argtypes = [c.c_void_p, c.c_int]
    x.XCloseDisplay.argtypes = [c.c_void_p]
    display = x.XOpenDisplay(None)
    assert display
    x.XSetInputFocus(display, found[0], 2, 0)
    x.XSync(display, 0)
    x.XCloseDisplay(display)
    return found[0]


def resize_window(window, width, height):
    x = c.CDLL('libX11.so.6')
    x.XOpenDisplay.argtypes, x.XOpenDisplay.restype = [c.c_char_p], c.c_void_p
    x.XResizeWindow.argtypes = [c.c_void_p, c.c_ulong, c.c_uint, c.c_uint]
    x.XGetGeometry.argtypes = [c.c_void_p, c.c_ulong, c.POINTER(c.c_ulong), c.POINTER(c.c_int),
                               c.POINTER(c.c_int), c.POINTER(c.c_uint), c.POINTER(c.c_uint),
                               c.POINTER(c.c_uint), c.POINTER(c.c_uint)]
    x.XSync.argtypes = [c.c_void_p, c.c_int]
    x.XCloseDisplay.argtypes = [c.c_void_p]
    display = x.XOpenDisplay(None)
    assert display
    x.XResizeWindow(display, window, width, height)
    x.XSync(display, 0)
    def changed():
        root = c.c_ulong()
        left, top = c.c_int(), c.c_int()
        w, h, border, depth = c.c_uint(), c.c_uint(), c.c_uint(), c.c_uint()
        assert x.XGetGeometry(display, window, c.byref(root), c.byref(left), c.byref(top),
                              c.byref(w), c.byref(h), c.byref(border), c.byref(depth))
        return (w.value, h.value) == (width, height)
    fixture.until(changed, timeout=5)
    x.XCloseDisplay(display)


def press(symbol, control=False, shift=False):
    x, xt = c.CDLL('libX11.so.6'), c.CDLL('libXtst.so.6')
    x.XOpenDisplay.argtypes, x.XOpenDisplay.restype = [c.c_char_p], c.c_void_p
    x.XKeysymToKeycode.argtypes, x.XKeysymToKeycode.restype = [c.c_void_p, c.c_ulong], c.c_ubyte
    x.XSync.argtypes = [c.c_void_p, c.c_int]
    x.XCloseDisplay.argtypes = [c.c_void_p]
    xt.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
    display = x.XOpenDisplay(None)
    assert display
    try:
        def send(sym, down):
            code = x.XKeysymToKeycode(display, sym)
            assert code and xt.XTestFakeKeyEvent(display, code, down, 0)
        if control:
            send(0xffe3, 1)
        if shift:
            send(0xffe1, 1)
        send(symbol, 1)
        send(symbol, 0)
        if shift:
            send(0xffe1, 0)
        if control:
            send(0xffe3, 0)
        x.XSync(display, 0)
    finally:
        x.XCloseDisplay(display)


def pixels(evidence, label, color, minimum=40, maximum=None):
    path = evidence / (label + '.png')
    result = [0]
    def check():
        result[0] = color_count(capture(path), color)
        return result[0] >= minimum and (maximum is None or result[0] <= maximum)
    fixture.until(check, timeout=10)
    return result[0]


def color_bounds(path, color):
    image = capture(path)
    data, stride, channels = image.get_pixels(), image.get_rowstride(), image.get_n_channels()
    bounds = [image.get_width(), image.get_height(), 0, 0]
    count = 0
    for y in range(image.get_height()):
        for x in range(image.get_width()):
            offset = y * stride + x * channels
            if all(abs(data[offset + i] - color[i]) <= 1 for i in range(3)):
                count += 1
                bounds = [min(bounds[0], x), min(bounds[1], y), max(bounds[2], x), max(bounds[3], y)]
    assert count >= 40, (path, color, count)
    return bounds


def assert_marker_pixels(hole_path, cleared_path, bounds):
    import gi
    gi.require_version('GdkPixbuf', '2.0')
    from gi.repository import GdkPixbuf
    hole = GdkPixbuf.Pixbuf.new_from_file(str(hole_path))
    a = hole.get_pixels()
    channels = hole.get_n_channels()
    left, top, right, bottom = bounds
    # The first cell was deliberately overwritten with X. Excluding it makes
    # the changed pixels in the surviving placement evidence of the marker.
    left += max(1, (right - left + 1) // 4)
    deadline = time.monotonic() + 10
    while True:
        cleared = capture(cleared_path)
        assert (hole.get_width(), hole.get_height(), channels) == (
            cleared.get_width(), cleared.get_height(), cleared.get_n_channels())
        b = cleared.get_pixels()
        changed = sum(a[y * hole.get_rowstride() + x * channels:y * hole.get_rowstride() + x * channels + 3] !=
                      b[y * cleared.get_rowstride() + x * channels:y * cleared.get_rowstride() + x * channels + 3]
                      for y in range(top, bottom + 1) for x in range(left, right + 1))
        if changed >= 2:
            return changed
        assert time.monotonic() < deadline, f'partial image marker has no visible pixels: {bounds}, {changed}'
        time.sleep(.01)


def release_commit(tap, gate):
    assert gate.held.wait(10), 'expected nonce commit was not received'
    assert not tap.acked(gate), 'ACK preceded release of commit'
    gate.release.set()
    assert gate.sent.wait(5)
    fixture.until(lambda: tap.acked(gate), timeout=10)


def scenario(soda, terminal, binary, display, root, evidence, url, operator, pane, run, nonce, project, interactive, supervisor, supervisor_cookie):
    cookie = login(url, operator)
    label = terminal + ('-input' if interactive else '-view')
    title = 'soda-images-' + secrets.token_hex(8)
    for name in ('caller-ready', 'caller-go', 'caller-exit'):
        (root / name).unlink(missing_ok=True)
    with reconnect_tap(url) as tap:
        gate = NonceImageGate(nonce + '_AFTER', (pane, run), len(tap.commands))
        tap.gate = gate
        command = [str(soda), 'tui', *(['--input'] if interactive else []), '--url', tap.url, '--pane', pane]
        wrapper = caller_wrapper(root, terminal, command)
        if terminal == 'kitty':
            args = [str(binary), '--config', 'NONE', '-o', 'linux_display_server=x11',
                    '-o', 'confirm_os_window_close=0', '--title', title, str(wrapper)]
        else:
            args = [str(binary), '-title', title, '-xrm', '*decTerminalID: vt340', '-xrm', '*sixelScrolling: true',
                    '-xrm', '*allowWindowOps: true', '-e', str(wrapper)]
        env = terminal_environment(display, root, SODA_SESSION=query_session(cookie),
                                   **({'SODA_TUI_IMAGES': 'sixel'} if terminal == 'xterm' else {}))
        observations = []
        with (evidence / (label + '.log')).open('wb') as log:
            process = subprocess.Popen(args, cwd=root, env=env, stdout=log, stderr=log)
            try:
                fixture.until(lambda: (root / 'caller-ready').exists(), timeout=10)
                focus_window(title)
                pixels(evidence, label + '-caller-before', (255, 0, 0))
                pixels(evidence, label + '-caller-before-green', (0, 255, 0))
                (root / 'caller-go').touch()
                release_commit(tap, gate)
                pixels(evidence, label + '-initial', (0, 0, 255))
                pixels(evidence, label + '-initial-no-caller-red', (255, 0, 0), 0, 0)
                initial_bounds = color_bounds(evidence / (label + '-initial-bounds.png'), (0, 0, 255))
                before = (project / 'received').read_bytes()
                if interactive:
                    for key, suffix, color in [('r', '_REDRAW_AFTER', (0, 0, 255)),
                                               ('h', '_HOLE', 'hole'),
                                               ('c', '_CLEARED', None),
                                               ('r', '_REDRAW_AFTER', (0, 0, 255)),
                                               ('a', '_ALT_AFTER', (255, 0, 0)),
                                               ('n', '_NORMAL', (0, 0, 255))]:
                        gate = (NonceImageGate(nonce + suffix, (pane, run), len(tap.commands)) if color else
                                CommitGate(nonce + suffix, False, False, len(tap.commands)))
                        tap.gate = gate
                        press(ord(key))
                        before += key.encode()
                        fixture.until(lambda: (project / 'received').read_bytes() == before, timeout=10)
                        release_commit(tap, gate)
                        if color == 'hole':
                            # One overwritten cell leaves a partial placement;
                            # save the actual marker screen and reject old pixels.
                            pixels(evidence, label + '-hole-marker', (0, 0, 255), 0, 0)
                        elif color:
                            pixels(evidence, label + '-' + suffix.lstrip('_'), color)
                            if color == (0, 0, 255):
                                pixels(evidence, label + '-' + suffix.lstrip('_') + '-no-red', (255, 0, 0), 0, 0)
                        else:
                            pixels(evidence, label + '-cleared', (0, 0, 255), 0, 0)
                            pixels(evidence, label + '-cleared-no-red', (255, 0, 0), 0, 0)
                            assert_marker_pixels(evidence / (label + '-hole-marker.png'),
                                                 evidence / (label + '-cleared.png'), initial_bounds)
                        observations.append({'marker': nonce + suffix, 'sequence': gate.projection[2]})
                else:
                    press(ord('r'))
                    time.sleep(.5)
                    assert (project / 'received').read_bytes() == before, 'view-only forwarded input'
                gate = NonceImageGate(nonce + ('_NORMAL' if interactive else '_AFTER'),
                                      (pane, run), len(tap.commands))
                tap.gate = gate
                old_connections = len(tap.sockets)
                tap.disconnect_viewer()
                release_commit(tap, gate)
                assert len(tap.sockets) > old_connections, 'viewer did not reconnect'
                pixels(evidence, label + '-reconnected', (0, 0, 255))
                observations.append({'marker': 'reconnect', 'sequence': gate.projection[2]})
                if interactive:
                    authority = WebSocket(url, query_session(supervisor_cookie))
                    try:
                        authority.state()
                        status, _, body = fixture.http(url, 'POST', f'/api/v1/panes/{pane}/stop', cookie=supervisor_cookie,
                            extra_headers={'Soda-Connection-Id': authority.connection, 'Soda-Run-Id': run})
                        (evidence / (label + '-stop-response.json')).write_text(json.dumps({
                            'status': status, 'body': body}, indent=2))
                        assert status == 200, (status, body)
                    finally:
                        authority.socket.close()
                else:
                    press(ord('b'), control=True)
                    press(ord('q'))
                fixture.until(lambda: (root / 'caller-exit').exists(), timeout=10)
                assert (root / 'caller-exit').read_text() == '0'
                pixels(evidence, label + '-caller-after', (255, 0, 0))
                pixels(evidence, label + '-caller-green', (0, 255, 0))
                pixels(evidence, label + '-caller-no-blue', (0, 0, 255), 0, 0)
                if interactive:
                    status, _, body = fixture.http(url, 'POST', f'/api/v1/panes/{pane}/start', cookie=cookie)
                    assert status == 200, (status, body)
                    status, _, current = fixture.http(url, 'GET', f'/api/v1/panes/{pane}/status', cookie=cookie)
                    assert status == 200 and current['run_id'] != run
                (evidence / (label + '-observation.json')).write_text(json.dumps({
                    'pane': pane, 'run': run, 'nonce': nonce, 'initial_sequence': gate.projection[2],
                    'updates': observations, 'commands': tap.commands,
                }, indent=2))
            finally:
                (evidence / (label + '-commands.json')).write_text(json.dumps(tap.commands, indent=2))
                terminate(process)


def tab_scenario(soda, terminal, binary, display, root, evidence, url, operator):
    label = terminal + '-tab'
    title = 'soda-tab-' + secrets.token_hex(8)
    projects = [root / (label + '-left'), root / (label + '-right')]
    nonces = ['I' + secrets.token_hex(8), 'I' + secrets.token_hex(8)]
    for project, nonce, color in zip(projects, nonces, ('blue', 'red'), strict=True):
        project.mkdir()
        (project / 'nonce').write_text(nonce)
        (project / 'color').write_text(color)
    cookie = login(url, operator)
    program = ROOT / 'scripts/terminal_inline_image_fixture.py'
    left = create_pane(url, cookie, projects[0], program)
    result = edit(url, cookie, {'op': 'split_pane', 'pane_id': left[0], 'direction': 'right',
        'ratio': 0.5, 'cwd': str(projects[1]), 'shell': str(program)})
    right_pane = result['pane_id']
    code, _, current = fixture.http(url, 'GET', f'/api/v1/panes/{right_pane}/status', cookie=cookie)
    assert code == 200 and current['status'] == 'running'
    right = (right_pane, current['run_id'])
    edit(url, cookie, {'op': 'focus_pane', 'pane_id': left[0]})
    supervisors = []
    with ExitStack() as stack:
        for target, nonce in zip((left, right), nonces, strict=True):
            ws = WebSocket(url, query_session(cookie))
            stack.callback(ws.socket.close)
            ws.subscribe(*target)
            wait_for_panel(ws, nonce + '_AFTER')
            supervisors.append(ws)
        state_snapshot = supervisors[0].state()['snapshot']
        tab = next(tab['id'] for workspace in state_snapshot['workspaces'] for tab in workspace['tabs']
                   if any(pane['id'] == left[0] for pane in tab['panes']))
        tap = stack.enter_context(reconnect_tap(url))
        first = NonceImageGate(nonces[0] + '_AFTER', left, len(tap.commands))
        tap.gate = first
        command = [str(soda), 'tui', '--input', '--url', tap.url, '--tab', tab]
        for name in ('caller-ready', 'caller-go', 'caller-exit'):
            (root / name).unlink(missing_ok=True)
        wrapper = caller_wrapper(root, terminal, command)
        if terminal == 'kitty':
            args = [str(binary), '--config', 'NONE', '-o', 'linux_display_server=x11',
                    '-o', 'confirm_os_window_close=0', '--title', title, str(wrapper)]
        else:
            args = [str(binary), '-title', title, '-xrm', '*decTerminalID: vt340', '-xrm', '*sixelScrolling: true',
                    '-xrm', '*allowWindowOps: true', '-e', str(wrapper)]
        env = terminal_environment(display, root, SODA_SESSION=query_session(login(url, operator)),
                                   **({'SODA_TUI_IMAGES': 'sixel'} if terminal == 'xterm' else {}))
        with (evidence / (label + '.log')).open('wb') as log:
            child = subprocess.Popen(args, cwd=root, env=env, stdout=log, stderr=log)
            try:
                fixture.until(lambda: (root / 'caller-ready').exists(), timeout=10)
                window = focus_window(title)
                pixels(evidence, label + '-caller-before-red', (255, 0, 0))
                pixels(evidence, label + '-caller-before-green', (0, 255, 0))
                (root / 'caller-go').touch()
                assert first.held.wait(10), 'first pane image commit missing'
                second = NonceImageGate(nonces[1] + '_AFTER', right, len(tap.commands))
                tap.gate = second
                release_commit(tap, first)
                release_commit(tap, second)
                pixels(evidence, label + '-blue', (0, 0, 255))
                pixels(evidence, label + '-red', (255, 0, 0))
                blue = color_bounds(evidence / (label + '-both.png'), (0, 0, 255))
                red = color_bounds(evidence / (label + '-both.png'), (255, 0, 0))
                assert blue[2] < red[0], (blue, red)
                # No inner PTY input or output occurs here: images must return after outer resize.
                resize_window(window, 850, 640)
                pixels(evidence, label + '-resize-blue', (0, 0, 255))
                pixels(evidence, label + '-resize-red', (255, 0, 0))
                press(ord('b'), control=True)
                press(0xff09)  # Tab selects the other pane.
                # Both panes already have ACKed projections; switching focus
                # redraws locally and does not issue a new confirm or ACK.
                time.sleep(.25)
                gate = NonceImageGate(nonces[1] + '_REDRAW_AFTER', right, len(tap.commands))
                tap.gate = gate
                press(ord('r'))
                fixture.until(lambda: (projects[1] / 'received').read_bytes() == b'r', timeout=10)
                assert (projects[0] / 'received').read_bytes() == b''
                release_commit(tap, gate)
                pixels(evidence, label + '-selected-red', (255, 0, 0))
                # Force the real viewer connection down and wait for its new image commit.
                recovery = NonceImageGate(nonces[0] + '_AFTER', left, len(tap.commands))
                tap.gate = recovery
                count = len(tap.sockets)
                tap.disconnect_viewer()
                release_commit(tap, recovery)
                assert len(tap.sockets) > count
                pixels(evidence, label + '-reconnected-blue', (0, 0, 255))
                pixels(evidence, label + '-reconnected-red', (255, 0, 0))
                press(ord('b'), control=True)
                press(ord('q'))
                fixture.until(lambda: (root / 'caller-exit').exists(), timeout=10)
                assert (root / 'caller-exit').read_text() == '0'
                pixels(evidence, label + '-caller-after', (255, 0, 0))
                pixels(evidence, label + '-caller-green', (0, 255, 0))
                pixels(evidence, label + '-caller-no-blue', (0, 0, 255), 0, 0)
                (evidence / (label + '-observation.json')).write_text(json.dumps({
                    'targets': [left, right], 'nonces': nonces, 'blue_bounds': blue,
                    'red_bounds': red, 'commands': tap.commands}, indent=2))
            finally:
                (evidence / (label + '-commands.json')).write_text(json.dumps(tap.commands, indent=2))
                terminate(child)


def text_only_scenario(soda, terminal, binary, display, root, evidence, url, operator, mode):
    label = terminal + '-text-' + mode
    project = root / label
    project.mkdir()
    nonce = 'I' + secrets.token_hex(8)
    (project / 'nonce').write_text(nonce)
    (project / 'color').write_text('blue')
    cookie = login(url, operator)
    pane, run = create_pane(url, cookie, project, ROOT / 'scripts/terminal_inline_image_fixture.py')
    with ExitStack() as stack:
        ws = WebSocket(url, query_session(cookie))
        stack.callback(ws.socket.close)
        ws.subscribe(pane, run)
        wait_for_panel(ws, nonce + '_AFTER')
        tap = stack.enter_context(reconnect_tap(url))
        gate = CommitGate(nonce + '_AFTER', False, False, len(tap.commands))
        tap.gate = gate
        for name in ('caller-ready', 'caller-go', 'caller-exit'):
            (root / name).unlink(missing_ok=True)
        title = 'soda-text-' + secrets.token_hex(8)
        wrapper = caller_wrapper(root, terminal, [str(soda), 'tui', '--input', '--url', tap.url, '--pane', pane])
        if terminal == 'kitty':
            args = [str(binary), '--config', 'NONE', '-o', 'linux_display_server=x11',
                    '-o', 'confirm_os_window_close=0', '--title', title, str(wrapper)]
        else:
            args = [str(binary), '-title', title, '-xrm', '*decTerminalID: vt340', '-xrm', '*sixelScrolling: true',
                    '-xrm', '*allowWindowOps: true', '-e', str(wrapper)]
        options = {'SODA_SESSION': query_session(login(url, operator))}
        options.update({'SODA_TUI_IMAGES': 'off'} if mode == 'off' else
                       {'TMUX': '/tmp/isolated,1,0'} if mode == 'tmux' else {})
        env = terminal_environment(display, root, **options)
        with (evidence / (label + '.log')).open('wb') as log:
            child = subprocess.Popen(args, cwd=root, env=env, stdout=log, stderr=log)
            try:
                fixture.until(lambda: (root / 'caller-ready').exists(), timeout=10)
                focus_window(title)
                pixels(evidence, label + '-caller-before-red', (255, 0, 0))
                pixels(evidence, label + '-caller-before-green', (0, 255, 0))
                (root / 'caller-go').touch()
                release_commit(tap, gate)
                subscriptions = [item for item in tap.commands if item.get('method') == 'pane_subscribe']
                assert subscriptions and all(not item['params'].get('inline_images', False) for item in subscriptions)
                pixels(evidence, label + '-no-image', (0, 0, 255), 0, 0)
                gate = CommitGate(nonce + '_REDRAW_AFTER', False, False, len(tap.commands))
                tap.gate = gate
                press(ord('r'))
                fixture.until(lambda: (project / 'received').read_bytes() == b'r', timeout=10)
                release_commit(tap, gate)
                pixels(evidence, label + '-still-no-image', (0, 0, 255), 0, 0)
                press(ord('b'), control=True)
                press(ord('q'))
                fixture.until(lambda: (root / 'caller-exit').exists(), timeout=10)
                assert (root / 'caller-exit').read_text() == '0'
                pixels(evidence, label + '-caller-after', (255, 0, 0))
                pixels(evidence, label + '-caller-green', (0, 255, 0))
                pixels(evidence, label + '-caller-no-blue', (0, 0, 255), 0, 0)
                (evidence / (label + '-observation.json')).write_text(json.dumps({
                    'pane': pane, 'run': run, 'nonce': nonce, 'mode': mode, 'commands': tap.commands}, indent=2))
            finally:
                (evidence / (label + '-commands.json')).write_text(json.dumps(tap.commands, indent=2))
                terminate(child)


def short_sixel_scenario(soda, binary, display, root, evidence, url, operator):
    label = 'xterm-short-sixel'
    project = root / label
    project.mkdir()
    nonce = 'I' + secrets.token_hex(8)
    (project / 'nonce').write_text(nonce)
    (project / 'color').write_text('blue')
    cookie = login(url, operator)
    pane, run = create_pane(url, cookie, project, ROOT / 'scripts/terminal_inline_image_fixture.py')
    with ExitStack() as stack:
        ws = WebSocket(url, query_session(cookie))
        stack.callback(ws.socket.close)
        ws.subscribe(pane, run)
        wait_for_panel(ws, nonce + '_AFTER')
        tap = stack.enter_context(reconnect_tap(url))
        gate = NonceImageGate(nonce + '_AFTER', (pane, run), len(tap.commands))
        tap.gate = gate
        for name in ('caller-ready', 'caller-go', 'caller-exit'):
            (root / name).unlink(missing_ok=True)
        title = 'soda-short-' + secrets.token_hex(8)
        wrapper = caller_wrapper(root, 'xterm', [str(soda), 'tui', '--input', '--url', tap.url, '--pane', pane])
        args = [str(binary), '-title', title, '-xrm', '*decTerminalID: vt340', '-xrm', '*sixelScrolling: true',
                '-xrm', '*allowWindowOps: true', '-e', str(wrapper)]
        env = terminal_environment(display, root, SODA_SESSION=query_session(cookie), SODA_TUI_IMAGES='sixel')
        with (evidence / (label + '.log')).open('wb') as log:
            child = subprocess.Popen(args, cwd=root, env=env, stdout=log, stderr=log)
            try:
                fixture.until(lambda: (root / 'caller-ready').exists(), timeout=10)
                focus_window(title)
                pixels(evidence, label + '-before-red', (255, 0, 0))
                pixels(evidence, label + '-before-green', (0, 255, 0))
                (root / 'caller-go').touch()
                release_commit(tap, gate)
                pixels(evidence, label + '-blue', (0, 0, 255))
                press(ord('b'), control=True)
                press(ord('q'))
                fixture.until(lambda: (root / 'caller-exit').exists(), timeout=10)
                assert (root / 'caller-exit').read_text() == '0'
                pixels(evidence, label + '-after-red', (255, 0, 0))
                pixels(evidence, label + '-after-green', (0, 255, 0))
                pixels(evidence, label + '-after-no-blue', (0, 0, 255), 0, 0)
                acks = [x['params'] for x in tap.commands if x.get('method') == 'pane_ack']
                assert len(acks) == 1 and (acks[0]['pane_id'], acks[0]['run_id'], acks[0]['sequence']) == gate.projection, acks
                (evidence / (label + '-observation.json')).write_text(json.dumps({
                    'commit_count': len(acks), 'origin': gate.projection, 'nonce': nonce,
                    'commands': tap.commands}, indent=2))
            finally:
                (evidence / (label + '-commands.json')).write_text(json.dumps(tap.commands, indent=2))
                terminate(child)


def default_scenario(soda, terminal, binary, display, root, evidence, text_only=False):
    label = terminal + ('-default-text' if text_only else '-default')
    fence_events = []
    local = root / label
    local.mkdir()
    xdg = local / 'xdg'
    xdg.mkdir()
    state = xdg / 'sodashitsu-rust'
    projects = [local / 'left', local / 'right']
    nonces = ['I' + secrets.token_hex(8), 'I' + secrets.token_hex(8)]
    for project, nonce, color in zip(projects, nonces, ('blue', 'red'), strict=True):
        project.mkdir()
        (project / 'nonce').write_text(nonce)
        (project / 'color').write_text(color)
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(local), 'XDG_STATE_HOME': str(xdg),
           'TMPDIR': str(local), 'LANG': 'C.UTF-8'}
    with ExitStack() as stack:
        _, url, token = stack.enter_context(fixture.server(state, env, local))
        cookie = login(url, token)
        program = ROOT / 'scripts/terminal_inline_image_fixture.py'
        left = create_pane(url, cookie, projects[0], program)
        result = edit(url, cookie, {'op': 'split_pane', 'pane_id': left[0], 'direction': 'right',
            'ratio': 0.5, 'cwd': str(projects[1]), 'shell': str(program)})
        code, _, current = fixture.http(url, 'GET', f"/api/v1/panes/{result['pane_id']}/status", cookie=cookie)
        assert code == 200 and current['status'] == 'running'
        right = (result['pane_id'], current['run_id'])
        status, _, snapshot = fixture.http(url, 'GET', '/api/v1/state', cookie=cookie)
        assert status == 200
        workspace = next(workspace for workspace in snapshot['snapshot']['workspaces']
                         if any(pane['id'] == left[0] for tab in workspace['tabs'] for pane in tab['panes']))
        first_tab = next(tab['id'] for tab in workspace['tabs'] if any(pane['id'] == left[0] for pane in tab['panes']))
        third_project = local / 'next-tab'
        third_project.mkdir()
        third_nonce = 'I' + secrets.token_hex(8)
        (third_project / 'nonce').write_text(third_nonce)
        (third_project / 'color').write_text('red')
        added = edit(url, cookie, {'op': 'add_tab', 'workspace_id': workspace['id'],
                                  'cwd': str(third_project), 'shell': str(program)})
        status, _, current = fixture.http(url, 'GET', f"/api/v1/panes/{added['pane_id']}/status", cookie=cookie)
        assert status == 200 and current['status'] == 'running'
        third = (added['pane_id'], current['run_id'])
        edit(url, cookie, {'op': 'focus_pane', 'pane_id': left[0]})
        for target, nonce in zip((left, right, third), (*nonces, third_nonce), strict=True):
            ws = WebSocket(url, query_session(cookie))
            stack.callback(ws.socket.close)
            ws.subscribe(*target)
            wait_for_panel(ws, nonce + '_AFTER')
        title = 'soda-default-' + secrets.token_hex(8)
        wrapper = caller_wrapper(local, terminal, [str(soda)])
        if terminal == 'kitty':
            args = [str(binary), '--config', 'NONE', '-o', 'linux_display_server=x11',
                    '-o', 'confirm_os_window_close=0', '--title', title, str(wrapper)]
        else:
            args = [str(binary), '-title', title, '-xrm', '*decTerminalID: vt340', '-xrm', '*sixelScrolling: true',
                    '-xrm', '*allowWindowOps: true', '-e', str(wrapper)]
        child_env = terminal_environment(display, local, XDG_STATE_HOME=str(xdg), TMPDIR=str(local),
                                         **({'SODA_TUI_IMAGES': 'sixel'} if terminal == 'xterm' and not text_only else {}))
        def input_fence(project, stage, key):
            received = project / 'received'
            before = received.read_bytes()
            started = time.monotonic()
            event = {'label': stage, 'probe_key': key, 'started_monotonic': started, 'before_hex': before.hex(), 'attempts': []}
            fence_events.append(event)
            deadline = started + 5
            while time.monotonic() < deadline:
                press(ord(key))
                current = received.read_bytes()
                event['attempts'].append({'monotonic': time.monotonic(), 'received_hex': current.hex()})
                if current.count(key.encode()) > before.count(key.encode()):
                    event['result'] = 'received'
                    return
                time.sleep(0.02)
            event['result'] = 'timeout'
            event['final_hex'] = received.read_bytes().hex()
            raise AssertionError(f'{stage}: input fence did not reach selected pane within 5 seconds')

        with (evidence / (label + '.log')).open('wb') as log:
            child = subprocess.Popen(args, cwd=local, env=child_env, stdout=log, stderr=log)
            try:
                fixture.until(lambda: (local / 'caller-ready').exists(), timeout=10)
                focus_window(title)
                pixels(evidence, label + '-caller-before-red', (255, 0, 0))
                pixels(evidence, label + '-caller-before-green', (0, 255, 0))
                (local / 'caller-go').touch()
                if text_only:
                    input_fence(projects[0], 'default-text', 'r')
                    capture(evidence / (label + '-text.png'))
                    pixels(evidence, label + '-no-blue', (0, 0, 255), 0, 0)
                    pixels(evidence, label + '-no-red', (255, 0, 0), 0, 0)
                    assert (projects[1] / 'received').read_bytes() == b''
                    press(ord('b'), control=True)
                    press(ord('q'))
                    fixture.until(lambda: (local / 'caller-exit').exists(), timeout=10)
                    assert (local / 'caller-exit').read_text() == '0'
                    pixels(evidence, label + '-caller-after', (255, 0, 0))
                    pixels(evidence, label + '-caller-green', (0, 255, 0))
                    pixels(evidence, label + '-caller-no-blue', (0, 0, 255), 0, 0)
                    (evidence / (label + '-observation.json')).write_text(json.dumps({
                        'targets': [left, right, third], 'nonces': [*nonces, third_nonce],
                        'received_hex': [(project / 'received').read_bytes().hex()
                                         for project in [*projects, third_project]],
                        'limitation': 'bare soda uses a private Unix connection; subscription and output bytes are not directly observed'
                    }, indent=2))
                    return
                pixels(evidence, label + '-blue', (0, 0, 255))
                pixels(evidence, label + '-red', (255, 0, 0))
                blue = color_bounds(evidence / (label + '-both.png'), (0, 0, 255))
                red = color_bounds(evidence / (label + '-both.png'), (255, 0, 0))
                assert blue[2] < red[0], (blue, red)
                press(ord('r'))
                fixture.until(lambda: (projects[0] / 'received').read_bytes() == b'r', timeout=10)
                assert (projects[1] / 'received').read_bytes() == b''
                press(ord('b'), control=True)
                press(ord('z'))
                pixels(evidence, label + '-zoomed-blue', (0, 0, 255))
                pixels(evidence, label + '-zoomed-no-red', (255, 0, 0), 0, 0)
                input_fence(projects[0], 'zoomed', 'g')
                press(ord('b'), control=True)
                press(ord('z'))
                pixels(evidence, label + '-unzoom-red', (255, 0, 0))
                pixels(evidence, label + '-unzoom-blue', (0, 0, 255))
                input_fence(projects[0], 'unzoomed', 'j')
                press(ord('b'), control=True)
                press(ord('s'), shift=True)
                pixels(evidence, label + '-overlay-no-blue', (0, 0, 255), 0, 0)
                pixels(evidence, label + '-overlay-no-red', (255, 0, 0), 0, 0)
                press(0xff1b)
                pixels(evidence, label + '-resume-blue', (0, 0, 255))
                pixels(evidence, label + '-resume-red', (255, 0, 0))
                input_fence(projects[0], 'overlay-closed', 'k')
                def active_tab():
                    code, _, value = fixture.http(url, 'GET', '/api/v1/state', cookie=cookie)
                    assert code == 200
                    return value['snapshot']['focus']['tab_id']
                press(ord('b'), control=True)
                press(ord('n'))
                fixture.until(lambda: active_tab() == added['tab_id'], timeout=10)
                pixels(evidence, label + '-next-tab-red', (255, 0, 0))
                pixels(evidence, label + '-next-tab-no-blue', (0, 0, 255), 0, 0)
                input_fence(third_project, 'next-tab', 'm')
                before = (third_project / 'received').read_bytes()
                press(ord('r'))
                fixture.until(lambda: (third_project / 'received').read_bytes().startswith(before) and
                              (third_project / 'received').read_bytes()[len(before):].replace(b'm', b'') == b'r',
                              timeout=10)
                press(ord('b'), control=True)
                press(ord('p'))
                fixture.until(lambda: active_tab() == first_tab, timeout=10)
                pixels(evidence, label + '-previous-tab-blue', (0, 0, 255))
                pixels(evidence, label + '-previous-tab-red', (255, 0, 0))
                input_fence(projects[0], 'previous-tab', 'p')
                press(ord('b'), control=True)
                press(ord('u'))
                pixels(evidence, label + '-picker-no-blue', (0, 0, 255), 0, 0)
                pixels(evidence, label + '-picker-no-red', (255, 0, 0), 0, 0)
                press(0xff1b)
                pixels(evidence, label + '-picker-return-blue', (0, 0, 255))
                pixels(evidence, label + '-picker-return-red', (255, 0, 0))
                input_fence(projects[0], 'picker-closed', 'v')
                assert (projects[1] / 'received').read_bytes() == b'', 'input reached the other pane'
                assert b'm' not in (projects[0] / 'received').read_bytes(), 'next-tab probe reached left pane'
                assert not (set((third_project / 'received').read_bytes()) - set(b'mr')), 'unexpected input reached next tab'
                press(ord('b'), control=True)
                press(ord('q'))
                fixture.until(lambda: (local / 'caller-exit').exists(), timeout=10)
                assert (local / 'caller-exit').read_text() == '0'
                if terminal == 'xterm' and label == 'xterm-default':
                    red_count = color_count(capture(evidence / (label + '-caller-after.png')), (255, 0, 0))
                    (evidence / (label + '-caller-red.json')).write_text(json.dumps(
                        {'red_pixels': red_count, 'limit': 'Xterm 390 shared graphics cache may evict primary images'}, indent=2))
                else:
                    pixels(evidence, label + '-caller-after', (255, 0, 0))
                pixels(evidence, label + '-caller-green', (0, 255, 0))
                pixels(evidence, label + '-caller-no-blue', (0, 0, 255), 0, 0)
                (evidence / (label + '-observation.json')).write_text(json.dumps({
                    'targets': [left, right], 'nonces': nonces, 'blue_bounds': blue, 'red_bounds': red}, indent=2))
            finally:
                terminate(child)
                (evidence / (label + '-input-fences.json')).write_text(
                    json.dumps(fence_events, indent=2) + '\n')


def main(soda):
    kitty, xterm = required_path('SODA_TEST_KITTY'), required_path('SODA_TEST_XTERM')
    required_path('SODA_TEST_XVFB')
    evidence_root = required_path('SODA_TEST_TUI_IMAGES_LOGDIR', directory=True)
    evidence = evidence_root / ('run-' + secrets.token_hex(12))
    evidence.mkdir(mode=0o700)
    print(f'inline image evidence: {evidence}', flush=True)
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix='soda-inline-images-') as directory, ExitStack() as stack:
        root = Path(directory)
        display_root = root / 'display'
        display_root.mkdir()
        display = stack.enter_context(x11(display_root, screen='1280x900x24'))
        os.environ.update(display)
        project = root / 'server-project'
        project.mkdir()
        env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'TMPDIR': str(root), 'LANG': 'C.UTF-8'}
        _, url, token = stack.enter_context(fixture.server(root / 'state', env, project))
        cookie = login(url, token)
        tty_ack_fault(soda, root, evidence, url, token)
        if os.environ.get('SODA_TEST_TUI_IMAGES_ACK_ONLY') == '1':
            print('ok TTY image ACK fault case', flush=True)
            return
        for name, binary in [('kitty', kitty), ('xterm', xterm)]:
            for interactive in (True, False):
                project = root / (name + ('-input' if interactive else '-view'))
                project.mkdir()
                nonce = 'I' + secrets.token_hex(8)
                (project / 'nonce').write_text(nonce)
                (project / 'color').write_text('blue')
                pane, run = create_pane(url, cookie, project, ROOT / 'scripts/terminal_inline_image_fixture.py')
                supervisor = WebSocket(url, query_session(cookie))
                stack.callback(supervisor.socket.close)
                supervisor.subscribe(pane, run)
                wait_for_panel(supervisor, nonce + '_AFTER')
                scenario(soda, name, binary, display, root, evidence, url, token, pane, run, nonce, project, interactive, supervisor, cookie)
            tab_scenario(soda, name, binary, display, root, evidence, url, token)
            default_scenario(soda, name, binary, display, root, evidence)
            if name == 'xterm':
                short_sixel_scenario(soda, binary, display, root, evidence, url, token)
                default_scenario(soda, name, binary, display, root, evidence, text_only=True)
            for mode in (('off', 'tmux', 'default') if name == 'xterm' else ('off', 'tmux')):
                text_only_scenario(soda, name, binary, display, root, evidence, url, token, mode)
        print('ok real Kitty and Xterm: input/view, image updates and caller restore', flush=True)


if __name__ == '__main__':
    run_isolated_ime(main, 1)
