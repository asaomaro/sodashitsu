"""Observe new terminal splits and input ownership through real Linux TTYs."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_input import create_pane
from smoke_terminal_tab_navigation import blocked_output, received, started, wait_tty_input_drained
from smoke_terminal_viewer import fixture, login
from smoke_terminal_zoom import EARLY, ZOOM, finish_after_failure, send_when_ready, state_tab

RIGHT = b"\x02v"
DOWN = b"\x02\x1b[45u"
INNER = """#!/usr/bin/python3
import os
from pathlib import Path
import tty

pane = os.environ["SODA_PANE_ID"]
record = Path(os.environ["SODA_FIXTURE_RECEIPTS"]) / pane
record.mkdir(mode=0o700, exist_ok=True)
(record / "cwd").write_text(str(Path.cwd()))
tty.setraw(0)
fd = os.open(record / "received", os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o600)
os.write(1, ("READY_" + pane[:8]).encode())
while data := os.read(0, 8192):
    os.write(fd, data)
"""


def marker(pane):
    return b"READY_" + pane[:8].encode()


def before_draw(slave, terminal, receipts, delivered):
    os.write(terminal.fd, EARLY)
    wait_tty_input_drained(slave)
    for pane, expected in delivered.items():
        assert received(receipts / pane) == expected


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-tui-pane-split-") as directory:
        root = Path(directory)
        state = root / "sodashitsu-rust"
        project = root / "project"
        receipts = root / "receipts"
        project.mkdir()
        receipts.mkdir()
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        env = {"PATH": "/usr/bin:/bin", "HOME": directory, "LANG": "C.UTF-8", "TERM": "xterm-256color",
               "XDG_STATE_HOME": directory, "SODA_FIXTURE_RECEIPTS": str(receipts)}
        with fixture.server(state, env, root) as (_, url, token):
            cookie = login(url, token)
            left, left_run = create_pane(url, cookie, project, program)
            viewer = root / "viewer.pid"
            with outer(soda, [], viewer, root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, marker(left))
                send_when_ready(terminal, receipts / left, b"L")
                offset = len(terminal.data)
                with blocked_output(viewer, terminal, RIGHT) as slave:
                    split = state_tab(url, cookie)
                    right = split["focused_pane_id"]
                    assert right != left and len(split["panes"]) == 2
                    assert split["layout"]["direction"] == "right"
                    assert split["layout"]["first"]["pane_id"] == left
                    assert split["layout"]["second"]["pane_id"] == right
                    right_run = pane_run(url, cookie, right)
                    fixture.until((receipts / right / "received").is_file)
                    before_draw(slave, terminal, receipts, {left: b"L", right: b""})
                terminal.until(marker(right), offset)
                send_when_ready(terminal, receipts / right, b"R")
                assert (receipts / right / "cwd").read_text() == str(project)
                assert pane_run(url, cookie, left) == left_run
                print("ok right split acquired a new run in the saved directory after real redraw and ACK", flush=True)

                offset = len(terminal.data)
                os.write(terminal.fd, ZOOM)
                fixture.until(lambda: state_tab(url, cookie)["zoomed_pane_id"] == right)
                terminal.until(marker(right), offset)
                send_when_ready(terminal, receipts / right, b"Z")
                offset = len(terminal.data)
                with blocked_output(viewer, terminal, DOWN) as slave:
                    split = state_tab(url, cookie)
                    down = split["focused_pane_id"]
                    latest = split["layout"]["second"]
                    assert down not in (left, right) and len(split["panes"]) == 3
                    assert split["zoomed_pane_id"] is None and latest["direction"] == "down"
                    assert latest["first"]["pane_id"] == right and latest["second"]["pane_id"] == down
                    down_run = pane_run(url, cookie, down)
                    fixture.until((receipts / down / "received").is_file)
                    before_draw(slave, terminal, receipts, {left: b"L", right: b"RZ", down: b""})
                terminal.until(marker(down), offset)
                send_when_ready(terminal, receipts / down, b"D")
                assert (receipts / down / "cwd").read_text() == str(project)
                assert pane_run(url, cookie, left) == left_run and pane_run(url, cookie, right) == right_run
                leave(terminal, start, attrs)
                print("ok down split restored the complete layout from zoom and selected only the new PTY", flush=True)

            args = ["--state-dir", str(state)]
            previous = state_tab(url, cookie)
            for noun, target in (("tab", previous["id"]), ("pane", down)):
                fixed = ["tui", "--input", *args, "--" + noun, target]
                with outer(soda, fixed, root / f"fixed-{noun}.pid", root, env) as (terminal, attrs):
                    os.write(terminal.fd, b"\n")
                    start = started(terminal, marker(down))
                    send_when_ready(terminal, receipts / down, b"F")
                    os.write(terminal.fd, RIGHT + DOWN)
                    send_when_ready(terminal, receipts / down, b"K")
                    assert state_tab(url, cookie) == previous
                    leave(terminal, start, attrs)
            print("ok fixed pane and tab kept their scope when split chords were pressed", flush=True)

            with outer(soda, args, root / "missing.pid", root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, marker(down))
                send_when_ready(terminal, receipts / down, b"M")
                moved = root / "project-moved"
                project.rename(moved)
                try:
                    os.write(terminal.fd, RIGHT + EARLY)
                    finish_after_failure(terminal, start, attrs)
                finally:
                    moved.rename(project)
                assert state_tab(url, cookie) == previous
                assert received(receipts / down) == b"DFKFKM"
                assert pane_run(url, cookie, down) == down_run
            print("ok missing saved directory gave no new pane or input and restored the real TTY", flush=True)

            viewer = root / "removed.pid"
            with outer(soda, args, viewer, root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, marker(down))
                send_when_ready(terminal, receipts / down, b"E")
                delivered = {left: b"L", right: b"RZ", down: b"DFKFKME"}
                with blocked_output(viewer, terminal, RIGHT) as slave:
                    split = state_tab(url, cookie)
                    new = split["focused_pane_id"]
                    assert new not in (left, right, down)
                    fixture.until((receipts / new / "received").is_file)
                    before_draw(slave, terminal, receipts, {**delivered, new: b""})
                    edit(url, cookie, {"op": "close_pane", "pane_id": new})
                finish_after_failure(terminal, start, attrs)
                assert received(receipts / new) == b""
                assert [pane_run(url, cookie, item) for item in (left, right, down)] == [left_run, right_run, down_run]
                for pane, expected in delivered.items():
                    assert received(receipts / pane) == expected
            print("ok removing the new split during redraw delivered no input and retained all earlier runs", flush=True)


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    if len(sys.argv) == 3 and sys.argv[2] == "--isolated":
        subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
        main(binary)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
                        str(Path(__file__).resolve()), binary, "--isolated"], check=True)
