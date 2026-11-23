"""Observe current waiting counts alongside a real local terminal and agent reports."""
from contextlib import ExitStack
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from smoke_agent_extra_detection import output, with_socket
from smoke_notification_state import begin_report
from smoke_terminal_cycle import edit, stop
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_navigation import document, inner_sockets, received, started
from smoke_terminal_viewer import fixture, login, screen
from smoke_terminal_workspace_navigation import open_picker
from smoke_terminal_zoom import send_when_ready
from smoke_web_preview_registration import pane

WAITING = b"waiting 1 / input "


def ready_tab(url, cookie, pid, cwd, program):
    result = edit(url, cookie, {"op": "add_tab", "workspace_id": pid, "cwd": str(cwd), "shell": str(program)})
    return result["tab_id"], result["pane_id"]


def wait_heading(terminal, after, waiting):
    prefix = WAITING if waiting else b"\x1b[2Kinput "
    seen = terminal.until(prefix, after)
    end = terminal.until(b"\x1b8", seen)
    return end, screen(terminal.data[:end])


def main(soda, cli):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-tui-waiting-") as directory, ExitStack() as stack:
        root = Path(directory)
        state = root / "sodashitsu-rust"
        alpha, beta, receipts = [root / name for name in ("alpha", "beta", "receipts")]
        for path in (alpha, beta, receipts):
            path.mkdir()
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        env = {"PATH": "/usr/bin:/bin", "HOME": directory, "LANG": "C.UTF-8", "TERM": "xterm-256color",
               "XDG_STATE_HOME": directory, "SODA_FIXTURE_RECEIPTS": str(receipts)}
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        act = with_socket(url, cookie)
        stack.callback(act.socket.close)
        alpha_shell, alpha_target = pane(stack, url, token, alpha)
        beta_shell, beta_target = pane(stack, url, token, beta)
        alpha_tab, alpha_pane = ready_tab(url, cookie, alpha_target["workspace_id"], alpha, program)
        _, beta_pane = ready_tab(url, cookie, beta_target["workspace_id"], beta, program)
        edit(url, cookie, {"op": "focus_pane", "pane_id": alpha_pane})
        original = {pend: pane_run(url, cookie, pend) for pend in (alpha_pane, beta_pane)}

        viewer = root / "main.pid"
        with outer(soda, [], viewer, root, env) as (terminal, attrs):
            os.write(terminal.fd, b"\n")
            start = started(terminal, marker(alpha_pane))
            terminal.until(b"\x1b[?25h", start)
            send_when_ready(terminal, receipts / alpha_pane, b"A")
            previous = screen(terminal.data)
            assert "waiting" not in previous["lines"][0]
            pid = int(viewer.read_text())
            sockets = inner_sockets(pid)
            assert len(sockets) >= 2
            offset = len(terminal.data)
            begin_report(cli, alpha, alpha_shell, alpha_target, True, False)
            end, active = wait_heading(terminal, offset, True)
            assert active["lines"][0].startswith(f"waiting 1 / input {alpha_pane[:8]}")
            assert active["lines"][1:] == previous["lines"][1:]
            assert active["cursor"] == previous["cursor"] and active["cursorHidden"] == previous["cursorHidden"]
            assert inner_sockets(pid) == sockets
            send_when_ready(terminal, receipts / alpha_pane, b"B")

            output(alpha_shell, alpha_target, ":\n")
            end, cleared = wait_heading(terminal, end, False)
            assert "waiting" not in cleared["lines"][0]
            assert cleared["lines"][1:] == previous["lines"][1:]
            assert received(receipts / alpha_pane) == b"AB"
            print("ok real agent waiting and release updated only the heading on the existing terminal connection", flush=True)

            begin_report(cli, alpha, alpha_shell, alpha_target, False, False)
            end, _ = wait_heading(terminal, end, True)
            end = open_picker(terminal, ["alpha", "beta"])
            os.write(terminal.fd, b"2")
            end = terminal.until(marker(beta_pane), end)
            send_when_ready(terminal, receipts / beta_pane, b"C")
            focused = document(url, cookie)["focus"]
            assert focused["workspace_id"] == beta_target["workspace_id"]
            rows = screen(terminal.data)["lines"]
            assert rows[0].startswith(f"input {beta_pane[:8]}")
            assert "waiting" not in rows[0]
            print("ok switching workspaces cleared the old watch count and kept the new run interactive", flush=True)

            begin_report(cli, beta, beta_shell, beta_target, True, False)
            end, beta_view = wait_heading(terminal, end, True)
            assert beta_view["lines"][0].startswith(f"waiting 1 / input {beta_pane[:8]}")
            stop(url, cookie, act, (beta_target["pane_id"], beta_target["run_id"]))
            _, cleared = wait_heading(terminal, end, False)
            assert cleared["lines"][0].startswith(f"input {beta_pane[:8]}")
            assert {pend: pane_run(url, cookie, pend) for pend in original} == original
            print("ok a waiting run on another tab cleared on stop and did not alter either displayed run", flush=True)

            end = open_picker(terminal, ["alpha", "beta"])
            os.write(terminal.fd, b"1")
            end = terminal.until(marker(alpha_pane), end)
            _, current = wait_heading(terminal, end, True)
            assert current["lines"][0].startswith(f"waiting 1 / input {alpha_pane[:8]}")
            leave(terminal, start, attrs)

        args = ["--state-dir", str(state)]
        fixed = ["tui", "--input", *args, "--tab", alpha_tab]
        with outer(soda, fixed, root / "fixed.pid", root, env) as (terminal, attrs):
            os.write(terminal.fd, b"\n")
            start = started(terminal, marker(alpha_pane))
            send_when_ready(terminal, receipts / alpha_pane, b"F")
            assert "waiting" not in screen(terminal.data)["lines"][0]
            leave(terminal, start, attrs)
        with outer(soda, args, root / "again.pid", root, env) as (terminal, attrs):
            os.write(terminal.fd, b"\n")
            start = started(terminal, marker(alpha_pane))
            _, current = wait_heading(terminal, start, True)
            assert current["lines"][0].startswith(f"waiting 1 / input {alpha_pane[:8]}")
            leave(terminal, start, attrs)
        print("ok a new normal attachment read its own live watch and an explicit tab kept its own display", flush=True)


if __name__ == "__main__":
    binaries = [str(Path(value).resolve(strict=True)) for value in sys.argv[1:3]]
    if len(sys.argv) == 4 and sys.argv[3] == "--isolated":
        subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
        main(*binaries)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
                        str(Path(__file__).resolve()), *binaries, "--isolated"], check=True)
