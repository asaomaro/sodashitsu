"""GTK regression: cancelling a URL-only draft must not cancel speaker lookup.

Usage: smoke_desktop_preferences_cancel.py SODA DESKTOP. Own namespace/session wrapper.
The private Python worker deliberately holds metadata; it is a timing fixture,
not real CORE. The actual soda CLI and its ordinary JSON IPC are exercised.
No audio playback or network service is used.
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

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'scripts'))
import desktop_accessibility as gui
from smoke_desktop_connection_settings import window
from smoke_desktop_reminders import node_state, press_key, wait_sensitive
from smoke_desktop_webview import physical_type
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import x11

TITLE = '操舵室の設定'

# Private worker participates in the ordinary resident protocol, but holds one
# metadata response behind a file to make the cancel interleaving deterministic.
WORKER = r'''import json, os, signal, subprocess, sys, time
from pathlib import Path
sys.dont_write_bytecode = True
config = json.loads(sys.stdin.buffer.readline())
assert config['version'] == '0.17.1'
data = Path(config['dataDir'])
data.mkdir(parents=True, exist_ok=True)
child = subprocess.Popen(['/bin/sleep', '60'])
def stop(*_):
    raise SystemExit(1)
signal.signal(signal.SIGTERM, stop)
signal.signal(signal.SIGINT, stop)
try:
    (data / 'pids').write_text(f'{os.getpid()} {child.pid}\n')
    print(json.dumps({'ready': True, 'version': '0.17.1', 'gpu': False}), flush=True)
    packet = json.loads(sys.stdin.buffer.readline())
    assert packet['request']['operation'] == 'speakers'
    (data / 'requested').touch()
    while not (data / 'release').exists():
        time.sleep(0.02)
    print(json.dumps({'id': packet['id'], 'ok': True, 'result': {'kind': 'json',
        'value': [{'name': '制御話者', 'styles': [{'id': 8, 'name': '通常', 'type': 'talk'}]}]}}, ensure_ascii=False), flush=True)
    shutdown = json.loads(sys.stdin.buffer.readline())
    assert shutdown.get('shutdown')
finally:
    child.terminate()
    child.wait(timeout=5)
'''


def key_button(screen, child, name):
    gui.WINDOW = TITLE
    node = screen.observe(child.pid, name)[name]
    physical_type('', node)
    press_key(0x20)


def read_text(screen, child, name):
    node = screen.tree(child.pid)[name]
    return screen.atspi.Text.get_text(node.get_text_iface(), 0, -1)


def alive(pid):
    try:
        status = Path(f'/proc/{pid}/stat').read_text()
        return status[status.rfind(')') + 2:].split()[0] != 'Z'
    except FileNotFoundError:
        return False


def main(soda, desktop):
    with tempfile.TemporaryDirectory(prefix='settings-cancel-voice-') as temporary, ExitStack() as stack:
        root = Path(temporary)
        display = root / 'display'
        display.mkdir(mode=0o700)
        xdisplay = stack.enter_context(x11(display))
        os.environ.update(xdisplay)
        os.environ.update({'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'})
        screen = gui.Screen()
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
        assets, runtime, data = root / 'assets', root / 'runtime', root / 'data'
        for directory in (assets, runtime, data):
            directory.mkdir(mode=0o700)
        (assets / 'resident.py').write_text(WORKER)
        profile = root / 'profile.json'
        profile.write_text(json.dumps({'schema': 1, 'python': '/usr/bin/python3',
            'assets_dir': str(assets), 'runtime_dir': str(runtime), 'data_dir': str(data),
            'core_version': '0.17.1', 'speaker': 8}))
        profile_before = profile.read_bytes()
        config = root / 'config' / 'sodashitsu'
        config.mkdir(mode=0o700, parents=True)
        settings = config / 'desktop.json'
        settings.write_text(json.dumps({'schema': 1, 'server_origin': origin,
            'voice': {'profile': str(profile), 'speaker': None, 'enabled': False, 'muted': False}}))
        settings.chmod(0o600)
        before, mode = settings.read_bytes(), settings.stat().st_mode & 0o777
        env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'TMPDIR': str(root),
               'LANG': 'C.UTF-8', 'TZ': 'UTC', 'XDG_CONFIG_HOME': str(config.parent),
               **xdisplay, 'DBUS_SESSION_BUS_ADDRESS': os.environ['DBUS_SESSION_BUS_ADDRESS'],
               'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'}
        with window(str(desktop), env, ['settings']) as child:
            gui.WINDOW = TITLE
            wait_sensitive(screen, child, '保存')
            assert read_text(screen, child, '接続先URL') == origin
            key_button(screen, child, '話者一覧を取得')
            fixture.until(lambda: (data / 'requested').exists(), timeout=8)
            worker, inference = map(int, (data / 'pids').read_text().split())
            assert alive(worker) and alive(inference)
            cli = int(next(line.split()[1] for line in Path(f'/proc/{worker}/status').read_text().splitlines() if line.startswith('PPid:')))
            assert alive(cli)
            screen.observe(child.pid, '話者一覧を取得中です。')
            entry = screen.observe(child.pid, '接続先URL')['接続先URL']
            assert entry.get_editable_text_iface().set_text_contents('http://127.0.0.1:1')
            key_button(screen, child, '変更を取り消す')
            screen.observe(child.pid, '変更を取り消しました。')
            # This assertion is after the cancellation handler's visible result,
            # with the worker still explicitly held; it does not rely on a sleep.
            screen.observe(child.pid, '話者一覧を取得中です。')
            assert read_text(screen, child, '接続先URL') == origin
            assert node_state(screen, child, '停止', screen.atspi.StateType.SENSITIVE, True)
            assert node_state(screen, child, '話者一覧を取得', screen.atspi.StateType.SENSITIVE, False)
            assert alive(cli) and alive(worker) and alive(inference)
            (data / 'release').touch()
            screen.observe(child.pid, '話者一覧を取得しました。')
            fixture.until(lambda: not alive(cli) and not alive(worker) and not alive(inference), timeout=15)
            # A voice condition change invalidates the held lookup. Its old
            # result must not replace the current UI, and retry must work.
            for name in ('requested', 'release', 'pids'):
                (data / name).unlink()
            key_button(screen, child, '話者一覧を取得')
            fixture.until(lambda: (data / 'requested').exists(), timeout=8)
            worker2, inference2 = map(int, (data / 'pids').read_text().split())
            cli2 = int(next(line.split()[1] for line in Path(f'/proc/{worker2}/status').read_text().splitlines() if line.startswith('PPid:')))
            key_button(screen, child, 'ミュート')
            fixture.until(lambda: not alive(cli2) and not alive(worker2) and not alive(inference2), timeout=15)
            wait_sensitive(screen, child, '話者一覧を取得', timeout=15)
            assert '話者一覧を取得しました。' not in screen.tree(child.pid)
            key_button(screen, child, 'ミュート')
            for name in ('requested', 'pids'):
                (data / name).unlink()
            key_button(screen, child, '話者一覧を取得')
            fixture.until(lambda: (data / 'requested').exists(), timeout=8)
            worker3, inference3 = map(int, (data / 'pids').read_text().split())
            cli3 = int(next(line.split()[1] for line in Path(f'/proc/{worker3}/status').read_text().splitlines() if line.startswith('PPid:')))
            (data / 'release').touch()
            screen.observe(child.pid, '話者一覧を取得しました。')
            fixture.until(lambda: not alive(cli3) and not alive(worker3) and not alive(inference3), timeout=15)
            gui.WINDOW = TITLE
            screen.close(child)
        for name in ('requested', 'release', 'pids'):
            (data / name).unlink()
        with window(str(desktop), env, ['settings']) as closing:
            gui.WINDOW = TITLE
            wait_sensitive(screen, closing, '保存')
            key_button(screen, closing, '話者一覧を取得')
            fixture.until(lambda: (data / 'requested').exists(), timeout=8)
            worker4, inference4 = map(int, (data / 'pids').read_text().split())
            cli4 = int(next(line.split()[1] for line in Path(f'/proc/{worker4}/status').read_text().splitlines() if line.startswith('PPid:')))
            screen.close(closing)
            fixture.until(lambda: not alive(cli4) and not alive(worker4) and not alive(inference4), timeout=15)
        assert settings.read_bytes() == before and settings.stat().st_mode & 0o777 == mode
        assert profile.read_bytes() == profile_before
        assert not connections, f'settings contacted management endpoint: {connections!r}'
        print('ok URL-only cancel leaves held speaker lookup active and completes it', flush=True)


if __name__ == '__main__':
    assert len(sys.argv) in (3, 7)
    soda, desktop = (Path(value).resolve(strict=True) for value in sys.argv[1:3])
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 7:
        assert sys.argv[3] == '--isolated'
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[4:], strict=True))
        main(soda, desktop)
    else:
        with tempfile.TemporaryDirectory(prefix='settings-cancel-voice-session-') as temporary:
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
