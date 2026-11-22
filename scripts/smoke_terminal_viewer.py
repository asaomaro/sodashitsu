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
    elif command == b'P':
        emit(b'\x1b[7;1HPANE_STILL_RUNNING')
    else:
        emit(b'\x1b[8;1HUNEXPECTED_INPUT_' + command.hex().encode())
"""

OUTER = r"""IFS= read -r ready
printf '\033[2J\033[HOUTER_BASELINE\033[3;5H\033[?25l'
if [ -n "$5" ]; then
    "$1" tui --url "$2" --pane "$3" <"$5" >"$5" &
    viewer=$!
else
    exec 3<&0
    "$1" tui --url "$2" --pane "$3" <&3 &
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

    def __init__(self, origin):
        self.origin = urllib.parse.urlsplit(origin)
        self.commands = []
        super().__init__(("127.0.0.1", 0), ManagementHandler)

    @property
    def url(self):
        return f"http://127.0.0.1:{self.server_address[1]}"


class ManagementHandler(socketserver.BaseRequestHandler):
    def handle(self):
        local = self.request
        origin = self.server.origin
        try:
            with socket.create_connection((origin.hostname, origin.port), timeout=4) as upstream:
                request = bytearray()
                while b"\r\n\r\n" not in request:
                    chunk = local.recv(4096)
                    if not chunk:
                        return
                    request.extend(chunk)
                    assert len(request) < 16384
                head, body = request.split(b"\r\n\r\n", 1)
                start, *headers = head.split(b"\r\n")
                websocket = start.startswith(b"GET /api/v1/ws ")
                rewritten = []
                for line in headers:
                    name = line.split(b":", 1)[0].lower()
                    if name == b"host":
                        line = b"Host: " + origin.netloc.encode()
                    elif name == b"origin":
                        line = b"Origin: " + origin.geturl().encode()
                    rewritten.append(line)
                upstream.sendall(b"\r\n".join([start, *rewritten, b"", bytes(body)]))
                pending = bytearray(body)
                while True:
                    ready, _, _ = select.select([local, upstream], [], [], 8)
                    if not ready:
                        return
                    for source in ready:
                        chunk = source.recv(65536)
                        if not chunk:
                            return
                        if websocket and source is local:
                            pending.extend(chunk)
                            self.server.commands.extend(buffered_text_frames(pending))
                        peer = upstream if source is local else local
                        peer.sendall(chunk)
        except (OSError, TimeoutError):
            return


@contextmanager
def management_tap(origin):
    with ManagementTap(origin) as tap:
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

    def until(self, marker, after=0):
        deadline = time.monotonic() + 8
        while (found := self.data.find(marker, after)) < 0:
            left = deadline - time.monotonic()
            assert left > 0, f"outer PTY did not display {marker!r}"
            ready, _, _ = select.select([self.fd], [], [], left)
            assert ready, f"outer PTY did not display {marker!r}"
            try:
                chunk = os.read(self.fd, 65536)
            except OSError as error:
                if error.errno != errno.EIO:
                    raise
                chunk = b""
            assert chunk, f"outer PTY closed before {marker!r}"
            self.data.extend(chunk)
            assert len(self.data) < 2 * 1024 * 1024
        return found + len(marker)


@contextmanager
def outer(soda, url, pane, cookie, pid_path, alternate_tty=""):
    pid, fd = pty.fork()
    if pid == 0:
        try:
            resize(0, COLUMNS, ROWS)
            environment = {
                "PATH": "/usr/bin:/bin", "TERM": "xterm-256color", "LANG": "C.UTF-8",
                "SODA_SESSION": query_session(cookie),
            }
            os.execve("/bin/sh", ["/bin/sh", "-c", OUTER, "viewer", soda, url, pane, str(pid_path), alternate_tty], environment)
        finally:
            os._exit(127)
    try:
        trace = Outer(fd)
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


def screen(trace):
    return json.loads(subprocess.check_output(
        [shutil.which("node"), str(ROOT / "web/scripts/observe-tui.mjs"), str(COLUMNS), str(ROWS)],
        input=bytes(trace), timeout=6,
    ))


def wait_for_panel(socket, text):
    deadline = time.monotonic() + 7
    while text not in socket.text():
        assert time.monotonic() < deadline, f"inner PTY did not display {text}"
        socket.event()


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

        for mode in ("quit", "early-quit", "signal", "disconnect"):
            status, _, current = fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=operator)
            assert status == 200 and current["run_id"] == run
            cookie = login(url, token)
            pid_path = root / (mode + ".pid")
            with outer(soda, tap.url, pane, cookie, pid_path) as (terminal, before_attrs):
                baseline = terminal.until(QUERY)
                if mode == "early-quit":
                    os.write(terminal.fd, b"\x1b[?25;\x02q")
                    end = terminal.until(b"VIEWER_STATUS_0", baseline)
                    assert OPEN not in terminal.data[:end]
                    assert termios.tcgetattr(terminal.fd) == before_attrs
                    os.write(terminal.fd, b"shell\n")
                    terminal.until(b"RESTORED_READ_shell", end)
                    continue
                os.write(terminal.fd, b"\x1b[?25;2$y")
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
                    os.write(terminal.fd, b"\x02q")
                elif mode == "signal":
                    fixture.until(lambda: pid_path.exists() and pid_path.stat().st_size > 0)
                    os.kill(int(pid_path.read_text()), signal.SIGTERM)
                else:
                    status, _, _ = fixture.http(url, "POST", "/api/v1/logout", cookie=cookie)
                    assert status == 200

                end = terminal.until(RESTORE, baseline)
                terminal.until(b"VIEWER_STATUS_1" if mode == "disconnect" else b"VIEWER_STATUS_0", end)
                assert termios.tcgetattr(terminal.fd) == before_attrs
                assert query_session(cookie).encode() not in terminal.data
                expected_screen = screen(terminal.data[:baseline])
                actual_screen = screen(terminal.data[:end])
                assert expected_screen == actual_screen
                os.write(terminal.fd, b"shell\n")
                terminal.until(b"RESTORED_READ_shell", end)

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
        assert methods.count("pane_subscribe") == 4 and methods.count("pane_ack") >= 4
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
