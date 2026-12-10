import os
from pathlib import Path
import select
import socket
import tty

tty.setraw(0)
def show_blocker(overlay=False, first_row=19):
    if overlay:
        # Keep the composer and its footer on screen while the approval redraws.
        scene = ("\x1b[16;1HWould you like to run the following command?"
                 "\x1b[17;1H  1. Yes, proceed (y)\x1b[18;1H› 2. No"
                 "\x1b[19;1HAuthorization required"
                 "\x1b[22;4Hscheduled composer text")
    else:
        scene = (f"\x1b[2J\x1b[{first_row};1HWould you like to run the following command?"
                 f"\x1b[{first_row + 1};1H› 1. Yes, proceed (y)"
                 f"\x1b[{first_row + 2};1H  2. No, and tell Codex what to do differently (esc)"
                 f"\x1b[{first_row + 3};1HPress enter to confirm or esc to cancel\x1b[{first_row + 1};3H")
    os.write(1, scene.encode())

show_blocker()
paste = False
with open("received", "ab", buffering=0) as received:
    while True:
        if Path("replace-image").exists():
            Path("replace-image-pid").write_text(str(os.getpid()))
            os.execv("/usr/bin/sleep", ["sleep", "60"])
        if Path("report-request").exists():
            data = Path("report-request").read_bytes()
            Path("report-request").unlink()
            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as peer:
                peer.connect("\0" + os.environ["SODA_PANE_SOCKET"])
                peer.sendall(data)
                result = b""
                while True:
                    part = peer.recv(4096)
                    if not part:
                        break
                    result += part
            Path("report-response-pending").write_bytes(result)
            Path("report-response-pending").replace("report-response")
        if Path("show-composer").exists():
            Path("show-composer").unlink()
            os.write(1, "\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H".encode())
        if Path("switch-to-approval").exists():
            Path("switch-to-approval").unlink()
            show_blocker(overlay=True)
        if Path("switch-to-full-approval").exists():
            Path("switch-to-full-approval").unlink()
            show_blocker(first_row=20)
        if Path("redraw-body").exists():
            Path("redraw-body").unlink()
            os.write(1, "\x1b[22;4Hscheduled composer text".encode())
        if not paste and Path("enable-bracketed-paste").exists():
            os.write(1, b"\x1b[?2004h")
            paste = True
        if select.select([0], [], [], 0.01)[0]:
            data = os.read(0, 4096)
            if not data:
                break
            received.write(data)
