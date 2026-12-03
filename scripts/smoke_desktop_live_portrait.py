"""Real GTK live portrait against an isolated ordinary server and native PTY.

The AT-SPI tree is the display oracle. The management relay is scoped by
physical connection; its requests and the fixture's input file detect side effects.
"""
from contextlib import ExitStack
import os
import signal
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.parse

import desktop_accessibility as gui
import smoke_machine_ssh as fixture
from smoke_agent_extra_detection import output
from smoke_desktop_conversation_actions import compile_fixture, current_binding, device, click
from smoke_desktop_conversation import HoldResponse
from smoke_desktop_reminders import wait_sensitive
from smoke_desktop_webview import processes_of, trace_browser, WebViewTrace
from smoke_operator_requests import server, login, call
from smoke_terminal_clipboard import terminate, x11
from smoke_web_preview_registration import pane
import smoke_desktop_live_portrait_gui as paint
from smoke_desktop_reminders import press_key
from smoke_desktop_webview import physical_type

WINDOW = '操舵室の立ち絵'
CONVERSATION = '操舵室の会話'


def tool(name):
    prefix = os.environ.get('SODA_TEST_PORTRAIT_GUI_ROOT')
    if prefix:
        assert Path(prefix).is_absolute(), 'SODA_TEST_PORTRAIT_GUI_ROOT must be absolute'
        candidate = Path(prefix) / 'usr/bin' / name
        if candidate.is_file():
            return str(candidate)
    return shutil.which(name) or (_ for _ in ()).throw(AssertionError(f'{name} is required'))


def label(screen, pid):
    try:
        node = screen.tree(pid).get('立ち絵の状態')
        return screen.atspi.Text.get_text(node.get_text_iface(), 0, -1) if node else ''
    except (RuntimeError, AttributeError):
        return ''


def state(screen, child, prefix):
    try:
        fixture.until(lambda: label(screen, child.pid).startswith(prefix))
    except AssertionError as error:
        raise AssertionError(f'portrait state expected {prefix!r}, observed {label(screen, child.pid)!r}') from error
    print('portrait state:', label(screen, child.pid), flush=True)


def desktop_until(predicate):
    # The observer owns a GDK connection but has no Gtk.main(). Dispatch its
    # compositor/workarea events; the tested application has its own main loop.
    from gi.repository import GLib
    context = GLib.MainContext.default()
    def refreshed():
        while context.pending():
            context.iteration(False)
        return predicate()
    gui.until(refreshed)


def commands(tap, address):
    return [command for connection, command in tap.physical_commands if connection == address]


def trace_processes(tap):
    # These /proc views belong to the fixture's private PID and net namespaces.
    # Capture ownership at the handshake while the client socket is still live.
    tap.peer_pids = {}
    class Traced(WebViewTrace):
        def request_seen(self, start, headers):
            if start.startswith(b'GET /api/v1/ws '):
                port = self.client_address[1]
                local_port = self.server.server_address[1]
                rows = [row.split() for row in Path('/proc/net/tcp').read_text().splitlines()[1:]]
                inodes = {row[9] for row in rows if int(row[1].split(':')[1], 16) == port
                          and int(row[2].split(':')[1], 16) == local_port and row[3] == '01'}
                assert len(inodes) == 1, ('client socket', port, inodes)
                owners = set()
                for process in Path('/proc').iterdir():
                    if not process.name.isdigit():
                        continue
                    try:
                        for fd in (process / 'fd').iterdir():
                            try:
                                if os.readlink(fd) == 'socket:[' + next(iter(inodes)) + ']':
                                    owners.add(int(process.name))
                            except FileNotFoundError:
                                pass
                    except (FileNotFoundError, PermissionError):
                        pass
                assert len(owners) == 1, ('client owner', port, owners)
                tap.peer_pids[self.client_address] = owners.pop()
            super().request_seen(start, headers)
    tap.RequestHandlerClass = Traced


def audit_get_only(tap, expected_device):
    rows = list(tap.physical_commands)
    assert rows, 'portrait relay saw no requests'
    by_connection = {address for address, _ in rows}
    for address in by_connection:
        requests = commands(tap, address)
        assert requests and all(c.get('method') == 'desktop_conversation_get' for c in requests), (address, requests)
        assert all(c['params']['device_id'] == expected_device for c in requests), (address, requests)
    print('GET-only portrait physical connections:', len(by_connection), flush=True)
    return by_connection


def main(soda, cli, desktop):
    import gi
    gi.require_version('Gdk', '3.0')
    gi.require_version('Gtk', '3.0')
    from gi.repository import Gdk
    gui.WINDOW = WINDOW
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix='soda-live-portrait-') as temporary, ExitStack() as stack:
        root = Path(temporary)
        display_dir = root / 'display'
        display_dir.mkdir(mode=0o700)
        bins = compile_fixture(root, cli)
        display = stack.enter_context(x11(display_dir, screen='1280x1024x24'))
        os.environ.update(display, GDK_BACKEND='x11', NO_AT_BRIDGE='0')
        helper_env = dict(os.environ)
        prefix = os.environ.get('SODA_TEST_PORTRAIT_GUI_ROOT')
        if prefix:
            helper_env['LD_LIBRARY_PATH'] = str(Path(prefix) / 'usr/lib/x86_64-linux-gnu')
            helper_env['XDG_DATA_DIRS'] = str(Path(prefix) / 'usr/share') + ':/usr/share'
        log = stack.enter_context((root / 'wm.log').open('w'))
        wm_config = root / 'openbox.xml'
        wm_config.write_text('<openbox_config xmlns="http://openbox.org/3.4/rc"><keyboard>\n<keybind key="A-F9"><action name="Iconify"/></keybind>\n<keybind key="A-Tab"><action name="NextWindow"><linear>yes</linear><interactive>no</interactive><finalactions><action name="Focus"/><action name="Raise"/><action name="Unshade"/></finalactions></action></keybind>\n</keyboard></openbox_config>')
        wm = subprocess.Popen([tool('openbox'), '--config-file', str(wm_config)], env=helper_env, stdout=log, stderr=log)
        stack.callback(terminate, wm)
        comp = subprocess.Popen([tool('xcompmgr'), '-n'], env=helper_env, stdout=log, stderr=log)
        stack.callback(terminate, comp)
        Gdk.init([])
        gs = Gdk.Screen.get_default()
        def wm_ready():
            p = subprocess.run(['xprop', '-root', '_NET_SUPPORTING_WM_CHECK'], capture_output=True, text=True)
            return 'window id #' in p.stdout and gs.is_composited() and gs.get_rgba_visual() is not None
        desktop_until(wm_ready)
        assert wm.poll() is None and comp.poll() is None
        x = paint.X11()
        stack.callback(x.close)
        settings, settings_config = paint.settings_start(root, helper_env, tool('xsettingsd'), x)
        stack.callback(terminate, settings)
        screen = gui.Screen()
        url, token, server_process = stack.enter_context(server(root, search_path=str(bins) + ':/usr/bin:/bin', observe_disconnect=True))
        cookie = login(url, token)
        configs = [root / 'config-a', root / 'config-b']
        for config in configs:
            config.mkdir(mode=0o700)
        def env(config):
            return {**display, 'HOME': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8',
                    'XDG_CONFIG_HOME': str(config), 'TMPDIR': str(root),
                    'DBUS_SESSION_BUS_ADDRESS': os.environ['DBUS_SESSION_BUS_ADDRESS'],
                    'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0', 'SODA_SESSION': cookie.split('=', 1)[1]}
        # A separate real GTK client supplies both a WM active window and an
        # AT-SPI focused control before the portrait is launched.
        focus_program = """
import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk
w = Gtk.Window(title='Focus sentinel')
w.set_default_size(240, 100)
w.move(30, 30)
b = Gtk.Entry()
b.set_name('focus-sentinel')
b.get_accessible().set_name('Focus sentinel entry')
w.add(b)
w.connect('destroy', Gtk.main_quit)
w.show_all()
Gtk.main()
"""
        sentinel_window = subprocess.Popen([sys.executable, '-c', focus_program], env=env(configs[1]),
                                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        stack.callback(terminate, sentinel_window)
        gui.WINDOW = 'Focus sentinel'
        entry = screen.observe(sentinel_window.pid, 'Focus sentinel entry')['Focus sentinel entry']
        sentinel_xid = paint.xid(sentinel_window.pid, gui.WINDOW)
        x.click(entry, screen)
        def sentinel_focused():
            gui.WINDOW = 'Focus sentinel'
            node = screen.tree(sentinel_window.pid).get('Focus sentinel entry')
            return (x.active() == sentinel_xid and x.focus_within(sentinel_xid) and node is not None
                    and node.get_state_set().contains(screen.atspi.StateType.FOCUSED))
        desktop_until(sentinel_focused)
        def background_until(predicate, timeout=8):
            deadline = time.monotonic() + timeout
            while True:
                assert sentinel_focused(), 'background work changed sentinel WM/input/control focus'
                if predicate():
                    return
                assert time.monotonic() < deadline, 'background observation deadline'
                time.sleep(.02)
        gui.WINDOW = WINDOW
        with trace_browser(url, track_sessions=True) as tap:
            tap.idle_timeout = 25
            trace_processes(tap)
            child = subprocess.Popen([desktop, 'portrait', '--live', '--url', tap.url, '--size', '512'],
                                     env=env(configs[0]), stdin=subprocess.DEVNULL,
                                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            stack.callback(lambda: terminate(child) if child.poll() is None else None)
            def portrait_initial():
                gui.WINDOW = WINDOW
                frame = screen.tree(child.pid)
                return all(name in frame for name in (WINDOW, '移動', '閉じる')) and label(screen, child.pid).startswith('担当がいません')
            background_until(portrait_initial)
            gui.WINDOW = WINDOW
            win = paint.xid(child.pid, WINDOW)
            assert win != sentinel_xid and child.pid != sentinel_window.pid
            print('initial background focus held:', hex(sentinel_xid), 'portrait:', hex(win), flush=True)
            first_device = device(configs[0])
            fixture.until(lambda: any(c.get('method') == 'desktop_conversation_get' for _, c in tap.physical_commands))
            address = next(a for a, c in tap.physical_commands if c.get('method') == 'desktop_conversation_get')
            assert commands(tap, address)[-1]['params']['device_id'] == first_device
            assert {a for a, _ in tap.physical_commands} == {address}
            # A separate relay and config make every physical connection for B
            # attributable to B, regardless of reconnects or the conversation.
            tap_b = stack.enter_context(trace_browser(url, track_sessions=True))
            tap_b.idle_timeout = 25
            child_b = subprocess.Popen([desktop, 'portrait', '--live', '--url', tap_b.url],
                                       env=env(configs[1]), stdin=subprocess.DEVNULL,
                                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            stack.callback(lambda: terminate(child_b) if child_b.poll() is None else None)
            gui.WINDOW = WINDOW
            state(screen, child_b, '担当がいません')
            second_device = device(configs[1])
            assert first_device != second_device and current_binding(root, second_device) is None
            audit_get_only(tap_b, second_device)
            def geometry():
                q = screen.observe(child.pid, WINDOW)[WINDOW].get_component_iface().get_extents(screen.atspi.CoordType.SCREEN)
                return (q.x, q.y, q.width, q.height)
            monitor = Gdk.Display.get_default().get_primary_monitor() or Gdk.Display.get_default().get_monitor(0)
            work = monitor.get_workarea()
            def initial():
                x, y, w, h = geometry()
                return (x, y) == (work.x + max(0, work.width-w-16), work.y + max(0, work.height-h-16))
            try: desktop_until(initial)
            except AssertionError as error: raise AssertionError(f'INITIAL_PORTRAIT_POSITION: {geometry()}') from error
            start = geometry()
            click(screen, child, '移動')
            def showing():
                frame = screen.tree(child.pid)
                return all(n in frame and frame[n].get_state_set().contains(screen.atspi.StateType.SHOWING)
                           for n in ('位置を確定', '移動を取り消す', '移動用ドラッグ領域'))
            try: desktop_until(showing)
            except AssertionError as error: raise AssertionError('MOVE_CONTROLS_VISIBLE') from error
            click(screen, child, '移動を取り消す')
            try: desktop_until(lambda: geometry()[:2] == start[:2])
            except AssertionError as error: raise AssertionError(f'MOVE_CANCEL_POSITION: {start} -> {geometry()}') from error
            project = root / 'ordinary-project'
            project.mkdir(mode=0o700)
            terminal, ordinary = pane(stack, url, token, project)
            sentinel = project / 'ordinary-alive'
            output(terminal, ordinary, 'echo ordinary > ordinary-alive\n')
            fixture.until(lambda: sentinel.exists() and sentinel.read_text() == 'ordinary\n')
            wait_sensitive(screen, child, '会話を開く')
            click(screen, child, '会話を開く')
            fixture.until(lambda: len(processes_of(child.pid)) == 1)
            child_pid = int(next(iter(processes_of(child.pid))))
            class Process:
                pid = child_pid
            conversation = Process()
            gui.WINDOW = CONVERSATION
            wait_sensitive(screen, conversation, '開始')
            gui.WINDOW = WINDOW
            for _ in range(5):
                button = screen.observe(child.pid, '会話を開く')['会話を開く']
                if button.get_state_set().contains(screen.atspi.StateType.SENSITIVE):
                    button.do_action(0)
            assert len(processes_of(child.pid)) == 1
            gui.WINDOW = CONVERSATION
            click(screen, conversation, '開始')
            wait_sensitive(screen, conversation, '本文を編集')
            fixture.until(lambda: current_binding(root, first_device) is not None)
            actor = root / 'state/desktop-work' / first_device
            fixture.until(lambda: (actor / 'started').exists())
            gui.WINDOW = WINDOW
            state(screen, child, '入力できます')
            binding = current_binding(root, first_device)
            first_label = label(screen, child.pid)
            assert binding and label(screen, child_b.pid).startswith('担当がいません')
            assert current_binding(root, second_device) is None
            audit_get_only(tap_b, second_device)
            click(screen, child_b, '閉じる')
            assert child_b.wait(timeout=6) == 0
            paint.changing(screen, child)
            click(screen, child, '動きを抑える')
            paint.still(screen, child)
            state(screen, child, '入力できます')
            click(screen, child, '動きを抑える')
            paint.changing(screen, child)
            paint.settings_set(settings, settings_config, False)
            desktop_until(lambda: 'システム設定により動きを抑えています' in screen.tree(child.pid))
            paint.still(screen, child)
            paint.settings_set(settings, settings_config, True)
            paint.changing(screen, child)
            # Minimize and restore through the WM's keyboard bindings. Restore
            # is an explicit selection, so the portrait should become active.
            gui.WINDOW = WINDOW
            x.click(screen.observe(child.pid, '移動')['移動'], screen)
            desktop_until(lambda: x.active() == win)
            # Clicking the button enters move mode; cancel before minimizing.
            desktop_until(showing)
            press_key(0xff1b)
            desktop_until(lambda: '移動' in screen.tree(child.pid))
            before_hide = geometry()
            x.chord(0xffe9, 0xffc6)  # Alt+F9: Openbox iconify
            desktop_until(lambda: 'Map State: IsUnMapped' in x.map_state(win))
            time.sleep(.4)
            corner = (before_hide[0] + 1, before_hide[1] + 1)
            hidden_pixel = paint.pixel(*corner)
            time.sleep(.5)
            assert paint.pixel(*corner) == hidden_pixel, 'hidden portrait affected the root pixels'
            for _ in range(8):
                previous_active = x.active()
                x.chord(0xffe9, 0xff09)  # Alt+Tab: explicit linear WM selection
                desktop_until(lambda: x.active() != previous_active)
                if x.active() == win:
                    break
            desktop_until(lambda: 'Map State: IsViewable' in x.map_state(win) and x.active() == win)
            desktop_until(lambda: geometry()[:2] == before_hide[:2])
            time.sleep(.4)
            assert paint.pixel(*corner) == hidden_pixel, 'composited window corner is not transparent'
            state(screen, child, '入力できます')
            press_key(0xff09)  # Give a GTK control keyboard focus.
            def portrait_control_focused():
                gui.WINDOW = WINDOW
                return any(node.get_state_set().contains(screen.atspi.StateType.FOCUSED)
                           for node in screen.tree(child.pid).values())
            desktop_until(portrait_control_focused)
            paint.changing(screen, child)
            # Stop the real compositor and observe the opaque fallback at the
            # same corner, while retaining readable controls and artwork.
            terminate(comp)
            desktop_until(lambda: not gs.is_composited())
            def opaque_corner():
                rgb = paint.pixel(*corner)
                return all(abs(actual - expected) <= 4 for actual, expected in zip(rgb, (31, 38, 51)))
            desktop_until(opaque_corner)
            assert len(set(paint.frame(screen, child)[0])) > 8
            state(screen, child, '入力できます')
            comp = subprocess.Popen([tool('xcompmgr'), '-n'], env=helper_env, stdout=log, stderr=log)
            stack.callback(terminate, comp)
            desktop_until(lambda: gs.is_composited())
            desktop_until(lambda: paint.pixel(*corner) == hidden_pixel)
            # Physical arrows and Enter/Escape exercise the top-level handler.
            physical_type('', screen.observe(child.pid, '移動')['移動'])
            press_key(0xff0d)
            desktop_until(showing)
            moving_origin = geometry()
            press_key(0xff51)
            desktop_until(lambda: geometry()[0] < moving_origin[0])
            press_key(0xff0d)
            desktop_until(lambda: '移動' in screen.tree(child.pid))
            committed = geometry()
            assert committed[0] < start[0]
            physical_type('', screen.observe(child.pid, '移動')['移動'])
            press_key(0xff0d)
            desktop_until(showing)
            moving_origin = geometry()
            press_key(0xff51)
            desktop_until(lambda: geometry()[0] < moving_origin[0])
            press_key(0xff1b)
            desktop_until(lambda: geometry()[:2] == committed[:2])
            click(screen, child, '移動')
            desktop_until(showing)
            drag_origin = geometry()
            paint.X11.drag(x, screen.observe(child.pid, '移動用ドラッグ領域')['移動用ドラッグ領域'], -60, -40, screen)
            desktop_until(lambda: geometry()[:2] != drag_origin[:2])
            click(screen, child, '位置を確定')
            desktop_until(lambda: '移動' in screen.tree(child.pid))
            dragged = geometry()
            assert dragged[:2] != committed[:2]
            # Reserve a real work area through Openbox's EWMH strut, then
            # inspect GDK's reported usable rectangle and the GTK allocation.
            dock = x.dock(400)
            try:
                desktop_until(lambda: monitor.get_workarea().y == 400)
            except AssertionError:
                print(subprocess.check_output(['xprop', '-id', hex(dock), '_NET_WM_WINDOW_TYPE', '_NET_WM_STRUT_PARTIAL'], text=True), flush=True)
                print(subprocess.check_output(['xprop', '-root', '_NET_WORKAREA', '_NET_CURRENT_DESKTOP'], text=True), flush=True)
                print(x.map_state(dock), flush=True)
                a = monitor.get_workarea()
                print('GDK workarea:', a.x, a.y, a.width, a.height, flush=True)
                raise
            def fits_workarea():
                area = monitor.get_workarea()
                px, py, pw, ph = geometry()
                return px >= area.x and py >= area.y and px + pw <= area.x + area.width and py + ph <= area.y + area.height
            try:
                desktop_until(fits_workarea)
            except AssertionError as error:
                a = monitor.get_workarea()
                raise AssertionError(f'SMALL_WORKAREA_FIT: window={geometry()} workarea={(a.x, a.y, a.width, a.height)}') from error
            shrunken = geometry()
            print("small workarea normal geometry:", shrunken, flush=True)
            assert shrunken[3] < dragged[3], (dragged, shrunken)
            # Two consecutive move completions ensure an unchanged allocation
            # cannot leave the window stuck in a pending move state.
            for _ in range(2):
                physical_type('', screen.observe(child.pid, '移動')['移動'])
                press_key(0xff0d)
                desktop_until(showing)
                desktop_until(fits_workarea)
                origin = geometry()
                print('small workarea moving geometry:', origin, flush=True)
                x.chord(0xffe1, 0xff51)  # Shift+Left, one pixel
                desktop_until(lambda: geometry()[0] == origin[0] - 1)
                press_key(0xff0d)
                desktop_until(lambda: '移動' in screen.tree(child.pid))
                desktop_until(fits_workarea)
            x.destroy(dock)
            desktop_until(lambda: monitor.get_workarea().y == 0)
            desktop_until(fits_workarea)
            gui.WINDOW = 'Focus sentinel'
            x.click(screen.observe(sentinel_window.pid, 'Focus sentinel entry')['Focus sentinel entry'], screen)
            desktop_until(sentinel_focused)
            for screen_value in ('busy', 'approval'):
                (actor / 'screen').write_text(screen_value)
                def portrait_label(prefix):
                    gui.WINDOW = WINDOW
                    return label(screen, child.pid).startswith(prefix)
                background_until(lambda: portrait_label('入力不可'))
                (actor / 'screen').write_text('idle')
                background_until(lambda: portrait_label('入力できます'))
            # Stop and restart A via its real conversation; B remains uncreated.
            gui.WINDOW = CONVERSATION
            wait_sensitive(screen, conversation, '停止')
            click(screen, conversation, '停止')
            gui.WINDOW = 'エージェントを停止'
            click(screen, conversation, '停止')
            gui.WINDOW = CONVERSATION
            wait_sensitive(screen, conversation, '開始')
            gui.WINDOW = WINDOW
            state(screen, child, '停止済み')
            gui.WINDOW = CONVERSATION
            click(screen, conversation, '開始')
            wait_sensitive(screen, conversation, '本文を編集')
            fixture.until(lambda: (current_binding(root, first_device) or {}).get('run_id') != binding['run_id'])
            replacement = current_binding(root, first_device)
            assert replacement['run_id'] != binding['run_id'] and replacement['pane_id'] != binding['pane_id']
            gui.WINDOW = WINDOW
            fixture.until(lambda: label(screen, child.pid).startswith('入力できます') and label(screen, child.pid) != first_label)
            assert current_binding(root, second_device) is None
            assert not (actor / 'input').exists() or not (actor / 'input').read_bytes()
            forbidden = {'desktop_conversation_change', 'desktop_conversation_receipt', 'agent_conversation', 'agent_conversation_source_watch'}
            assert not [c for c in commands(tap, address) if c.get('method') in forbidden]
            click(screen, child, '閉じる')
            assert child.wait(timeout=6) == 0
            before = len(commands(tap, address))
            time.sleep(2.5)
            assert len(commands(tap, address)) == before
            assert Path('/proc', str(child_pid)).exists()
            sentinel.unlink()
            output(terminal, ordinary, 'echo ordinary > ordinary-alive\n')
            fixture.until(lambda: sentinel.exists() and sentinel.read_text() == 'ordinary\n')
            gui.WINDOW = CONVERSATION
            click(screen, conversation, '閉じる')
            desktop_until(lambda: not Path('/proc', str(child_pid)).exists())
            # The initial A address existed before its conversation child. Any
            # other A-relay addresses are child connections; require explicit
            # proof and ensure no portrait reconnection was missed in this phase.
            assert {tap.peer_pids[a] for a, _ in tap.physical_commands} == {child.pid, child_pid}
            portrait_addresses = {a for a, _ in tap.physical_commands if tap.peer_pids[a] == child.pid}
            assert address in portrait_addresses
            for portrait_address in portrait_addresses:
                assert all(c.get('method') == 'desktop_conversation_get' and
                           c['params']['device_id'] == first_device for c in commands(tap, portrait_address))
            print('portrait/child socket PIDs:', sorted(set(tap.peer_pids.values())), flush=True)

            # Exercise the slot with ordinary child processes: normal close,
            # abnormal termination, then a successful retry via keyboard.
            slot_tap = stack.enter_context(trace_browser(url, track_sessions=True))
            trace_processes(slot_tap)
            slot = subprocess.Popen([desktop, 'portrait', '--live', '--url', slot_tap.url],
                                    env=env(configs[0]), stdin=subprocess.DEVNULL,
                                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            stack.callback(lambda: terminate(slot) if slot.poll() is None else None)
            gui.WINDOW = WINDOW
            wait_sensitive(screen, slot, '会話を開く')
            slot_win = paint.xid(slot.pid, WINDOW)
            # Select through the WM, then Tab/Space through actual GTK controls.
            for _ in range(8):
                if x.active() == slot_win:
                    break
                previous = x.active()
                x.chord(0xffe9, 0xff09)
                desktop_until(lambda: x.active() != previous)
            assert x.active() == slot_win
            x.chord(0xffe1, 0xff09)  # Shift+Tab reverse traversal
            def slot_move_visible(moving):
                nodes = screen.tree(slot.pid)
                def visible(name):
                    node = nodes.get(name)
                    return node is not None and node.get_state_set().contains(screen.atspi.StateType.SHOWING)
                return (visible('移動') != moving and all(visible(name) == moving for name in
                        ('位置を確定', '移動を取り消す', '移動用ドラッグ領域')))
            def stable_slot_geometry():
                deadline = time.monotonic() + 8
                previous, since = None, time.monotonic()
                while time.monotonic() < deadline:
                    current = paint.geometry(screen, slot)
                    if current != previous:
                        previous, since = current, time.monotonic()
                    elif time.monotonic() - since >= .4:
                        return current
                    time.sleep(.05)
                raise AssertionError(f'keyboard portrait geometry did not settle: {previous}')
            desktop_until(lambda: slot_move_visible(False))
            original = stable_slot_geometry()
            paint.keyboard_activate(screen, slot, '移動')
            desktop_until(lambda: slot_move_visible(True))
            moving_origin = stable_slot_geometry()
            press_key(0xff51)  # Left: ten pixels
            desktop_until(lambda: paint.geometry(screen, slot)[0] == moving_origin[0] - 10)
            press_key(0xff1b)
            desktop_until(lambda: slot_move_visible(False))
            desktop_until(lambda: paint.geometry(screen, slot)[:2] == original[:2])
            stable_slot_geometry()
            paint.keyboard_activate(screen, slot, '移動')
            desktop_until(lambda: slot_move_visible(True))
            moving_origin = stable_slot_geometry()
            x.chord(0xffe1, 0xff51)  # Shift+Left: one pixel
            desktop_until(lambda: paint.geometry(screen, slot)[0] == moving_origin[0] - 1)
            press_key(0xff0d)
            desktop_until(lambda: slot_move_visible(False))
            settled = stable_slot_geometry()
            assert settled[0] == moving_origin[0] - 1, (moving_origin, settled)
            paint.keyboard_activate(screen, slot, '動きを抑える')
            paint.still(screen, slot)
            paint.keyboard_activate(screen, slot, '動きを抑える')
            paint.changing(screen, slot)
            x.scroll(screen.observe(slot.pid, '立ち絵 女性船長')['立ち絵 女性船長'], screen)
            assert not (actor / 'input').exists() or not (actor / 'input').read_bytes()
            paint.keyboard_activate(screen, slot, '会話を開く')
            fixture.until(lambda: len(processes_of(slot.pid)) == 1)
            slot_pid = int(next(iter(processes_of(slot.pid))))
            class SlotConversation:
                pid = slot_pid
            gui.WINDOW = CONVERSATION
            screen.observe(slot_pid, '閉じる')
            click(screen, SlotConversation(), '閉じる')
            gui.WINDOW = WINDOW
            fixture.until(lambda: not Path('/proc', str(slot_pid)).exists())
            wait_sensitive(screen, slot, '会話を開く')
            click(screen, slot, '会話を開く')
            fixture.until(lambda: len(processes_of(slot.pid)) == 1)
            failed_pid = int(next(iter(processes_of(slot.pid))))
            gui.WINDOW = CONVERSATION
            screen.observe(failed_pid, '閉じる')
            os.kill(failed_pid, signal.SIGKILL)
            gui.WINDOW = WINDOW
            fixture.until(lambda: not Path('/proc', str(failed_pid)).exists())
            fixture.until(lambda: paint.text(screen, slot, '立ち絵の操作案内') == '会話ウィンドウを開けませんでした')
            wait_sensitive(screen, slot, '会話を開く')
            click(screen, slot, '会話を開く')
            fixture.until(lambda: len(processes_of(slot.pid)) == 1)
            retried_pid = int(next(iter(processes_of(slot.pid))))
            gui.WINDOW = CONVERSATION
            screen.observe(retried_pid, '閉じる')
            class RetriedConversation:
                pid = retried_pid
            click(screen, RetriedConversation(), '閉じる')
            gui.WINDOW = WINDOW
            fixture.until(lambda: not Path('/proc', str(retried_pid)).exists())
            wait_sensitive(screen, slot, '会話を開く')
            # Escape on an explicitly selected portrait closes only the display.
            for _ in range(8):
                if x.active() == slot_win:
                    break
                previous = x.active()
                x.chord(0xffe9, 0xff09)
                desktop_until(lambda: x.active() != previous)
            assert x.active() == slot_win
            press_key(0xff1b)
            assert slot.wait(timeout=6) == 0
            for address in {a for a, _ in slot_tap.physical_commands if slot_tap.peer_pids[a] == slot.pid}:
                assert all(c.get('method') == 'desktop_conversation_get' and c['params']['device_id'] == first_device
                           for c in commands(slot_tap, address))

            # /proc/self/exe resolves to a deleted ordinary copy, causing the
            # real launcher to fail without test hooks or a modified binary.
            unlinked = root / 'deleted-desktop'
            shutil.copy2(desktop, unlinked)
            fail_tap = stack.enter_context(trace_browser(url, track_sessions=True))
            fail = subprocess.Popen([str(unlinked), 'portrait', '--live', '--url', fail_tap.url],
                                    env=env(configs[0]), stdin=subprocess.DEVNULL,
                                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            stack.callback(lambda: terminate(fail) if fail.poll() is None else None)
            gui.WINDOW = WINDOW
            wait_sensitive(screen, fail, '会話を開く')
            unlinked.unlink()
            for _ in range(2):
                click(screen, fail, '会話を開く')
                fixture.until(lambda: paint.text(screen, fail, '立ち絵の操作案内') == '会話ウィンドウを開けませんでした')
                wait_sensitive(screen, fail, '会話を開く')
                assert not processes_of(fail.pid)
            audit_get_only(fail_tap, first_device)
            click(screen, fail, '閉じる')
            assert fail.wait(timeout=6) == 0

            # Reopen after both old clients have exited on a portrait-only tap.
            # Every connection here belongs to the portrait, including reconnects.
            tap_live = stack.enter_context(trace_browser(url, track_sessions=True))
            tap_live.idle_timeout = 25
            live = subprocess.Popen([desktop, 'portrait', '--live', '--url', tap_live.url],
                                    env=env(configs[0]), stdin=subprocess.DEVNULL,
                                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            stack.callback(lambda: terminate(live) if live.poll() is None else None)
            gui.WINDOW = WINDOW
            state(screen, live, '入力できます')
            fixture.until(lambda: len(tap_live.physical_commands) > 0)
            gate = HoldResponse(tap_live, 'desktop_conversation_get')
            gate.connection = next(a for a, _ in tap_live.physical_commands)
            tap_live.gate = gate
            assert gate.held.wait(8), 'old ready response was not held'
            try:
                (actor / 'screen').write_text('busy')
                gui.WINDOW = 'Focus sentinel'
                x.click(screen.observe(sentinel_window.pid, 'Focus sentinel entry')['Focus sentinel entry'], screen)
                desktop_until(sentinel_focused)
                def live_label(prefix):
                    gui.WINDOW = WINDOW
                    return label(screen, live.pid).startswith(prefix)
                # Timeout discards the held connection before a new GET is used.
                background_until(lambda: live_label('接続が切断されました'), timeout=18)
                background_until(lambda: live_label('入力不可'), timeout=18)
                assert len({a for a, _ in tap_live.physical_commands}) >= 2
            finally:
                gate.release.set()
            # Releasing the stale response cannot restore its ready display.
            end = time.monotonic() + 2.5
            while time.monotonic() < end:
                assert sentinel_focused()
                assert live_label('入力不可'), label(screen, live.pid)
                time.sleep(.05)
            audit_get_only(tap_live, first_device)
            (actor / 'screen').write_text('idle')
            background_until(lambda: live_label('入力できます'))
            server_process.terminate()
            server_process.wait(timeout=12)
            background_until(lambda: live_label('接続が切断されました'), timeout=18)
            url, token, server_process = stack.enter_context(server(root, search_path=str(bins) + ':/usr/bin:/bin', observe_disconnect=True))
            assert token is None
            tap_live.origin = urllib.parse.urlsplit(url)
            background_until(lambda: live_label('停止済み'), timeout=25)
            # Logout revokes the actual cookie; the live window must invalidate
            # its old target and settle on authentication required.
            call(url, '/api/v1/logout', cookie=cookie, method='POST')
            background_until(lambda: live_label('認証が必要です'), timeout=25)
            gui.WINDOW = WINDOW
            wait_sensitive(screen, live, '会話を開く', expected=False)
            audit_get_only(tap_live, first_device)
            click(screen, live, '閉じる')
            assert live.wait(timeout=6) == 0
            final_count = len(tap_live.physical_commands)
            time.sleep(2.5)
            assert len(tap_live.physical_commands) == final_count
            print('ok two devices, actor restart, stale reply, reconnect, server restart and auth', flush=True)


if __name__ == '__main__':
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:4]]
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 8 and sys.argv[4] == '--isolated':
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[5:], strict=True))
        main(*paths)
    else:
        assert len(sys.argv) == 4
        with tempfile.TemporaryDirectory(prefix='soda-live-portrait-session-') as session:
            env = dict(os.environ)
            for variable in ('DISPLAY', 'WAYLAND_DISPLAY', 'XAUTHORITY', 'DBUS_SESSION_BUS_ADDRESS', 'SODA_SESSION'):
                env.pop(variable, None)
            for variable in ('HOME', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'XDG_CACHE_HOME', 'XDG_RUNTIME_DIR'):
                path = Path(session) / variable
                path.mkdir(mode=0o700)
                env[variable] = str(path)
            env['DBUS_SYSTEM_BUS_ADDRESS'] = f'unix:path={session}/no-system-bus'
            subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation', 'private', '--net',
                            '--pid', '--fork', '--kill-child', '--mount-proc', 'dbus-run-session', '--',
                            sys.executable, str(Path(__file__).resolve()), *(str(path) for path in paths),
                            '--isolated', *namespaces], env=env, check=True)
