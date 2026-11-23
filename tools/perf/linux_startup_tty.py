"""Observe a first usable tab at the real, read-complete outer TTY boundary."""
from bisect import bisect_left
import base64
from contextlib import contextmanager
from dataclasses import dataclass
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import select
import shutil
import subprocess
import time

from pty_input_latency import TYPING_KEY
from smoke_terminal_viewer import Outer, screen

GENERATION = re.compile(r"[A-Z0-9]{2}")
KEY_DEADLINE_SECONDS = 4
OBSERVER = Path(__file__).resolve().parents[2] / "web/scripts/observe-startup-tui.mjs"
MARKER_ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"
# Change every cell so a delta-only viewer emits the complete response marker.
RESPONSE_ALPHABET = MARKER_ALPHABET[13:] + MARKER_ALPHABET[:13]
RESPONSE_CELLS = str.maketrans(MARKER_ALPHABET, RESPONSE_ALPHABET)


def generation(value):
    if not isinstance(value, str) or not GENERATION.fullmatch(value):
        raise ValueError("invalid test generation")
    return value


def receipt_name(stamp):
    return f"received-{generation(stamp)}"


def size_name(stamp):
    return f"sizes-{generation(stamp)}"


def marker(project, stamp, *, response=False):
    if not re.fullmatch(r"p[0-9]{4}", project.name):
        raise ValueError("project needs a fixed pane name")
    label = project.name.upper() + generation(stamp) + "T"
    return (label.translate(RESPONSE_CELLS) if response else label).encode()


def startup_program(inner):
    replacements = [
        (
            "import tty\n",
            "import tty\n\n"
            'generation = Path(__file__).with_name("startup-generation").read_text().strip()\n'
            'marker = Path.cwd().name.upper() + generation + "T"\n'
            f"response_marker = marker.translate(str.maketrans({MARKER_ALPHABET!r}, {RESPONSE_ALPHABET!r}))\n",
        ),
        ('open("sizes", "a")', 'open("sizes-" + generation, "a")'),
        (
            '("\\x1b[2J\\x1b[H" + Path.cwd().name.upper()).encode()',
            '("\\x1b[2J\\x1b[3J\\x1b[H" + marker).encode()',
        ),
        (
            'os.open("received", os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o600)',
            'os.open("received-" + generation, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)',
        ),
        (
            '    os.write(fd, data)\n',
            '    os.write(fd, data)\n'
            f'    if Path.cwd().name.endswith("00") and data == {TYPING_KEY!r}:\n'
            '        os.write(1, ("\\x1b[H\\x1b[2K" + response_marker).encode())\n',
        ),
    ]
    for old, new in replacements:
        if inner.count(old) != 1:
            raise ValueError("startup shell fixture no longer has a unique replacement point")
        inner = inner.replace(old, new, 1)
    return inner


class TimedOuter(Outer):
    def __init__(self, fd):
        super().__init__(fd)
        self.reads = []

    def record(self, chunk):
        instant = time.monotonic_ns()
        super().record(chunk)
        self.reads.append((len(self.data), instant))

    def capture(self, end):
        if not 0 < end <= len(self.data):
            raise ValueError("no physical read covers the marker")
        offset, instant = self.reads[bisect_left(self.reads, (end, 0))]
        return bytes(self.data[:offset]), instant


@contextmanager
def viewport_reader(dimensions, executable=None):
    binary = str(executable) if executable else shutil.which("node")
    if not binary:
        raise ValueError("Node is required for the independent TUI observer")
    with subprocess.Popen(
        [binary, str(OBSERVER), *map(str, dimensions)], stdin=subprocess.PIPE,
        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
    ) as process:
        view = ViewportReader(process)
        try:
            if view.line() != b"ready":
                raise ValueError("the startup TUI observer did not become ready")
            yield view
        finally:
            process.stdin.close()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=3)
                raise ValueError("the startup TUI observer did not exit")


class ViewportReader:
    def __init__(self, process):
        self.process = process
        self.offset = 0

    def line(self):
        if not select.select([self.process.stdout], [], [], 4)[0]:
            raise TimeoutError("the startup TUI observer did not respond")
        response = self.process.stdout.readline(1024)
        if not response.endswith(b"\n"):
            raise ValueError("invalid startup TUI observer line")
        return response[:-1]

    def observe(self, trace, labels):
        data = base64.b64encode(trace.data[self.offset:]).decode()
        self.offset = len(trace.data)
        message = json.dumps({"data": data, "labels": labels}, ensure_ascii=False).encode()
        self.process.stdin.write(message + b"\n")
        self.process.stdin.flush()
        view = json.loads(self.line())
        counts = view["matches"]
        if view["active"] not in ("normal", "alternate") or len(counts) != len(labels):
            raise ValueError("invalid viewport marker response")
        return view["active"], counts

    def wait(self, trace, labels, predicate, *, timeout=8):
        deadline = time.monotonic() + timeout
        while True:
            active, counts = self.observe(trace, labels)
            if active == "alternate" and predicate(counts):
                return counts
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("startup markers did not become visible")
            trace.receive(remaining, "startup viewport markers")


@dataclass(frozen=True)
class ObservedStartup:
    ready_ns: int
    key_ns: int
    reply_ns: int
    ready_screen: bytes
    reply_screen: bytes


def observe_input(trace, projects, stamp, *, after=0, reader=None, forbidden=()):
    initial_markers = [marker(project, stamp) for project in projects]
    first_reply = marker(projects[0], stamp, response=True)
    if reader is None:
        initial_end = max(trace.until(label, after=after) for label in initial_markers)
    else:
        labels = [label.decode() for label in initial_markers] + list(forbidden)
        reader.wait(trace, labels, lambda counts: all(count == 1 for count in counts[:len(initial_markers)])
                    and not any(counts[len(initial_markers):]))
        initial_end = len(trace.data)
    ready_screen, ready_ns = trace.capture(initial_end)
    if first_reply in trace.data:
        raise ValueError("generation response was visible before the input")
    start = len(trace.data)
    sent_ns = time.monotonic_ns()
    if os.write(trace.fd, TYPING_KEY) != len(TYPING_KEY):
        raise OSError("outer PTY did not accept the startup key")
    if reader is None:
        reply_end = trace.until(first_reply, after=start, timeout=KEY_DEADLINE_SECONDS)
    else:
        # Require at least one real read after sending the key even if the decoder is current.
        trace.receive(KEY_DEADLINE_SECONDS, first_reply)
        labels = [first_reply.decode(), *[label.decode() for label in initial_markers[1:]]]
        reader.wait(trace, labels, lambda counts: all(count == 1 for count in counts),
                    timeout=KEY_DEADLINE_SECONDS)
        reply_end = len(trace.data)
    reply_screen, reply_ns = trace.capture(reply_end)
    if not ready_ns <= sent_ns <= reply_ns:
        raise ValueError("startup markers and physical read clock are inconsistent")
    return ObservedStartup(ready_ns, sent_ns, reply_ns, ready_screen, reply_screen)


def marker_points(view, expected, *, decode=screen, dimensions):
    decoded = decode(view, dimensions)
    if decoded["active"] != "alternate":
        raise ValueError("startup markers were outside the live TUI")
    points = []
    for label in expected:
        label = label.decode()
        positions = [(row, found.start()) for row, text in enumerate(decoded["lines"])
                     for found in re.finditer(re.escape(label), text)]
        if len(positions) != 1:
            raise ValueError(f"outer screen did not show exactly one {label}")
        points.append(positions[0])
    if len(set(points)) != len(expected):
        raise ValueError("startup pane markers overlap")
    return points


def validate_screen(observed, projects, stamp, dimensions):
    initial = [marker(project, stamp) for project in projects]
    ready = marker_points(observed.ready_screen, initial, dimensions=dimensions)
    final = [marker(projects[0], stamp, response=True), *initial[1:]]
    reply = marker_points(observed.reply_screen, final, dimensions=dimensions)
    if ready != reply:
        raise ValueError("first-pane response or other pane moved during startup typing")
    return {
        "markers": [label.decode() for label in initial],
        "inputMarker": final[0].decode(),
        "cells": reply,
        "readyTranscriptSha256": sha256(observed.ready_screen).hexdigest(),
        "replyTranscriptSha256": sha256(observed.reply_screen).hexdigest(),
    }


def validate_receipts(projects, stamp, dimensions):
    expected_size = f"{dimensions[0]}x{dimensions[1]}"
    sizes = []
    for index, project in enumerate(projects):
        receipt = (project / receipt_name(stamp)).read_bytes()
        if receipt != (TYPING_KEY if index == 0 else b""):
            raise ValueError("startup key did not go to exactly the selected first PTY")
        entries = (project / size_name(stamp)).read_text().splitlines()
        if not entries or entries[-1] != expected_size:
            raise ValueError("startup PTY did not preserve the requested dimensions")
        sizes.append(entries)
    return sizes
