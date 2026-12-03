"""Ordinary static portrait saved defaults, CLI precedence, and next launch."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'scripts'))
import desktop_accessibility as gui
import smoke_desktop_portrait as portrait
from smoke_terminal_clipboard import x11


def main(binary):
    with tempfile.TemporaryDirectory(prefix='soda-preferences-portrait-') as temporary:
        root = Path(temporary)
        config = Path(os.environ['XDG_CONFIG_HOME']) / 'sodashitsu'
        config.mkdir(mode=0o700, exist_ok=True)
        document = config / 'desktop.json'

        def save(character, size):
            document.write_text(json.dumps({'schema': 1, 'server_origin': None,
                'portrait': {'character': character, 'size': size, 'reduced_motion': True}}) + '\n')
            document.chmod(0o600)

        save('captain-robot', 96)
        with x11(root) as display:
            os.environ.update(display)
            os.environ.update({'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'})
            import gi
            gi.require_version('Gtk', '3.0')
            from gi.repository import Gtk
            assert Gtk.init_check()[0]
            screen = gui.Screen()
            gui.WINDOW = portrait.WINDOW
            keys = ('HOME', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_RUNTIME_DIR',
                    'DBUS_SESSION_BUS_ADDRESS', 'DBUS_SYSTEM_BUS_ADDRESS')
            env = {key: os.environ[key] for key in keys}
            env.update(display)
            env.update({'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8',
                        'TMPDIR': temporary, 'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'})
            before = document.read_bytes()
            with portrait.window(binary, env, []) as saved:
                portrait.observe_drawing(screen, saved, 'ロボット船長', 'captain-robot.png',
                    (150, 10, 870, 1359), (61, 96))
                cases = [(['--character', 'captain-male'], '男性船長', 'captain-male.png',
                          (105, 22, 735, 1501), (47, 96)),
                         (['--size', '128'], 'ロボット船長', 'captain-robot.png',
                          (150, 10, 870, 1359), (82, 128)),
                         (['--character', 'captain-male', '--size', '64'], '男性船長',
                          'captain-male.png', (105, 22, 735, 1501), (31, 64))]
                for flags, name, filename, frame, dimensions in cases:
                    with portrait.window(binary, env, flags) as explicit:
                        portrait.observe_drawing(screen, explicit, name, filename, frame, dimensions)
                        screen.close(explicit)
                assert document.read_bytes() == before, 'launch modified saved preferences'
                save('captain-female', 192)
                portrait.observe_drawing(screen, saved, 'ロボット船長', 'captain-robot.png',
                    (150, 10, 870, 1359), (61, 96))
                with portrait.window(binary, env, []) as restarted:
                    portrait.observe_drawing(screen, restarted, '女性船長', 'captain-female.png',
                        (133, 6, 732, 1521), (92, 192))
                    screen.close(restarted)
                screen.close(saved)
            assert not (config / 'desktop-device.json').exists(), 'offline portrait created server device state'
            print('ok actual saved artwork pixels and size, per-field CLI override, next-launch application and offline no-child/no-device', flush=True)


if __name__ == '__main__':
    binary = Path(sys.argv[1]).resolve(strict=True)
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 6 and sys.argv[2] == '--isolated':
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[3:], strict=True))
        main(str(binary))
    else:
        assert len(sys.argv) == 2
        with tempfile.TemporaryDirectory(prefix='soda-preferences-portrait-session-') as temporary:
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
                'dbus-run-session', '--', sys.executable, str(Path(__file__).resolve()),
                str(binary), '--isolated', *namespaces], env=env, check=True)
