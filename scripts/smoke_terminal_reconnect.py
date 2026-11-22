"""Cut the ordinary TUI WebSocket while both real PTYs stay open."""
from contextlib import ExitStack, contextmanager
import fcntl
import os
from pathlib import Path
import select
import signal
import socket
import struct
import sys
import tempfile
import termios
import threading
import time

from native_ws import WebSocket
import smoke_machine_ssh as fixture
from smoke_terminal_cycle import INNER, painted, stop
from smoke_terminal_input import create_pane, payload, requests, restored, start_probe
from smoke_terminal_viewer import (
    ManagementHandler, ManagementTap, OPEN, QUERY, login, outer, query_session, screen, wait_for_panel,
)

WAITING = b"Reconnecting to the same pane"
VISIBLE = b"VISIBLE_A"
QUIT = b"\x02q"


class ReconnectHandler(ManagementHandler):
    def request_seen(self, start, _headers):
        if start.startswith(b"GET /api/v1/ws "):
            self.server.sockets.append(self.request)
        elif self.server.drop_status.is_set() and start.startswith(b"GET /api/v1/panes/") and b"/status " in start:
            self.server.cut_status_requests.append(start)
            self.request.shutdown(socket.SHUT_RDWR)


class ReconnectTap(ManagementTap):
    def __init__(self, origin):
        super().__init__(origin)
        self.RequestHandlerClass = ReconnectHandler
        self.sockets = []
        self.drop_status = threading.Event()
        self.cut_status_requests = []

    def disconnect_viewer(self):
        self.sockets[-1].shutdown(socket.SHUT_RDWR)


@contextmanager
def reconnect_tap(origin):
    with ReconnectTap(origin) as tap:
        serving = threading.Thread(target=tap.serve_forever, daemon=True)
        serving.start()
        try:
            yield tap
        finally:
            tap.shutdown()
            serving.join()


@contextmanager
def view(soda, tap, target, cookie, pid_path, interactive=False):
    start = len(tap.commands)
    with outer(soda, tap.url, target[0], cookie, pid_path, interactive=interactive) as (terminal, attrs):
        if interactive:
            baseline = start_probe(terminal)
        else:
            baseline = terminal.until(QUERY)
            os.write(terminal.fd, b"\x1b[?25;2$y\x1b[?1049;2$y")
        terminal.until(OPEN, baseline)
        painted(tap, terminal, baseline, start, *target, "A")
        yield terminal, attrs, baseline


def disconnect(tap, terminal):
    before = len(terminal.data)
    tap.disconnect_viewer()
    pending = terminal.until(WAITING, before)
    current = screen(terminal.data[:pending])
    assert current["lines"][0].rstrip() == WAITING.decode()
    assert not any(line.strip() for line in current["lines"][1:]), current
    assert terminal.data.count(OPEN) == 1
    return pending


def observe_unconfirmed_screen(terminal, pending):
    deadline = time.monotonic() + 0.15
    while time.monotonic() < deadline:
        if not select.select([terminal.fd], [], [], max(0, deadline - time.monotonic()))[0]:
            break
        chunk = os.read(terminal.fd, 65536)
        assert chunk
        terminal.data.extend(chunk)
        assert len(terminal.data) < 2 * 1024 * 1024
    assert VISIBLE not in terminal.data[pending:]
    current = screen(terminal.data)
    assert current["lines"][0].rstrip() == WAITING.decode()
    assert not any(line.strip() for line in current["lines"][1:])


def recover_view(soda, tap, target, cookie, root, received, interactive):
    mode = "input" if interactive else "view"
    with view(soda, tap, target, cookie, root / f"{mode}.pid", interactive) as (terminal, attrs, baseline):
        before = len(tap.commands)
        count = len(tap.sockets)
        gate = tap.hold_confirmation(target[0])
        attempts = len(tap.cut_status_requests)
        if interactive:
            tap.drop_status.set()
        try:
            pending = disconnect(tap, terminal)
            os.write(terminal.fd, b"BEFORE_CONNECTION")
            if interactive:
                fixture.until(lambda: len(tap.cut_status_requests) == attempts + 1, timeout=4)
        finally:
            tap.drop_status.clear()
        assert gate.held.wait(5) and len(tap.sockets) == count + 1
        os.write(terminal.fd, b"BEFORE_CONFIRMATION")
        observe_unconfirmed_screen(terminal, pending)
        assert not requests(tap, before)
        assert not any(command.get("method") == "pane_ack" for command in tap.commands[before:])
        assert received.read_bytes() == b""
        gate.release.set()
        active = painted(tap, terminal, pending, before, *target, "A")
        trace = terminal.data[pending:active]
        assert f" / {mode}".encode() in trace and terminal.data.count(OPEN) == 1
        first = [command for command in tap.commands[before:] if command["method"] in
                 ("pane_subscribe", "pane_confirm", "pane_ack")]
        assert [command["method"] for command in first][:3] == ["pane_subscribe", "pane_confirm", "pane_ack"]
        assert all((command["params"]["pane_id"], command["params"]["run_id"]) == tuple(target) for command in first)
        os.write(terminal.fd, b"AFTER")
        if interactive:
            fixture.until(lambda: received.read_bytes() == b"AFTER")
            assert [payload(request) for request in requests(tap, before)] == [b"AFTER"]
        else:
            assert received.read_bytes() == b"" and not requests(tap, before)
        os.write(terminal.fd, QUIT)
        restored(terminal, baseline, attrs, 0, owned=interactive)
    retry = " after a retry" if interactive else ""
    print(f"ok {mode} restored the same run{retry} with a confirmed paint and discarded old keystrokes", flush=True)


def exit_while_disconnected(soda, tap, target, cookie, root, timeout):
    name = "retry-timeout" if timeout else "quit"
    with view(soda, tap, target, cookie, root / f"{name}.pid") as (terminal, attrs, baseline):
        first = len(tap.cut_status_requests)
        tap.drop_status.set()
        try:
            disconnect(tap, terminal)
            if timeout:
                fixture.until(lambda: len(tap.cut_status_requests) >= first + 3, timeout=9)
                end = restored(terminal, baseline, attrs, 1, owned=False)
                assert b"terminal reconnection timed out" in terminal.data[end:]
            else:
                os.write(terminal.fd, QUIT)
                restored(terminal, baseline, attrs, 0, owned=False)
        finally:
            tap.drop_status.clear()
    print(f"ok {name} restored the surrounding terminal with no available management connection", flush=True)


def exit_while_confirming(soda, tap, target, cookie, root):
    with view(soda, tap, target, cookie, root / "projection-timeout.pid") as (terminal, attrs, baseline):
        before = len(tap.commands)
        gate = tap.hold_confirmation(target[0])
        pending = disconnect(tap, terminal)
        assert gate.held.wait(5)
        try:
            end = restored(terminal, baseline, attrs, 1, owned=False)
            assert b"terminal projection did not finish" in terminal.data[end:]
            assert VISIBLE not in terminal.data[pending:end]
            assert not any(command.get("method") == "pane_ack" for command in tap.commands[before:])
        finally:
            gate.release.set()
    print("ok a replacement projection timed out behind the real confirmation gate without drawing or ACK", flush=True)


def split_key_during_cut(soda, tap, target, cookie, root, received):
    pid_path = root / "split-key.pid"
    with view(soda, tap, target, cookie, pid_path, interactive=True) as (terminal, attrs, baseline):
        start = len(tap.commands)
        current = received.read_bytes()
        pid = int(pid_path.read_text())
        process = Path(f"/proc/{pid}")
        descriptor = os.open(process / "fd/0", os.O_RDONLY | os.O_NOCTTY | os.O_NONBLOCK)
        partial = "日".encode()[:2]

        def in_kernel():
            return struct.unpack("i", fcntl.ioctl(descriptor, termios.FIONREAD, bytes(4)))[0]

        try:
            os.kill(pid, signal.SIGSTOP)
            try:
                fixture.until(lambda: "\nState:\tT " in (process / "status").read_text())
                assert os.write(terminal.fd, partial) == len(partial)
                fixture.until(lambda: in_kernel() == len(partial))
            finally:
                os.kill(pid, signal.SIGCONT)
            fixture.until(lambda: in_kernel() == 0)
        finally:
            os.close(descriptor)

        tap.disconnect_viewer()
        end = restored(terminal, baseline, attrs, 1, owned=True)
        assert b"management connection closed or unavailable" in terminal.data[end:]
        assert WAITING not in terminal.data[baseline:end]
        assert received.read_bytes() == current and not requests(tap, start)
    print("ok cutting the socket with an unfinished physical UTF-8 key restored the surrounding terminal", flush=True)


def logout_during_reconnect(soda, tap, target, cookie, root, url):
    with view(soda, tap, target, cookie, root / "logout.pid") as (terminal, attrs, baseline):
        checked = tap.hold_status(target[0])
        pending = disconnect(tap, terminal)
        assert checked.held.wait(5)
        try:
            status, _, _ = fixture.http(url, "POST", "/api/v1/logout", cookie=cookie)
            assert status == 200
        finally:
            checked.release.set()
        end = restored(terminal, baseline, attrs, 3, owned=False)
        assert b"authentication rejected" in terminal.data[end:]
        assert VISIBLE not in terminal.data[pending:end]
    print("ok reconnect did not renew revoked authentication", flush=True)


def run_replaced_during_reconnect(soda, tap, target, cookie, root, url, operator, supervisor):
    with view(soda, tap, target, cookie, root / "replacement.pid") as (terminal, attrs, baseline):
        subscriptions = len(tap.commands)
        tap.drop_status.set()
        try:
            pending = disconnect(tap, terminal)
            stop(url, operator, supervisor, target)
            status, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{target[0]}/start", cookie=operator)
            assert status == 200
            status, _, current = fixture.http(url, "GET", f"/api/v1/panes/{target[0]}/status", cookie=operator)
            assert status == 200 and current["run_id"] != target[1]
        finally:
            tap.drop_status.clear()
        end = restored(terminal, baseline, attrs, 1, owned=False)
        assert b"selected pane is unavailable or not running" in terminal.data[end:]
        assert not any(command.get("method") == "pane_subscribe" for command in tap.commands[subscriptions:])
        assert VISIBLE not in terminal.data[pending:end]
    print("ok a moved run identity could not be substituted on reconnect", flush=True)


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-native-tui-reconnect-") as directory, ExitStack() as stack:
        root = Path(directory)
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        project = root / "a"
        project.mkdir()
        received = project / "received"
        environment = {"PATH": "/usr/bin:/bin", "HOME": str(root), "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(root / "state", environment, root))
        operator = login(url, token)
        target = create_pane(url, operator, project, program)
        supervisor = WebSocket(url, query_session(operator))
        stack.callback(supervisor.socket.close)
        supervisor.subscribe(*target)
        wait_for_panel(supervisor, VISIBLE.decode())
        fixture.until(received.exists)
        tap = stack.enter_context(reconnect_tap(url))

        for interactive in (False, True):
            recover_view(soda, tap, target, login(url, token), root, received, interactive)
        exit_while_disconnected(soda, tap, target, login(url, token), root, timeout=False)
        exit_while_disconnected(soda, tap, target, login(url, token), root, timeout=True)
        exit_while_confirming(soda, tap, target, login(url, token), root)
        split_key_during_cut(soda, tap, target, login(url, token), root, received)
        logout_during_reconnect(soda, tap, target, login(url, token), root, url)
        run_replaced_during_reconnect(soda, tap, target, login(url, token), root, url, operator, supervisor)


if __name__ == "__main__":
    main(str(Path(sys.argv[1]).resolve(strict=True)))
