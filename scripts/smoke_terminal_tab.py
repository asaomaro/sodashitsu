"""Observe actual 1, 9 and 32-pane tabs through a real Linux outer PTY."""
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import time

from native_ws import WebSocket
import smoke_machine_ssh as fixture
from smoke_terminal_cycle import edit, stop
from smoke_terminal_input import create_pane, restored, start_probe
from smoke_terminal_reconnect import reconnect_tap
from smoke_terminal_viewer import OPEN, QUERY, login, outer, query_session, resize, screen, suspended_output, wait_for_panel

DIMENSIONS = (132, 43)
SMALLER = (108, 35)
INNER = r"""#!/usr/bin/python3
import os
from pathlib import Path
import signal
import tty

def record_size(_signal=None, _frame=None):
    size = os.get_terminal_size(0)
    with open("sizes", "a") as receiver:
        receiver.write(f"{size.columns}x{size.lines}\n")

tty.setraw(0)
signal.signal(signal.SIGWINCH, record_size)
record_size()
os.write(1, ("\x1b[2J\x1b[H" + Path.cwd().name.upper()).encode())
fd = os.open("received", os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o600)
while data := os.read(0, 8192):
    os.write(fd, data)
    if data in (b"u", b"z"):
        marker = ("UPD" if data == b"u" else "POST") + Path.cwd().name[-2:]
        os.write(1, ("\x1b[H\x1b[2K" + marker).encode())
    elif data == b"r":
        os.write(1, ("\x1b[H\x1b[2K" + Path.cwd().name.upper()).encode())
"""


def make_tab(root, url, cookie, control, program, count, *, receipt="received"):
    project = root / f"p{count:02d}00"
    project.mkdir()
    first, _ = create_pane(url, cookie, project, program)
    projects = {first: project}

    def divide(pane, remaining, direction):
        if remaining == 1:
            return
        first_count = remaining // 2
        folder = root / f"p{count:02d}{len(projects):02d}"
        folder.mkdir()
        result = edit(url, cookie, {"op": "split_pane", "pane_id": pane, "direction": direction,
            "ratio": first_count / remaining, "cwd": str(folder), "shell": str(program)})
        partner = result["pane_id"]
        projects[partner] = folder
        opposite = "down" if direction == "right" else "right"
        divide(pane, first_count, opposite)
        divide(partner, remaining - first_count, opposite)

    divide(first, count, "right")
    tab = next(tab for workspace in control.state()["snapshot"]["workspaces"] for tab in workspace["tabs"]
               if any(pane["id"] == first for pane in tab["panes"]))
    targets = {}
    for pane, folder in projects.items():
        code, _, status = fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=cookie)
        assert code == 200 and status["status"] == "running"
        targets[pane] = status["run_id"]
        fixture.until((folder / receipt).is_file)
    return tab["id"], targets, projects


@contextmanager
def viewer(soda, tap, tab, targets, projects, cookie, pid_path, dimensions=DIMENSIONS, *, interactive=False):
    first = len(tap.commands)
    socket_count = len(tap.sockets)
    with outer(soda, tap.url, tab, cookie, pid_path, selector="--tab",
               dimensions=dimensions, interactive=interactive) as (terminal, attrs):
        if interactive:
            baseline = start_probe(terminal)
        else:
            baseline = terminal.until(QUERY)
            os.write(terminal.fd, b"\x1b[?25;2$y\x1b[?1049;2$y")
        terminal.until(OPEN, baseline)
        for pane in targets:
            terminal.until(projects[pane].name.upper().encode(), baseline)
        fixture.until(lambda: sum(item.get("method") == "pane_ack" for item in tap.commands[first:]) >= len(targets))
        assert len(tap.sockets) == socket_count + 1
        actual = {}
        for item in tap.commands[first:]:
            method = item["method"]
            if method in ("pane_subscribe", "pane_confirm", "pane_ack"):
                params = item["params"]
                assert targets[params["pane_id"]] == params["run_id"]
                actual.setdefault(params["pane_id"], []).append(method)
        assert set(actual) == set(targets)
        assert all(steps[:3] == ["pane_subscribe", "pane_confirm", "pane_ack"] for steps in actual.values())
        yield terminal, attrs, baseline, first


def positions(trace, dimensions, tab, targets, projects, changed=None, *, interactive=False):
    observed = screen(trace, dimensions)
    assert observed["active"] == "alternate"
    lines = observed["lines"]
    assert tab[:8] in lines[0]
    if interactive:
        assert lines[0].startswith("input ")
    else:
        assert "/ view" in lines[0]
    points = set()
    for pane in targets:
        name = changed[pane] if changed and pane in changed else projects[pane].name.upper()
        found = [(column, row) for row, line in enumerate(lines) if (column := line.find(name)) >= 0]
        assert len(found) == 1, (name, lines)
        column, row = found[0]
        assert row >= 2 and lines[row - 1][column:].removeprefix("> ").startswith(pane[:8]), (pane, name, found, lines)
        points.add((column, row))
    assert len(points) == len(targets)
    return points


def exercise_layout(soda, tap, tab, targets, projects, cookie, root):
    sizes = {pane: (project / "sizes").read_bytes() for pane, project in projects.items()}
    with viewer(soda, tap, tab, targets, projects, cookie, root / f"grid-{len(targets)}.pid") as (
            terminal, attrs, baseline, first):
        initial = positions(terminal.data, DIMENSIONS, tab, targets, projects)
        assert len(targets) == 1 or len({x for x, _ in initial}) > 1
        resize_start = len(terminal.data)
        os.write(terminal.fd, b"READ_ONLY")
        resize(terminal.fd, *SMALLER)
        for pane in targets:
            terminal.until(projects[pane].name.upper().encode(), resize_start)
        resized = positions(OPEN + terminal.data[resize_start:], SMALLER, tab, targets, projects)
        assert len(targets) == 1 or resized != initial
        assert all(not (folder / "received").read_bytes() and (folder / "sizes").read_bytes() == sizes[pane]
                   for pane, folder in projects.items())
        assert not any(event.get("method") in ("pane_input", "pane_resize") for event in tap.commands[first:])
        os.write(terminal.fd, b"\x02q")
        restored(terminal, baseline, attrs, 0, owned=False)
    print(f"ok {len(targets)} actual panes shared one WebSocket, drew in different cells and resized locally", flush=True)


def ack_after_output(soda, tap, grid, cookie, root):
    tab, targets, projects = grid
    pane = next(iter(targets))
    marker = projects[pane].name.upper().encode()
    before = len(tap.commands)
    gate = tap.hold_confirmation(pane)
    pid_path = root / "blocked-output.pid"

    def acknowledged():
        return any(item["method"] == "pane_ack" for item in tap.commands[before:])

    with outer(soda, tap.url, tab, cookie, pid_path, selector="--tab", dimensions=DIMENSIONS) as (terminal, attrs):
        baseline = terminal.until(QUERY)
        os.write(terminal.fd, b"\x1b[?25;2$y\x1b[?1049;2$y")
        terminal.until(pane[:8].encode(), baseline)
        assert gate.held.wait(3) and not acknowledged()
        with suspended_output(pid_path):
            gate.release.set()
            assert not select.select([terminal.fd], [], [], 0.15)[0]
            assert marker not in terminal.data and not acknowledged()
        terminal.until(marker, baseline)
        fixture.until(acknowledged)
        os.write(terminal.fd, b"\x02q")
        restored(terminal, baseline, attrs, 0, owned=False)
    print("ok the management ACK waited for an actual tab pane to be painted on the outer PTY", flush=True)


def serialize_initial_paint(soda, tap, grid, cookie, root):
    tab, targets, projects = grid
    first = next(iter(targets))
    marker = projects[first].name.upper()
    gate = tap.hold_commit(marker)
    start = len(tap.commands)
    pid_path = root / "serial.pid"
    with outer(soda, tap.url, tab, cookie, pid_path, selector="--tab", dimensions=DIMENSIONS) as (terminal, attrs):
        baseline = terminal.until(QUERY)
        os.write(terminal.fd, b"\x1b[?25;2$y\x1b[?1049;2$y")
        terminal.until(OPEN, baseline)
        assert gate.held.wait(3)
        try:
            # Leave the first commit unavailable for more than three control intervals.
            time.sleep(0.27)
            subscribed = [item["params"]["pane_id"] for item in tap.commands[start:]
                          if item["method"] == "pane_subscribe"]
            assert subscribed == [first], f"subscribed to another pane before the first paint: {len(subscribed)}"
            assert not tap.acked(gate)
        finally:
            gate.release.set()
        for pane in targets:
            terminal.until(projects[pane].name.upper().encode(), baseline)
        fixture.until(lambda: sum(item.get("method") == "pane_ack" for item in tap.commands[start:]) == len(targets))
        order = [(item["method"], item["params"]["pane_id"]) for item in tap.commands[start:]
                 if item["method"] in ("pane_subscribe", "pane_confirm", "pane_ack")]
        assert len(order) == len(targets) * 3
        assert all(order[index:index + 3] == [("pane_subscribe", pane), ("pane_confirm", pane), ("pane_ack", pane)]
                   for index, (_, pane) in enumerate(order) if index % 3 == 0), order
        os.write(terminal.fd, b"\x02q")
        restored(terminal, baseline, attrs, 0, owned=False)
    print("ok a held first projection blocked every later subscription until confirm, visible paint and ACK", flush=True)


def later_output(soda, tap, grid, cookie, url, token, root):
    tab, targets, projects = grid
    updated = list(targets)[:2]
    names = {pane: "UPD" + projects[pane].name[-2:] for pane in updated}
    with viewer(soda, tap, tab, targets, projects, login(url, token), root / "updates.pid") as (
            terminal, attrs, baseline, _):
        expected = positions(terminal.data, DIMENSIONS, tab, targets, projects)
        before = len(terminal.data)
        prior = len(tap.commands)
        for pane in updated:
            connection = WebSocket(url, query_session(cookie))
            try:
                connection.subscribe(pane, targets[pane])
                connection.input(pane, targets[pane], b"u")
                terminal.until(names[pane].encode(), before)
            finally:
                connection.socket.close()
        assert positions(terminal.data, DIMENSIONS, tab, targets, projects, names) == expected

        def acknowledged():
            return {item["params"]["pane_id"] for item in tap.commands[prior:] if item["method"] == "pane_ack"}

        fixture.until(lambda: acknowledged() == set(updated))
        assert all(item["params"]["run_id"] == targets[item["params"]["pane_id"]]
                   for item in tap.commands[prior:] if item["method"] == "pane_ack")
        os.write(terminal.fd, b"\x02q")
        restored(terminal, baseline, attrs, 0, owned=False)
    for pane in updated:
        connection = WebSocket(url, query_session(cookie))
        try:
            connection.subscribe(pane, targets[pane])
            connection.input(pane, targets[pane], b"z")
            wait_for_panel(connection, "POST" + projects[pane].name[-2:])
            assert (projects[pane] / "received").read_bytes() == b"uz"
            connection.input(pane, targets[pane], b"r")
            wait_for_panel(connection, projects[pane].name.upper())
        finally:
            connection.socket.close()
    print("ok two established panes repainted later output in the same cells and kept the same runs through quit", flush=True)


def exercise_lifecycle(soda, tap, grid, other, cookie, url, token, root):
    tab, targets, projects = grid
    other_pane = next(iter(other[1]))
    selected = next(iter(targets))
    viewer_cookie = login(url, token)
    with viewer(soda, tap, tab, targets, projects, viewer_cookie, root / "lifecycle.pid") as (
            terminal, attrs, baseline, _):
        edit(url, cookie, {"op": "zoom_pane", "pane_id": other_pane, "enabled": True})
        resize_start = len(terminal.data)
        resize(terminal.fd, *SMALLER)
        terminal.until(projects[selected].name.upper().encode(), resize_start)
        checked = tap.hold_status(selected)
        tap.disconnect_viewer()
        reconnecting = terminal.until(b"Reconnecting to the same tab", resize_start)
        try:
            assert checked.held.wait(4)
            edit(url, cookie, {"op": "zoom_pane", "pane_id": other_pane, "enabled": False})
        finally:
            checked.release.set()
        for project in projects.values():
            terminal.until(project.name.upper().encode(), reconnecting)
        assert len(positions(terminal.data, SMALLER, tab, targets, projects)) == len(targets)
        os.write(terminal.fd, b"\x02q")
        restored(terminal, baseline, attrs, 0, owned=False)

    viewer_cookie = login(url, token)
    with viewer(soda, tap, tab, targets, projects, viewer_cookie, root / "logout.pid") as (
            terminal, attrs, baseline, _):
        code, _, _ = fixture.http(url, "POST", "/api/v1/logout", cookie=viewer_cookie)
        assert code == 200
        end = restored(terminal, baseline, attrs, 3, owned=False)
        assert b"authentication rejected" in terminal.data[end:]

    edit(url, cookie, {"op": "zoom_pane", "pane_id": selected, "enabled": True})
    target = {selected: targets[selected]}
    with viewer(soda, tap, tab, target, projects, login(url, token), root / "zoom.pid") as (
            terminal, attrs, baseline, first):
        assert positions(terminal.data, DIMENSIONS, tab, target, projects) == {(0, 2)}
        edit(url, cookie, {"op": "zoom_pane", "pane_id": selected, "enabled": False})
        end = restored(terminal, baseline, attrs, 1, owned=False)
        assert b"selected tab is unavailable or has changed" in terminal.data[end:]
        assert sum(event.get("method") == "pane_subscribe" for event in tap.commands[first:]) == 1

    supervisor = WebSocket(url, query_session(cookie))
    try:
        supervisor.subscribe(selected, targets[selected])
        with viewer(soda, tap, tab, targets, projects, login(url, token), root / "run-end.pid") as (
                terminal, attrs, baseline, first):
            stop(url, cookie, supervisor, (selected, targets[selected]))
            code, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{selected}/start", cookie=cookie)
            assert code == 200
            restored(terminal, baseline, attrs, 0, owned=False)
            assert sum(event.get("method") == "pane_subscribe" for event in tap.commands[first:]) == len(targets)
    finally:
        supervisor.socket.close()
    print("ok changes to another tab stayed independent during reconnection, and logout, zoom and replaced run restored the outer PTY", flush=True)


def main(soda):
    fixture.binary = soda
    result = subprocess.run([soda, "tui", "--input", "--url", "http://127.0.0.1:1", "--tab",
                             "invalid"], capture_output=True, timeout=3)
    assert result.returncode == 2 and b"a full tab UUID is required" in result.stderr
    with tempfile.TemporaryDirectory(prefix="soda-native-tui-tab-") as directory, ExitStack() as stack:
        root = Path(directory)
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(root / "state", env, root))
        operator = login(url, token)
        control = WebSocket(url, query_session(operator))
        stack.callback(control.socket.close)
        tap = stack.enter_context(reconnect_tap(url))
        tap.idle_timeout = 25
        groups = {}
        for count in (1, 9, 32):
            groups[count] = make_tab(root, url, operator, control, program, count)
            exercise_layout(soda, tap, *groups[count], login(url, token), root)
        ack_after_output(soda, tap, groups[1], login(url, token), root)
        serialize_initial_paint(soda, tap, groups[9], login(url, token), root)
        later_output(soda, tap, groups[9], operator, url, token, root)
        exercise_lifecycle(soda, tap, groups[9], groups[1], operator, url, token, root)


if __name__ == "__main__":
    main(str(Path(sys.argv[1]).resolve(strict=True)))
