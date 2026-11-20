import os
from pathlib import Path
import select
import tty

tty.setraw(0)
os.write(
    1,
    ("\x1b[2J\x1b[19;1HWould you like to run the following command?"
     "\x1b[20;1H› 1. Yes, proceed (y)"
     "\x1b[21;1H  2. No, and tell Codex what to do differently (esc)"
     "\x1b[22;1HPress enter to confirm or esc to cancel\x1b[20;3H").encode(),
)
rendered = False
paste = False
with open("received", "ab", buffering=0) as received:
    while True:
        if not rendered and Path("show-composer").exists():
            os.write(1, "\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H".encode())
            rendered = True
        if not paste and Path("enable-bracketed-paste").exists():
            os.write(1, b"\x1b[?2004h")
            paste = True
        if select.select([0], [], [], 0.01)[0]:
            data = os.read(0, 4096)
            if not data:
                break
            received.write(data)
