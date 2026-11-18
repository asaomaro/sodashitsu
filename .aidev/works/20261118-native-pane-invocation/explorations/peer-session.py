import fcntl
import json
import os
from pathlib import Path
import pty
import socket
import struct
import subprocess
import sys
import tempfile
import termios

CLIENT = (
    'import socket,sys; s=socket.socket(socket.AF_UNIX); s.settimeout(3); '
    's.connect(chr(0) + sys.argv[1]); s.sendall(b"check"); assert s.recv(16)==b"ok"'
)
LEADER = 'import subprocess,sys; subprocess.run([sys.executable,"-c",sys.argv[1],sys.argv[2]],check=True)'


def credentials(connection):
    connection.settimeout(2)
    assert connection.recv(16) == b'check'
    return struct.unpack('3i', connection.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))


def own_terminal():
    os.setsid()
    fcntl.ioctl(0, termios.TIOCSCTTY, 0)


with tempfile.TemporaryDirectory(prefix='soda-pane-creds-') as scratch:
    endpoint = Path(scratch).name
    with socket.socket(socket.AF_UNIX) as listener:
        listener.bind(chr(0) + endpoint)
        listener.listen(2)
        listener.settimeout(5)
        controller, slave = pty.openpty()
        try:
            with subprocess.Popen([sys.executable, '-c', LEADER, CLIENT, endpoint],
                                  stdin=slave, stdout=slave, stderr=slave,
                                  preexec_fn=own_terminal) as pane:
                os.close(slave)
                with listener.accept()[0] as inside:
                    pid, uid, _ = credentials(inside)
                    assert pid != pane.pid and uid == os.geteuid() and os.getsid(pid) == pane.pid
                    inside.sendall(b'ok')
                assert pane.wait(timeout=5) == 0
        finally:
            os.close(controller)
        with subprocess.Popen([sys.executable, '-c', CLIENT, endpoint],
                              stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                              stderr=subprocess.DEVNULL, start_new_session=True) as outside:
            with listener.accept()[0] as detached:
                pid, uid, _ = credentials(detached)
                assert pid == outside.pid and uid == os.geteuid() and os.getsid(pid) != pane.pid
                detached.sendall(b'ok')
            assert outside.wait(timeout=5) == 0
    with socket.socket(socket.AF_UNIX) as after:
        after.settimeout(2)
        try:
            after.connect(chr(0) + endpoint)
        except ConnectionRefusedError:
            pass
        else:
            raise AssertionError('closed abstract endpoint remained reachable')
print(json.dumps({
    'unix_peer_certifies_pid_and_same_uid': True,
    'nested_real_pty_subprocess_matches_owner_session': True,
    'same_uid_detached_subprocess_does_not_match': True,
    'abstract_endpoint_released': True,
    'scope': 'isolated Linux feasibility experiment without product server'
}))
