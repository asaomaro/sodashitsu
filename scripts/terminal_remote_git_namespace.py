#!/usr/bin/python3
"""Private same-path namespace server fixture; never touches a live state."""
from contextlib import contextmanager
import ctypes
import hashlib
import json
import os
from pathlib import Path
import platform
import signal
import shutil
import stat
import subprocess
import sys
import time


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def trusted_loader():
    names = {
        'x86_64': ['/lib64/ld-linux-x86-64.so.2'],
        'aarch64': ['/lib/ld-linux-aarch64.so.1'],
        'i686': ['/lib/ld-linux.so.2'],
        'armv7l': ['/lib/ld-linux-armhf.so.3', '/lib/ld-linux.so.3'],
        'riscv64': ['/lib/ld-linux-riscv64-lp64d.so.1'],
    }
    for name in names.get(platform.machine(), []):
        try:
            path = Path(name).resolve(strict=True)
            info = path.stat()
            if stat.S_ISREG(info.st_mode) and info.st_uid == 0 and info.st_mode & 0o022 == 0:
                return path
        except FileNotFoundError:
            pass
    raise RuntimeError('no trusted system loader for private namespace')


def loader_metadata(path):
    info = path.stat()
    return (info.st_dev, info.st_ino, info.st_mode, info.st_uid, info.st_gid,
            info.st_size, info.st_mtime_ns, info.st_ctime_ns, digest(path))

def identity(pid):
    stat = Path(f'/proc/{pid}/stat').read_text()
    fields = stat[stat.rfind(')') + 2:].split()
    return int(fields[1]), int(fields[19])


def verify(pid, start, soda, namespace):
    assert identity(pid)[1] == start, 'private server PID was replaced'
    assert os.path.samefile(f'/proc/{pid}/exe', soda), 'private server executable changed'
    for kind, expected in namespace.items():
        assert os.readlink(f'/proc/{pid}/ns/{kind}') == expected, 'private namespace changed'


def child(source, visible, state, sideband, soda, loader, private_loader):
    libc = ctypes.CDLL(None, use_errno=True)
    libc.mount.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p,
                           ctypes.c_ulong, ctypes.c_void_p]
    libc.mount.restype = ctypes.c_int
    for origin, target in ((source, visible), (private_loader, loader)):
        if libc.mount(os.fsencode(origin), os.fsencode(target), None, 4096, None):
            error = ctypes.get_errno()
            raise OSError(error, os.strerror(error))
    loader_info = Path(loader).stat()
    assert loader_info.st_uid == 0 and loader_info.st_mode & 0o022 == 0
    loader_sha = digest(Path(loader))
    assert loader_sha == digest(Path(private_loader))
    pid = os.getpid()
    Path(sideband).write_text(json.dumps({'pid': pid, 'starttime': identity(pid)[1],
        'namespace': {kind: os.readlink('/proc/self/ns/' + kind) for kind in ('user', 'mnt')},
        'uid_map': Path('/proc/self/uid_map').read_text(), 'loader': str(loader),
        'loader_uid': loader_info.st_uid, 'loader_mode': stat.S_IMODE(loader_info.st_mode),
        'loader_sha256': loader_sha}))
    os.chmod(sideband, 0o600)
    os.execv(soda, [soda, 'serve', '--state-dir', state, '--listen', '127.0.0.1:0'])


@contextmanager
def server(soda, source, visible, state, root, env, side):
    import smoke_machine_ssh as ssh
    sideband = root / (side + '-server-pid.json')
    loader = trusted_loader()
    original = loader_metadata(loader)
    private_loader = root / (side + '-trusted-loader')
    with loader.open('rb') as source_file, private_loader.open('xb') as copy_file:
        shutil.copyfileobj(source_file, copy_file)
    private_loader.chmod(0o755)
    assert digest(private_loader) == original[-1], 'private loader copy differs'
    argv = ['/usr/bin/unshare', '--user', '--map-root-user', '--keep-caps',
            '--mount', '--propagation', 'private', '--fork', '--kill-child',
            sys.executable, str(Path(__file__).resolve()), '--child', str(source),
            str(visible), str(state), str(sideband), str(soda), str(loader), str(private_loader)]
    process = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                               stderr=subprocess.PIPE, cwd=root, env=env, bufsize=0)
    info = None
    try:
        ready = ssh.line(process.stdout)
        assert ready['event'] == 'ready'
        token = ssh.line(process.stderr)['token']
        info = json.loads(sideband.read_text())
        assert info['pid'] != process.pid, 'unshare wrapper is not the server'
        assert info['loader_uid'] == 0 and info['loader_sha256'] == original[-1]
        assert loader_metadata(loader) == original and digest(private_loader) == original[-1], 'host or private loader changed at startup'
        verify(info['pid'], info['starttime'], soda, info['namespace'])
        assert Path(visible).is_dir() and not any(Path(visible).iterdir()), 'bind leaked into parent'
        yield process, info, ready['url'], token
    finally:
        if info is not None:
            try:
                verify(info['pid'], info['starttime'], soda, info['namespace'])
                os.kill(info['pid'], signal.SIGTERM)
            except (FileNotFoundError, ProcessLookupError):
                pass
        try:
            process.wait(timeout=15)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)
        process.stdout.close()
        process.stderr.close()
        assert loader_metadata(loader) == original and digest(private_loader) == original[-1], 'host or private loader changed at shutdown'


def bridge_argv(soda, info):
    verify(info['pid'], info['starttime'], soda, info['namespace'])
    return ['/usr/bin/nsenter', '--target', str(info['pid']), '--user', '--mount',
            '--preserve-credentials', str(soda), 'bridge']


if __name__ == '__main__':
    if len(sys.argv) != 9 or sys.argv[1] != '--child':
        raise SystemExit('private namespace child invocation only')
    child(*sys.argv[2:])
