"""GTK real CORE/ALSA cancellation, private FIFO PCM sink, no audio hardware.

The first observation is Python worker/inference alive before player start; it
is not evidence that a particular internal CORE inference function was reached.
The second holds the real aplay after observing actual PCM in a private FIFO.
"""
from contextlib import ExitStack
from array import array
import fcntl
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import termios

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'scripts'))
import desktop_accessibility as gui
from smoke_desktop_connection_settings import window
from smoke_desktop_preferences_ownership import gone, parent
from smoke_desktop_reminders import wait_sensitive
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import x11
from smoke_voice_alsa_playback import alsa_env, pcm
from smoke_voice_python_worker import ASSETS, arguments, validate_wav

TITLE = '操舵室の設定'
TEXT = 'こんにちは。操舵室の音声です。'


def action(screen, child, label):
    gui.WINDOW = TITLE
    node = screen.observe(child.pid, label)[label]
    assert node.get_n_actions() and node.do_action(0), label


def descendants(pid):
    found, pending = set(), [pid]
    while pending:
        current = pending.pop()
        try:
            tasks = list(Path(f'/proc/{current}/task').iterdir())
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


def exe(pid):
    try:
        return Path(os.readlink(f'/proc/{pid}/exe')).resolve()
    except (FileNotFoundError, ProcessLookupError):
        return None


def cmdline(pid):
    try:
        return Path(f'/proc/{pid}/cmdline').read_bytes().split(b'\0')
    except (FileNotFoundError, ProcessLookupError):
        return []


def find_before_player(child, aplay):
    selected = None
    def check():
        nonlocal selected
        pids = descendants(child.pid)
        if any(exe(pid) == aplay for pid in pids):
            return False
        workers = [pid for pid in pids if any(arg.endswith(b'/resident.py') for arg in cmdline(pid))]
        for worker in workers:
            try:
                inference = [pid for pid in workers if parent(pid) == worker]
                if inference:
                    cli = parent(worker)
                    if cli in pids and all(Path(f'/proc/{pid}').exists() for pid in (cli, worker, inference[0])):
                        selected = (cli, worker, inference[0])
                        return True
            except FileNotFoundError:
                continue
        return False
    fixture.until(check, timeout=45)
    return selected


def find_aplay(child, aplay):
    selected = None
    def check():
        nonlocal selected
        players = [pid for pid in descendants(child.pid) if exe(pid) == aplay]
        if len(players) != 1:
            return False
        try:
            selected = (parent(players[0]), players[0])
            return True
        except FileNotFoundError:
            return False
    fixture.until(check, timeout=45)
    return selected


def case(screen, soda, desktop, root, display, mode, expected):
    base = root / mode
    audio, config = base / 'audio', base / 'config'
    audio.mkdir(mode=0o700, parents=True)
    config.mkdir(mode=0o700)
    installed = Path(os.environ['SODA_TEST_VOICE_HOME']).resolve(strict=True)
    aplay = Path(os.environ['SODA_TEST_APLAY']).resolve(strict=True)
    sound = alsa_env(audio, str(aplay))
    profile = audio / 'profile.json'
    profile.write_text(json.dumps({'schema': 1, 'python': '/usr/bin/python3',
        'python_path': str(installed / 'python'), 'assets_dir': str(ASSETS),
        'runtime_dir': str(installed / 'runtime'), 'data_dir': str(audio / 'data'),
        'core_version': '0.17.1', 'speaker': 2, 'device': 'capture'}))
    private = config / 'sodashitsu'
    private.mkdir(mode=0o700)
    settings = private / 'desktop.json'
    settings.write_text(json.dumps({'schema': 1, 'voice': {'profile': str(profile),
        'speaker': 2, 'enabled': False, 'muted': False}}))
    settings.chmod(0o600)
    before, profile_before = settings.read_bytes(), profile.read_bytes()
    capture = audio / 'capture.pcm'
    fifo = None
    if mode == 'playback':
        os.mkfifo(capture, 0o600)
        fifo = os.open(capture, os.O_RDONLY | os.O_NONBLOCK)
        capacity = fcntl.fcntl(fifo, fcntl.F_SETPIPE_SZ, 4096)
        assert capacity == 4096 and fcntl.fcntl(fifo, fcntl.F_GETPIPE_SZ) == capacity
        assert len(expected) > capacity
    env = {**display, 'PATH': sound['PATH'], 'ALSA_CONFIG_PATH': sound['ALSA_CONFIG_PATH'],
        'HOME': os.environ['HOME'], 'TMPDIR': str(base), 'LANG': 'C.UTF-8',
        'XDG_CONFIG_HOME': str(config), 'DBUS_SESSION_BUS_ADDRESS': os.environ['DBUS_SESSION_BUS_ADDRESS'],
        'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'}
    try:
        with window(str(desktop), env, ['settings']) as child:
            gui.WINDOW = TITLE
            wait_sensitive(screen, child, '試し聞き')
            action(screen, child, '試し聞き')
            screen.observe(child.pid, '試し聞き中です。')
            if mode == 'synthesis':
                known = find_before_player(child, aplay)
                print(f'real CORE worker and inference before aplay: {known!r}', flush=True)
            else:
                first = bytearray()
                def received():
                    try:
                        chunk = os.read(fifo, 512)
                    except BlockingIOError:
                        return False
                    first.extend(chunk)
                    return bool(first)
                fixture.until(received, timeout=60)
                known = find_aplay(child, aplay)
                assert bytes(first) == expected[:len(first)]
                assert first and Path(f'/proc/{known[1]}/exe').resolve() == aplay
                diagnostic = {}
                def pipe_blocked():
                    count = array('i', [0])
                    fcntl.ioctl(fifo, termios.FIONREAD, count, True)
                    diagnostic['remaining'] = count[0]
                    try:
                        diagnostic['wchan'] = Path(f'/proc/{known[1]}/wchan').read_text().strip()
                    except OSError as error:
                        diagnostic['wchan'] = f'{type(error).__name__}: {error}'
                    return (0 < count[0] <= capacity and 'pipe_write' in diagnostic['wchan']
                            and Path(f'/proc/{known[1]}').exists())
                # A blocking write can wait with unread data below capacity.
                # Observe both the unread PCM and the actual player's wait site.
                try:
                    fixture.until(pipe_blocked, timeout=15)
                except AssertionError as error:
                    process = Path(f'/proc/{known[1]}')
                    for name in ('status', 'syscall'):
                        try:
                            diagnostic[name] = (process / name).read_text()
                        except OSError as read_error:
                            diagnostic[name] = f'{type(read_error).__name__}: {read_error}'
                    try:
                        diagnostic['fds'] = {fd.name: os.readlink(fd) for fd in (process / 'fd').iterdir()}
                    except OSError as read_error:
                        diagnostic['fds'] = f'{type(read_error).__name__}: {read_error}'
                    raise AssertionError(f'aplay pipe-write wait not observed; first={len(first)}, '
                                         f'capacity={capacity}, pid={known[1]}, diagnostics={diagnostic!r}') from error
                print(f'real aplay produced {len(first)} FIFO bytes and waits in pipe_write: '
                      f'{known!r} {diagnostic!r}', flush=True)
            action(screen, child, '停止')
            gone(*known)
            wait_sensitive(screen, child, '試し聞き', timeout=20)
            assert '試し聞きが終わりました。' not in screen.tree(child.pid)
            if fifo is not None:
                os.close(fifo)
                fifo = None
                capture.unlink()
            elif capture.exists():
                capture.unlink()
            action(screen, child, '試し聞き')
            fixture.until(lambda: capture.exists() and capture.stat().st_size > 0, timeout=60)
            screen.observe(child.pid, '試し聞きが終わりました。')
            actual = capture.read_bytes()
            assert actual.startswith(expected), (mode, len(actual), len(expected))
            padding = actual[len(expected):]
            assert len(padding) < 6000 and not any(padding)
            screen.close(child)
    finally:
        if fifo is not None:
            os.close(fifo)
    assert settings.read_bytes() == before and profile.read_bytes() == profile_before
    print(f'ok real CORE/ALSA {mode} stop, known PID reap and matching retry', flush=True)


def main(soda, desktop):
    assert soda.parent == desktop.parent
    with tempfile.TemporaryDirectory(prefix='settings-real-cancel-') as temporary, ExitStack() as stack:
        root = Path(temporary)
        display_dir = root / 'display'
        display_dir.mkdir(mode=0o700)
        session_home = os.environ['HOME']
        display = stack.enter_context(x11(display_dir))
        os.environ.update(display)
        os.environ['HOME'] = session_home
        os.environ.update({'GDK_BACKEND': 'x11', 'NO_AT_BRIDGE': '0'})
        screen = gui.Screen()
        installed = Path(os.environ['SODA_TEST_VOICE_HOME']).resolve(strict=True)
        command = arguments(str(soda), ASSETS, installed / 'runtime', root / 'expected-data', '-', installed / 'python')
        command[command.index('--speaker') + 1] = '2'
        command[command.index('--text') + 1] = TEXT
        result = subprocess.run(command, capture_output=True, timeout=60)
        assert result.returncode == 0, result.stderr
        validate_wav(result.stdout)
        expected = pcm(result.stdout)
        for mode in ('synthesis', 'playback'):
            case(screen, soda, desktop, root, display, mode, expected)


if __name__ == '__main__':
    assert len(sys.argv) in (3, 7)
    soda, desktop = (Path(value).resolve(strict=True) for value in sys.argv[1:3])
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 7:
        assert sys.argv[3] == '--isolated'
        assert all(own != old for own, old in zip(namespaces, sys.argv[4:], strict=True))
        main(soda, desktop)
    else:
        with tempfile.TemporaryDirectory(prefix='settings-real-cancel-session-') as temporary:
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
