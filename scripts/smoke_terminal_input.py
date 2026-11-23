"""Observe native input through two real PTYs and the scoped management WS."""
import base64
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import select
import sys
import tempfile
import termios
import threading
import time

from native_ws import WebSocket
from smoke_terminal_viewer import (
    OPEN, RESTORE, fixture, login, management_tap, outer, query_session, screen, suspended_output,
    wait_for_panel,
)

INPUT_QUERY = b"\x1b[?2004$p"
PASTE_ON = b"\x1b[?2004h"
PASTE_OFF = b"\x1b[?2004l"
BEGIN_PASTE = b"\x1b[200~"
END_PASTE = b"\x1b[201~"
MARKER = "INPUT_READY"

INNER = r"""#!/usr/bin/python3
import os
from pathlib import Path
import select
import tty

tty.setraw(0)
received = os.open("received", os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o600)
mode = Path("application-mode")
os.write(1, b"\x1b[2J\x1b[HINPUT_READY")
old = False
while True:
    application = mode.exists()
    if application != old:
        old = application
        if application:
            os.write(1, b"\x1b[?1h\x1b[?2004h\x1b[3;1HINPUT_APPLICATION")
        else:
            os.write(1, b"\x1b[?1l\x1b[?2004l\x1b[3;1HINPUT_NORMAL     ")
    ready, _, _ = select.select([0], [], [], 0.02)
    if ready:
        data = os.read(0, 8192)
        if not data:
            break
        os.write(received, data)
"""


def create_pane(url, operator, project, program):
    status, _, result = fixture.http(url, "POST", "/api/v1/workspaces",
        {"cwd": str(project), "shell": str(program)}, operator)
    assert status == 201
    pane = result["pane_id"]
    status, _, current = fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=operator)
    assert status == 200
    return pane, current["run_id"]


def requests(tap, start=0):
    return [item for item in tap.commands[start:] if item.get("method") == "pane_input"]


def payload(request):
    value = request["params"]["data_base64"]
    return base64.urlsafe_b64decode(value + "=" * (-len(value) % 4))


def start_probe(terminal, paste=2, *, cursor=2):
    baseline = terminal.until(INPUT_QUERY)
    os.write(terminal.fd, f"\x1b[?25;{cursor}$y\x1b[?1049;2$y\x1b[?2004;{paste}$y".encode())
    return baseline


def first_draw(terminal, baseline, tap, start):
    visible = terminal.until(MARKER.encode(), baseline)
    fixture.until(lambda: any(item.get("method") == "pane_ack" for item in tap.commands[start:]))
    return visible


def restored(terminal, start, attrs, status, owned, *, leave=RESTORE):
    end = terminal.until(leave, start)
    terminal.until(f"VIEWER_STATUS_{status}".encode(), end)
    assert termios.tcgetattr(terminal.fd) == attrs
    assert (PASTE_OFF in terminal.data[start:end]) == owned
    assert screen(terminal.data[:start]) == screen(terminal.data[:end])
    os.write(terminal.fd, b"shell\n")
    terminal.until(b"RESTORED_READ_shell", end)
    return end


@contextmanager
def continuous_terminal_reports(fd):
    stop = threading.Event()
    written = [0]

    def feed():
        chunk = b"\x1b[I" * 64
        while not stop.is_set():
            if select.select([], [fd], [], 0.02)[1]:
                try:
                    written[0] += os.write(fd, chunk)
                except OSError:
                    return

    thread = threading.Thread(target=feed, daemon=True)
    thread.start()
    try:
        yield written
    finally:
        stop.set()
        thread.join(timeout=1)
        assert not thread.is_alive()


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-native-tui-input-") as directory, ExitStack() as stack:
        root = Path(directory)
        project = root / "selected"
        project.mkdir()
        other = root / "other"
        other.mkdir()
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        selected_bytes = project / "received"
        other_bytes = other / "received"
        environment = {"PATH": "/usr/bin:/bin", "HOME": str(root), "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(root / "state", environment, root))
        operator = login(url, token)
        pane, run = create_pane(url, operator, project, program)
        other_pane, other_run = create_pane(url, operator, other, program)
        supervisor = WebSocket(url, query_session(operator))
        observer = WebSocket(url, query_session(operator))
        stack.callback(supervisor.socket.close)
        stack.callback(observer.socket.close)
        supervisor.subscribe(pane, run)
        observer.subscribe(other_pane, other_run)
        wait_for_panel(supervisor, MARKER)
        wait_for_panel(observer, MARKER)
        tap = stack.enter_context(management_tap(url))

        cookie = login(url, token)
        gate = tap.hold_commit(MARKER)
        with outer(soda, tap.url, pane, cookie, root / "initial.pid", interactive=True) as (terminal, attrs):
            baseline = start_probe(terminal)
            terminal.until(PASTE_ON, baseline)
            assert gate.held.wait(3)
            os.write(terminal.fd, b"BEFORE_ACK" + BEGIN_PASTE[:1])
            time.sleep(0.20)
            assert not requests(tap) and selected_bytes.read_bytes() == b""
            gate.release.set()
            visible = terminal.until(MARKER.encode(), baseline)
            fixture.until(lambda: tap.acked(gate))
            assert b" / input" in terminal.data[baseline:visible]
            os.write(terminal.fd, BEGIN_PASTE[1:] + b"tail\x02q" + END_PASTE + b"x")
            fixture.until(lambda: selected_bytes.read_bytes() == b"x")

            normal = "日本".encode()
            os.write(terminal.fd, normal[:2])
            time.sleep(0.04)
            controls = b"\r\t\x7f\x01\x03\x04\x15\x17"
            os.write(terminal.fd, normal[2:] + controls)
            os.write(terminal.fd, b"\x1b")
            expected = b"x" + normal + controls + b"\x1b"
            fixture.until(lambda: selected_bytes.read_bytes() == expected)
            os.write(terminal.fd, b"\x1b[")
            time.sleep(0.20)
            os.write(terminal.fd, b"?25;2$y\x1bOA\x1b[H")
            expected += b"\x1b[A\x1b[H"
            fixture.until(lambda: selected_bytes.read_bytes() == expected)

            body = "日\n".encode() + b"\x02q"
            os.write(terminal.fd, BEGIN_PASTE[:-1])
            time.sleep(0.20)
            os.write(terminal.fd, BEGIN_PASTE[-1:] + body + END_PASTE[:4])
            time.sleep(0.03)
            os.write(terminal.fd, END_PASTE[4:] + b"\x02\x02")
            expected += body + b"\x02"
            fixture.until(lambda: selected_bytes.read_bytes() == expected)

            with continuous_terminal_reports(terminal.fd) as sent:
                fixture.until(lambda: sent[0] > 64 * 1024)
                os.write(terminal.fd, b"k")
                (project / "application-mode").touch()
                terminal.until(b"INPUT_APPLICATION", visible)
                expected += b"k"
                fixture.until(lambda: selected_bytes.read_bytes() == expected)
                assert sent[0] > 64 * 1024
            wait_for_panel(supervisor, "INPUT_APPLICATION")
            os.write(terminal.fd, b"\x1b[A\x1b[4~" + BEGIN_PASTE + body + END_PASTE)
            expected += b"\x1bOA\x1bOF" + BEGIN_PASTE + body + END_PASTE
            fixture.until(lambda: selected_bytes.read_bytes() == expected)

            for request in requests(tap):
                assert request["params"]["pane_id"] == pane
                assert request["params"]["run_id"] == run
                assert 0 < len(payload(request)) <= 8192
            assert sum(payload(request) == BEGIN_PASTE + body + END_PASTE for request in requests(tap)) == 1
            assert b"".join(map(payload, requests(tap))) == expected

            before = len(terminal.data)
            os.write(terminal.fd, BEGIN_PASTE + b"\xff" + END_PASTE)
            terminal.until(b"invalid paste text", before)
            assert selected_bytes.read_bytes() == expected
            os.write(terminal.fd, b"v")
            expected += b"v"
            fixture.until(lambda: selected_bytes.read_bytes() == expected)

            gate = tap.hold_commit("INPUT_NORMAL")
            (project / "application-mode").unlink()
            assert gate.held.wait(3)
            wait_for_panel(supervisor, "INPUT_NORMAL")
            before = len(terminal.data)
            with suspended_output(root / "initial.pid"):
                gate.release.set()
                assert gate.sent.wait(3)
                time.sleep(0.08)
                while select.select([terminal.fd], [], [], 0)[0]:
                    terminal.data.extend(os.read(terminal.fd, 65536))
                assert b"INPUT_NORMAL" not in terminal.data[before:]
                oversized = BEGIN_PASTE + b"z" * 8193 + END_PASTE
                assert os.write(terminal.fd, oversized) == len(oversized)
                time.sleep(0.12)
                assert not tap.acked(gate)
            mode_painted = terminal.until(b"INPUT_NORMAL", before)
            rejected = terminal.until(b"paste too large", before)
            assert mode_painted > before
            assert selected_bytes.read_bytes() == expected
            os.write(terminal.fd, b"r")
            expected += b"r"
            fixture.until(lambda: selected_bytes.read_bytes() == expected)
            os.write(terminal.fd, b"\x02q")
            restored(terminal, baseline, attrs, 0, owned=True)
            assert rejected > visible

        assert other_bytes.read_bytes() == b""
        observer.input(other_pane, other_run, b"OTHER")
        fixture.until(lambda: other_bytes.read_bytes() == b"OTHER")

        for name, after_ack, forwarded in (
            ("bracket-text", b"[cat [x", b"[cat [x"),
            ("literal-OSC-prefix", b"]123", b"]123"),
            ("literal-DCS-prefix", b"P1", b"P1"),
            ("OSC-reply", b"]11;rgb:00/00/00\x07z", b"z"),
            ("DCS-reply", b"P1$r0m\x1b\\y", b"y"),
        ):
            cookie = login(url, token)
            initial_commit = tap.hold_commit(MARKER)
            pid_path = root / f"{name}.pid"
            with outer(soda, tap.url, pane, cookie, pid_path, interactive=True) as (terminal, attrs):
                baseline = start_probe(terminal)
                terminal.until(PASTE_ON, baseline)
                assert initial_commit.held.wait(3)
                os.write(terminal.fd, b"\x1b")
                time.sleep(0.20)
                initial_commit.release.set()
                terminal.until(MARKER.encode(), baseline)
                fixture.until(lambda: tap.acked(initial_commit))
                os.write(terminal.fd, after_ack)
                expected += forwarded
                fixture.until(lambda: selected_bytes.read_bytes() == expected)
                os.write(terminal.fd, b"\x02q")
                restored(terminal, baseline, attrs, 0, owned=True)

        cookie = login(url, token)
        with outer(soda, tap.url, pane, cookie, root / "cannot-paste.pid", interactive=True) as (terminal, attrs):
            baseline = start_probe(terminal, paste=4)
            problem = terminal.until(b"outer terminal bracketed paste cannot be enabled", baseline)
            end = terminal.until(b"VIEWER_STATUS_2", problem)
            assert OPEN not in terminal.data[:end]
            assert termios.tcgetattr(terminal.fd) == attrs

        for scenario in ("release", "cut", "timeout"):
            cookie = login(url, token)
            first_request = len(tap.commands)
            gate = tap.hold_input_reply(cut=scenario == "cut")
            with outer(soda, tap.url, pane, cookie, root / f"{scenario}.pid",
                       interactive=True, initial_paste=True) as (terminal, attrs):
                baseline = start_probe(terminal, paste=1)
                visible = first_draw(terminal, baseline, tap, first_request)
                assert PASTE_ON not in terminal.data[baseline:visible]
                os.write(terminal.fd, b"a")
                assert gate.held.wait(3)
                expected += b"a"
                fixture.until(lambda: selected_bytes.read_bytes() == expected)
                os.write(terminal.fd, b"KEEP" if scenario == "release" else b"DROP")
                time.sleep(0.15)
                assert [payload(item) for item in requests(tap, first_request)] == [b"a"]
                assert selected_bytes.read_bytes() == expected
                if scenario == "release":
                    gate.release.set()
                    expected += b"KEEP"
                    fixture.until(lambda: selected_bytes.read_bytes() == expected)
                    os.write(terminal.fd, b"\x02q")
                    restored(terminal, baseline, attrs, 0, owned=False)
                    assert b"".join(map(payload, requests(tap, first_request))) == b"aKEEP"
                else:
                    if scenario == "cut":
                        gate.release.set()
                    else:
                        time.sleep(3)
                    restored(terminal, baseline, attrs, 1, owned=False)
                    if scenario == "timeout":
                        assert b"pane input response timed out" in terminal.data
                    assert [payload(item) for item in requests(tap, first_request)] == [b"a"]
                    assert selected_bytes.read_bytes() == expected

        cookie = login(url, token)
        first_request = len(tap.commands)
        gate = tap.hold_input_reply()
        with outer(soda, tap.url, pane, cookie, root / "logout.pid", interactive=True) as (terminal, attrs):
            baseline = start_probe(terminal)
            first_draw(terminal, baseline, tap, first_request)
            os.write(terminal.fd, b"l")
            assert gate.held.wait(3)
            expected += b"l"
            fixture.until(lambda: selected_bytes.read_bytes() == expected)
            os.write(terminal.fd, b"DROP_LOGOUT")
            time.sleep(0.15)
            status, _, _ = fixture.http(url, "POST", "/api/v1/logout", cookie=cookie)
            assert status == 200
            restored(terminal, baseline, attrs, 1, owned=True)
            assert [payload(item) for item in requests(tap, first_request)] == [b"l"]
        assert selected_bytes.read_bytes() == expected
        assert other_bytes.read_bytes() == b"OTHER"

        cookie = login(url, token)
        first_request = len(tap.commands)
        gate = tap.hold_input_reply()
        with outer(soda, tap.url, pane, cookie, root / "run-changed.pid", interactive=True) as (terminal, attrs):
            baseline = start_probe(terminal)
            first_draw(terminal, baseline, tap, first_request)
            os.write(terminal.fd, b"s")
            assert gate.held.wait(3)
            expected += b"s"
            fixture.until(lambda: selected_bytes.read_bytes() == expected)
            os.write(terminal.fd, b"OLD_QUEUE")
            assert [payload(item) for item in requests(tap, first_request)] == [b"s"]
            status, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{pane}/stop", cookie=operator,
                extra_headers={"Soda-Connection-Id": supervisor.connection, "Soda-Run-Id": run})
            assert status == 200
            status, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{pane}/start", cookie=operator)
            assert status == 200
            status, _, current = fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=operator)
            assert status == 200 and current["run_id"] != run
            restored(terminal, baseline, attrs, 0, owned=True)
            assert b"selected pane's run ended" in terminal.data
            assert [payload(item) for item in requests(tap, first_request)] == [b"s"]
            assert selected_bytes.read_bytes() == expected
            new_operator = WebSocket(url, query_session(operator))
            stack.callback(new_operator.socket.close)
            new_operator.subscribe(pane, current["run_id"])
            wait_for_panel(new_operator, MARKER)
            new_operator.input(pane, current["run_id"], b"NEW")
            fixture.until(lambda: selected_bytes.read_bytes() == expected + b"NEW")
        print("ok Linux terminal input: scope, raw keys, paste, response backpressure, discard and restore")


if __name__ == "__main__":
    main(str(Path(sys.argv[1]).resolve(strict=True)))
