"""Exercise the Linux viewer through real inner and outer PTYs."""
from contextlib import ExitStack, contextmanager
import errno
import fcntl
import json
import os
from pathlib import Path
import pty
import select
import shutil
import signal
import socket
import socketserver
import struct
import subprocess
import sys
import tempfile
import termios
import time
import threading
import urllib.parse

from native_ws import WebSocket, buffered_text_frames
import smoke_machine_ssh as fixture

ROOT = Path(__file__).resolve().parents[1]
QUERY = b"\x1b[?25$p"
QUERY_ALTERNATE = b"\x1b[?1049$p"
OPEN = b"\x1b[?1049h"
RESTORE = b"\x1b[?1049l\x1b[?25l"
COLUMNS = 48
ROWS = 12

INNER = r"""#!/usr/bin/python3
import os
import select
import tty

tty.setraw(0)
def emit(data):
    os.write(1, data)
emit(b'\x1b[2J\x1b[H\x1b[38;2;12;34;56mTUI_WIDE_' + '界'.encode() + b'\x1b[0m')
while True:
    command = os.read(0, 1)
    if not command:
        break
    if command == b'A':
        emit(b'\x1b[?1049h\x1b[HINNER_ALT\x1b[3;4H')
    elif command == b'N':
        emit(b'\x1b[?1049l\x1b[2;1HNORMAL_RESUMED')
    elif command == b'G':
        size = os.get_terminal_size(0)
        emit(f'\x1b[4;1HPTY_SIZE_{size.columns}x{size.lines}'.encode())
    elif command == b'R':
        emit(b'\x1b[5;6H\x1b[6n')
        end = b''
        while not end.endswith(b'R'):
            ready, _, _ = select.select([0], [], [], 2)
            assert ready
            end += os.read(0, 1)
        assert end == b'\x1b[5;6R', repr(end)
        ready, _, _ = select.select([0], [], [], 0.15)
        assert not ready
        emit(b'\x1b[6;1HDSR_ONCE')
    elif command == b'H':
        emit(b'\x1b[9;1HSTAGED_OUTPUT')
    elif command == b'L':
        emit(b'\x1b[10;1HLATE_MUST_NOT_DRAW')
    elif command == b'X':
        emit(b'\x1b[11;1HCUT_MUST_NOT_DRAW')
    elif command == b'P':
        emit(b'\x1b[7;1HPANE_STILL_RUNNING')
    else:
        emit(b'\x1b[8;1HUNEXPECTED_INPUT_' + command.hex().encode())
"""

OUTER = r"""IFS= read -r ready
if [ -n "$6" ]; then
    printf '\033[?1049h'
fi
if [ -n "$9" ]; then
    printf '\033[?2004h'
fi
printf '\033[2J\033[HOUTER_BASELINE\033[3;5H\033[?25l'
if [ -n "$5" ]; then
    "$1" tui ${8:+"$8"} "${11}" "$2" "${10}" "$3" <"$5" >"$5" &
    viewer=$!
else
    exec 3<&0
    if [ -n "$7" ]; then
        "$1" tui ${8:+"$8"} "${11}" "$2" "${10}" "$3" <&3 2>"$7" &
    else
        "$1" tui ${8:+"$8"} "${11}" "$2" "${10}" "$3" <&3 &
    fi
    viewer=$!
    exec 3<&-
fi
printf '%s\n' "$viewer" > "$4"
wait "$viewer"
code=$?
printf '\r\nVIEWER_STATUS_%d\r\n' "$code"
IFS= read -r response
printf '\r\nRESTORED_READ_%s\r\n' "$response"
"""


class ManagementTap(socketserver.ThreadingTCPServer):
    daemon_threads = True

    def __init__(self, origin, address=("127.0.0.1", 0), handler=None):
        self.origin = urllib.parse.urlsplit(origin)
        self.commands = []
        self.physical_commands = []
        self.gate = None
        self.http_gate = None
        self.confirm_gate = None
        self.idle_timeout = 8
        super().__init__(address, handler or ManagementHandler)

    @property
    def url(self):
        return f"http://127.0.0.1:{self.server_address[1]}"


    def hold_commit(self, marker, cut=False, suppress_following=False):
        assert self.gate is None
        self.gate = CommitGate(marker, cut, suppress_following, len(self.commands))
        return self.gate

    def hold_input_reply(self, cut=False):
        assert self.gate is None
        self.gate = InputReplyGate(self.commands, cut)
        return self.gate

    def hold_tab_zoom(self, tab, pane):
        assert self.gate is None
        self.gate = TabZoomGate(tab, pane)
        return self.gate

    def hold_status(self, pane):
        return self.hold_http_response(f"GET /api/v1/panes/{pane}/status ")

    def hold_http_response(self, request):
        assert self.http_gate is None
        self.http_gate = ResponseGate(request.encode())
        return self.http_gate

    def hold_confirmation(self, pane):
        assert self.confirm_gate is None
        self.confirm_gate = ConfirmationGate(pane)
        return self.confirm_gate

    def acked(self, gate):
        return any(command.get("method") == "pane_ack" and
                   (command["params"]["pane_id"], command["params"]["run_id"],
                    command["params"]["sequence"]) == gate.projection
                   for command in self.commands[gate.first_request:])


class FrameGate:
    block_following = True
    connection = None

    def __init__(self, cut, suppress_following):
        self.cut = cut
        self.suppress_following = suppress_following
        self.held = threading.Event()
        self.release = threading.Event()
        self.sent = threading.Event()


class CommitGate(FrameGate):
    def __init__(self, marker, cut, suppress_following, first_request):
        super().__init__(cut, suppress_following)
        self.marker = marker
        self.first_request = first_request
        self.projection = None

    def takes(self, packet):
        if packet.get("event") == "terminal_rows":
            if any(self.marker in row["text"] for row in packet["rows"]):
                self.projection = packet["pane_id"], packet["run_id"], packet["sequence"]
        return packet.get("event") == "terminal_commit" and (
            packet["pane_id"], packet["run_id"], packet["sequence"]) == self.projection


class InputReplyGate(FrameGate):
    block_following = False

    def __init__(self, requests, cut):
        super().__init__(cut, False)
        self.requests = requests
        self.first = len(requests)

    def takes(self, packet):
        return any(request.get("method") == "pane_input" and request["id"] == packet.get("id")
                   for request in self.requests[self.first:])


class TabZoomGate(FrameGate):
    def __init__(self, tab, pane):
        super().__init__(False, False)
        self.tab = tab
        self.pane = pane

    def takes(self, packet):
        return packet.get("event") == "state_changed" and any(
            tab["id"] == self.tab and tab.get("zoomed_pane_id") == self.pane
            for workspace in packet["state"]["snapshot"]["workspaces"] for tab in workspace["tabs"]
        )


class ResponseGate:
    def __init__(self, request):
        self.request = request
        self.held = threading.Event()
        self.release = threading.Event()
        self.sent = threading.Event()
        self.response = None


class ConfirmationGate:
    def __init__(self, pane):
        self.pane = pane
        self.id = None
        self.held = threading.Event()
        self.release = threading.Event()
        self.replied = threading.Event()

    def takes(self, packet):
        if packet.get("method") == "pane_confirm" and packet["params"]["pane_id"] == self.pane:
            self.id = packet["id"]
            return True
        return False


class ManagementHandler(socketserver.BaseRequestHandler):
    http_keep_alive = True

    def local_response(self, start):
        return None

    def request_seen(self, start, headers):
        pass

    def response_seen(self, packet):
        pass

    @contextmanager
    def open_upstream(self, local):
        origin = self.server.origin
        with socket.create_connection((origin.hostname, origin.port), timeout=4) as upstream:
            yield upstream

    def handle(self):
        local = self.request
        origin = self.server.origin
        local.settimeout(4)
        try:
            with self.open_upstream(local) as upstream:
                if upstream is None:
                    return
                request = bytearray()
                while b"\r\n\r\n" not in request:
                    chunk = local.recv(4096)
                    if not chunk:
                        return
                    request.extend(chunk)
                    assert len(request) < 16384
                head, body = request.split(b"\r\n\r\n", 1)
                start, *headers = head.split(b"\r\n")
                self.request_seen(start, headers)
                response = self.local_response(start)
                if response is not None:
                    local.sendall(response)
                    return
                websocket = start.startswith(b"GET /api/v1/ws ")
                status_gate = self.server.http_gate
                if status_gate and start.startswith(status_gate.request):
                    self.server.http_gate = None
                else:
                    status_gate = None
                rewritten = []
                for line in headers:
                    name = line.split(b":", 1)[0].lower()
                    if name == b"host":
                        line = b"Host: " + origin.netloc.encode()
                    elif name == b"origin":
                        line = b"Origin: " + origin.geturl().encode()
                    rewritten.append(line)
                if not websocket and not self.http_keep_alive:
                    rewritten = [line for line in rewritten if not line.lower().startswith(b"connection:")]
                    rewritten.append(b"Connection: close")
                upstream.sendall(b"\r\n".join([start, *rewritten, b"", bytes(body)]))
                self.relay(local, upstream, websocket, bytearray(body), status_gate)
        except OSError:
            return

    def relay(self, local, upstream, websocket, requests, status_gate):
        frames = bytearray()
        header_sent = False
        held = None
        self.confirmation = None
        skip_upstream = False
        while True:
            if held and held[0].release.is_set():
                gate, raw = held
                if gate.cut:
                    return
                local.sendall(raw)
                gate.sent.set()
                skip_upstream = gate.suppress_following
                held = None if skip_upstream else self.forward(local, frames)
            readers = [local] if skip_upstream or held and held[0].block_following else [local, upstream]
            ready, _, _ = select.select(readers, [], [], 0.025 if held else self.server.idle_timeout)
            if not ready and not held:
                return
            for source in ready:
                chunk = source.recv(65536)
                if not chunk:
                    return
                if source is local:
                    if websocket:
                        requests.extend(chunk)
                        commands = list(buffered_text_frames(requests))
                        self.server.commands.extend(commands)
                        self.server.physical_commands.extend((self.client_address, packet) for packet in commands)
                        gate = self.server.confirm_gate
                        if gate and any(gate.takes(command) for command in commands):
                            self.server.confirm_gate = None
                            self.confirmation = gate
                            gate.held.set()
                            if not gate.release.wait(8):
                                return
                    upstream.sendall(chunk)
                elif not websocket:
                    if status_gate:
                        status_gate.response = chunk
                        status_gate.held.set()
                        if not status_gate.release.wait(8):
                            return
                    local.sendall(chunk)
                    if status_gate:
                        status_gate.sent.set()
                        status_gate = None
                else:
                    frames.extend(chunk)
                    if not header_sent:
                        boundary = frames.find(b"\r\n\r\n")
                        if boundary < 0:
                            assert len(frames) < 16384
                            continue
                        end = boundary + 4
                        local.sendall(frames[:end])
                        del frames[:end]
                        header_sent = True
                    next_held = self.forward(local, frames)
                    if next_held:
                        assert held is None
                        held = next_held

    def forward(self, local, frames):
        before = bytes(frames)
        offset = 0
        for packet in buffered_text_frames(frames):
            end = len(before) - len(frames)
            self.response_seen(packet)
            gate = self.server.gate
            if gate and gate.connection in (None, self.client_address) and gate.takes(packet):
                self.server.gate = None
                gate.held.set()
                return gate, before[offset:end]
            local.sendall(before[offset:end])
            if self.confirmation and packet.get("id") == self.confirmation.id and "result" in packet:
                self.confirmation.replied.set()
            offset = end
        end = len(before) - len(frames)
        if end > offset:
            local.sendall(before[offset:end])
        return None


@contextmanager
def management_tap(origin, tap_factory=ManagementTap):
    with tap_factory(origin) as tap:
        serving = threading.Thread(target=tap.serve_forever, daemon=True)
        serving.start()
        try:
            yield tap
        finally:
            tap.shutdown()
            serving.join()

def login(url, token):
    status, headers, _ = fixture.http(url, "POST", "/api/v1/login", {"token": token})
    assert status == 200
    return headers["set-cookie"].split(";", 1)[0]


def query_session(cookie):
    return cookie.split("=", 1)[1]


def resize(fd, columns, rows):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, columns, 0, 0))


class Outer:
    def __init__(self, fd):
        self.fd = fd
        self.data = bytearray()

    def until(self, marker, after=0, forbidden=None, *, timeout=8):
        deadline = time.monotonic() + timeout
        while True:
            assert forbidden is None or self.data.find(forbidden, after) < 0, f"outer PTY rendered {forbidden!r} before restoration"
            if (found := self.data.find(marker, after)) >= 0:
                return found + len(marker)
            left = deadline - time.monotonic()
            assert left > 0, f"outer PTY did not display {marker!r}"
            self.receive(left, marker)

    def receive(self, timeout, marker):
        ready, _, _ = select.select([self.fd], [], [], timeout)
        assert ready, f"outer PTY did not display {marker!r}"
        try:
            chunk = os.read(self.fd, 65536)
        except OSError as error:
            if error.errno != errno.EIO:
                raise
            chunk = b""
        assert chunk, f"outer PTY closed before {marker!r}"
        self.record(chunk)

    def record(self, chunk):
        self.data.extend(chunk)
        assert len(self.data) < 2 * 1024 * 1024


@contextmanager
def outer(soda, url, pane, cookie, pid_path, alternate_tty="", initial_alternate=False, stderr_log="", interactive=False, initial_paste=False, extra_env=None, *, selector="--pane", dimensions=(COLUMNS, ROWS), source="--url", trace_factory=Outer):
    pid, fd = pty.fork()
    if pid == 0:
        try:
            resize(0, *dimensions)
            environment = {
                "PATH": "/usr/bin:/bin", "TERM": "xterm-256color", "LANG": "C.UTF-8",
            }
            if cookie is not None:
                environment["SODA_SESSION"] = query_session(cookie)
            if extra_env:
                environment.update(extra_env)
            os.execve("/bin/sh", ["/bin/sh", "-c", OUTER, "viewer", soda, url, pane,
                                 str(pid_path), alternate_tty, "1" if initial_alternate else "",
                                 str(stderr_log), "--input" if interactive else "", "1" if initial_paste else "",
                                 selector, source], environment)
        finally:
            os._exit(127)
    try:
        trace = trace_factory(fd)
        cached = termios.tcgetattr(fd)
        os.write(fd, b"\n")
        yield trace, cached
    finally:
        os.close(fd)
        try:
            os.killpg(pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        os.waitpid(pid, 0)


def screen(trace, dimensions=(COLUMNS, ROWS)):
    return json.loads(subprocess.check_output(
        [shutil.which("node"), str(ROOT / "web/scripts/observe-tui.mjs"), *(str(value) for value in dimensions)],
        input=bytes(trace), timeout=6,
    ))


def wait_for_panel(socket, text):
    deadline = time.monotonic() + 7
    while text not in socket.text():
        assert time.monotonic() < deadline, f"inner PTY did not display {text}"
        socket.event()



@contextmanager
def suspended_output(pid_path):
    fixture.until(lambda: pid_path.exists() and pid_path.stat().st_size > 0)
    pid = int(pid_path.read_text())
    fd = os.open(os.readlink(f"/proc/{pid}/fd/1"), os.O_RDWR | os.O_NOCTTY)
    try:
        termios.tcflow(fd, termios.TCOOFF)
        try:
            yield fd
        finally:
            termios.tcflow(fd, termios.TCOON)
    finally:
        os.close(fd)

def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-native-tui-") as directory, ExitStack() as stack:
        root = Path(directory)
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        environment = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "HOME": str(root)}
        _server, url, token = stack.enter_context(fixture.server(root / "state", environment, root))
        operator = login(url, token)
        status, _, created = fixture.http(url, "POST", "/api/v1/workspaces",
            {"cwd": str(root), "shell": str(program)}, operator)
        assert status == 201
        pane = created["pane_id"]
        status, _, current = fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=operator)
        assert status == 200
        run = current["run_id"]
        tap = stack.enter_context(management_tap(url))
        supervisor = WebSocket(url, query_session(operator))
        stack.callback(supervisor.socket.close)
        supervisor.subscribe(pane, run)
        wait_for_panel(supervisor, "TUI_WIDE_界")
        size = f'{supervisor.view["cols"]}x{supervisor.view["rows"]}'

        alternate_log = root / "used-alternate.stderr"
        for alternate_status, stderr_log, diagnostic in (
            (1, "", ""),
            (1, alternate_log, "outer terminal alternate screen is already in use"),
            (3, "", ""),
            (4, alternate_log, "outer terminal alternate screen cannot be enabled"),
        ):
            first_request = len(tap.commands)
            cookie = login(url, token)
            with outer(soda, tap.url, pane, cookie, root / "used-alternate.pid",
                       initial_alternate=alternate_status in (1, 3), stderr_log=stderr_log) as (terminal, before_attrs):
                baseline = terminal.until(QUERY)
                os.write(terminal.fd, f"\x1b[?1049;{alternate_status}$y\x1b[?25;2$y".encode())
                end = terminal.until(b"VIEWER_STATUS_2", baseline, forbidden=b"TUI_WIDE_")
                assert QUERY_ALTERNATE in terminal.data
                assert terminal.data.count(OPEN) == int(alternate_status in (1, 3))
                assert b"\x1b[?1049l" not in terminal.data[:end]
                status = terminal.data.index(b"VIEWER_STATUS_2", baseline)
                assert screen(terminal.data[:baseline]) == screen(terminal.data[:status].rstrip(b"\r\n"))
                if stderr_log:
                    assert stderr_log.read_text().strip() == diagnostic
                assert termios.tcgetattr(terminal.fd) == before_attrs
                os.write(terminal.fd, b"shell\n")
                terminal.until(b"RESTORED_READ_shell", end)
            commands = tap.commands[first_request:]
            assert not commands, f"rejected alternate status {alternate_status}: unexpected methods {[c.get('method') for c in commands]}"

        for mode in ("quit", "early-quit", "signal", "logout", "fragment-cut", "late-commit", "fixed-cursor"):
            status, _, current = fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=operator)
            assert status == 200 and current["run_id"] == run
            cookie = login(url, token)
            pid_path = root / (mode + ".pid")
            first_request = len(tap.commands)
            with outer(soda, tap.url, pane, cookie, pid_path) as (terminal, before_attrs):
                baseline = terminal.until(QUERY)
                if mode == "early-quit":
                    os.write(terminal.fd, b"\x1b[?25;\x02q")
                    end = terminal.until(b"VIEWER_STATUS_0", baseline)
                    assert OPEN not in terminal.data[:end]
                    assert termios.tcgetattr(terminal.fd) == before_attrs
                    os.write(terminal.fd, b"shell\n")
                    terminal.until(b"RESTORED_READ_shell", end)
                    commands = tap.commands[first_request:]
                    assert not commands, f"{mode}: unexpected methods {[c.get('method') for c in commands]}"
                    continue
                # The signal case also covers emulators without a screen-mode report.
                if mode != "signal":
                    terminal.until(QUERY_ALTERNATE, baseline)
                    os.write(terminal.fd, b"\x1b[?1049;2$y")
                os.write(terminal.fd, b"\x1b[?25;4$y" if mode == "fixed-cursor" else b"\x1b[?25;2$y")
                terminal.until(OPEN, baseline)
                expected = "TUI_WIDE_界" if mode == "quit" else "NORMAL_RESUMED"
                terminal.until(expected.encode(), baseline)
                if mode == "quit":
                    outer_screen = screen(terminal.data)
                    assert outer_screen["active"] == "alternate"
                    assert f"{pane[:8]}" in outer_screen["lines"][0]
                    assert "TUI_WIDE_界" in outer_screen["lines"][1]
                    assert outer_screen["colors"][1][0] == 0x0c2238
                    assert termios.tcgetattr(terminal.fd) != before_attrs
                    os.write(terminal.fd, b"KEYS_ARE_LOCAL")
                    resize(terminal.fd, COLUMNS - 2, ROWS - 1)
                    supervisor.input(pane, run, b"G")
                    terminal.until(f"PTY_SIZE_{size}".encode(), baseline)
                    wait_for_panel(supervisor, f"PTY_SIZE_{size}")
                    assert "UNEXPECTED_INPUT" not in supervisor.text()
                    resize(terminal.fd, COLUMNS, ROWS)

                    supervisor.input(pane, run, b"A")
                    alternate = terminal.until(b"INNER_ALT", baseline)
                    rendered_cursor = terminal.until(b"\x1b[4;4H\x1b[?25h", alternate)
                    outer_screen = screen(terminal.data[:rendered_cursor])
                    assert outer_screen["lines"][1].rstrip() == "INNER_ALT", outer_screen["lines"]
                    assert outer_screen["cursor"] == [3, 3] and not outer_screen["cursorHidden"]
                    supervisor.input(pane, run, b"N")
                    normal = terminal.until(b"NORMAL_RESUMED", alternate)
                    supervisor.input(pane, run, b"R")
                    terminal.until(b"DSR_ONCE", normal)
                    gate = tap.hold_commit("STAGED_OUTPUT")
                    supervisor.input(pane, run, b"H")
                    assert gate.held.wait(3)
                    before = len(terminal.data)
                    resize(terminal.fd, COLUMNS - 1, ROWS)
                    previous = terminal.until(b"DSR_ONCE", before)
                    terminal.until(b"\x1b[?25h", previous)
                    assert b"STAGED_OUTPUT" not in terminal.data and not tap.acked(gate)
                    with suspended_output(pid_path):
                        gate.release.set()
                        assert gate.sent.wait(3)
                        # The old snapshot remains observable and writes are blocked in the kernel.
                        assert not select.select([terminal.fd], [], [], 0.15)[0]
                        assert not tap.acked(gate)
                    terminal.until(b"STAGED_OUTPUT", before)
                    fixture.until(lambda: tap.acked(gate))
                    resize(terminal.fd, COLUMNS, ROWS)
                    os.write(terminal.fd, b"\x02q")
                elif mode == "signal":
                    fixture.until(lambda: pid_path.exists() and pid_path.stat().st_size > 0)
                    os.kill(int(pid_path.read_text()), signal.SIGTERM)
                elif mode == "logout":
                    fixture.until(lambda: any(command.get("method") == "pane_ack"
                                              for command in tap.commands[first_request:]))
                    status, _, _ = fixture.http(url, "POST", "/api/v1/logout", cookie=cookie)
                    assert status == 200
                elif mode == "fragment-cut":
                    gate = tap.hold_commit("CUT_MUST_NOT_DRAW", cut=True)
                    supervisor.input(pane, run, b"X")
                    assert gate.held.wait(3) and not tap.acked(gate)
                    gate.release.set()
                elif mode == "fixed-cursor":
                    terminal.until(b"\x1b[0;7;", baseline)
                    os.write(terminal.fd, b"\x02q")
                else:
                    gate = tap.hold_commit("LATE_MUST_NOT_DRAW", suppress_following=True)
                    supervisor.input(pane, run, b"L")
                    assert gate.held.wait(3)
                    # Begin a resize redraw while the transaction is current, then
                    # make its queued commit arrive beyond the five-second deadline.
                    staged_at = time.monotonic()
                    wait_for_panel(supervisor, gate.marker)
                    time.sleep(max(0, staged_at + 3.6 - time.monotonic()))
                    with suspended_output(pid_path):
                        resize(terminal.fd, COLUMNS - 1, ROWS)
                        time.sleep(max(0, staged_at + 5.15 - time.monotonic()))
                        gate.release.set()
                        assert gate.sent.wait(0.4) and not tap.acked(gate)

                forbidden = gate.marker.encode() if mode in ("fragment-cut", "late-commit") else None
                restoration = b"\x1b[?1049l" if mode == "fixed-cursor" else RESTORE
                end = terminal.until(restoration, baseline, forbidden=forbidden)
                if mode == "fixed-cursor":
                    assert b"\x1b[?25h" not in terminal.data[baseline:end]
                    assert b"\x1b[?25l" not in terminal.data[baseline:end]
                status = 3 if mode == "logout" else 1 if mode in ("fragment-cut", "late-commit") else 0
                terminal.until(f"VIEWER_STATUS_{status}".encode(), end)
                if mode == "logout":
                    assert b"authentication rejected" in terminal.data[end:]
                if mode in ("fragment-cut", "late-commit"):
                    assert gate.marker.encode() not in terminal.data and not tap.acked(gate)
                assert termios.tcgetattr(terminal.fd) == before_attrs
                assert query_session(cookie).encode() not in terminal.data
                expected_screen = screen(terminal.data[:baseline])
                actual_screen = screen(terminal.data[:end])
                assert expected_screen == actual_screen
                os.write(terminal.fd, b"shell\n")
                terminal.until(b"RESTORED_READ_shell", end)
            mode_methods = [command["method"] for command in tap.commands[first_request:]]
            assert mode_methods.count("pane_subscribe") == 1, f"{mode}: methods {mode_methods}"

        other_master, other_slave = pty.openpty()
        try:
            cookie = login(url, token)
            with outer(soda, tap.url, pane, cookie, root / "wrong-tty.pid", os.ttyname(other_slave)) as (terminal, before_attrs):
                end = terminal.until(b"VIEWER_STATUS_2")
                assert OPEN not in terminal.data[:end] and QUERY not in terminal.data[:end]
                assert termios.tcgetattr(terminal.fd) == before_attrs
                assert not select.select([other_master], [], [], 0)[0]
                os.write(terminal.fd, b"shell\n")
                terminal.until(b"RESTORED_READ_shell", end)
        finally:
            os.close(other_master)
            os.close(other_slave)

        methods = [command["method"] for command in tap.commands]
        assert set(methods) == {"state_read", "pane_subscribe", "pane_ack"}
        assert methods.count("pane_subscribe") == 6, f"unexpected subscribe count: {methods}"
        assert methods.count("pane_ack") >= 4, f"insufficient ACKs: {methods}"
        for command in tap.commands:
            if command["method"] == "pane_ack":
                assert command["params"]["pane_id"] == pane and command["params"]["run_id"] == run

        supervisor.input(pane, run, b"P")
        wait_for_panel(supervisor, "PANE_STILL_RUNNING")
        cookie = login(url, token)
        nonterminal = subprocess.run([soda, "tui", "--pane", pane, "--url", url],
            stdin=subprocess.DEVNULL, capture_output=True, env={"SODA_SESSION": query_session(cookie)}, timeout=5)
        assert nonterminal.returncode == 2
        assert OPEN not in nonterminal.stdout and query_session(cookie).encode() not in nonterminal.stderr
        print("ok Linux terminal viewer: inner/outer PTY, cells, cursor, no forwarding, restore on quit, signal and logout")


if __name__ == "__main__":
    main(str(Path(sys.argv[1]).resolve(strict=True)))
