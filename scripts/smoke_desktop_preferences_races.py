"""Ordinary GTK settings races. Usage: smoke_desktop_preferences_races.py DESKTOP."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'scripts'))
import desktop_accessibility as gui
from smoke_desktop_connection_settings import held_lock, window
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import x11

TITLE = '操舵室の設定'
CONFLICT = '別の窓で設定が変わりました。再読込みしてください。'
FAILED = '設定を読み書きできませんでした。'


def action(screen, child, name, title=TITLE):
    gui.WINDOW = title
    node = screen.observe(child.pid, name)[name]
    assert node.get_n_actions() and node.do_action(0), name


def entry(screen, child, value):
    gui.WINDOW = TITLE
    assert screen.observe(child.pid, '接続先URL')['接続先URL'].get_editable_text_iface().set_text_contents(value)


def size(screen, child, value):
    gui.WINDOW = TITLE
    node = screen.observe(child.pid, '立ち絵のサイズ')['立ち絵のサイズ']
    assert node.get_value_iface().set_current_value(float(value))


def expect_ui(screen, child, url, value):
    gui.WINDOW = TITLE
    def matches():
        try:
            tree = screen.tree(child.pid)
            text = tree['接続先URL'].get_text_iface()
            return (screen.atspi.Text.get_text(text, 0, -1) == url and
                    tree['立ち絵のサイズ'].get_value_iface().get_current_value() == value)
        except (KeyError, RuntimeError, AttributeError):
            return False
    fixture.until(matches)


def expect_file(path, url, value):
    doc = json.loads(path.read_text())
    assert doc['schema'] == 1 and doc['server_origin'] == url
    assert doc['portrait'] == {'character': 'captain-female', 'size': value, 'reduced_motion': False}
    assert doc['voice'] == {'profile': None, 'speaker': None, 'enabled': False, 'muted': False}
    assert path.stat().st_mode & 0o777 == 0o600


def reload_keep(screen, child):
    action(screen, child, '再読込み')
    action(screen, child, '変更を残して再読込み', '再読込み')
    gui.WINDOW = TITLE


def hidden(screen, child):
    gui.WINDOW = TITLE
    tree = screen.tree(child.pid)
    frame = tree.get(TITLE)
    return frame is None or not frame.get_state_set().contains(screen.atspi.StateType.SHOWING)


def base(root, stack):
    display = root / 'display'
    display.mkdir(mode=0o700)
    xdisplay = stack.enter_context(x11(display))
    os.environ.update(xdisplay)
    os.environ.update({'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'})
    screen = gui.Screen()
    config = root / 'config' / 'sodashitsu'
    config.mkdir(mode=0o700, parents=True)
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'TMPDIR': str(root),
           'LANG': 'C.UTF-8', 'TZ': 'UTC', 'XDG_CONFIG_HOME': str(config.parent),
           **xdisplay, 'DBUS_SESSION_BUS_ADDRESS': os.environ['DBUS_SESSION_BUS_ADDRESS'],
           'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'}
    return screen, config / 'desktop.json', env


def seed(config, url):
    config.write_text(json.dumps({'schema': 1, 'server_origin': url,
        'portrait': {'character': 'captain-female', 'size': 192, 'reduced_motion': False},
        'voice': {'profile': None, 'speaker': None, 'enabled': False, 'muted': False}}))
    config.chmod(0o600)


def main(desktop):
    a, b, c, d, e, f = (f'http://127.0.0.1:{port}' for port in range(4400, 4406))
    with tempfile.TemporaryDirectory(prefix='settings-save-races-') as temporary, ExitStack() as stack:
        screen, config, env = base(Path(temporary), stack)
        seed(config, a)
        with window(str(desktop), env, ['settings']) as first, window(str(desktop), env, ['settings']) as second:
            expect_ui(screen, first, a, 192)
            expect_ui(screen, second, a, 192)
            entry(screen, first, b)
            action(screen, first, '保存')
            screen.observe(first.pid, '保存しました。')
            expect_file(config, b, 192)
            size(screen, second, 256)
            action(screen, second, '保存')
            screen.observe(second.pid, CONFLICT)
            expect_file(config, b, 192)
            reload_keep(screen, second)
            screen.observe(second.pid, '再読込みしました。')
            expect_ui(screen, second, b, 256)
            action(screen, second, '保存')
            screen.observe(second.pid, '保存しました。')
            expect_file(config, b, 256)
            gui.WINDOW = TITLE
            screen.close(first)
            with held_lock(config):
                entry(screen, second, c)
                action(screen, second, '保存')
                screen.observe(second.pid, '保存中')
                tree = screen.tree(second.pid)
                for name in ('接続先URL', '立ち絵のサイズ'):
                    assert tree[name].get_state_set().contains(screen.atspi.StateType.SENSITIVE)
                entry(screen, second, d)
                size(screen, second, 300)
                expect_file(config, b, 256)
            screen.observe(second.pid, '保存しました。')
            expect_file(config, c, 256)
            expect_ui(screen, second, d, 300)
            action(screen, second, '変更を取り消す')
            screen.observe(second.pid, '変更を取り消しました。')
            expect_ui(screen, second, c, 256)
            with held_lock(config):
                entry(screen, second, e)
                action(screen, second, '保存')
                screen.observe(second.pid, '保存中')
                action(screen, second, '閉じる')
                fixture.until(lambda: hidden(screen, second), timeout=1)
                assert second.poll() is None
                expect_file(config, c, 256)
            stdout, stderr = second.communicate(timeout=8)
            assert second.returncode == 0 and not stdout and not stderr, (second.returncode, stdout, stderr)
            expect_file(config, e, 256)
        with window(str(desktop), env, ['settings']) as retry:
            expect_ui(screen, retry, e, 256)
            before = config.read_bytes()
            with held_lock(config):
                entry(screen, retry, f)
                action(screen, retry, '保存')
                screen.observe(retry.pid, '保存中')
                screen.observe(retry.pid, FAILED)
                assert config.read_bytes() == before
            action(screen, retry, '保存')
            screen.observe(retry.pid, '保存しました。')
            expect_file(config, f, 256)
            # Both windows change the same field; keep shows the latest value
            # while retaining the local draft until the next explicit save.
            with window(str(desktop), env, ['settings']) as peer:
                expect_ui(screen, peer, f, 256)
                entry(screen, retry, a)
                entry(screen, peer, b)
                action(screen, peer, '保存')
                screen.observe(peer.pid, '保存しました。')
                action(screen, retry, '保存')
                screen.observe(retry.pid, CONFLICT)
                reload_keep(screen, retry)
                fixture.until(lambda: any(name and ('最新値:' in name or '最新値：' in name)
                    and b in name for name in screen.tree(retry.pid)))
                expect_ui(screen, retry, a, 256)
                action(screen, retry, '再読込み')
                action(screen, retry, '破棄して再読込み', '再読込み')
                gui.WINDOW = TITLE
                screen.observe(retry.pid, '再読込みしました。')
                expect_ui(screen, retry, b, 256)
                expect_file(config, b, 256)
                screen.close(peer)
            gui.WINDOW = TITLE
            screen.close(retry)
        print('ok settings conflict, save during edits, accepted close, failure and retry', flush=True)


def isolated_main(main_fn):
    assert len(sys.argv) in (2, 6)
    binary = Path(sys.argv[1]).resolve(strict=True)
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 6:
        assert sys.argv[2] == '--isolated'
        assert all(own != old for own, old in zip(namespaces, sys.argv[3:], strict=True))
        main_fn(binary)
    else:
        with tempfile.TemporaryDirectory(prefix='settings-races-session-') as temporary:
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
                'dbus-run-session', '--', '/usr/bin/python3', '-B', str(Path(sys.argv[0]).resolve()),
                str(binary), '--isolated', *namespaces], env=env, check=True)


if __name__ == '__main__':
    isolated_main(main)
