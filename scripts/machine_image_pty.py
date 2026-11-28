#!/usr/bin/python3
"""Immutable private PTY program copied into the machine browser fixture."""
import base64
import os
import struct
import sys
import tty
import zlib

SIDE = 'FIXTURE_SIDE'
COLOR = {'A': (255, 51, 16, 255), 'B': (16, 160, 240, 255)}[SIDE]


def chunk(kind, data):
    return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data) & 0xffffffff)


def png(color):
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 1, 1, 8, 6, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(b'\0' + bytes(color))) + chunk(b'IEND', b''))


def image(color=COLOR, width=2, height=2):
    data = png(color)
    return (f'\x1b]1337;File=inline=1;size={len(data)};width={width};height={height};'
            f'preserveAspectRatio=0:{base64.b64encode(data).decode()}\x07')


def out(value):
    data = value.encode('ascii')
    while data:
        data = data[os.write(1, data):]


def screen(marker):
    return f'\x1b[3J\x1b[2J\x1b[H{marker}\x1b[2;3H{image()}\x1b[1;20H'


tty.setraw(sys.stdin.fileno())
out(f'INLINE_{SIDE}_READY')
image_count = 0
while True:
    command = os.read(0, 1)
    if not command:
        break
    if command == b'p':
        image_count += 1
        out(screen(f'IMAGE_{SIDE}_{image_count}'))
    elif command == b'c':
        out('\x1b[3;3H')
    elif command == b'x':
        out('\x1b[2;3HZ\x1b[1;20H')
    elif command == b'e':
        out(f'\x1b[2;1H\x1b[2K\x1b[3;1H\x1b[2K\x1b[1;1HERASED_{SIDE}\x1b[1;20H')
    elif command == b's':
        out('\x1b[4;1H' + ''.join(f'\r\nscroll-content-{SIDE}-{i:03d}' for i in range(100))
            + f'\r\nSCROLL_END_{SIDE}\r\n')
    elif command == b'i':
        out(f'\r\nLIVE_RECEIVED_{SIDE}\r\n')
    elif command == b'b':
        out(f'\x1b[3J\x1b[2J\x1b[HIMAGE_BUDGET_{SIDE}')
        for number in range(9):
            color = (number * 23, 110 + number, 230 - number, 255)
            out(f'\x1b[4;{number + 1}H' + image(color, 1, 1))
        out(f'\x1b[2;1HBUDGET_CONTINUED_{SIDE}\x1b[1;30H')
    elif command == b'a':
        out('\x1b[?1049h' + screen(f'ALT_{SIDE}'))
    elif command == b'n':
        out('\x1b[?1049l')
    elif command == b'u':
        out(f'\x1b[6;1H\x1b]1337;File=inline=1;size=4;width=1;height=1;preserveAspectRatio=0:AAAAAA==\x07INVALID_CONTINUED_{SIDE}\x1b[1;30H')
