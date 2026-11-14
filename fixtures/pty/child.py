"""Development-only PTY fixture. Never connects to a real Sodashitsu pane."""
import fcntl
import json
import os
import signal
import struct
import sys
import termios
import time
import tty


def write(data):
    while data:
        data = data[os.write(1, data):]


def read_exact(count):
    result = b''
    while len(result) < count:
        chunk = os.read(0, count - len(result))
        if not chunk:
            raise RuntimeError('unexpected input EOF')
        result += chunk
    return result


def size():
    return list(struct.unpack('HHHH', fcntl.ioctl(0, termios.TIOCGWINSZ, b'\0' * 8)))


tty.setraw(0)
mode = sys.argv[1]
if mode == 'metadata':
    controlling = os.open('/dev/tty', os.O_RDWR | os.O_NOCTTY)
    os.close(controlling)
    targets = {}
    for fd in os.listdir('/proc/self/fd'):
        try:
            targets[fd] = os.readlink('/proc/self/fd/' + fd)
        except FileNotFoundError:
            pass
    observed = {
        'tty': [os.isatty(fd) for fd in range(3)], 'pid': os.getpid(),
        'sid': os.getsid(0), 'pgid': os.getpgrp(), 'foreground': os.tcgetpgrp(0),
        'size': size(), 'cwd': os.getcwd(),
        'argvHex': [os.fsencode(arg).hex() for arg in sys.argv[2:]],
        'envHex': {key.decode('ascii'): value.hex() for key, value in os.environb.items()},
        'fds': targets,
        'ignored': {str(int(sig)): signal.getsignal(sig) == signal.SIG_IGN for sig in
                    [signal.SIGHUP, signal.SIGINT, signal.SIGTERM, signal.SIGCHLD,
                     signal.SIGTTIN, signal.SIGTTOU, signal.SIGTSTP, signal.SIGWINCH]},
        'blocked': sorted(int(sig) for sig in signal.pthread_sigmask(signal.SIG_BLOCK, [])),
    }
    write(json.dumps(observed).encode() + b'\n')
    write(b'ECHO' + read_exact(4))
    raise SystemExit(23)
elif mode == 'resize':
    signal.signal(signal.SIGWINCH, lambda *_: write(json.dumps(size()).encode() + b'\n'))
    write(b'READY\n')
    read_exact(1)
elif mode == 'bulk':
    write(b'READY\n')
    read_exact(1)
    for i in range(2048):
        write(('%06d:' % i).encode() + b'x' * 120 + b'\n')
    with open(sys.argv[2], 'x') as marker:
        marker.write('complete')
elif mode == 'nonreading':
    write(b'READY\n')
    time.sleep(10)
elif mode == 'descendant':
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    child = os.fork()
    if child == 0:
        time.sleep(10)
        raise SystemExit(0)
    write(json.dumps({'leader': os.getpid(), 'child': child, 'group': os.getpgrp()}).encode() + b'\n')
    time.sleep(10)
elif mode == 'signal':
    write(b'READY\n')
    time.sleep(10)
else:
    raise ValueError('unknown fixture mode')
