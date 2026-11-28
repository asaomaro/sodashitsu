#!/usr/bin/python3
"""Real Chafa pixels in an isolated fixed-run Wry/WebKitGTK window.

SODA_SIXEL_CHAFA and SODA_SIXEL_LIBS identify the private, verified Chafa
installation. SODA_SIXEL_LOGDIR is a persistent, private evidence directory.
Run with the same two distribution binaries as smoke_desktop_agent_webview.py.
"""
from contextlib import ExitStack
import json
import ctypes as c
import time
from urllib.parse import unquote
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import traceback

import desktop_accessibility as gui
from smoke_agent_conversation import login
from smoke_agent_extra_detection import with_socket
from smoke_desktop_agent_webview import (AGENT_WINDOW, EXPIRED_RUN, arguments, enter_target, observe_alert, sign_in, start_pane)
from smoke_desktop_screenshot import root_pixel
from smoke_desktop_webview import ENTRY, TERMINAL, WebViewTrace, close, observe_vue, physical_type, trace_browser, visible_terminal_line, window
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import x11
from smoke_terminal_input import payload, requests
from smoke_terminal_viewer import CommitGate
from smoke_terminal_cycle import stop
from smoke_agent_extra_detection import pane_status


class ImageCommitGate(CommitGate):
    """Hold the actual image-bearing commit, not a marker-only transaction."""
    def __init__(self, target, first_request):
        super().__init__('', False, False, first_request)
        self.target = target

    def takes(self, packet):
        if (packet.get('event') == 'terminal_commit' and packet.get('graphics', {}).get('assets')
                and (packet.get('pane_id'), packet.get('run_id')) == self.target):
            self.projection = packet['pane_id'], packet['run_id'], packet['sequence']
            return True
        return False


def records(directory, side):
    paths = list(directory.glob(side + '-*.jsonl'))
    assert len(paths) == 1, paths
    return [json.loads(line) for line in paths[0].read_text().splitlines()]


def image(screen, child, Gdk, path):
    node = screen.observe(child.pid, TERMINAL)[TERMINAL]
    bounds = node.get_component_iface().get_extents(screen.atspi.CoordType.SCREEN)
    assert bounds.width > 40 and bounds.height > 40, (bounds.width, bounds.height)
    root = Gdk.get_default_root_window()
    pixbuf = Gdk.pixbuf_get_from_window(root, bounds.x, bounds.y, bounds.width, bounds.height)
    assert pixbuf is not None
    pixbuf.savev(str(path), 'png', [], [])
    return pixbuf


def color_count(pixbuf, color):
    # WebKit can round color conversion by one level; only opaque raw center
    # samples are accepted, and many pixels must agree in the terminal host.
    data = pixbuf.get_pixels()
    channels, stride = pixbuf.get_n_channels(), pixbuf.get_rowstride()
    red, green, blue = color[:3]
    return sum(abs(data[i] - red) <= 1 and abs(data[i + 1] - green) <= 1 and
               abs(data[i + 2] - blue) <= 1
               for y in range(pixbuf.get_height())
               for i in range(y * stride, y * stride + pixbuf.get_width() * channels, channels))


def until_image(screen, child, Gdk, path, color, minimum):
    found = [0]
    def check():
        found[0] = color_count(image(screen, child, Gdk, path), color)
        return found[0] >= minimum
    fixture.until(check)
    return found[0]


def x_action(node, *, key=None, shift=False, button=None, drag=False, point=(35, 35)):
    """Send real XTest input to the visible terminal host."""
    xlib, xtst = c.CDLL('libX11.so.6'), c.CDLL('libXtst.so.6')
    xlib.XOpenDisplay.argtypes, xlib.XOpenDisplay.restype = [c.c_char_p], c.c_void_p
    xlib.XKeysymToKeycode.argtypes, xlib.XKeysymToKeycode.restype = [c.c_void_p, c.c_ulong], c.c_ubyte
    xlib.XSync.argtypes = [c.c_void_p, c.c_int]
    xlib.XCloseDisplay.argtypes = [c.c_void_p]
    xtst.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
    xtst.XTestFakeMotionEvent.argtypes = [c.c_void_p, c.c_int, c.c_int, c.c_int, c.c_ulong]
    xtst.XTestFakeButtonEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
    from gi.repository import Atspi
    rect = node.get_component_iface().get_extents(Atspi.CoordType.SCREEN)
    display = xlib.XOpenDisplay(None)
    assert display and rect.width > 40 and rect.height > 40
    try:
        xtst.XTestFakeMotionEvent(display, -1, rect.x + point[0], rect.y + point[1], 0)
        if key is not None:
            code = xlib.XKeysymToKeycode(display, key)
            modifier = xlib.XKeysymToKeycode(display, 0xffe1)
            assert code and modifier
            if shift:
                xtst.XTestFakeKeyEvent(display, modifier, 1, 0)
            xtst.XTestFakeKeyEvent(display, code, 1, 0)
            xtst.XTestFakeKeyEvent(display, code, 0, 0)
            if shift:
                xtst.XTestFakeKeyEvent(display, modifier, 0, 0)
        if button is not None:
            xtst.XTestFakeButtonEvent(display, button, 1, 0)
            if drag:
                xtst.XTestFakeMotionEvent(display, -1, rect.x + point[0] + 20, rect.y + point[1], 0)
            xtst.XTestFakeButtonEvent(display, button, 0, 0)
        xlib.XSync(display, 0)
    finally:
        xlib.XCloseDisplay(display)
    time.sleep(.1)


def diagnose(screen, child, Gdk, evidence, tap, prefix):
    """Best-effort independent diagnostics must not replace the original error."""
    failures = {}
    def save(name, action):
        try:
            action()
        except Exception:
            failures[name] = traceback.format_exc()
    save('ws', lambda: (evidence / (prefix + '-ws.json')).write_text(json.dumps(tap.commands, indent=2)))
    def tree():
        value = screen.tree(child.pid)
        if isinstance(value, dict):
            value = list(value)
        (evidence / (prefix + '-tree.json')).write_text(json.dumps(value, ensure_ascii=False, indent=2))
    save('tree', tree)
    if child.poll() is None:
        save('image', lambda: image(screen, child, Gdk, evidence / (prefix + '.png')))
    save('diagnostic-errors', lambda: (evidence / (prefix + '-diagnostic-errors.json')).write_text(json.dumps(failures, indent=2)))


def setup_program(root, directory, side, chafa, libs):
    source = Path(__file__).with_name('machine_sixel_pty.py').read_text()
    for key, value in {'SIDE': side, 'CHAFA': str(chafa), 'LIBS': str(libs), 'LOGDIR': str(directory)}.items():
        # Replace the quoted literal as a whole to keep arbitrary paths safe.
        source = source.replace("'FIXTURE_" + key + "'", repr(value))
    assert 'FIXTURE_' not in source
    program = root / ('kitty-' + side)
    program.write_text(source)
    program.chmod(0o700)
    return program


def main(soda, desktop, chafa, libs, evidence):
    fixture.binary = str(soda)
    evidence.mkdir(mode=0o700, parents=True, exist_ok=True)
    assert not list(evidence.glob('[AB]-*.jsonl')), 'evidence directory must be fresh'
    with tempfile.TemporaryDirectory(prefix='soda-sixel-gtk-') as directory, ExitStack() as stack:
        root = Path(directory)
        display_root = root / 'display'
        display_root.mkdir(mode=0o700)
        display = stack.enter_context(x11(display_root))
        for key in ('SSH_CONNECTION', 'SSH_CLIENT', 'SSH_TTY', 'WSL_INTEROP', 'WSL_DISTRO_NAME', 'WAYLAND_DISPLAY'):
            os.environ.pop(key, None)
        os.environ.update({**display, 'GDK_BACKEND': 'x11', 'GDK_SCALE': '1', 'NO_AT_BRIDGE': '0'})
        import gi
        gi.require_version('Gdk', '3.0')
        gi.require_version('Gtk', '3.0')
        from gi.repository import Gdk, Gtk
        assert Gtk.init_check()[0]
        screen = gui.Screen()
        gui.WINDOW = AGENT_WINDOW
        projects = [root / ('project-' + side) for side in 'AB']
        for project in projects:
            project.mkdir(mode=0o700)
        programs = [setup_program(root, evidence, side, chafa, libs) for side in 'AB']
        env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'TMPDIR': str(root), 'LANG': 'C.UTF-8'}
        server, url, token = stack.enter_context(fixture.server(root / 'state', env, projects[0]))
        operator = login(url, token)
        targets = [start_pane(url, operator, project, program) for project, program in zip(projects, programs, strict=True)]
        observer = with_socket(url, operator)
        stack.callback(observer.socket.close)
        commits = []
        responses = []
        def record_commit(_handler, packet):
            responses.append(packet)
            if packet.get('event') == 'terminal_commit':
                commits.append(packet)
        WebViewTrace.response_seen = record_commit
        def marked_input(side, key, prefix, start):
            def record():
                return next((r for r in reversed(records(evidence, side))
                             if r['event'] == 'input' and r['bytes'] == [ord(key)]), None)
            fixture.until(record)
            marker = f"{prefix}_{side}_{nonces['AB'.index(side)]}_{record()['operation']}"
            def row():
                return next((r for r in responses[start:] if r.get('event') == 'terminal_rows'
                             and (r.get('pane_id'), r.get('run_id')) == targets['AB'.index(side)][1:]
                             and any(marker in item.get('text', '') for item in r.get('rows', []))), None)
            fixture.until(row)
            prior = max((int(r['sequence']) for r in responses[:start] if r.get('event') == 'terminal_commit' and (r.get('pane_id'), r.get('run_id')) == targets['AB'.index(side)][1:]), default=0)
            def committed():
                return next((r for r in responses[start:] if r.get('event') == 'terminal_commit'
                             and (r.get('pane_id'), r.get('run_id')) == targets['AB'.index(side)][1:]
                             and int(r['sequence']) > prior and int(r['sequence']) >= int(row()['sequence'])
                             and any(c.get('method') == 'pane_ack' and
                                     (c['params']['pane_id'], c['params']['run_id'], c['params']['sequence']) ==
                                     (r['pane_id'], r['run_id'], r['sequence']) for c in tap.commands)), None)
            fixture.until(committed)
            return marker
        observer_script = b'''(() => {
          const rect = e => { if (!e) return null; const r=e.getBoundingClientRect(); return {x:r.x,y:r.y,w:r.width,h:r.height}; };
          const session=crypto.randomUUID();
          let wheel=0, down=0, up=0;
          document.addEventListener('wheel', () => wheel++, true);
          document.addEventListener('mousedown', () => down++, true);
          document.addEventListener('mouseup', () => up++, true);
          setInterval(() => {
            const host=document.querySelector('.terminal-host'), tile=host?.querySelector('.terminal-image-tile');
            const slider=host?.querySelector('.scrollbar.vertical .slider');
            const track=host?.querySelector('.scrollbar.vertical');
            const selection=host?.querySelector('.xterm-selection div');
            const data={session,host:rect(host),tile:rect(tile),slider:rect(slider),track:rect(track),
              selection:rect(selection), active:document.activeElement?.outerHTML.slice(0,200),wheel,down,up};
            fetch('/sixel-observe?'+encodeURIComponent(JSON.stringify(data)),{cache:'no-store'}).catch(()=>{});
          },250);
        })();'''
        local_http, arrivals = observe_vue(url, observer_script, (b'/sixel-observe?',))
        def layout():
            return json.loads(unquote(arrivals[-1].decode().split('?', 1)[1])) if arrivals else {}
        tap = stack.enter_context(trace_browser(url, local_http=local_http, track_sessions=True))
        for side in 'AB':
            fixture.until(lambda: bool(list(evidence.glob(side + '-*.jsonl'))))
        nonces = [records(evidence, side)[0]['nonce'] for side in 'AB']
        try:
            with window(desktop, tap.url, arguments(targets[1])) as child:
                try:
                    surface = enter_target(screen, child, token, f'READY_B_{nonces[1]}')
                    calls = [c['params'] for c in tap.commands if c.get('method') == 'pane_subscribe']
                    assert calls == [{'pane_id': targets[1][1], 'run_id': targets[1][2], 'inline_images': True}], calls
                    before = image(screen, child, Gdk, evidence / 'before.png')
                    offset = len(tap.commands)
                    physical_type('', surface[TERMINAL], click=True)
                    fixture.until(lambda: screen.observe(child.pid, ENTRY)[ENTRY].get_state_set().contains(screen.atspi.StateType.FOCUSED))
                    # Hold the completed image transaction before selecting its visible marker.
                    physical_type('h', surface[ENTRY])
                    visible_terminal_line(screen, child, f'HELD_B_{nonces[1]}_1')
                    fixture.until(lambda: any(r['event'] == 'held' for r in records(evidence, 'B')))
                    fixture.until(lambda: bool(list(evidence.glob('B-*-held-1.json'))))
                    pending_sample = json.loads(next(evidence.glob('B-*-held-1.json')).read_text())
                    assert color_count(image(screen, child, Gdk, evidence / 'pending.png'), pending_sample['center']) < 10
                    assert tap.gate is None
                    previous_sequence = max((int(c['sequence']) for c in commits if (c.get('pane_id'), c.get('run_id')) == targets[1][1:]), default=0)
                    gate = tap.gate = ImageCommitGate(targets[1][1:], len(tap.commands))
                    try:
                        physical_type('f', surface[ENTRY])
                        assert gate.held.wait(8), 'image-bearing commit was not received'
                        assert gate.projection[:2] == targets[1][1:] and int(gate.projection[2]) > previous_sequence, gate.projection
                        fixture.until(lambda: layout().get('host'))
                        before_selection = layout()
                        x_action(surface[TERMINAL], button=1, drag=True, point=(35, 8))
                        fixture.until(lambda: layout().get('session') == before_selection['session'] and
                                      layout().get('selection') and layout()['selection']['w'] > 0)
                        selected_before_image = layout()
                        # Focus the existing native close control while the real
                        # image transaction is held, without activating it.
                        close_control = screen.observe(child.pid, '閉じる')['閉じる']
                        assert close_control.get_component_iface().grab_focus()
                        fixture.until(lambda: close_control.get_state_set().contains(screen.atspi.StateType.FOCUSED))
                        fixture.until(lambda: layout().get('session') == selected_before_image['session'] and layout().get('selection') and layout()['selection']['w'] > 0)
                    finally:
                        gate.release.set()
                    assert gate.sent.wait(8)
                    fixture.until(lambda: tap.acked(gate))
                    tap.gate = None
                    fixture.until(lambda: bool(list(evidence.glob('B-*-held-1.json'))))
                    sample = json.loads(next(evidence.glob('B-*-held-1.json')).read_text())
                    assert all(sample['winsize']) and sample['exit'] == 0 and sample['center'][3] == 255, sample
                    visible_terminal_line(screen, child, f'RELEASED_B_{nonces[1]}_1')
                    assert color_count(before, sample['center']) < 10
                    def image_ack():
                        return next((commit for commit in commits if commit.get('graphics', {}).get('assets') and commit.get('graphics', {}).get('rows')
                                     and (commit['pane_id'], commit['run_id'], commit['sequence']) == gate.projection
                                     and any(c.get('method') == 'pane_ack' and
                                             (c['params']['pane_id'], c['params']['run_id'], c['params']['sequence']) ==
                                             (commit['pane_id'], commit['run_id'], commit['sequence'])
                                             for c in tap.commands)), None)
                    fixture.until(image_ack)
                    (evidence / 'image-commit.json').write_text(json.dumps(image_ack(), indent=2))
                    assert close_control.get_state_set().contains(screen.atspi.StateType.FOCUSED)
                    fixture.until(lambda: layout().get('session') == selected_before_image['session'] and layout().get('selection') and layout()['selection']['w'] > 0)
                    (evidence / 'selection-after-image.json').write_text(json.dumps(layout(), indent=2))
                    physical_type('', surface[TERMINAL], click=True)
                    fixture.until(lambda: screen.observe(child.pid, ENTRY)[ENTRY].get_state_set().contains(screen.atspi.StateType.FOCUSED))
                    fixture.until(lambda: not layout().get('selection'))
                    count = until_image(screen, child, Gdk, evidence / 'draw.png', sample['center'], 30)
                    fixture.until(lambda: layout().get('tile') and layout().get('host'))
                    layout_before = layout()
                    tile, host = layout_before['tile'], layout_before['host']
                    point = (int(tile['x'] - host['x'] + tile['w'] / 2),
                             int(tile['y'] - host['y'] + tile['h'] / 2))
                    assert point[0] > 0 and point[1] > 0, layout_before
                    x_action(surface[TERMINAL], button=1, drag=True, point=point)
                    fixture.until(lambda: layout().get('session') == layout_before['session'] and
                                  layout().get('up', 0) > layout_before['up'] and
                                  layout().get('selection') and layout()['selection']['w'] > 0)
                    selected = layout()
                    x_action(surface[TERMINAL], button=4, point=point)
                    x_action(surface[TERMINAL], button=5, point=point)
                    fixture.until(lambda: layout().get('wheel', 0) >= layout_before['wheel'] + 2)
                    (evidence / 'layout-selection.json').write_text(json.dumps(layout(), indent=2))
                    physical_type('', surface[TERMINAL], click=True)
                    fixture.until(lambda: screen.observe(child.pid, ENTRY)[ENTRY].get_state_set().contains(screen.atspi.StateType.FOCUSED))
                    response_start = len(responses)
                    physical_type('s', surface[ENTRY])
                    scroll_marker = marked_input('B', 's', 'SCROLL_END', response_start)
                    visible_terminal_line(screen, child, scroll_marker)
                    for _ in range(8):
                        x_action(surface[TERMINAL], key=0xff55, shift=True)
                    visible_terminal_line(screen, child, f'HELD_B_{nonces[1]}_1')
                    until_image(screen, child, Gdk, evidence / 'history.png', sample['center'], 30)
                    for _ in range(8):
                        x_action(surface[TERMINAL], key=0xff56, shift=True)
                    visible_terminal_line(screen, child, scroll_marker)
                    fixture.until(lambda: layout().get('track') and layout().get('slider') and
                                  abs((layout()['track']['y'] + layout()['track']['h']) -
                                      (layout()['slider']['y'] + layout()['slider']['h'])) <= 3)
                    (evidence / 'layout-live.json').write_text(json.dumps(layout(), indent=2))
                    response_start = len(responses)
                    physical_type('i', surface[ENTRY])
                    live_marker = marked_input('B', 'i', 'LIVE', response_start)
                    visible_terminal_line(screen, child, live_marker)
                    fixture.until(lambda: len([r for r in records(evidence, 'B') if r['event'] == 'input']) >= 3)
                    received = bytes(r['bytes'][0] for r in records(evidence, 'B') if r['event'] == 'input')
                    assert received == b'hfsi', received
                    traffic = requests(tap, offset)
                    assert b''.join(payload(item) for item in traffic) == b'hfsi', traffic
                    assert all((item['params']['pane_id'], item['params']['run_id']) == targets[1][1:] for item in traffic)
                    assert not [r for r in records(evidence, 'A') if r['event'] == 'input']
                    (evidence / 'observation.json').write_text(json.dumps({'target': targets[1], 'center': sample['center'], 'pixel_count': count, 'commands': tap.commands}, indent=2))
                    close(screen, child)
                    assert tap.browser_sockets[0].wait(3)
                except BaseException:
                    diagnose(screen, child, Gdk, evidence, tap, 'failure')
                    raise
            # A fresh dedicated window must show A's own picture and never B's.
            with window(desktop, tap.url, arguments(targets[0])) as child:
                try:
                    surface = enter_target(screen, child, token, f'READY_A_{nonces[0]}')
                    blank = image(screen, child, Gdk, evidence / 'a-before.png')
                    assert color_count(blank, sample['center']) < 10
                    physical_type('', surface[TERMINAL], click=True)
                    fixture.until(lambda: screen.observe(child.pid, ENTRY)[ENTRY].get_state_set().contains(screen.atspi.StateType.FOCUSED))
                    physical_type('p', surface[ENTRY])
                    fixture.until(lambda: bool(list(evidence.glob('A-*-1.json'))))
                    a_sample = json.loads(next(evidence.glob('A-*-1.json')).read_text())
                    assert all(a_sample['winsize']) and a_sample['exit'] == 0 and a_sample['center'][3] == 255
                    visible_terminal_line(screen, child, f'AFTER_A_{nonces[0]}_1')
                    assert screen.observe(child.pid, ENTRY)[ENTRY].get_state_set().contains(screen.atspi.StateType.FOCUSED)
                    until_image(screen, child, Gdk, evidence / 'a-draw.png', a_sample['center'], 30)
                    assert color_count(image(screen, child, Gdk, evidence / 'a-final.png'), sample['center']) < 10
                    close(screen, child)
                    assert tap.browser_sockets[-1].wait(3)
                except BaseException:
                    diagnose(screen, child, Gdk, evidence, tap, 'a-failure')
                    raise
            stop(url, operator, observer, targets[1][1:])
            status, _, result = fixture.http(url, 'POST', f'/api/v1/panes/{targets[1][1]}/start', cookie=operator)
            assert status == 200, result
            fresh = pane_status(url, operator, targets[1][1])['run_id']
            assert fresh and fresh != targets[1][2]
            offset = len(tap.commands)
            with window(desktop, tap.url, arguments(targets[1])) as child:
                sign_in(screen, child, token)
                observe_alert(screen, child, EXPIRED_RUN)
                assert not [c for c in tap.commands[offset:] if c.get('method') == 'pane_subscribe']
                assert not requests(tap, offset)
                close(screen, child)
            assert server.poll() is None
        finally:
            (evidence / 'ws.json').write_text(json.dumps({'sent': tap.commands, 'received': responses}, indent=2))


if __name__ == '__main__':
    soda, desktop = [Path(value).resolve(strict=True) for value in sys.argv[1:3]]
    chafa = Path(os.environ['SODA_SIXEL_CHAFA']).resolve(strict=True)
    libs = Path(os.environ['SODA_SIXEL_LIBS']).resolve(strict=True)
    evidence = Path(os.environ['SODA_SIXEL_LOGDIR']).resolve()
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net')]
    if len(sys.argv) == 6 and sys.argv[3] == '--isolated':
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[4:], strict=True))
        main(soda, desktop, chafa, libs, evidence)
    else:
        assert len(sys.argv) == 3
        subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
                        'dbus-run-session', '--', sys.executable, str(Path(__file__).resolve()), str(soda),
                        str(desktop), '--isolated', *namespaces], check=True)
