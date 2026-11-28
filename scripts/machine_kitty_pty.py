#!/usr/bin/python3
"""Private terminal program for real Chafa integration tests.

The fixture launcher substitutes the four CONFIG values before making this executable.
Only the Chafa child receives the private library path. Commands are single keys.
"""
import base64
import fcntl
import json
import os
import pty
import select
import struct
import subprocess
import sys
import termios
import time
import tty
import uuid
import zlib

SIDE = 'FIXTURE_SIDE'
CHAFA = 'FIXTURE_CHAFA'
LIBS = 'FIXTURE_LIBS'
LOGDIR = 'FIXTURE_LOGDIR'
NONCE = uuid.uuid4().hex[:12]
COLOR = {'A': (255, 51, 16, 255), 'B': (16, 160, 240, 255)}[SIDE]
count = 0
held = b''
held_count = 0


def log(event, **data):
    with open(os.path.join(LOGDIR, SIDE + '-' + NONCE + '.jsonl'), 'a') as stream:
        stream.write(json.dumps({'event': event, 'side': SIDE, 'nonce': NONCE, **data}) + '\n')


def out(data):
    if isinstance(data, str):
        data = data.encode('ascii')
    while data:
        data = data[os.write(1, data):]


def png(color):
    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data) & 0xffffffff)
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 1, 1, 8, 6, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(b'\0' + bytes(color))) + chunk(b'IEND', b''))


def geometry(fd=0):
    return struct.unpack('HHHH', fcntl.ioctl(fd, termios.TIOCGWINSZ, bytes(8)))


def args(image, size):
    rows, cols, _, _ = size
    return [CHAFA, '-f', 'kitty', '-s', '4x2', '--stretch', '--view-size', f'{cols}x{rows}', '--animate', 'off', image]


def env():
    return {**os.environ, 'LD_LIBRARY_PATH': LIBS}


def sample(image, size, stem):
    master, slave = pty.openpty()
    try:
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', *size))
        termios.tcsetattr(slave, termios.TCSANOW, termios.tcgetattr(0))
        child = subprocess.Popen(args(image, size), stdin=slave, stdout=slave, stderr=subprocess.PIPE, env=env(), close_fds=True)
        os.close(slave)
        slave = -1
        data = bytearray()
        while True:
            try:
                part = os.read(master, 65536)
            except OSError:
                break
            if not part:
                break
            data.extend(part)
        stderr = child.communicate()[1]
        open(stem + '.bin', 'wb').write(data)
        chunks = []
        for frame in bytes(data).split(b'\x1b_G')[1:]:
            frame = frame.split(b'\x1b\\', 1)[0]
            header, _, body = frame.partition(b';')
            chunks.append((header.decode('ascii'), base64.b64decode(body, validate=True)))
        raw = b''.join(body for _, body in chunks)
        head = dict(part.split('=', 1) for part in chunks[0][0].split(',') if '=' in part)
        width, height = int(head['s']), int(head['v'])
        assert len(raw) == width * height * 4
        center = list(raw[((height // 2) * width + width // 2) * 4:][:4])
        info = {'winsize': size, 'headers': [h for h, _ in chunks], 'lengths': [len(b) for _, b in chunks],
                'width': width, 'height': height, 'center': center, 'exit': child.returncode,
                'stderr': stderr.decode('utf8', 'replace')}
        assert child.returncode == 0 and head['c'] == '4' and head['r'] == '2' and center[3] == 255, info
        open(stem + '.json', 'w').write(json.dumps(info))
        return bytes(data), info
    finally:
        os.close(master)
        if slave != -1:
            os.close(slave)


def draw():
    global count
    count += 1
    size = geometry()
    assert all(size), size
    image = os.path.join(LOGDIR, SIDE + '-' + NONCE + '.png')
    open(image, 'wb').write(png(COLOR))
    stem = os.path.join(LOGDIR, SIDE + '-' + NONCE + '-' + str(count))
    _, info = sample(image, size, stem)
    marker = f'DRAW_{SIDE}_{NONCE}_{count}'
    out(f'\x1b[3J\x1b[2J\x1b[H{marker}\x1b[2;3H')
    result = subprocess.run(args(image, size), stdin=0, stdout=1, stderr=subprocess.PIPE, env=env(), check=False)
    log('draw', count=count, winsize=size, exit=result.returncode, sample=info, stderr=result.stderr.decode('utf8', 'replace'))
    assert result.returncode == 0
    out(f'\x1b[5;1HAFTER_{SIDE}_{NONCE}_{count}\x1b[6;1H')


tty.setraw(0)
log('ready', winsize=geometry())
out(f'READY_{SIDE}_{NONCE}')
while key := os.read(0, 1):
    log('input', bytes=list(key))
    if key == b'p':
        draw()
    elif key == b'h':
        held_count += 1
        size = geometry()
        assert all(size), size
        image = os.path.join(LOGDIR, SIDE + '-' + NONCE + '.png')
        open(image, 'wb').write(png(COLOR))
        data, info = sample(image, size, os.path.join(LOGDIR, SIDE + '-' + NONCE + '-held-' + str(held_count)))
        last = data.rfind(b'\x1b_G')
        assert last >= 0
        held = data[last:]
        out('\x1b[3J\x1b[2J\x1b[HHELD_' + SIDE + '_' + NONCE + '\x1b[2;3H')
        out(data[:last])
        out('\x1b[6;1HPENDING_' + SIDE + '_' + NONCE + '_' + str(held_count))
        log('held', count=held_count, winsize=size, sample=info)
    elif key in (b'f', b'g'):
        assert held
        if key == b'g':
            gate = os.path.join(LOGDIR, SIDE + '-' + NONCE + '.gate')
            log('gate_wait')
            deadline = time.monotonic() + 8
            while not os.path.exists(gate) and time.monotonic() < deadline:
                time.sleep(0.01)
            assert os.path.exists(gate), 'completion gate timed out'
        out('\x1b[2;3H')
        out(held)
        held = b''
        out('\x1b[6;1HRELEASED_' + SIDE + '_' + NONCE + '_' + str(held_count))
    elif key == b'c':
        out('\x1b[3;3H')
    elif key == b'x':
        out('\x1b[2;3HZ\x1b[6;1H')
    elif key == b'e':
        out(f'\x1b[2;1H\x1b[2K\x1b[3;1H\x1b[2K\x1b[5;1HERASED_{SIDE}_{NONCE}\x1b[6;1H')
    elif key == b's':
        out('\x1b[6;1H' + ''.join(f'\r\nscroll-{SIDE}-{i:03d}' for i in range(100)) + f'\r\nSCROLL_END_{SIDE}_{NONCE}\r\n')
    elif key == b'q':
        out('\x1b[6n')
        reply = bytearray()
        while len(reply) < 32 and select.select([0], [], [], 2)[0]:
            reply.extend(os.read(0, 1))
            if reply.endswith(b'R'):
                break
        log('query', reply=list(reply))
        out(f'\x1b[7;1HQUERY_{SIDE}_{NONCE}_' + ('OK' if reply.startswith(b'\x1b[') and reply.endswith(b'R') else 'FAILED'))
    elif key == b'i':
        out(f'\r\nLIVE_{SIDE}_{NONCE}\r\n')
    elif key == b'a':
        out('\x1b[?1049h')
        draw()
    elif key == b'n':
        out('\x1b[?1049l')
    elif key == b'u':
        out(f'\x1b_Ga=T,f=32,s=1,v=1,c=1,r=1,m=1;AAAA\x1b\\\x1b[6;1HPENDING_{SIDE}_{NONCE}')
    elif key == b'b':
        out('\x1b[3J\x1b[2J\x1b[H')
        for number in range(9):
            rgba = bytes((number * 23, 110 + number, 230 - number, 255))
            body = base64.b64encode(rgba).decode('ascii')
            out(f'\x1b[4;{number + 1}H\x1b_Ga=T,f=32,s=1,v=1,c=1,r=1;{body}\x1b\\')
        out(f'\x1b[6;1HBUDGET_{SIDE}_{NONCE}')
    elif key == b'v':
        out(f'\x18\x1b[6;1HCANCELLED_{SIDE}_{NONCE}')
