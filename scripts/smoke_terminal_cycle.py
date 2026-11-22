"""Exercise local pane cycling with actual Rust sessions, PTYs and management frames."""
from contextlib import ExitStack
import os
from pathlib import Path
import sys
import tempfile
import time

from native_ws import WebSocket
from smoke_terminal_input import (
    BEGIN_PASTE, END_PASTE, PASTE_ON, create_pane, payload, requests, restored, start_probe,
)
from smoke_terminal_viewer import (
    OPEN, fixture, login, management_tap, outer, query_session, screen, wait_for_panel,
)

NEXT = b"\x02\t"
PREVIOUS = b"\x02\x1b[Z"
QUIT = b"\x02q"

INNER = r"""#!/usr/bin/python3
import os
from pathlib import Path
import tty

tty.setraw(0)
name = Path.cwd().name.upper()
os.write(1, f"\x1b[2J\x1b[HVISIBLE_{name}".encode())
fd = os.open("received", os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o600)
while True:
    data = os.read(0, 8192)
    if not data:
        break
    os.write(fd, data)
"""


def edit(url, operator, op):
    status, _, body = fixture.http(url, "POST", "/api/v1/workspace-operations", op, operator)
    assert status == 200, body
    return body


def split(url, operator, parent, project, program):
    result = edit(url, operator, {"op": "split_pane", "pane_id": parent, "direction": "down",
        "ratio": 0.5, "cwd": str(project), "shell": str(program)})
    pane = result["pane_id"]
    status, _, current = fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=operator)
    assert status == 200 and current["status"] == "running"
    return pane, current["run_id"]


def painted(tap, terminal, before, first_request, pane, run, label):
    name = f"VISIBLE_{label}".encode()
    line = terminal.until(name, before)
    rendered = terminal.until(b"\x1b[?25h", line)
    fixture.until(lambda: any(command.get("method") == "pane_ack" and
        command["params"]["pane_id"] == pane and command["params"]["run_id"] == run
        for command in tap.commands[first_request:]))
    outer_screen = screen(terminal.data[:rendered])
    assert pane[:8] in outer_screen["lines"][0]
    assert outer_screen["lines"][1].rstrip() == name.decode()
    return rendered


def move(tap, terminal, direction, target, marker):
    before = len(terminal.data)
    first_request = len(tap.commands)
    os.write(terminal.fd, direction)
    return painted(tap, terminal, before, first_request, *target, marker)


def stop(url, cookie, supervisor, pane):
    pane_id, run = pane
    status, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{pane_id}/stop", cookie=cookie,
        extra_headers={"Soda-Connection-Id": supervisor.connection, "Soda-Run-Id": run})
    assert status == 200


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-native-tui-cycle-") as directory, ExitStack() as stack:
        root = Path(directory)
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        projects = {name: root / name for name in "abcdx"}
        for project in projects.values():
            project.mkdir()
        received = {name: project / "received" for name, project in projects.items()}
        env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(root / "state", env, root))
        operator = login(url, token)
        a = create_pane(url, operator, projects["a"], program)
        b = split(url, operator, a[0], projects["b"], program)
        c = split(url, operator, b[0], projects["c"], program)
        d = create_pane(url, operator, projects["d"], program)
        supervisors = []
        for target, name in [(a, "A"), (b, "B"), (c, "C"), (d, "D")]:
            ws = WebSocket(url, query_session(operator))
            stack.callback(ws.socket.close)
            ws.subscribe(*target)
            wait_for_panel(ws, f"VISIBLE_{name}")
            supervisors.append(ws)
        a_controller, b_controller, c_controller, unrelated = supervisors
        tap = stack.enter_context(management_tap(url))
        cookie = login(url, token)

        first_request = len(tap.commands)
        with outer(soda, tap.url, a[0], cookie, root / "cycle.pid", interactive=True) as (terminal, attrs):
            baseline = start_probe(terminal)
            terminal.until(PASTE_ON, baseline)
            painted(tap, terminal, baseline, first_request, *a, "A")

            # Hold the old response while selecting, and hold the new first paint.
            old = tap.hold_input_reply()
            os.write(terminal.fd, b"a")
            assert old.held.wait(3)
            fixture.until(lambda: received["a"].read_bytes() == b"a")
            first_request = len(tap.commands)
            new = tap.hold_commit("VISIBLE_B")
            before = len(terminal.data)
            os.write(terminal.fd, b"DROP" + NEXT + BEGIN_PASTE + b"OLD")
            assert new.held.wait(3)
            os.write(terminal.fd, b"CONTINUED\x02q" + END_PASTE + b"TOO_EARLY")
            time.sleep(0.08)
            assert not requests(tap, first_request)
            new.release.set()
            painted(tap, terminal, before, first_request, *b, "B")
            os.write(terminal.fd, b"b")
            fixture.until(lambda: received["b"].read_bytes() == b"b")
            assert received["a"].read_bytes() == b"a"
            assert payload(requests(tap, first_request)[0]) == b"b"

            move(tap, terminal, NEXT, c, "C")
            os.write(terminal.fd, b"c")
            fixture.until(lambda: received["c"].read_bytes() == b"c")
            move(tap, terminal, NEXT, a, "A")
            move(tap, terminal, PREVIOUS, c, "C")
            move(tap, terminal, PREVIOUS, b, "B")
            move(tap, terminal, PREVIOUS, a, "A")
            assert terminal.data.count(OPEN) == 1
            assert received["d"].read_bytes() == b""

            # The next subscription is accepted. Its first commit never arrives.
            first_request = len(tap.commands)
            failed = tap.hold_commit("VISIBLE_B", cut=True)
            before = len(terminal.data)
            os.write(terminal.fd, NEXT)
            assert failed.held.wait(3)
            assert any(command.get("method") == "pane_subscribe" and command["params"]["pane_id"] == b[0]
                       for command in tap.commands[first_request:])
            os.write(terminal.fd, b"DROP_B")
            recovering = tap.hold_commit("VISIBLE_A")
            failed.release.set()
            assert recovering.held.wait(3)
            time.sleep(0.10)
            assert not tap.acked(recovering)
            recovering.release.set()
            terminal.until(b"pane unavailable", before)
            recovered = painted(tap, terminal, before, first_request, *a, "A")
            assert b"VISIBLE_B" not in terminal.data[before:recovered]
            assert not tap.acked(failed)
            assert not requests(tap, first_request)
            os.write(terminal.fd, b"r")
            fixture.until(lambda: received["a"].read_bytes() == b"ar")

            # The live commit was already generated when the selected run ended.
            stale_run = tap.hold_commit("VISIBLE_B")
            first_request = len(tap.commands)
            before = len(terminal.data)
            os.write(terminal.fd, NEXT)
            assert stale_run.held.wait(3)
            confirm = tap.hold_confirmation(b[0])
            stale_run.release.set()
            assert stale_run.sent.wait(3)
            assert confirm.held.wait(3)
            stop(url, operator, b_controller, b)
            status, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{b[0]}/start", cookie=operator)
            assert status == 200
            status, _, current = fixture.http(url, "GET", f"/api/v1/panes/{b[0]}/status", cookie=operator)
            assert status == 200 and current["status"] == "running" and current["run_id"] != b[1]
            confirm.release.set()
            terminal.until(b"pane unavailable", before)
            recovered = painted(tap, terminal, before, first_request, *a, "A")
            assert b"VISIBLE_B" not in terminal.data[before:recovered]
            assert not tap.acked(stale_run)
            assert not requests(tap, first_request)

            # A genuine HTTP status from a live pane becomes stale before the WS opens.
            stale = tap.hold_status(b[0])
            first_request = len(tap.commands)
            before = len(terminal.data)
            os.write(terminal.fd, NEXT)
            assert stale.held.wait(3)
            assert stale.response.startswith(b"HTTP/1.1 200")
            edit(url, operator, {"op": "close_pane", "pane_id": b[0]})
            stale.release.set()
            terminal.until(b"pane unavailable", before)
            painted(tap, terminal, before, first_request, *a, "A")
            os.write(terminal.fd, b"u")
            fixture.until(lambda: received["a"].read_bytes() == b"aru")
            assert received["b"].read_bytes() == b"b"

            # Revalidate the order after opening a new connection. A newly split
            # pane can become the next leaf while the old candidate is still live.
            stale_order = tap.hold_status(c[0])
            first_request = len(tap.commands)
            before = len(terminal.data)
            os.write(terminal.fd, NEXT)
            assert stale_order.held.wait(3)
            x = split(url, operator, a[0], projects["x"], program)
            stale_order.release.set()
            terminal.until(b"pane unavailable", before)
            recovered = painted(tap, terminal, before, first_request, *a, "A")
            assert b"VISIBLE_C" not in terminal.data[before:recovered]
            assert not any(command.get("method") == "pane_subscribe" and
                           command["params"]["pane_id"] == c[0]
                           for command in tap.commands[first_request:])
            move(tap, terminal, NEXT, x, "X")
            move(tap, terminal, PREVIOUS, a, "A")

            # Both actions arise from the same read. Quit wins without another subscription.
            first_request = len(tap.commands)
            os.write(terminal.fd, NEXT + QUIT)
            end = restored(terminal, baseline, attrs, 0, owned=True)
            assert terminal.data[:end].count(OPEN) == 1
            assert not any(command.get("method") == "pane_subscribe"
                           for command in tap.commands[first_request:])

        edit(url, operator, {"op": "close_pane", "pane_id": x[0]})
        cookie = login(url, token)
        first_request = len(tap.commands)
        with outer(soda, tap.url, a[0], cookie, root / "quit-recheck.pid", interactive=True) as (terminal, attrs):
            baseline = start_probe(terminal)
            painted(tap, terminal, baseline, first_request, *a, "A")
            first = tap.hold_commit("VISIBLE_C")
            before = len(terminal.data)
            os.write(terminal.fd, NEXT)
            assert first.held.wait(3)
            recheck = tap.hold_confirmation(c[0])
            first.release.set()
            assert recheck.held.wait(3)
            os.write(terminal.fd, QUIT)
            try:
                end = restored(terminal, baseline, attrs, 0, owned=True)
                assert b"VISIBLE_C" not in terminal.data[before:end]
                assert not tap.acked(first)
            finally:
                recheck.release.set()

        cookie = login(url, token)
        first_request = len(tap.commands)
        with outer(soda, tap.url, a[0], cookie, root / "both-ended.pid", interactive=True) as (terminal, attrs):
            baseline = start_probe(terminal)
            painted(tap, terminal, baseline, first_request, *a, "A")
            first_request = len(tap.commands)
            stale = tap.hold_status(c[0])
            os.write(terminal.fd, NEXT)
            assert stale.held.wait(3)
            stop(url, operator, c_controller, c)
            stop(url, operator, a_controller, a)
            stale.release.set()
            os.write(terminal.fd, b"DO_NOT_REPLAY")
            end = restored(terminal, baseline, attrs, 1, owned=True)
            assert b"selected pane is unavailable or not running" in terminal.data[end:]
            assert not requests(tap, first_request)
        unrelated.input(*d, b"Z")
        fixture.until(lambda: received["d"].read_bytes() == b"Z")
        assert received["a"].read_bytes() == b"aru"
        assert received["c"].read_bytes() == b"c"
        print("ok Linux pane cycling: local order, scoped input, late failures, recovery and terminal ownership")


if __name__ == "__main__":
    main(str(Path(sys.argv[1]).resolve(strict=True)))
