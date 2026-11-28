#!/usr/bin/python3
"""Private PTY producer for the scrollback integration driver.

The working directory is private to the run. Input is recorded verbatim in
``received``. A driver may atomically replace ``command`` with one of the
commands below; each is acknowledged in ``completed``. No credentials or
server state are read by this producer.
"""
import base64
import os
from pathlib import Path
import select
import struct
import tty
import zlib


def png(rgb):
    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    raw = b''.join(b'\0' + bytes(rgb) * 16 for _ in range(16))
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 16, 16, 8, 2, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b''))


def emit(data):
    os.write(1, data)


def command(name):
    if name == 'history':
        for index in range(80):
            emit(f'{nonce}_HISTORY_{index:03d}\r\n'.encode())
        emit(f'{nonce}_CURRENT\r\n'.encode())
    elif name in ('wrap', 'wrap-space'):
        # The final narrow cell is an implicit wide-character wrap pad in the
        # first line, but a real space in the second. Start each at column 0.
        columns = os.get_terminal_size(1).columns
        assert columns >= 8
        stem = b'x' * (columns - 1)
        prefix = stem if name == 'wrap' else stem + b' '
        marker = '_WRAP_PAD' if name == 'wrap' else '_WRAP_SPACE'
        emit(b'\r\n' + nonce.encode() + marker.encode() + b'\r\n'
             + prefix + '界'.encode() + b'\r\n')
        Path('wrap-columns').write_text(str(columns))
    elif name == 'image':
        image = png((255, 0, 0) if Path('color').read_text().strip() == 'red' else (0, 0, 255))
        emit(b'\r\n' + nonce.encode() + b'_IMAGE\r\n'
             + b'\x1b]1337;File=inline=1;size=' + str(len(image)).encode()
             + b';width=4;height=2;preserveAspectRatio=0:' + base64.b64encode(image) + b'\x07\r\n')
    elif name == 'trim':
        for index in range(12000):
            emit(f'{nonce}_TRIM_{index:05d}\r\n'.encode())
    elif name == 'alternate':
        emit(b'\x1b[?1049h' + nonce.encode() + b'_ALT')
    elif name == 'normal':
        emit(b'\x1b[?1049l\r\n' + nonce.encode() + b'_NORMAL')
    elif name == 'reconnect-marker':
        emit(b'\r\n' + nonce.encode() + b'_RECONNECTED_NEW\r\n')
    elif name == 'mouse-on':
        emit(b'\x1b[?1003h\x1b[?1006h')
    elif name == 'mouse-off':
        emit(b'\x1b[?1003l\x1b[?1006l')
    else:
        raise ValueError('unknown fixture command: ' + name)


tty.setraw(0)
nonce = Path('nonce').read_text().strip()
received = os.open('received', os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)
command('history')
command('image')
Path('ready').touch()
while True:
    readable, _, _ = select.select([0], [], [], .02)
    if readable:
        data = os.read(0, 8192)
        if not data:
            break
        os.write(received, data)
    path = Path('command')
    if path.exists():
        name = path.read_text().strip()
        path.unlink()
        command(name)
        Path('completed').write_text(name)
