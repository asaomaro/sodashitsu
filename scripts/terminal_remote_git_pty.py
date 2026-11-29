#!/usr/bin/python3
"""PTY producer: workspace cwd is private and supplied side log is outside PJ."""
import os
from pathlib import Path
import sys
import tty

log, label = Path(sys.argv[1]), sys.argv[2]
tty.setraw(0)
fd = os.open(log, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)
os.write(1, ('\x1b[2J\x1b[H' + label + '_PTY_READY').encode())
while True:
    data = os.read(0, 8192)
    if not data:
        break
    os.write(fd, data)
