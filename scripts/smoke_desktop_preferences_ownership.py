"""Exercise GTK preview ownership with controlled worker/player, not real CORE.

The ordinary desktop and soda binaries exchange real CLI/worker frames. The
private worker holds synthesis or supplies a valid test WAV; the private player
holds playback without opening audio hardware. Real CORE and real ALSA output
are covered separately by smoke_desktop_preferences_voice.py.
"""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))
import desktop_accessibility as gui
from smoke_desktop_connection_settings import window
from smoke_desktop_preferences_cancel import alive
from smoke_desktop_reminders import node_state, wait_sensitive
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import x11

TITLE = '操舵室の設定'
WORKER = ROOT / 'crates/server/tests/fixtures/voice_worker.py'


def action(screen, child, label):
    gui.WINDOW = TITLE
    node = screen.observe(child.pid, label)[label]
    assert node.get_n_actions() and node.do_action(0), label


def parent(pid):
    return int(next(line.split()[1] for line in Path(f'/proc/{pid}/status').read_text().splitlines()
                    if line.startswith('PPid:')))


def pair(path):
    try:
        values = path.read_text().split()
        return tuple(map(int, values)) if len(values) == 2 else None
    except FileNotFoundError:
        return None


def wait_pair(path):
    values = None
    def present():
        nonlocal values
        values = pair(path)
        return values is not None
    fixture.until(present, timeout=15)
    return values


def gone(*pids):
    fixture.until(lambda: all(not Path(f'/proc/{pid}').exists() for pid in pids), timeout=20)


def case(screen, desktop, root, display, mode, operation):
    base = root / f'{mode}-{operation}'
    assets, runtime, data, bindir, config = (base / name for name in ('assets', 'runtime', 'data', 'bin', 'config'))
    for directory in (assets, runtime, data, bindir, config):
        directory.mkdir(mode=0o700, parents=True)
    (assets / 'resident.py').write_bytes(WORKER.read_bytes())
    (data / 'mode').write_text('in-flight' if mode == 'synthesis' else 'normal')
    player_pids, release, completed = (base / name for name in ('player-pids', 'release', 'played'))
    player = bindir / 'aplay'
    player.write_text(f'''#!/usr/bin/python3
import os, pathlib, signal, subprocess, sys, time
assert sys.argv[1:] == ['-q', '-D', 'capture']
assert sys.stdin.buffer.read().startswith(b'RIFF')
child = subprocess.Popen(['/bin/sleep', '60'])
def stop(*args):
    raise SystemExit(1)
signal.signal(signal.SIGTERM, stop)
signal.signal(signal.SIGINT, stop)
try:
    pathlib.Path({str(player_pids)!r}).write_text(f'{{os.getpid()}} {{child.pid}}')
    while not pathlib.Path({str(release)!r}).exists():
        time.sleep(.02)
    pathlib.Path({str(completed)!r}).touch()
finally:
    child.terminate()
    child.wait(timeout=5)
''')
    player.chmod(0o700)
    profile = base / 'profile.json'
    profile.write_text(json.dumps({'schema': 1, 'python': '/usr/bin/python3', 'assets_dir': str(assets),
        'runtime_dir': str(runtime), 'data_dir': str(data), 'core_version': '0.17.1', 'speaker': 8,
        'device': 'capture'}))
    private = config / 'sodashitsu'
    private.mkdir(mode=0o700)
    settings = private / 'desktop.json'
    settings.write_text(json.dumps({'schema': 1, 'voice': {'profile': str(profile), 'speaker': None,
        'enabled': False, 'muted': False}}))
    settings.chmod(0o600)
    before = settings.read_bytes()
    env = {**display, 'PATH': str(bindir), 'HOME': os.environ['HOME'], 'TMPDIR': str(base),
        'LANG': 'C.UTF-8', 'XDG_CONFIG_HOME': str(config),
        'DBUS_SESSION_BUS_ADDRESS': os.environ['DBUS_SESSION_BUS_ADDRESS'],
        'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'}

    def start(child):
        gui.WINDOW = TITLE
        wait_sensitive(screen, child, '試し聞き')
        action(screen, child, '試し聞き')
        screen.observe(child.pid, '試し聞き中です。')
        fixture.until(lambda: (data / 'requested').exists(), timeout=15)
        worker, inference = wait_pair(data / 'pids')
        known = [worker, inference]
        if mode == 'synthesis':
            cli = parent(worker)
            assert all(alive(pid) for pid in (cli, worker, inference))
            assert not player_pids.exists(), 'player started before synthesis was released'
        else:
            player_pid, player_child = wait_pair(player_pids)
            cli = parent(player_pid)
            assert alive(cli) and alive(player_pid) and alive(player_child)
            known += [player_pid, player_child]
        assert node_state(screen, child, '試し聞き', screen.atspi.StateType.SENSITIVE, False)
        assert node_state(screen, child, '話者一覧を取得', screen.atspi.StateType.SENSITIVE, False)
        assert node_state(screen, child, '停止', screen.atspi.StateType.SENSITIVE, True)
        return (cli, *known)

    def prepare_retry():
        for path in (data / 'requested', data / 'pids', player_pids):
            path.unlink(missing_ok=True)
        (data / 'mode').write_text('normal')
        release.unlink(missing_ok=True)

    def retry(child):
        gui.WINDOW = TITLE
        wait_sensitive(screen, child, '試し聞き', timeout=20)
        action(screen, child, '試し聞き')
        worker, inference = wait_pair(data / 'pids')
        player_pid, player_child = wait_pair(player_pids)
        cli = parent(player_pid)
        assert alive(cli) and alive(player_pid) and alive(player_child)
        release.touch()
        screen.observe(child.pid, '試し聞きが終わりました。')
        assert completed.exists(), 'controlled player did not finish on retry'
        gone(cli, worker, inference, player_pid, player_child)

    with window(str(desktop), env, ['settings']) as child:
        participants = start(child)
        if operation == 'stop':
            action(screen, child, '停止')
        elif operation == 'mute':
            action(screen, child, 'ミュート')
        else:
            screen.close(child)
        gone(*participants)
        if operation != 'close':
            wait_sensitive(screen, child, '試し聞き', timeout=20)
            assert '試し聞きが終わりました。' not in screen.tree(child.pid), 'cancelled generation updated UI'
            if operation == 'mute':
                action(screen, child, 'ミュート')
            prepare_retry()
            retry(child)
            gui.WINDOW = TITLE
            screen.close(child)
    if operation == 'close':
        prepare_retry()
        with window(str(desktop), env, ['settings']) as reopened:
            retry(reopened)
            gui.WINDOW = TITLE
            screen.close(reopened)
    assert settings.read_bytes() == before
    print(f'ok controlled {mode}: {operation}, ownership and retry', flush=True)


def main(soda, desktop):
    assert desktop.parent == soda.parent, 'desktop starts the sibling ordinary soda executable'
    with tempfile.TemporaryDirectory(prefix='settings-ownership-') as temporary, ExitStack() as stack:
        root = Path(temporary)
        display_dir = root / 'display'
        display_dir.mkdir(mode=0o700)
        session_home = os.environ['HOME']
        display = stack.enter_context(x11(display_dir))
        os.environ.update(display)
        os.environ['HOME'] = session_home
        os.environ.update({'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'})
        screen = gui.Screen()
        for mode in ('synthesis', 'playback'):
            for operation in ('stop', 'mute', 'close'):
                case(screen, desktop, root, display, mode, operation)


if __name__ == '__main__':
    assert len(sys.argv) in (3, 7)
    soda, desktop = (Path(value).resolve(strict=True) for value in sys.argv[1:3])
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 7:
        assert sys.argv[3] == '--isolated'
        assert all(own != old for own, old in zip(namespaces, sys.argv[4:], strict=True))
        main(soda, desktop)
    else:
        with tempfile.TemporaryDirectory(prefix='settings-ownership-session-') as temporary:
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
