"""Exercise ordinary Rust CLI metadata against unchanged real CPU CORE."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

ROOT = Path('/workspaces/sodashiitsu-rust')
ASSETS = ROOT / 'crates/server/assets/voice-core'
INSTALLED = Path('/home/asaomaro/.local/share/sodashitsu/voice-core')


def assets():
    return {path.name: hashlib.sha256(path.read_bytes()).hexdigest()
            for path in sorted(ASSETS.glob('*.py'))}


def no_children():
    assert not Path(f'/proc/self/task/{os.getpid()}/children').read_text().strip(), 'CLI left an adopted child'


def main(binary):
    before = assets()
    no_children()
    with tempfile.TemporaryDirectory(prefix='soda-speakers-cli-') as temporary:
        command = [binary, 'voice', 'speakers', '--python', '/usr/bin/python3',
                   '--python-path', str(INSTALLED / 'python'), '--assets-dir', str(ASSETS),
                   '--runtime-dir', str(INSTALLED / 'runtime'), '--data-dir', temporary,
                   '--core-version', '0.17.1']
        env = {key: os.environ[key] for key in ('HOME', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_RUNTIME_DIR')}
        env['PATH'] = '/usr/bin:/bin'
        replies = []
        for _ in range(2):
            result = subprocess.run(command, env=env, capture_output=True, timeout=80)
            assert result.returncode == 0, ('SPEAKERS_CLI_FAILED', result.returncode, result.stderr)
            assert not result.stderr and result.stdout.endswith(b'\n') and result.stdout.count(b'\n') == 1
            assert len(result.stdout) <= 256 * 1024
            rows = json.loads(result.stdout)
            assert isinstance(rows, list) and len(rows) == 136
            assert all(set(row) == {'id', 'name', 'style'} for row in rows)
            assert len({row['id'] for row in rows}) == len(rows)
            assert any(row['id'] == 2 and row['name'] == '四国めたん' and row['style'] == 'ノーマル' for row in rows)
            replies.append(rows)
            no_children()
        assert replies[0] == replies[1]
        print(json.dumps({'realCore': '0.17.1 CPU', 'styles': len(rows),
                          'metadataBytes': len(result.stdout), 'stableAcrossProcesses': True,
                          'sample': rows[:2]}, ensure_ascii=False), flush=True)

        # A dedicated pipe has independent OFD flags, as in the GTK owner.
        read_fd, write_fd = os.pipe2(os.O_NONBLOCK | os.O_CLOEXEC)
        fcntl.fcntl(write_fd, fcntl.F_SETPIPE_SZ, 4096)
        monitor_fd = os.dup(write_fd)
        original_flags = fcntl.fcntl(monitor_fd, fcntl.F_GETFL)
        start = time.monotonic()
        try:
            with subprocess.Popen(command, env=env, stdin=subprocess.DEVNULL,
                                  stdout=write_fd, stderr=subprocess.PIPE) as child:
                os.close(write_fd)
                write_fd = None
                try:
                    _, errors = child.communicate(timeout=15)
                    assert child.returncode != 0, 'full unconsumed stdout pipe reported success'
                    assert errors, 'bounded output failure was not reported'
                finally:
                    if child.poll() is None:
                        child.terminate()
                        child.wait(timeout=15)
            assert time.monotonic() - start < 15
            assert fcntl.fcntl(monitor_fd, fcntl.F_GETFL) == original_flags
            no_children()
            print(json.dumps({'unconsumedPipeBounded': True, 'exit': child.returncode,
                              'elapsedSeconds': round(time.monotonic() - start, 3),
                              'stderr': errors.decode(errors='replace')}), flush=True)
        finally:
            if write_fd is not None:
                os.close(write_fd)
            os.close(monitor_fd)
            os.close(read_fd)
        assert before == assets()
    print('ok real Rust speakers CLI, unchanged Python, no surviving child, bounded dedicated stdout', flush=True)


if __name__ == '__main__':
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    namespaces = [os.readlink(f'/proc/self/ns/{kind}') for kind in ('mnt', 'net', 'pid')]
    if len(sys.argv) == 6 and sys.argv[2] == '--isolated':
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[3:], strict=True))
        main(binary)
    else:
        assert len(sys.argv) == 2
        with tempfile.TemporaryDirectory(prefix='soda-speakers-cli-session-') as temporary:
            env = {key: value for key, value in os.environ.items()
                   if key not in ('SODA_SESSION', 'DISPLAY', 'WAYLAND_DISPLAY', 'DBUS_SESSION_BUS_ADDRESS')}
            for key in ('HOME', 'XDG_CONFIG_HOME', 'XDG_DATA_HOME', 'XDG_STATE_HOME', 'XDG_CACHE_HOME', 'XDG_RUNTIME_DIR'):
                directory = Path(temporary) / key
                directory.mkdir(mode=0o700)
                env[key] = str(directory)
            subprocess.run(['unshare', '--user', '--map-root-user', '--mount', '--propagation',
                'private', '--net', '--pid', '--fork', '--kill-child', '--mount-proc',
                sys.executable, '-B', str(Path(__file__).resolve()), binary, '--isolated', *namespaces],
                env=env, check=True)
