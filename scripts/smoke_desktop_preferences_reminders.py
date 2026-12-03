"""Ordinary GTK saved reminder voice integration; run only in a private namespace/session.

Usage: smoke_desktop_preferences_reminders.py SODA DESKTOP
The wrapper creates private namespaces, a D-Bus session and HOME/XDG; the
caller supplies SODA_TEST_* paths. No physical PCM. Process polling cannot
prove that every short-lived descendant was observed or reaped.
"""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time
import uuid

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'scripts'))

import desktop_accessibility as gui
from smoke_agent_conversation import login
from smoke_desktop_connection_settings import window
from smoke_desktop_reminders import click, has_body, node_state, wait_sensitive
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import x11
from smoke_voice_alsa_playback import alsa_env, pcm
from smoke_voice_python_worker import ASSETS, arguments, validate_wav
from smoke_desktop_preferences_voice import select_by_keys


def descendants(parent):
    """Snapshot the actual process tree, without matching unrelated processes by name."""
    found, pending = set(), [parent]
    while pending:
        pid = pending.pop()
        try:
            tasks = list(Path(f'/proc/{pid}/task').iterdir())
        except FileNotFoundError:
            continue
        for task in tasks:
            try:
                children = (task / 'children').read_text().split()
            except FileNotFoundError:
                continue
            for child in map(int, children):
                if child not in found:
                    found.add(child)
                    pending.append(child)
    return found


def exercise(screen, soda, desktop, root, env, url, cookie, name, enabled, muted, override):
    case = root / name
    case.mkdir(mode=0o700)
    audio = case / 'audio'
    audio.mkdir(mode=0o700)
    installed = Path(os.environ['SODA_TEST_VOICE_HOME']).resolve(strict=True)
    aplay = Path(os.environ['SODA_TEST_APLAY']).resolve(strict=True)
    audio_env = alsa_env(audio, str(aplay))
    profile = audio / 'profile.json'
    profile.write_text(json.dumps({'schema': 1, 'python': '/usr/bin/python3',
        'python_path': str(installed / 'python'),
        'assets_dir': str(audio / 'missing-assets' if name == 'saved-unavailable' else ASSETS),
        'runtime_dir': str(installed / 'runtime'), 'data_dir': str(audio / 'data'),
        'core_version': '0.17.1', 'speaker': 8, 'device': 'capture'}))
    profile_before = profile.read_bytes()
    config = case / 'config' / 'sodashitsu'
    config.mkdir(mode=0o700, parents=True)
    settings = config / 'desktop.json'
    document = {'schema': 1, 'server_origin': url}
    if name != 'saved-speaker':
        document['voice'] = {'profile': str(profile), 'speaker': 2, 'enabled': enabled, 'muted': muted}
    settings.write_text(json.dumps(document, ensure_ascii=False))
    settings.chmod(0o600)
    local = {**env, 'XDG_CONFIG_HOME': str(config.parent), 'PATH': audio_env['PATH'],
             'ALSA_CONFIG_PATH': audio_env['ALSA_CONFIG_PATH']}
    if name == 'saved-speaker':
        # Feed the reminder from values saved through the ordinary settings UI.
        with window(str(desktop), local, ['settings']) as editor:
            gui.WINDOW = '操舵室の設定'
            wait_sensitive(screen, editor, '保存')
            field = screen.observe(editor.pid, '音声プロファイル')['音声プロファイル']
            assert field.get_editable_text_iface().set_text_contents(str(profile))
            click(screen, editor, '操舵室の設定', '話者一覧を取得')
            screen.observe(editor.pid, '話者一覧を取得しました。')
            select_by_keys(screen, editor, '話者', 1, '四国めたん・ノーマル')
            click(screen, editor, '操舵室の設定', '音声を有効にする')
            click(screen, editor, '操舵室の設定', '保存')
            screen.observe(editor.pid, '保存しました。')
            assert json.loads(settings.read_text())['voice'] == {'profile': str(profile), 'speaker': 2, 'enabled': True, 'muted': False}
            screen.close(editor)
    settings_before = settings.read_bytes()
    title, body = f'保存音声 {name}', '本文です。'
    capture = audio / 'capture.pcm'
    expected = None
    if enabled and not muted and name != 'saved-unavailable':
        command = arguments(str(soda), ASSETS, installed / 'runtime', audio / 'expected-data', '-', installed / 'python')
        command[command.index('--speaker') + 1] = '8' if override else '2'
        command[command.index('--text') + 1] = f'お知らせです。{title}。{body}'
        result = subprocess.run(command, env=env, capture_output=True, timeout=60)
        assert result.returncode == 0, result.stderr
        validate_wav(result.stdout)
        expected = pcm(result.stdout)
    args = ['reminders', '--url', url]
    if override:
        args += ['--voice-profile', str(profile)]
    with window(str(desktop), local, args, cookie) as child:
        seen = set()
        stop = threading.Event()
        def track():
            while not stop.wait(0.01):
                seen.update(descendants(child.pid))
        thread = threading.Thread(target=track, daemon=True)
        thread.start()
        try:
            gui.WINDOW = 'リマインダー'
            wait_sensitive(screen, child, '新しい予約')
            screen.observe(child.pid, '音声で知らせる', 'ミュート')
            for label, checked in [('音声で知らせる', enabled), ('ミュート', muted)]:
                fixture.until(lambda: node_state(screen, child, label, screen.atspi.StateType.CHECKED, checked))
            if enabled and not muted:
                screen.observe(child.pid, '音声は待機中です。')
            device = json.loads((config / 'desktop-device.json').read_text())['device_id']
            base = f'/api/v1/desktop-reminders/{device}'
            item = str(uuid.uuid4())
            status, _, _ = fixture.http(url, 'POST', base + '/reservations', {
                'id': item, 'due_at_ms': int(time.time() * 1000) + 1500,
                'title': title, 'body': body}, cookie)
            assert status == 201
            fixture.until(lambda: item in [r['id'] for r in fixture.http(url, 'GET', base, cookie=cookie)[2]['inbox']], timeout=15)
            click(screen, child, 'リマインダー', '更新')
            screen.observe(child.pid, title, '本文を開く')
            if expected is not None:
                fixture.until(lambda: capture.exists() and capture.stat().st_size > 0, timeout=60)
                screen.observe(child.pid, '音声の再生が終わりました。')
                actual = capture.read_bytes()
                assert actual.startswith(expected), (name, len(actual), len(expected))
                padding = actual[len(expected):]
                assert len(padding) < 6000 and not any(padding), (name, len(padding))
            else:
                if name == 'saved-unavailable':
                    screen.observe(child.pid, '音声を再生できません。')
                click(screen, child, 'リマインダー', '本文を開く')
                gui.WINDOW = title
                screen.observe(child.pid, '確認済みにする')
                fixture.until(lambda: has_body(screen, child, body, title))
                click(screen, child, title, '確認済みにする')
                gui.WINDOW = 'リマインダー'
                time.sleep(1)
                assert not capture.exists() or capture.stat().st_size == 0, name
            gui.WINDOW = 'リマインダー'
            screen.close(child)
        finally:
            stop.set()
            thread.join(timeout=3)
        fixture.until(lambda: all(not Path(f'/proc/{pid}').exists() for pid in seen), timeout=15)
    assert settings.read_bytes() == settings_before and profile.read_bytes() == profile_before
    with window(str(desktop), local, args, cookie) as restarted:
        gui.WINDOW = 'リマインダー'
        wait_sensitive(screen, restarted, '新しい予約')
        assert json.loads((config / 'desktop-device.json').read_text())['device_id'] == device
        screen.close(restarted)
    assert settings.read_bytes() == settings_before and profile.read_bytes() == profile_before
    print(f'ok {name}: saved controls, arrival, PCM, unchanged config and device restart', flush=True)


def main(soda, desktop):
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix='saved-reminder-voice-') as temporary, ExitStack() as stack:
        root = Path(temporary)
        project, display = root / 'project', root / 'display'
        project.mkdir(mode=0o700)
        display.mkdir(mode=0o700)
        xdisplay = stack.enter_context(x11(display))
        os.environ.update(xdisplay)
        os.environ.update({'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'})
        screen = gui.Screen()
        env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'TMPDIR': str(root),
               'LANG': 'C.UTF-8', 'TZ': 'UTC'}
        _, url, token = stack.enter_context(fixture.server(root / 'state', env, project))
        cookie = login(url, token)
        local = {**env, **xdisplay, 'DBUS_SESSION_BUS_ADDRESS': os.environ['DBUS_SESSION_BUS_ADDRESS'],
                 'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'}
        for case in [('saved-speaker', True, False, False), ('cli-profile', True, False, True),
                     ('saved-muted', True, True, False), ('saved-disabled', False, False, False),
                     ('saved-unavailable', True, False, False)]:
            exercise(screen, soda, desktop, root, local, url, cookie, *case)


if __name__ == '__main__':
    assert len(sys.argv) in (3, 7)
    soda, desktop = (Path(value).resolve(strict=True) for value in sys.argv[1:3])
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 7:
        assert sys.argv[3] == '--isolated'
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[4:], strict=True))
        main(soda, desktop)
    else:
        with tempfile.TemporaryDirectory(prefix='saved-reminder-voice-session-') as temporary:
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
