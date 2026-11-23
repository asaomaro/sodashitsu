"""Observe Linux pane zoom through a real terminal, native state and running PTYs."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import termios

from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_input import create_pane
from smoke_terminal_tab import INNER
from smoke_terminal_tab_navigation import blocked_output, document, received, started, wait_tty_input_drained
from smoke_terminal_viewer import RESTORE, fixture, login, screen

ZOOM = b"\x02z"
EARLY = b"BEFORE_ACK\x1b[200~PASTE_BEFORE_ACK\x1b[201~"


def send_when_ready(terminal, project, value):
    before = received(project)
    for attempt in range(8):
        os.write(terminal.fd, value)
        try:
            fixture.until(lambda: received(project) != before, timeout=0.30)
        except AssertionError:
            if attempt == 7:
                raise
        else:
            assert received(project) == before + value
            return


def state_tab(url, cookie):
    [workspace] = document(url, cookie)["workspaces"]
    [tab] = workspace["tabs"]
    return tab


def finish_after_failure(terminal, start, attrs):
    end = terminal.until(RESTORE, start, forbidden=b"Reconnecting to the same tab")
    terminal.until(b"VIEWER_STATUS_", end)
    assert termios.tcgetattr(terminal.fd) == attrs


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-tui-zoom-") as directory:
        root = Path(directory)
        env = {"PATH": "/usr/bin:/bin", "HOME": directory, "LANG": "C.UTF-8", "TERM": "xterm-256color",
               "XDG_STATE_HOME": directory}
        state = root / "sodashitsu-rust"
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        alpha, beta = root / "alpha", root / "beta"
        alpha.mkdir()
        beta.mkdir()
        with fixture.server(state, env, root) as (server, url, token):
            cookie = login(url, token)
            left, left_run = create_pane(url, cookie, alpha, program)
            right = edit(url, cookie, {"op": "split_pane", "pane_id": left, "direction": "right",
                                      "ratio": 0.5, "cwd": str(beta), "shell": str(program)})["pane_id"]
            right_run = pane_run(url, cookie, right)
            edit(url, cookie, {"op": "focus_pane", "pane_id": left})
            original = state_tab(url, cookie)
            tab = original["id"]
            args = ["--state-dir", str(state)]
            viewer = root / "zoom.pid"
            with outer(soda, [], viewer, root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, b"ALPHA")
                end = terminal.until(b"BETA", start)
                send_when_ready(terminal, alpha, b"L")
                os.write(terminal.fd, b"\x02\t")
                end = terminal.until(f"input {right[:8]}".encode(), end)
                terminal.until(b"BETA", end)
                send_when_ready(terminal, beta, b"P")
                end = len(terminal.data)
                with blocked_output(viewer, terminal, ZOOM) as slave:
                    assert state_tab(url, cookie)["zoomed_pane_id"] == right
                    os.write(terminal.fd, EARLY)
                    wait_tty_input_drained(slave)
                    assert received(alpha) == b"L" and received(beta) == b"P"
                zoomed = terminal.until(b"BETA", end)
                assert not any("ALPHA" in line for line in screen(terminal.data[:zoomed])["lines"])
                send_when_ready(terminal, beta, b"Z")
                assert state_tab(url, cookie)["focused_pane_id"] == right
                print("ok zoom painted only the selected pane and discarded keys and paste before its first ACK", flush=True)

                with blocked_output(viewer, terminal, ZOOM) as slave:
                    restored = state_tab(url, cookie)
                    assert restored["zoomed_pane_id"] is None and restored["layout"] == original["layout"]
                    os.write(terminal.fd, EARLY)
                    wait_tty_input_drained(slave)
                    assert received(alpha) == b"L" and received(beta) == b"PZ"
                full = terminal.until(b"BETA", zoomed)
                assert any("ALPHA" in line for line in screen(terminal.data[:full])["lines"])
                send_when_ready(terminal, beta, b"R")
                assert [pane_run(url, cookie, pane) for pane in (left, right)] == [left_run, right_run]
                assert state_tab(url, cookie)["focused_pane_id"] == right
                leave(terminal, start, attrs)
                print("ok unzoom restored both panes, retained the selected run and preserved both original PTYs", flush=True)

            for noun, target in (("pane", right), ("tab", tab)):
                fixed = ["tui", "--input", *args, "--" + noun, target]
                with outer(soda, fixed, root / f"fixed-{noun}.pid", root, env) as (terminal, attrs):
                    os.write(terminal.fd, b"\n")
                    start = started(terminal, b"BETA")
                    send_when_ready(terminal, beta, b"F")
                    os.write(terminal.fd, ZOOM)
                    send_when_ready(terminal, beta, b"K")
                    assert state_tab(url, cookie)["zoomed_pane_id"] is None
                    leave(terminal, start, attrs)
            assert received(beta) == b"PZRFKFK"
            print("ok explicitly selected pane and tab ignored the zoom chord and kept ordinary input", flush=True)

            viewer = root / "removed.pid"
            with outer(soda, args, viewer, root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, b"BETA")
                send_when_ready(terminal, beta, b"D")
                with blocked_output(viewer, terminal, ZOOM) as slave:
                    os.write(terminal.fd, EARLY)
                    wait_tty_input_drained(slave)
                    edit(url, cookie, {"op": "close_pane", "pane_id": right})
                finish_after_failure(terminal, start, attrs)
                assert received(beta) == b"PZRFKFKD"
                assert pane_run(url, cookie, left) == left_run
            print("ok removing the selected pane while zoom was drawing restored the TTY and preserved the sibling", flush=True)

            viewer = root / "shutdown.pid"
            with outer(soda, args, viewer, root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, b"ALPHA")
                send_when_ready(terminal, alpha, b"S")
                with blocked_output(viewer, terminal, ZOOM) as slave:
                    os.write(terminal.fd, EARLY)
                    wait_tty_input_drained(slave)
                    server.terminate()
                finish_after_failure(terminal, start, attrs)
                assert received(alpha) == b"LS" and server.wait(timeout=12) == 0
            print("ok server shutdown during the replacement draw restored the TTY without retrying zoom or input", flush=True)


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    if len(sys.argv) == 3 and sys.argv[2] == "--isolated":
        subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
        main(binary)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
                        str(Path(__file__).resolve()), binary, "--isolated"], check=True)
