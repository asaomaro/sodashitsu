"""Real WM, settings, conversation, PTY and saved portrait integration."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))
import desktop_accessibility as gui
import smoke_desktop_live_portrait_gui as paint
import smoke_desktop_portrait as portrait
from smoke_desktop_connection_settings import held_lock, window
from smoke_desktop_conversation_actions import compile_fixture, current_binding, dedicated, device
from smoke_desktop_live_portrait import desktop_until, state, tool
from smoke_desktop_preferences_races import action, size, expect_ui
from smoke_desktop_reminders import node_state, press_key, wait_sensitive
from smoke_desktop_webview import physical_type
from smoke_agent_extra_detection import output
from smoke_operator_requests import server, login
from smoke_terminal_clipboard import terminate, x11
from smoke_web_preview_registration import pane
import smoke_machine_ssh as fixture
from smoke_voice_python_worker import WORKER

SETTINGS = '操舵室の設定'
CONVERSATION = '操舵室の会話'


def focused_names(screen, child, diagnostics):
    """Return focused accessible name and ancestors (GTK combos focus a child)."""
    result = set()
    frame = screen.tree(child.pid).get(SETTINGS)
    pending = [frame] if frame is not None else []
    while pending:
        node = pending.pop()
        try:
            pending.extend(node.get_child_at_index(i) for i in range(node.get_child_count()))
            if not node.get_state_set().contains(screen.atspi.StateType.FOCUSED):
                continue
            ancestors = []
            for _ in range(12):
                if node is None:
                    break
                result.add(node.get_name())
                ancestors.append((node.get_name(), node.get_role_name()))
                node = node.get_parent()
            diagnostics.append(ancestors)
        except (RuntimeError, AttributeError):
            continue
    return result


def combo_diagnostics(screen, child):
    result = []
    tree = screen.tree(child.pid)
    for name in ('話者', '立ち絵の素材'):
        pending = [(tree.get(name), 0)]
        while pending:
            node, depth = pending.pop()
            if node is None:
                continue
            try:
                result.append((name, depth, node.get_name(), node.get_role_name(),
                               str(node.get_state_set().get_states())))
                pending.extend((node.get_child_at_index(i), depth + 1) for i in range(node.get_child_count()))
            except (RuntimeError, AttributeError):
                continue
    return result


def key_button(screen, child, label):
    gui.WINDOW = SETTINGS
    node = screen.observe(child.pid, label)[label]
    physical_type('', node)
    press_key(0x20)


def set_character(screen, child, index):
    gui.WINDOW = SETTINGS
    anchor = screen.observe(child.pid, '接続先URL')['接続先URL']
    physical_type('', anchor)
    press_key(0xff09)
    press_key(0xff50)
    for _ in range(index):
        press_key(0xff54)


def combo_selection(screen, child, name, expected):
    try:
        node = screen.tree(child.pid)[name]
        selection = node.get_selection_iface()
        return (selection.get_n_selected_children() == 1 and
                selection.get_selected_child(0).get_name() == expected)
    except (KeyError, RuntimeError, AttributeError):
        return False


def speaker_menu_visible(screen, child):
    try:
        combo = screen.tree(child.pid)['話者']
        return any(combo.get_child_at_index(i).get_role() == screen.atspi.Role.MENU and
                   combo.get_child_at_index(i).get_state_set().contains(screen.atspi.StateType.SHOWING)
                   for i in range(combo.get_child_count()))
    except (KeyError, RuntimeError, AttributeError):
        return False


def document(path, character, size_value, reduced):
    value = json.loads(path.read_text())
    assert value['server_origin'] is None
    assert value['portrait'] == {'character': character, 'size': size_value, 'reduced_motion': reduced}
    assert path.stat().st_mode & 0o777 == 0o600


def controlled_preview(root):
    """Private worker/player hold point; this is not a real CORE/ALSA test."""
    base = root / 'preview-control'
    assets, runtime, data, bins = (base / name for name in ('assets', 'runtime', 'data', 'bin'))
    for directory in (assets, runtime, data, bins):
        directory.mkdir(mode=0o700, parents=True)
    (assets / 'resident.py').write_bytes(WORKER.read_bytes())
    (data / 'mode').write_text('normal')
    ready, release = base / 'playing', base / 'release'
    player = bins / 'aplay'
    player.write_text(f'''#!/usr/bin/python3
import pathlib, sys, time
assert sys.argv[1:] == ['-q', '-D', 'capture']
assert sys.stdin.buffer.read().startswith(b'RIFF')
pathlib.Path({str(ready)!r}).touch()
while not pathlib.Path({str(release)!r}).exists():
    time.sleep(.02)
''')
    player.chmod(0o700)
    profile = base / 'profile.json'
    profile.write_text(json.dumps({'schema': 1, 'python': '/usr/bin/python3',
        'assets_dir': str(assets), 'runtime_dir': str(runtime), 'data_dir': str(data),
        'core_version': '0.17.1', 'speaker': 8, 'device': 'capture'}))
    return bins, profile, ready, release


def live_image(screen, child, name, filename, crop, expected_size):
    from gi.repository import Gdk, GdkPixbuf
    gui.WINDOW = portrait.WINDOW
    node = screen.observe(child.pid, name)[name]
    width, height = expected_size
    original = GdkPixbuf.Pixbuf.new_from_file(str(portrait.ASSETS / filename))
    expected = original.new_subpixbuf(*crop).scale_simple(width, height, GdkPixbuf.InterpType.BILINEAR)
    wanted = portrait.colors(expected)
    # Interior flat, opaque pixels tolerate Cairo's half-pixel centering while
    # retaining a comparison against the actual source artwork.
    samples = []
    for y in range(2, height - 2, 2):
        for x in range(2, width - 2, 2):
            pixel = wanted(x, y)
            if pixel[3] < 250:
                continue
            neighbors = (wanted(x + dx, y + dy) for dx, dy in ((-1, 0), (1, 0), (0, -1), (0, 1)))
            if all(neighbor[3] >= 250 and all(abs(neighbor[i] - pixel[i]) <= 8 for i in range(3))
                   for neighbor in neighbors):
                samples.append((x, y, pixel[:3]))
    assert len(samples) >= 30 and len({rgb for _, _, rgb in samples}) >= 5, (filename, len(samples))
    print(f'live source {filename}: {len(samples)} samples, {len({rgb for _, _, rgb in samples})} colors', flush=True)
    diagnostic = {}
    def observed():
        rect = node.get_component_iface().get_extents(screen.atspi.CoordType.SCREEN)
        diagnostic['canvas'] = (rect.x, rect.y, rect.width, rect.height)
        if rect.height != height or rect.width < width:
            return False
        image = Gdk.pixbuf_get_from_window(Gdk.get_default_root_window(), rect.x, rect.y, rect.width, rect.height)
        if image is None:
            return False
        actual = portrait.colors(image)
        center = (rect.width - width) // 2
        counts = []
        for offset in (center, center + ((rect.width - width) % 2)):
            matches = sum(all(abs(actual(offset + x, y)[i] - rgb[i]) <= 12 for i in range(3))
                          for x, y, rgb in samples)
            counts.append((offset, matches, len(samples)))
        diagnostic['matches'] = counts
        return max(count[1] for count in counts) * 100 >= len(samples) * 98
    try:
        fixture.until(observed)
    except AssertionError as error:
        raise AssertionError(f'live image {name!r} ({filename}) mismatch: {diagnostic!r}') from error
    print(f'live image {name}: {diagnostic!r}', flush=True)


def main(soda, cli, desktop):
    import gi
    gi.require_version('Gtk', '3.0')
    gi.require_version('Gdk', '3.0')
    from gi.repository import Gdk
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix='settings-focus-') as temporary, ExitStack() as stack:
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
        wm = subprocess.Popen([tool('openbox')], env=helper_env, stdout=log, stderr=log)
        stack.callback(terminate, wm)
        compositor = subprocess.Popen([tool('xcompmgr'), '-n'], env=helper_env, stdout=log, stderr=log)
        stack.callback(terminate, compositor)
        Gdk.init([])
        x = paint.X11()
        stack.callback(x.close)
        desktop_until(lambda: bool(x.owner('WM_S0')) and Gdk.Screen.get_default().is_composited())
        xsettings, xsettings_config = paint.settings_start(root, helper_env, tool('xsettingsd'), x)
        stack.callback(terminate, xsettings)
        screen = gui.Screen()
        config = root / 'config'
        config.mkdir(mode=0o700)
        env = {**display, 'HOME': str(root), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8',
               'XDG_CONFIG_HOME': str(config), 'TMPDIR': str(root),
               'DBUS_SESSION_BUS_ADDRESS': os.environ['DBUS_SESSION_BUS_ADDRESS'],
               'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'}
        doc = config / 'sodashitsu/desktop.json'
        preview_bin, preview_profile, playing, release_preview = controlled_preview(root)
        # No server URL: configure and open an offline portrait.
        with window(str(desktop), env, ['settings']) as settings:
            expect_ui(screen, settings, '', 192)
            gui.WINDOW = SETTINGS
            url = screen.observe(settings.pid, '接続先URL')['接続先URL']
            physical_type('', url)
            names = set()
            focus_trace = []
            # A full cycle must reach each enabled control, including combo
            # ancestors; Stop is intentionally insensitive when idle.
            for _ in range(35):
                names.update(focused_names(screen, settings, focus_trace))
                press_key(0xff09)
                time.sleep(.03)
            required = {'接続先URL', '立ち絵の素材', '立ち絵のサイズ', '動きを抑える',
                        '音声プロファイル', '選ぶ…', '消す', '話者', '音声を有効にする',
                        'ミュート', '話者一覧を取得', '試し聞き', '保存', '再読込み',
                        '変更を取り消す', '閉じる'}
            # GTK exposes the combo boxes without a focused accessible node.
            # Verify the Tab targets by operating their actual selection/menu.
            set_character(screen, settings, 1)
            fixture.until(lambda: combo_selection(screen, settings, '立ち絵の素材', '男性船長'))
            press_key(0xff50)
            fixture.until(lambda: combo_selection(screen, settings, '立ち絵の素材', '女性船長'))
            names.add('立ち絵の素材')
            print('Tab reached portrait combo: male selected, female restored', flush=True)
            profile_entry = screen.observe(settings.pid, '音声プロファイル')['音声プロファイル']
            physical_type('', profile_entry)
            for _ in range(3):
                press_key(0xff09)
            x.chord(0xffe9, 0xff54)  # GTK combo default: Alt+Down opens the menu.
            try:
                fixture.until(lambda: speaker_menu_visible(screen, settings))
            except AssertionError as error:
                raise AssertionError(f'speaker menu did not open: {combo_diagnostics(screen, settings)!r}') from error
            press_key(0xff1b)
            try:
                fixture.until(lambda: not speaker_menu_visible(screen, settings))
            except AssertionError as error:
                raise AssertionError(f'speaker menu did not close: {combo_diagnostics(screen, settings)!r}') from error
            assert combo_selection(screen, settings, '話者', 'プロファイルの既定')
            names.add('話者')
            print('Tab reached speaker combo: menu opened and dismissed, default retained', flush=True)
            assert required <= names, (required - names, names, focus_trace, combo_diagnostics(screen, settings))
            assert node_state(screen, settings, '停止', screen.atspi.StateType.SENSITIVE, False)
            size(screen, settings, 96)
            action(screen, settings, '動きを抑える')
            action(screen, settings, '保存')
            screen.observe(settings.pid, '保存しました。')
            document(doc, 'captain-female', 96, True)
            gui.WINDOW = SETTINGS
            screen.close(settings)
        with portrait.window(str(desktop), env, []) as old:
            gui.WINDOW = portrait.WINDOW
            portrait.observe_drawing(screen, old, '女性船長', 'captain-female.png', (133, 6, 732, 1521), (46, 96))
            with window(str(desktop), env, ['settings']) as settings:
                gui.WINDOW = SETTINGS
                wait_sensitive(screen, settings, '保存')
                set_character(screen, settings, 2)
                size(screen, settings, 160)
                action(screen, settings, '動きを抑える')
                action(screen, settings, '保存')
                screen.observe(settings.pid, '保存しました。')
                document(doc, 'captain-robot', 160, False)
                screen.close(settings)
            gui.WINDOW = portrait.WINDOW
            portrait.observe_drawing(screen, old, '女性船長', 'captain-female.png', (133, 6, 732, 1521), (46, 96))
            with portrait.window(str(desktop), env, []) as new:
                portrait.observe_drawing(screen, new, 'ロボット船長', 'captain-robot.png', (150, 10, 870, 1359), (102, 160))
                screen.close(new)
            screen.close(old)
        # Restore female/reduced through the UI for the live animation check.
        with window(str(desktop), env, ['settings']) as settings:
            set_character(screen, settings, 0)
            size(screen, settings, 96)
            action(screen, settings, '動きを抑える')
            action(screen, settings, '保存')
            screen.observe(settings.pid, '保存しました。')
            document(doc, 'captain-female', 96, True)
            screen.close(settings)
        url, token, _ = stack.enter_context(server(root, search_path=str(bins) + ':/usr/bin:/bin', observe_disconnect=True))
        cookie = login(url, token)
        project = root / 'project'
        project.mkdir(mode=0o700)
        terminal, target = pane(stack, url, token, project)
        sentinel = project / 'ordinary-alive'
        output(terminal, target, 'echo before > ordinary-alive\n')
        fixture.until(lambda: sentinel.exists() and sentinel.read_text() == 'before\n')
        with dedicated(str(desktop), env, url, cookie) as conversation:
            gui.WINDOW = CONVERSATION
            wait_sensitive(screen, conversation, '開始')
            screen.observe(conversation.pid, '開始')['開始'].do_action(0)
            wait_sensitive(screen, conversation, '本文を編集')
            actor_input = root / 'state/desktop-work' / device(config) / 'input'
            before_input = actor_input.read_bytes() if actor_input.exists() else b''
            screen.observe(conversation.pid, '本文を編集')['本文を編集'].do_action(0)
            editor = screen.observe(conversation.pid, '送信本文')['送信本文']
            x.click(editor, screen)
            convo_xid = paint.xid(conversation.pid, CONVERSATION)
            desktop_until(lambda: x.active() == convo_xid and x.focus_within(convo_xid))
            with window(str(desktop), {**env, 'PATH': str(preview_bin)}, ['settings']) as settings:
                gui.WINDOW = SETTINGS
                wait_sensitive(screen, settings, '保存')
                # Observe a parented dirty reload dialog, Escape, then focus return.
                field = screen.observe(settings.pid, '接続先URL')['接続先URL']
                physical_type('http://127.0.0.1:1', field)
                key_button(screen, settings, '再読込み')
                gui.WINDOW = '再読込み'
                screen.observe(settings.pid, '戻る')
                press_key(0xff1b)
                gui.WINDOW = SETTINGS
                desktop_until(lambda: node_state(screen, settings, '再読込み', screen.atspi.StateType.FOCUSED, True))
                key_button(screen, settings, '閉じる')
                gui.WINDOW = '未保存の変更'
                screen.observe(settings.pid, '編集に戻る')
                press_key(0xff1b)
                gui.WINDOW = SETTINGS
                desktop_until(lambda: node_state(screen, settings, '閉じる', screen.atspi.StateType.FOCUSED, True))
                x.scroll(screen.observe(settings.pid, '接続先URL')['接続先URL'], screen)
                action(screen, settings, '変更を取り消す')
                assert (actor_input.read_bytes() if actor_input.exists() else b'') == before_input
                # Switch back to the actual conversation while the settings
                # save completes in the background; observe WM and control focus.
                with held_lock(doc):
                    action(screen, settings, '保存')
                    screen.observe(settings.pid, '保存中')
                    gui.WINDOW = CONVERSATION
                    x.click(screen.observe(conversation.pid, '送信本文')['送信本文'], screen)
                    desktop_until(lambda: x.active() == convo_xid and x.focus_within(convo_xid))
                    physical_type('before', screen.observe(conversation.pid, '送信本文')['送信本文'])
                gui.WINDOW = SETTINGS
                screen.observe(settings.pid, '保存しました。')
                assert x.active() == convo_xid and x.focus_within(convo_xid)
                gui.WINDOW = CONVERSATION
                assert node_state(screen, conversation, '送信本文', screen.atspi.StateType.FOCUSED, True)
                physical_type('after', screen.observe(conversation.pid, '送信本文')['送信本文'])
                text = screen.observe(conversation.pid, '送信本文')['送信本文'].get_text_iface()
                assert screen.atspi.Text.get_text(text, 0, -1) == 'beforeafter'
                gui.WINDOW = SETTINGS
                profile_entry = screen.observe(settings.pid, '音声プロファイル')['音声プロファイル']
                assert profile_entry.get_editable_text_iface().set_text_contents(str(preview_profile))
                action(screen, settings, '試し聞き')
                screen.observe(settings.pid, '試し聞き中です。')
                fixture.until(playing.exists, timeout=15)
                gui.WINDOW = CONVERSATION
                x.click(screen.observe(conversation.pid, '送信本文')['送信本文'], screen)
                desktop_until(lambda: x.active() == convo_xid and x.focus_within(convo_xid))
                release_preview.touch()
                gui.WINDOW = SETTINGS
                screen.observe(settings.pid, '試し聞きが終わりました。')
                assert x.active() == convo_xid and x.focus_within(convo_xid)
                gui.WINDOW = CONVERSATION
                assert node_state(screen, conversation, '送信本文', screen.atspi.StateType.FOCUSED, True)
                physical_type('preview', screen.observe(conversation.pid, '送信本文')['送信本文'])
                assert screen.atspi.Text.get_text(screen.tree(conversation.pid)['送信本文'].get_text_iface(), 0, -1) == 'beforeafterpreview'
                assert (actor_input.read_bytes() if actor_input.exists() else b'') == before_input
                gui.WINDOW = SETTINGS
                action(screen, settings, '変更を取り消す')
                screen.observe(settings.pid, '変更を取り消しました。')
                x.click(screen.observe(settings.pid, '接続先URL')['接続先URL'], screen)
                settings_xid = paint.xid(settings.pid, SETTINGS)
                desktop_until(lambda: x.active() == settings_xid and x.focus_within(settings_xid))
                x.chord(0xffe9, 0xffc1)  # Alt+F4, ordinary WM close.
                stdout, stderr = settings.communicate(timeout=8)
                assert settings.returncode == 0 and not stdout and not stderr, (settings.returncode, stdout, stderr)
                desktop_until(lambda: x.active() == convo_xid and x.focus_within(convo_xid))
                gui.WINDOW = CONVERSATION
                desktop_until(lambda: node_state(screen, conversation, '送信本文', screen.atspi.StateType.FOCUSED, True))
            sentinel.unlink()
            output(terminal, target, 'echo after > ordinary-alive\n')
            fixture.until(lambda: sentinel.exists() and sentinel.read_text() == 'after\n')
            with window(str(desktop), {**env, 'SODA_SESSION': cookie.split('=', 1)[1]},
                        ['portrait', '--live', '--url', url]) as live:
                gui.WINDOW = portrait.WINDOW
                screen.observe(live.pid, '動きを抑える')
                state(screen, live, '入力できます')
                fixture.until(lambda: node_state(screen, live, '動きを抑える', screen.atspi.StateType.CHECKED, True))
                paint.still(screen, live)
                action(screen, live, '動きを抑える', portrait.WINDOW)
                fixture.until(lambda: node_state(screen, live, '動きを抑える', screen.atspi.StateType.CHECKED, False))
                fixture.until(lambda: 'システム設定により動きを抑えています' not in screen.tree(live.pid))
                try:
                    paint.changing(screen, live)
                except AssertionError as error:
                    tree = screen.tree(live.pid)
                    observed = []
                    for name, node in tree.items():
                        try:
                            observed.append((name, node.get_role_name(), str(node.get_state_set().get_states())))
                        except (RuntimeError, AttributeError):
                            continue
                    actor = root / 'state/desktop-work' / device(config)
                    actor_files = {name: (actor / name).read_text(errors='replace')
                                   for name in ('started', 'screen') if (actor / name).is_file()}
                    xid = paint.xid(live.pid, portrait.WINDOW)
                    raise AssertionError(f'live did not animate: tree={observed!r}; actor={actor_files!r}; '
                        f'binding={current_binding(root, device(config))!r}; '
                        f'geometry={paint.geometry(screen, live)!r}; X11={x.map_state(xid)!r}') from error
                paint.settings_set(xsettings, xsettings_config, False)
                desktop_until(lambda: 'システム設定により動きを抑えています' in screen.tree(live.pid))
                paint.still(screen, live)
                paint.settings_set(xsettings, xsettings_config, True)
                paint.changing(screen, live)
                action(screen, live, '動きを抑える', portrait.WINDOW)
                fixture.until(lambda: node_state(screen, live, '動きを抑える', screen.atspi.StateType.CHECKED, True))
                paint.still(screen, live)
                live_image(screen, live, '立ち絵 女性船長', 'captain-female.png', (133, 6, 732, 1521), (46, 96))
                action(screen, live, '動きを抑える', portrait.WINDOW)
                fixture.until(lambda: node_state(screen, live, '動きを抑える', screen.atspi.StateType.CHECKED, False))
                paint.changing(screen, live)
                with window(str(desktop), env, ['settings']) as editor:
                    set_character(screen, editor, 2)
                    size(screen, editor, 160)
                    action(screen, editor, '保存')
                    screen.observe(editor.pid, '保存しました。')
                    document(doc, 'captain-robot', 160, True)
                    screen.close(editor)
                gui.WINDOW = portrait.WINDOW
                assert '立ち絵 女性船長' in screen.tree(live.pid)
                assert node_state(screen, live, '動きを抑える', screen.atspi.StateType.CHECKED, False)
                with window(str(desktop), {**env, 'SODA_SESSION': cookie.split('=', 1)[1]},
                            ['portrait', '--live', '--url', url]) as new_live:
                    gui.WINDOW = portrait.WINDOW
                    state(screen, new_live, '入力できます')
                    fixture.until(lambda: node_state(screen, new_live, '動きを抑える', screen.atspi.StateType.CHECKED, True))
                    live_image(screen, new_live, '立ち絵 ロボット船長', 'captain-robot.png', (150, 10, 870, 1359), (102, 160))
                    screen.close(new_live)
                gui.WINDOW = portrait.WINDOW
                action(screen, live, '動きを抑える', portrait.WINDOW)
                fixture.until(lambda: node_state(screen, live, '動きを抑える', screen.atspi.StateType.CHECKED, True))
                paint.still(screen, live)
                live_image(screen, live, '立ち絵 女性船長', 'captain-female.png', (133, 6, 732, 1521), (46, 96))
                screen.close(live)
            gui.WINDOW = CONVERSATION
            screen.observe(conversation.pid, '編集を取り消す')['編集を取り消す'].do_action(0)
            screen.close(conversation)
        print('ok WM settings controls, drafts, offline saved portraits, conversation/PTy and live reduced motion', flush=True)


if __name__ == '__main__':
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:4]]
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 8 and sys.argv[4] == '--isolated':
        assert all(own != old for own, old in zip(namespaces, sys.argv[5:], strict=True))
        main(*paths)
    else:
        assert len(sys.argv) == 4
        with tempfile.TemporaryDirectory(prefix='settings-focus-session-') as session:
            env = dict(os.environ)
            for key in ('DISPLAY', 'WAYLAND_DISPLAY', 'XAUTHORITY', 'DBUS_SESSION_BUS_ADDRESS', 'SODA_SESSION'):
                env.pop(key, None)
            for key in ('HOME', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'XDG_CACHE_HOME', 'XDG_RUNTIME_DIR'):
                directory = Path(session) / key
                directory.mkdir(mode=0o700)
                env[key] = str(directory)
            env['DBUS_SYSTEM_BUS_ADDRESS'] = f'unix:path={session}/no-system-bus'
            subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation',
                'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc',
                'dbus-run-session', '--', '/usr/bin/python3', '-B', str(Path(__file__).resolve()),
                *(str(path) for path in paths), '--isolated', *namespaces], env=env, check=True)
