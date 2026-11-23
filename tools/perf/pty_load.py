"""Feed a fixed corpus through the measured pane and witness its actual TUI output."""
from collections import deque
from contextlib import contextmanager
from dataclasses import dataclass
from hashlib import sha256
import json
import os
from pathlib import Path
import re
from select import select
import threading
import time

BLOCK_BYTES = 4096
NANOSECONDS = 1_000_000_000
END = b"SODAEND"
FINAL_PAINT = b"\x1b[2J\x1b[H" + END
LOAD_ENV = "SODA_PERF_LOAD"
TTY_TAIL_BYTES = 256 * 1024
MATCH_WINDOW_BYTES = 2048
CSI = re.compile(rb"\x1b\[[0-?]*[ -/]*[@-~]")
SYNC_END = b"\x1b[?2026l"
SYNC_START = b"\x1b[?2026h"

@dataclass
class LoadTerminal:
    roles: dict[str, int]
    fd: int
    directory: Path


def prepare_replay(root, environment):
    directory = root / "load"
    directory.mkdir(mode=0o700)
    os.mkfifo(directory / "begin", mode=0o600)
    environment[LOAD_ENV] = str(directory)
    return directory


def wait_until(at, clock=time.monotonic_ns, sleep=time.sleep):
    while (remaining := at - clock()) > 0:
        sleep(remaining / NANOSECONDS)


def write_all(write, data):
    remaining = memoryview(data)
    while remaining:
        written = write(remaining)
        if not 0 < written <= len(remaining):
            raise OSError("invalid PTY write count")
        remaining = remaining[written:]


def replay(corpus, bytes_per_second, write, report, clock=time.monotonic_ns, sleep=time.sleep,
           *, output_bytes=None):
    total = len(corpus) if output_bytes is None else output_bytes
    if not corpus or total < 1 or (total > len(corpus) and len(corpus) % BLOCK_BYTES != 0):
        raise ValueError("a repeated replay requires block-aligned input")
    started = report["inputStartNs"] = clock()
    report["blocks"] = []
    for offset in range(0, total, BLOCK_BYTES):
        within = offset % len(corpus)
        data = corpus[within:within + min(BLOCK_BYTES, total - offset)]
        target = started + (offset + len(data)) * NANOSECONDS // bytes_per_second
        wait_until(target, clock, sleep)
        write_all(write, data)
        report["blocks"].append({"bytes": len(data), "writtenAtNs": clock()})
    report["inputEndNs"] = clock()
    write_all(write, FINAL_PAINT)


def inner_load(root):
    """The first synthetic pane waits on the private run's one-shot FIFO."""
    directory = Path(root)
    report_path = directory / "replay.json"
    report = {"failure": None}
    try:
        with (directory / "begin").open("rb") as signal:
            request = json.loads(signal.read(4096))
        corpus = Path(request["corpus"]).read_bytes()
        report["corpusSha256"] = sha256(corpus).hexdigest()
        if report["corpusSha256"] != request["sha256"] or len(corpus) != request["corpusBytes"]:
            raise ValueError("replay corpus identity changed")
        replay(corpus, request["bytesPerSecond"], lambda data: os.write(1, data), report,
               output_bytes=request["bytes"])
    except (OSError, ValueError, KeyError) as error:
        report["failure"] = str(error)
    finally:
        staging = report_path.with_suffix(".new")
        staging.write_text(json.dumps(report))
        staging.replace(report_path)


def with_load(inner):
    before, separator, after = inner.partition("while data := os.read(0, 8192):")
    if not separator:
        raise ValueError("no observation point in synthetic terminal program")
    package = str(Path(__file__).resolve().parent)
    hook = f"""
if Path.cwd().name.endswith("00"):
    import sys
    sys.dont_write_bytecode = True
    sys.path.insert(0, {package!r})
    from pty_load import inner_load
    inner_load(os.environ[{LOAD_ENV!r}])
"""
    return before + hook + separator + after


def signal_replay(directory, request):
    descriptor = os.open(directory / "begin", os.O_WRONLY | os.O_NONBLOCK)
    try:
        write_all(lambda data: os.write(descriptor, data), json.dumps(request).encode())
    finally:
        os.close(descriptor)


class TerminalDrain:
    def __init__(self, marker):
        self.marker = marker
        self.marker_at = None
        self.failure = None
        self._paint = deque()
        self._paint_bytes = 0
        self.ready = threading.Event()
        self.finished = threading.Event()
        self.stop = threading.Event()

    @property
    def paint(self):
        return b"".join(self._paint)

    def keep_tail(self, data):
        self._paint.append(data)
        self._paint_bytes += len(data)
        while self._paint_bytes > TTY_TAIL_BYTES:
            excess = self._paint_bytes - TTY_TAIL_BYTES
            first = self._paint.popleft()
            if len(first) > excess:
                self._paint.appendleft(first[excess:])
                self._paint_bytes -= excess
            else:
                self._paint_bytes -= len(first)

    def drain(self, fd):
        self.ready.set()
        pending = b""
        synchronizing = False
        matching = False
        try:
            while not self.stop.is_set():
                readable, _, _ = select([fd], [], [], 0.05)
                if not readable:
                    continue
                data = os.read(fd, 65536)
                if not data:
                    raise OSError("outer PTY closed before ending the trial")
                if self.marker_at is None:
                    combined = pending + data
                    # The reference TUI may move the cursor between even
                    # adjacent glyphs. The completed rows are verified later
                    # by the physical-terminal parser before assessing a trial.
                    start, end = combined.rfind(SYNC_START), combined.rfind(SYNC_END)
                    if start != end:
                        synchronizing = start > end
                    matching |= self.marker in CSI.sub(b"", combined)
                    self.keep_tail(data)
                    if matching and not synchronizing:
                        self.marker_at = time.monotonic_ns()
                        self.finished.set()
                    pending = combined[-MATCH_WINDOW_BYTES:]
        except OSError as error:
            self.failure = str(error)
            self.finished.set()


@contextmanager
def watch_output(fd, marker=END):
    drain = TerminalDrain(marker)
    worker = threading.Thread(target=drain.drain, args=(fd,), daemon=True)
    worker.start()
    try:
        if not drain.ready.wait(1):
            raise TimeoutError("outer PTY reader did not start")
        yield drain
    finally:
        drain.stop.set()
        worker.join(1)
        if worker.is_alive():
            raise TimeoutError("outer PTY reader did not stop")
