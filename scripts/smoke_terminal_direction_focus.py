"""Observe directional focus, saved selection and input through real Linux TTYs."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_input import create_pane
from smoke_terminal_pane_split import INNER, before_draw, marker
from smoke_terminal_tab_navigation import received, started
from smoke_terminal_viewer import fixture, login, suspended_output
from smoke_terminal_zoom import ZOOM, finish_after_failure, send_when_ready, state_tab

LEFT = b"\x02h"
DOWN = b"\x02j"
UP = b"\x02k"
RIGHT = b"\x02\x1b[108u"


def split(url, cookie, anchor, direction, program, project):
    return edit(url, cookie, {"op": "split_pane", "pane_id": anchor, "direction": direction,
                              "ratio": 0.5, "cwd": str(project), "shell": str(program)})["pane_id"]


def selected(url, cookie, terminal, pane, after=0):
    end = terminal.until(f"input {pane[:8]}".encode(), after)
    fixture.until(lambda: state_tab(url, cookie)["focused_pane_id"] == pane)
    return end


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-tui-direction-focus-") as directory:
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
            left, _ = create_pane(url, cookie, project, program)
            upper = split(url, cookie, left, "right", program, project)
            lower = split(url, cookie, upper, "down", program, project)
            panes = (left, upper, lower)
            runs = [pane_run(url, cookie, pane) for pane in panes]
            edit(url, cookie, {"op": "focus_pane", "pane_id": left})
            tab_id = state_tab(url, cookie)["id"]
            viewer = root / "viewer.pid"
            with outer(soda, [], viewer, root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, marker(left))
                terminal.until(marker(lower), start)
                send_when_ready(terminal, receipts / left, b"L")
                offset = len(terminal.data)
                with suspended_output(viewer) as slave:
                    os.write(terminal.fd, RIGHT)
                    before_draw(slave, terminal, receipts, {left: b"L", upper: b"", lower: b""})
                    assert state_tab(url, cookie)["focused_pane_id"] == left
                selected(url, cookie, terminal, upper, offset)
                send_when_ready(terminal, receipts / upper, b"R")
                assert received(receipts / left) == b"L" and received(receipts / lower) == b""
                print("ok directional focus withheld input and saved selection after the physical redraw", flush=True)

                for command, pane, value in ((DOWN, lower, b"D"), (UP, upper, b"U"), (LEFT, left, b"A")):
                    offset = len(terminal.data)
                    os.write(terminal.fd, command)
                    selected(url, cookie, terminal, pane, offset)
                    send_when_ready(terminal, receipts / pane, value)
                os.write(terminal.fd, LEFT)
                send_when_ready(terminal, receipts / left, b"EDGE")
                assert state_tab(url, cookie)["focused_pane_id"] == left
                assert received(receipts / lower) == b"D" and received(receipts / upper) == b"RU"
                print("ok left, down, up and right chose the nearest split without wrapping at the edge", flush=True)

                offset = len(terminal.data)
                os.write(terminal.fd, ZOOM)
                fixture.until(lambda: state_tab(url, cookie)["zoomed_pane_id"] == left)
                terminal.until(marker(left), offset)
                send_when_ready(terminal, receipts / left, b"Z")
                os.write(terminal.fd, RIGHT)
                send_when_ready(terminal, receipts / left, b"STAY")
                assert state_tab(url, cookie)["zoomed_pane_id"] == left
                offset = len(terminal.data)
                os.write(terminal.fd, ZOOM)
                fixture.until(lambda: state_tab(url, cookie)["zoomed_pane_id"] is None)
                terminal.until(marker(lower), offset)
                send_when_ready(terminal, receipts / left, b"N")
                offset = len(terminal.data)
                os.write(terminal.fd, RIGHT)
                selected(url, cookie, terminal, upper, offset)
                leave(terminal, start, attrs)
            print("ok the zoomed pane retained focus and unzoom restored directional navigation", flush=True)

            args = ["--state-dir", str(state)]
            with outer(soda, args, root / "again.pid", root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, marker(upper))
                selected(url, cookie, terminal, upper, start)
                send_when_ready(terminal, receipts / upper, b"P")
                leave(terminal, start, attrs)
            assert [pane_run(url, cookie, pane) for pane in panes] == runs
            print("ok reopening the tab restored the saved directional selection and the same run", flush=True)

            fixed = ["tui", "--input", *args, "--tab", tab_id]
            with outer(soda, fixed, root / "fixed.pid", root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, marker(lower))
                send_when_ready(terminal, receipts / upper, b"F")
                os.write(terminal.fd, DOWN)
                send_when_ready(terminal, receipts / upper, b"K")
                offset = len(terminal.data)
                os.write(terminal.fd, b"\x02\t")
                terminal.until(f"input {lower[:8]}".encode(), offset)
                send_when_ready(terminal, receipts / lower, b"C")
                assert state_tab(url, cookie)["focused_pane_id"] == upper
                leave(terminal, start, attrs)
            print("ok explicit tab ignored directional focus but retained ordinary pane cycling", flush=True)

            edit(url, cookie, {"op": "focus_pane", "pane_id": left})
            viewer = root / "changed.pid"
            with outer(soda, args, viewer, root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, marker(lower))
                send_when_ready(terminal, receipts / left, b"V")
                delivered = {left: b"LAEDGEZSTAYNV", upper: b"RUPFK", lower: b"DC"}
                with suspended_output(viewer) as slave:
                    os.write(terminal.fd, RIGHT)
                    before_draw(slave, terminal, receipts, delivered)
                    edit(url, cookie, {"op": "zoom_pane", "pane_id": lower, "enabled": True})
                finish_after_failure(terminal, start, attrs)
                assert state_tab(url, cookie)["zoomed_pane_id"] == lower
                assert state_tab(url, cookie)["focused_pane_id"] == lower
                assert [pane_run(url, cookie, pane) for pane in panes] == runs
                for pane, value in delivered.items():
                    assert received(receipts / pane) == value
            print("ok a newer zoom during directional redraw preserved all runs and returned to the original TTY", flush=True)


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    if len(sys.argv) == 3 and sys.argv[2] == "--isolated":
        subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
        main(binary)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
                        str(Path(__file__).resolve()), binary, "--isolated"], check=True)
