"""Observe the selected cursor in native and fallback modes through real Linux PTYs."""
from contextlib import ExitStack
import os
from pathlib import Path
import sys
import tempfile

from native_ws import WebSocket
from smoke_terminal_cycle import NEXT, QUIT, edit
from smoke_terminal_input import restored
from smoke_terminal_reconnect import reconnect_tap
from smoke_terminal_tab import DIMENSIONS, INNER, SMALLER, make_tab, viewer
from smoke_terminal_tab_input import focused, observe_for, operate, order, painted
from smoke_terminal_viewer import fixture, login, query_session, resize, screen, suspended_output

SHOW = b"\x1b[?25h"
HIDE = b"\x1b[?25l"
INNER_WITH_CURSOR = INNER + r'''
    elif data in (b"h", b"c"):
        name = ("HIDE" if data == b"h" else "CLIP") + Path.cwd().name[-2:]
        mode = b"\x1b[?25l" if data == b"h" else b"\x1b[?25h"
        column = b"" if data == b"h" else b"\x1b[1;100H"
        os.write(1, mode + b"\x1b[H\x1b[2K" + name.encode() + column)
'''


def locate(frame, marker):
    for y, row in enumerate(frame["lines"]):
        if marker in row:
            return [row.index(marker) + len(marker), y]
    raise AssertionError(f"the outer terminal did not draw {marker}")


def visible_cursor(terminal, marker, dimensions=DIMENSIONS):
    observe_for(terminal, 0.065)
    frame = screen(terminal.data, dimensions)
    expected = locate(frame, marker)
    assert not frame["cursorHidden"], f"outer cursor stayed hidden at {marker}"
    assert frame["cursor"] == expected, (frame["cursor"], expected, marker)
    return expected


def native(soda, tap, group, control, url, operator, token, root):
    tab, targets, projects = group
    left, right = order(control, tab)
    left_marker = projects[left].name.upper()
    right_suffix = projects[right].name[-2:]
    right_updated = "UPD" + right_suffix
    edit(url, operator, {"op": "focus_pane", "pane_id": left})
    gate = tap.hold_commit(left_marker)
    with operate(soda, tap, tab, login(url, token), root) as (terminal, attrs, baseline, first):
        terminal.until(f"input {left[:8]}".encode(), baseline)
        assert gate.held.wait(3)
        assert gate.projection[:2] == (left, targets[left])
        with suspended_output(root / "viewer.pid"):
            gate.release.set()
            assert gate.sent.wait(3)
            fixture.until(lambda: any(
                command["method"] == "pane_confirm"
                and (command["params"]["pane_id"], command["params"]["run_id"], command["params"]["sequence"])
                == gate.projection
                for command in tap.commands[first:]))
            observe_for(terminal, 0.12)
            assert left_marker.encode() not in terminal.data[baseline:]
            assert SHOW not in terminal.data[baseline:] and not tap.acked(gate)
        painted(tap, terminal, left, targets, projects, first, baseline)
        left_position = visible_cursor(terminal, left_marker)
        assert tap.acked(gate)
        watcher = WebSocket(url, query_session(operator))
        try:
            watcher.subscribe(right, targets[right])
            watcher.input(right, targets[right], b"u")
            terminal.until(right_updated.encode(), baseline)
            assert visible_cursor(terminal, left_marker) == left_position
        finally:
            watcher.socket.close()

        offset = len(terminal.data)
        os.write(terminal.fd, NEXT)
        terminal.until(f"input {right[:8]}".encode(), offset)
        terminal.until(right_updated.encode(), offset)
        right_position = visible_cursor(terminal, right_updated)
        assert right_position != left_position

        offset = len(terminal.data)
        resize(terminal.fd, *SMALLER)
        terminal.until(right_updated.encode(), offset)
        assert visible_cursor(terminal, right_updated, SMALLER)[0] != right_position[0]

        for command, label in ((b"h", "HIDE"), (b"c", "CLIP")):
            offset = len(terminal.data)
            os.write(terminal.fd, command)
            terminal.until((label + right_suffix).encode(), offset)
            observe_for(terminal, 0.065)
            assert screen(terminal.data, SMALLER)["cursorHidden"]
        os.write(terminal.fd, QUIT)
        restored(terminal, baseline, attrs, 0, owned=True)
    print("ok real active cursor followed selection and resize, survived background updates, and hid out of bounds", flush=True)
    print("ok physical output backpressure kept both the active cursor and its exact projection ACK pending", flush=True)


def inverse_cells(frame):
    return [[x, y] for y, row in enumerate(frame["inverse"]) for x, inverse in enumerate(row) if inverse]


def fallback(soda, tap, group, control, url, operator, token, root):
    tab, targets, projects = group
    left, right = order(control, tab)
    edit(url, operator, {"op": "focus_pane", "pane_id": left})
    with operate(soda, tap, tab, login(url, token), root, cursor=0) as (terminal, attrs, baseline, first):
        painted(tap, terminal, left, targets, projects, first, baseline)
        offset = baseline
        for index, pane in enumerate((left, right)):
            if index:
                offset = len(terminal.data)
                os.write(terminal.fd, NEXT)
                focused(terminal, pane, projects, offset)
            observe_for(terminal, 0.065)
            frame = screen(terminal.data, DIMENSIONS)
            assert inverse_cells(frame) == [locate(frame, projects[pane].name.upper())]
            assert SHOW not in terminal.data[offset:] and HIDE not in terminal.data[offset:]
        os.write(terminal.fd, QUIT)
        end = restored(terminal, baseline, attrs, 0, owned=True, leave=b"\x1b[?1049l")
        assert SHOW not in terminal.data[baseline:end] and HIDE not in terminal.data[baseline:end]
    with viewer(soda, tap, tab, targets, projects, login(url, token), root / "readonly.pid") as (
            terminal, attrs, baseline, _first):
        frame = screen(terminal.data, DIMENSIONS)
        assert frame["cursorHidden"] and not inverse_cells(frame)
        os.write(terminal.fd, QUIT)
        restored(terminal, baseline, attrs, 0, owned=False)
    print("ok unknown outer mode inverted only the selected cell without claiming the cursor; read-only stayed clear", flush=True)


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-native-tab-cursor-") as directory, ExitStack() as stack:
        root = Path(directory)
        program = root / "inner"
        program.write_text(INNER_WITH_CURSOR)
        program.chmod(0o700)
        env = {"PATH": "/usr/bin:/bin", "HOME": directory, "TMPDIR": directory, "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(root / "state", env, root))
        operator = login(url, token)
        control = WebSocket(url, query_session(operator))
        stack.callback(control.socket.close)
        tap = stack.enter_context(reconnect_tap(url))
        tap.idle_timeout = 25
        for test in (native, fallback):
            workspace = root / test.__name__
            workspace.mkdir()
            tab = make_tab(workspace, url, operator, control, program, 2)
            test(soda, tap, tab, control, url, operator, token, root)


if __name__ == "__main__":
    main(str(Path(sys.argv[1]).resolve(strict=True)))
