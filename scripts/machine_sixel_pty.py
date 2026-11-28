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
import re
import math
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
last_layout = None
operation = 0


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
    return [CHAFA, '-f', 'sixels', '-s', '4x2', '--stretch', '--view-size', f'{cols}x{rows}', '--animate', 'off', image]


def env():
    return {**os.environ, 'LD_LIBRARY_PATH': LIBS}


def sample(image, size, stem, cell):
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
        raw = bytes(data)
        start = raw.index(b'\x1bP')
        end = raw.index(b'\x1b\\', start)
        assert b'q' in raw[start:end], raw
        # Chafa's documented integer 0..100 palette quantization.
        center = [(int(channel * 100 / 255) * 255 + 50) // 100 for channel in COLOR[:3]] + [255]
        raster = re.search(rb'\"1;1;(\d+);(\d+)', raw[start:end])
        assert raster, raw
        width, height = map(int, raster.groups())
        cell_height, cell_width = cell
        info = {'winsize': size, 'width': width, 'height': height, 'cell': cell,
                'cols': math.ceil(width / cell_width), 'rows': math.ceil(height / cell_height), 'center': center,
                'exit': child.returncode, 'stderr': stderr.decode('utf8', 'replace'),
                'dcs_start': start, 'st_start': end, 'bytes': len(raw)}
        assert child.returncode == 0, info
        open(stem + '.json', 'w').write(json.dumps(info))
        return bytes(data), info
    finally:
        os.close(master)
        if slave != -1:
            os.close(slave)


def query_cell():
    deadline = time.monotonic() + 12
    attempt = 0
    while time.monotonic() < deadline:
        size = geometry()
        if not all(size):
            time.sleep(0.05)
            continue
        attempt += 1
        out('\x1b[16t')
        reply = bytearray()
        end = min(deadline, time.monotonic() + 0.75)
        while len(reply) < 64 and time.monotonic() < end and select.select([0], [], [], max(0, end-time.monotonic()))[0]:
            reply.extend(os.read(0, 1))
            if reply.endswith(b't'):
                break
        match = re.search(rb'\x1b\[6;(\d+);(\d+)t', reply)
        cell = tuple(map(int, match.groups())) if match else ()
        log('cell_query', attempt=attempt, reply=list(reply), winsize=size, cell=cell)
        if cell and all(cell) and geometry() == size:
            log('cell_ready', attempt=attempt, winsize=size, cell=cell)
            return size, cell
    raise TimeoutError('positive PTY geometry and CSI 16 t response were not observed')


def draw():
    global count, last_layout
    count += 1
    size, cell = query_cell()
    image = os.path.join(LOGDIR, SIDE + '-' + NONCE + '.png')
    open(image, 'wb').write(png(COLOR))
    stem = os.path.join(LOGDIR, SIDE + '-' + NONCE + '-' + str(count))
    _, info = sample(image, size, stem, cell)
    last_layout = info
    marker = f'DRAW_{SIDE}_{NONCE}_{count}'
    out(f'\x1b[3J\x1b[2J\x1b[H{marker}\x1b[2;3H')
    result = subprocess.run(args(image, size), stdin=0, stdout=1, stderr=subprocess.PIPE, env=env(), check=False)
    log('draw', count=count, winsize=size, exit=result.returncode, sample=info, stderr=result.stderr.decode('utf8', 'replace'))
    assert result.returncode == 0
    after_row = min(size[0], 2 + info['rows'])
    out(f'\x1b[{after_row};1HAFTER_{SIDE}_{NONCE}_{count}\x1b[{min(size[0], after_row + 1)};1H')


tty.setraw(0)
log('ready', winsize=geometry())
out(f'READY_{SIDE}_{NONCE}')
while key := os.read(0, 1):
    operation += 1
    log('input', operation=operation, bytes=list(key))
    if key == b'p':
        draw()
    elif key == b'h':
        held_count += 1
        size, cell = query_cell()
        image = os.path.join(LOGDIR, SIDE + '-' + NONCE + '.png')
        open(image, 'wb').write(png(COLOR))
        data, info = sample(image, size, os.path.join(LOGDIR, SIDE + '-' + NONCE + '-held-' + str(held_count)), cell)
        last_layout = info
        last = data.index(b'\x1b\\', data.index(b'\x1bP'))
        held = data[last:]
        out(f'\x1b[3J\x1b[2J\x1b[HHELD_{SIDE}_{NONCE}_{held_count}\x1b[2;3H')
        out(data[:last])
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
        out(held)
        held = b''
        after_row = min(geometry()[0], 2 + last_layout['rows'])
        out(f'\x1b[{after_row};1HRELEASED_{SIDE}_{NONCE}_{held_count}')
    elif key == b'c':
        assert last_layout
        out(f'\x1b[{1 + last_layout["rows"]};3H')
    elif key == b'x':
        out(f'\x1b[2;3HZ\x1b[12;1HOVERWRITE_{SIDE}_{NONCE}_{operation}')
    elif key == b'e':
        assert last_layout
        for row in range(2, 2 + last_layout['rows']):
            out(f'\x1b[{row};1H\x1b[2K')
        out(f'\x1b[10;1HERASED_{SIDE}_{NONCE}_{operation}\x1b[11;1H')
    elif key == b's':
        out('\x1b[6;1H' + ''.join(f'\r\nscroll-{SIDE}-{i:03d}' for i in range(100)) + f'\r\nSCROLL_END_{SIDE}_{NONCE}_{operation}\r\n')
    elif key == b'q':
        out('\x1b[6n')
        reply = bytearray()
        while len(reply) < 32 and select.select([0], [], [], 2)[0]:
            reply.extend(os.read(0, 1))
            if reply.endswith(b'R'):
                break
        log('query', reply=list(reply))
        out(f'\x1b[7;1HQUERY_{SIDE}_{NONCE}_{operation}_' + ('OK' if reply.startswith(b'\x1b[') and reply.endswith(b'R') else 'FAILED'))
    elif key == b'i':
        out(f'\r\nLIVE_{SIDE}_{NONCE}_{operation}\r\n')
    elif key == b'a':
        out('\x1b[?1049h')
        draw()
    elif key == b'n':
        out(f'\x1b[?1049l\x1b[12;1HNORMAL_{SIDE}_{NONCE}_{operation}')
    elif key == b'u':
        out(f'\x1b[6;1HPENDING_{SIDE}_{NONCE}_{operation}\x1bP0;0;0q#1;2;100;0;0~')
    elif key == b'b':
        size, cell = query_cell()
        cell_height, cell_width = cell
        log('budget_geometry', winsize=size, cell=cell, raster=[cell_width, cell_height], rows=1, cols=1)
        out('\x1b[3J\x1b[2J\x1b[H')
        for number in range(9):
            bands = []
            for y in range(0, cell_height, 6):
                bits = (1 << min(6, cell_height - y)) - 1
                bands.append(f'!{cell_width}{chr(63 + bits)}')
            body = '-'.join(bands)
            out(f'\x1b[4;{number + 1}H\x1bP0;0;0q\"1;1;{cell_width};{cell_height}#1;2;{number * 10};40;80{body}\x1b\\')
        out(f'\x1b[6;1HBUDGET_{SIDE}_{NONCE}_{operation}')
    elif key == b'v':
        out(f'\x18\x1b[6;1HCANCELLED_{SIDE}_{NONCE}_{operation}')
