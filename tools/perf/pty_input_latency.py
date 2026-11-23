"""One identical outer keypress and one witnessed logical screen update."""
from dataclasses import dataclass
import os
from pathlib import Path
import subprocess
import time

from pty_load import watch_output

TYPING_KEY = b"j"
KEY_DEADLINE_SECONDS = 3
ROW_START = b"\x1b[H\x1b[2K"
DIGITS = (b"ABCDEFGHJKLMNPQR", b"STUVWXYZ01234567")

@dataclass
class TypingTerminal:
    roles: dict[str, int]
    fd: int
    projects: tuple[Path, ...]

    def verify_input(self, count):
        first, *others = self.projects
        if (first / "received").read_bytes() != TYPING_KEY * count:
            raise ValueError("first pane did not receive exactly the measured keys")
        if any((project / "received").stat().st_size for project in others):
            raise ValueError("key arrived in a different pane")


def typing_marker(sequence):
    if not 1 <= sequence <= 255:
        raise ValueError("typing sequence exhausted")
    bank = DIGITS[sequence % len(DIGITS)]
    return b"".join(bytes([bank[shift]]) for shift in (15, sequence >> 4, sequence & 15, 0))


def with_input_latency(inner):
    counter = "while data := os.read(0, 8192):"
    received = "    os.write(fd, data)"
    if inner.count(counter) != 1 or inner.count(received) != 1:
        raise ValueError("no input point in synthetic terminal program")
    package = str(Path(__file__).resolve().parent)
    setup = f"""
import sys
sys.dont_write_bytecode = True
sys.path.insert(0, {package!r})
from pty_input_latency import ROW_START, TYPING_KEY, typing_marker
sequence = 0
"""
    echo = """
    if Path.cwd().name.endswith("00") and data == TYPING_KEY:
        sequence += 1
        os.write(1, ROW_START + typing_marker(sequence))
"""
    return inner.replace(counter, setup + counter).replace(received, received + echo)


def measure_key(fd, sequence, dimensions):
    # This import is outside the worker; starting the observer is not timed.
    from smoke_terminal_viewer import screen

    label = typing_marker(sequence)
    result = {"key": TYPING_KEY.decode(), "marker": label.decode(), "failure": None, "noise": []}
    try:
        with watch_output(fd, label) as observed:
            result["sentAtNs"] = time.monotonic_ns()
            if os.write(fd, TYPING_KEY) != len(TYPING_KEY):
                raise OSError("outer TTY did not accept the key")
            if not observed.finished.wait(KEY_DEADLINE_SECONDS):
                raise TimeoutError("matching outer paint did not arrive")
            if observed.failure:
                raise OSError(observed.failure)
            result["paintedAtNs"] = observed.marker_at
        elapsed = result["paintedAtNs"] - result["sentAtNs"]
        if elapsed < 0:
            raise ValueError("typing marker was already present before the keypress")
        lines = screen(observed.paint, dimensions)["lines"]
        if sum(line.count(label.decode()) for line in lines) != 1:
            raise ValueError("outer terminal row did not contain exactly one typing marker")
        result["milliseconds"] = elapsed / 1_000_000
    except (OSError, ValueError, AssertionError, subprocess.SubprocessError) as error:
        result["failure"] = str(error)
    return result
