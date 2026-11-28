#!/usr/bin/python3
"""A deterministic, isolated PTY producer for the inline-image smoke.

The working directory is scenario-private. Every input byte is appended to
``received``; commands update the screen so the test can correlate a fresh
nonce, an image commit and its ACK with the pixels on the outer terminal.
"""
import base64
import os
from pathlib import Path
import struct
import tty
import zlib


def chunk(kind, data):
    return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))


def png(rgb):
    width = height = 16
    raw = b''.join(b'\0' + bytes(rgb) * width for _ in range(height))
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b''))


def emit(data):
    os.write(1, data)


def draw(color, marker):
    image = png(color)
    payload = base64.b64encode(image)
    emit(b'\x1b[2J\x1b[H' + marker.encode() + b'_BEFORE\x1b[3;3H'
         + b'\x1b]1337;File=inline=1;size=' + str(len(image)).encode()
         + b';width=4;height=2;preserveAspectRatio=0:' + payload + b'\x07'
         + b'\x1b[6;1H' + marker.encode() + b'_AFTER')


tty.setraw(0)
nonce = Path('nonce').read_text().strip()
color = (255, 0, 0) if Path('color').read_text().strip() == 'red' else (0, 0, 255)
received = os.open('received', os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)
draw(color, nonce)
while data := os.read(0, 8192):
    os.write(received, data)
    for command in data:
        if command == ord('r'):
            draw(color, nonce + '_REDRAW')
        elif command == ord('h'):
            emit(b'\x1b[3;3HX\x1b[7;1H' + nonce.encode() + b'_HOLE')
        elif command == ord('c'):
            emit(b'\x1b[3;3H\x1b[2K\x1b[4;1H\x1b[2K\x1b[7;1H' + nonce.encode() + b'_CLEARED')
        elif command == ord('a'):
            emit(b'\x1b[?1049h')
            draw((255, 0, 0), nonce + '_ALT')
        elif command == ord('n'):
            emit(b'\x1b[?1049l\x1b[8;1H' + nonce.encode() + b'_NORMAL')
