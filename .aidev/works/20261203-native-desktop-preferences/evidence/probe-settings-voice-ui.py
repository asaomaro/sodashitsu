"""Ordinary GTK settings draft, real CORE preview and persisted defaults.

Usage: probe-settings-voice-ui.py SODA DESKTOP. The wrapper provides private
namespaces, HOME/XDG and D-Bus; SODA_TEST_VOICE_HOME/APLAY/XVFB are required.
The loopback listener only records connections, and ALSA uses a file/null sink.
"""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading
import time

ROOT = Path('/workspaces/sodashiitsu-rust')
sys.path.insert(0, str(ROOT / 'scripts'))
import desktop_accessibility as gui
from smoke_desktop_connection_settings import window
from smoke_desktop_reminders import node_state, press_key, wait_sensitive
from smoke_desktop_webview import physical_type
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import x11
from smoke_voice_alsa_playback import alsa_env, pcm
from smoke_voice_python_worker import ASSETS, arguments, validate_wav

TITLE = '操舵室の設定'
SPEAKER_TWO = '四国めたん・ノーマル'  # CORE 0.17.1 research: ID 2


def set_text(screen, child, name, value):
    gui.WINDOW = TITLE
    field = screen.observe(child.pid, name)[name]
    assert field.get_editable_text_iface().set_text_contents(value)


def click(screen, child, title, name):
    gui.WINDOW = title
    node = screen.observe(child.pid, name)[name]
    physical_type('', node)
    press_key(0x20)  # Space activates the focused GTK button or toggle.


def set_size(screen, child, value):
    gui.WINDOW = TITLE
    spin = screen.observe(child.pid, '立ち絵のサイズ')['立ち絵のサイズ']
    physical_type('', spin)
    assert spin.get_editable_text_iface().set_text_contents(value)
    press_key(0xff09)  # Tab commits the spin button adjustment.


def text_value(screen, child, name):
    node = screen.tree(child.pid)[name]
    return screen.atspi.Text.get_text(node.get_text_iface(), 0, -1)


def select_by_keys(screen, child, name, index, expected):
    """GTK ComboBox helper; adjust here if final accessible ordering differs."""
    gui.WINDOW = TITLE
    anchors = {'立ち絵の素材': ('接続先URL', 1), '話者': ('音声プロファイル', 3)}
    anchor, tabs = anchors[name]
    entry = screen.observe(child.pid, anchor, name)[anchor]
    physical_type('', entry)
    for _ in range(tabs):
        press_key(0xff09)  # Tab reaches the GTK combo's internal focus target.
    press_key(0xff50)  # Home: first option.
    for _ in range(index):
        press_key(0xff54)  # Down.
    def selected():
        try:
            node = screen.tree(child.pid)[name]
            selection = node.get_selection_iface()
            return selection.get_n_selected_children() == 1 and expected in selection.get_selected_child(0).get_name()
        except (AttributeError, RuntimeError, KeyError, NotImplementedError):
            return False
    try:
        fixture.until(selected, timeout=2)
    except AssertionError:
        press_key(0xff0d)  # Commit if GTK opened a selection menu.
        try:
            fixture.until(selected, timeout=8)
        except AssertionError as error:
            tree = screen.tree(child.pid)
            states = {}
            for label, node in tree.items():
                try:
                    if node.get_state_set().contains(screen.atspi.StateType.FOCUSED):
                        states[label] = str(node.get_role())
                except (RuntimeError, AttributeError):
                    pass
            raise AssertionError(f'{name!r} did not select {expected!r}; focused={states!r}; tree={list(tree)!r}') from error


def check(screen, child, name, value):
    fixture.until(lambda: node_state(screen, child, name, screen.atspi.StateType.CHECKED, value))


def toggle(screen, child, name, value):
    click(screen, child, TITLE, name)
    check(screen, child, name, value)


def unchanged(path, before, mode):
    assert path.read_bytes() == before and path.stat().st_mode & 0o777 == mode


def main(soda, desktop):
    with tempfile.TemporaryDirectory(prefix='settings-voice-ui-') as temporary, ExitStack() as stack:
        root = Path(temporary)
        display, audio = root / 'display', root / 'audio'
        display.mkdir(mode=0o700)
        audio.mkdir(mode=0o700)
        xdisplay = stack.enter_context(x11(display))
        os.environ.update(xdisplay)
        os.environ.update({'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'})
        screen = gui.Screen()
        installed = Path(os.environ['SODA_TEST_VOICE_HOME']).resolve(strict=True)
        aplay = Path(os.environ['SODA_TEST_APLAY']).resolve(strict=True)
        audio_env = alsa_env(audio, str(aplay))
        profile = audio / 'profile.json'
        profile.write_text(json.dumps({'schema': 1, 'python': '/usr/bin/python3',
            'python_path': str(installed / 'python'), 'assets_dir': str(ASSETS),
            'runtime_dir': str(installed / 'runtime'), 'data_dir': str(audio / 'data'),
            'core_version': '0.17.1', 'speaker': 8, 'device': 'capture'}))
        profile_before = profile.read_bytes()
        listener = stack.enter_context(socket.socket(socket.AF_INET, socket.SOCK_STREAM))
        listener.bind(('127.0.0.1', 0))
        listener.listen()
        listener.settimeout(0.1)
        connections = []
        stopping = threading.Event()
        def accept():
            while not stopping.is_set():
                try:
                    conn, address = listener.accept()
                    connections.append(address)
                    conn.close()
                except socket.timeout:
                    pass
        thread = threading.Thread(target=accept, daemon=True)
        thread.start()
        stack.callback(lambda: (stopping.set(), thread.join(timeout=3)))
        origin = f'http://127.0.0.1:{listener.getsockname()[1]}'
        config = root / 'config' / 'sodashitsu'
        config.mkdir(mode=0o700, parents=True)
        settings = config / 'desktop.json'
        settings.write_text(json.dumps({'schema': 1, 'server_origin': origin}))
        settings.chmod(0o600)
        before, mode = settings.read_bytes(), settings.stat().st_mode & 0o777
        env = {'PATH': audio_env['PATH'], 'ALSA_CONFIG_PATH': audio_env['ALSA_CONFIG_PATH'],
               'HOME': str(root), 'TMPDIR': str(root), 'LANG': 'C.UTF-8', 'TZ': 'UTC',
               'XDG_CONFIG_HOME': str(config.parent), **xdisplay,
               'DBUS_SESSION_BUS_ADDRESS': os.environ['DBUS_SESSION_BUS_ADDRESS'],
               'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'}
        command = arguments(str(soda), ASSETS, installed / 'runtime', audio / 'expected-data', '-', installed / 'python')
        command[command.index('--speaker') + 1] = '2'
        command[command.index('--text') + 1] = 'こんにちは。操舵室の音声です。'
        result = subprocess.run(command, env=env, capture_output=True, timeout=60)
        assert result.returncode == 0, result.stderr
        validate_wav(result.stdout)
        expected = pcm(result.stdout)
        capture = audio / 'capture.pcm'
        with window(str(desktop), env, ['settings']) as child:
            gui.WINDOW = TITLE
            wait_sensitive(screen, child, '保存')
            assert text_value(screen, child, '接続先URL') == origin
            select_by_keys(screen, child, '立ち絵の素材', 2, 'ロボット船長')
            set_size(screen, child, '96')
            toggle(screen, child, '動きを抑える', True)
            entry = screen.observe(child.pid, '音声プロファイル')['音声プロファイル']
            physical_type(str(profile), entry)
            check(screen, child, '音声を有効にする', False)
            check(screen, child, 'ミュート', False)
            click(screen, child, TITLE, '話者一覧を取得')
            screen.observe(child.pid, '話者一覧を取得しました。')
            select_by_keys(screen, child, '話者', 1, SPEAKER_TWO)
            unchanged(settings, before, mode)
            click(screen, child, TITLE, '試し聞き')
            fixture.until(lambda: capture.exists() and capture.stat().st_size > 0, timeout=60)
            wait_sensitive(screen, child, '試し聞き', timeout=60)
            actual = capture.read_bytes()
            assert actual.startswith(expected), (len(actual), len(expected))
            padding = actual[len(expected):]
            assert len(padding) < 6000 and not any(padding)
            unchanged(settings, before, mode)
            # Stop an in-flight retry, then verify another retry can be started.
            click(screen, child, TITLE, '試し聞き')
            wait_sensitive(screen, child, '停止')
            click(screen, child, TITLE, '停止')
            wait_sensitive(screen, child, '試し聞き', timeout=60)
            toggle(screen, child, 'ミュート', True)
            prior = (capture.stat().st_mtime_ns, capture.read_bytes())
            click(screen, child, TITLE, '試し聞き')
            screen.observe(child.pid, 'ミュートを解除してから試し聞きしてください。')
            time.sleep(0.5)
            assert (capture.stat().st_mtime_ns, capture.read_bytes()) == prior
            toggle(screen, child, 'ミュート', False)
            click(screen, child, TITLE, '試し聞き')
            wait_sensitive(screen, child, '試し聞き', timeout=60)
            unchanged(settings, before, mode)
            click(screen, child, TITLE, '保存')
            screen.observe(child.pid, '保存しました。')
            saved = json.loads(settings.read_text())
            assert saved['server_origin'] == origin
            assert saved['portrait'] == {'character': 'captain-robot', 'size': 96, 'reduced_motion': True}
            assert saved['voice'] == {'profile': str(profile), 'speaker': 2, 'enabled': False, 'muted': False}
            assert settings.stat().st_mode & 0o777 == 0o600
            click(screen, child, TITLE, '再読込み')
            screen.observe(child.pid, '再読込みしました。')
            assert text_value(screen, child, '音声プロファイル') == str(profile)
            check(screen, child, '動きを抑える', True)
            check(screen, child, '音声を有効にする', False)
            check(screen, child, 'ミュート', False)
            gui.WINDOW = TITLE
            screen.close(child)
        with window(str(desktop), env, ['settings']) as child:
            gui.WINDOW = TITLE
            wait_sensitive(screen, child, '保存')
            assert text_value(screen, child, '接続先URL') == origin
            assert text_value(screen, child, '音声プロファイル') == str(profile)
            assert text_value(screen, child, '立ち絵のサイズ') == '96'
            check(screen, child, '動きを抑える', True)
            check(screen, child, '音声を有効にする', False)
            check(screen, child, 'ミュート', False)
            # Selection labels for an unloaded list contain the persisted ID.
            assert '保存された話者 2' in str(screen.tree(child.pid)['話者'].get_selection_iface().get_selected_child(0).get_name())
            screen.close(child)
        assert profile.read_bytes() == profile_before
        time.sleep(0.2)
        assert not connections, f'settings contacted management endpoint: {connections!r}'
        print('ok GTK saved draft, speaker 2 preview PCM, mute, stop, reload, restart and no management connection', flush=True)


if __name__ == '__main__':
    assert len(sys.argv) in (3, 7)
    soda, desktop = (Path(value).resolve(strict=True) for value in sys.argv[1:3])
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 7:
        assert sys.argv[3] == '--isolated'
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[4:], strict=True))
        main(soda, desktop)
    else:
        with tempfile.TemporaryDirectory(prefix='settings-voice-ui-session-') as temporary:
            env = dict(os.environ)
            for key in ('DISPLAY', 'WAYLAND_DISPLAY', 'XAUTHORITY', 'DBUS_SESSION_BUS_ADDRESS', 'SODA_SESSION'):
                env.pop(key, None)
            for key in ('HOME', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'XDG_CACHE_HOME', 'XDG_RUNTIME_DIR'):
                directory = Path(temporary) / key
                directory.mkdir(mode=0o700)
                env[key] = str(directory)
            env['DBUS_SYSTEM_BUS_ADDRESS'] = f'unix:path={temporary}/no-system-bus'
            subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation',
                'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc',
                'dbus-run-session', '--', '/usr/bin/python3', '-B', str(Path(__file__).resolve()),
                str(soda), str(desktop), '--isolated', *namespaces], env=env, check=True)
