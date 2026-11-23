"""Observe tab commands across a real local client, kernel TTY and server state."""
from contextlib import contextmanager
import fcntl
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import termios
import time

from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_input import create_pane, start_probe
from smoke_terminal_tab import INNER
from native_ws import WebSocket
from smoke_terminal_viewer import OPEN, RESTORE, fixture, login, management_tap, query_session

NEXT = b"\x02n"
PREVIOUS = b"\x02p"


def document(url, cookie):
    status, _, response = fixture.http(url, "GET", "/api/v1/state", cookie=cookie)
    assert status == 200
    return response["snapshot"]


def active(url, cookie, tab):
    return document(url, cookie)["focus"]["tab_id"] == tab


def started(terminal, marker):
    start = start_probe(terminal)
    terminal.until(OPEN, start)
    terminal.until(marker, start)
    return start


def received(project):
    return (project / "received").read_bytes()


def inner_sockets(pid):
    goal = Path(f"/proc/{pid}/fd")
    try:
        return {target for path in goal.iterdir()
                if (target := os.readlink(path)).startswith("socket:[")}
    except FileNotFoundError:
        return set()


@contextmanager
def blocked_output(pid_file, terminal, command):
    pid = int(pid_file.read_text())
    original = inner_sockets(pid)
    assert len(original) >= 2
    fd = os.open(os.readlink(f"/proc/{pid}/fd/1"), os.O_RDWR | os.O_NOCTTY)
    try:
        termios.tcflow(fd, termios.TCOOFF)
        os.write(terminal.fd, command)
        try:
            def changed():
                current = inner_sockets(pid)
                return len(current) == len(original) and current != original
            fixture.until(changed, timeout=2)
            yield fd
        finally:
            termios.tcflow(fd, termios.TCOON)
    finally:
        os.close(fd)


def wait_tty_input_drained(fd):
    fixture.until(lambda: struct.unpack("i", fcntl.ioctl(fd, termios.FIONREAD, bytes(4)))[0] == 0)


def show_tab(terminal, after, url, cookie, tab, project):
    terminal.until(project.name.upper().encode(), after)
    fixture.until(lambda: active(url, cookie, tab))


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-tui-tab-navigation-") as directory:
        root = Path(directory)
        env = {"PATH": "/usr/bin:/bin", "HOME": directory, "LANG": "C.UTF-8", "TERM": "xterm-256color"}
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        state = root / "state"
        folders = [root / label for label in ("alpha", "bravo", "charlie")]
        for project in folders:
            project.mkdir()
        with fixture.server(state, env, root) as (server, url, token):
            cookie = login(url, token)
            create_pane(url, cookie, folders[0], program)
            [workspace] = document(url, cookie)["workspaces"]
            for project in folders[1:]:
                edit(url, cookie, {"op":"add_tab","workspace_id":workspace["id"],
                                  "cwd":str(project), "shell":str(program)})
            [workspace] = document(url, cookie)["workspaces"]
            tabs = [tab["id"] for tab in workspace["tabs"]]
            panes = [tab["panes"][0]["id"] for tab in workspace["tabs"]]
            runs = [pane_run(url, cookie, pane) for pane in panes]
            edit(url, cookie, {"op":"focus_pane", "pane_id":panes[0]})
            args = ["--state-dir", str(state)]
            viewer = root / "viewer.pid"
            with outer(soda, args, viewer, root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, b"ALPHA")
                offset = len(terminal.data)
                with blocked_output(viewer, terminal, NEXT) as slave:
                    os.write(terminal.fd, b"BEFORE_DRAW" + b"\x1b[200~PASTE_BEFORE\x1b[201~")
                    wait_tty_input_drained(slave)
                    assert active(url, cookie, tabs[0])
                    assert all(received(project) == b"" for project in folders)
                show_tab(terminal, offset, url, cookie, tabs[1], folders[1])
                os.write(terminal.fd, b"AFTER_DRAW")
                fixture.until(lambda: received(folders[1]) == b"AFTER_DRAW")
                assert received(folders[0]) == b"" and received(folders[2]) == b""
                print("ok old and new runs received no input while the new outer frame was physically blocked", flush=True)

                for chord, index in [(PREVIOUS, 0), (PREVIOUS, 2), (NEXT, 0), (b"\x022", 1)]:
                    offset = len(terminal.data)
                    os.write(terminal.fd, chord)
                    show_tab(terminal, offset, url, cookie, tabs[index], folders[index])
                os.write(terminal.fd, b"\x029")
                time.sleep(0.15)
                os.write(terminal.fd, b"STILL")
                fixture.until(lambda: received(folders[1]) == b"AFTER_DRAWSTILL")
                assert active(url, cookie, tabs[1])
                assert [pane_run(url, cookie, pane) for pane in panes] == runs
                leave(terminal, start, attrs)
            print("ok relative and numeric tab selections wrapped, kept run IDs and ignored a missing index", flush=True)

            with outer(soda, args, root / "again.pid", root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, b"BRAVO")
                assert active(url, cookie, tabs[1])
                leave(terminal, start, attrs)

            with management_tap(url) as tap:
                explicit = ["tui", "--input", "--url", tap.url, "--tab", tabs[0]]
                with outer(soda, explicit, root / "fixed.pid", root,
                           dict(env, SODA_SESSION=query_session(cookie))) as (terminal, attrs):
                    os.write(terminal.fd, b"\n")
                    start = started(terminal, b"ALPHA")
                    fixture.until(lambda: any(command.get("method") == "pane_ack" and
                                              command["params"]["run_id"] == runs[0]
                                              for command in tap.commands))
                    os.write(terminal.fd, NEXT)
                    os.write(terminal.fd, b"FIXED_TAB")
                    fixture.until(lambda: received(folders[0]) == b"FIXED_TAB")
                    assert active(url, cookie, tabs[1])
                    leave(terminal, start, attrs)
            print("ok a later default TUI opened the saved tab and explicit tabs kept their scope", flush=True)

            control = WebSocket(url, query_session(cookie))
            try:
                edit(url, cookie, {"op":"focus_pane", "pane_id":panes[2]})
                code, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{panes[2]}/stop",
                                           cookie=cookie, extra_headers={
                                               "soda-connection-id":control.connection, "soda-run-id":runs[2],
                                           })
                assert code == 200
            finally:
                control.socket.close()
            with outer(soda, args, root / "stopped.pid", root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, b"no running pane")
                offset = len(terminal.data)
                os.write(terminal.fd, PREVIOUS)
                try:
                    show_tab(terminal, offset, url, cookie, tabs[1], folders[1])
                except AssertionError as error:
                    raise AssertionError("tab navigation was unavailable on a saved tab without a running pane") from error
                leave(terminal, start, attrs)
            code, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{panes[2]}/start", cookie=cookie)
            assert code == 200
            assert pane_run(url, cookie, panes[2]) != runs[2]
            print("ok the normal TUI navigated from a stopped tab without forwarding its keys", flush=True)

            viewer = root / "deleted.pid"
            with outer(soda, args, viewer, root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, b"BRAVO")
                with blocked_output(viewer, terminal, NEXT) as slave:
                    os.write(terminal.fd, b"BEFORE_REMOVAL")
                    wait_tty_input_drained(slave)
                    edit(url, cookie, {"op":"close_tab","tab_id":tabs[2],"expected_pane_ids":[panes[2]]})
                end = terminal.until(RESTORE, start)
                terminal.until(b"VIEWER_STATUS_1", end)
                assert termios.tcgetattr(terminal.fd) == attrs
                assert received(folders[2]) == b""
                assert received(folders[1]) == b"AFTER_DRAWSTILL"
                assert pane_run(url, cookie, panes[1]) == runs[1]
            print("ok deleting a target during the blocked switch restored the outer terminal without input", flush=True)

            viewer = root / "shutdown.pid"
            with outer(soda, args, viewer, root, env) as (terminal, attrs):
                os.write(terminal.fd, b"\n")
                start = started(terminal, b"BRAVO")
                with blocked_output(viewer, terminal, PREVIOUS) as slave:
                    os.write(terminal.fd, b"BEFORE_AUTH_END")
                    wait_tty_input_drained(slave)
                    server.terminate()
                end = terminal.until(RESTORE, start)
                terminal.until(b"VIEWER_STATUS_", end)
                assert termios.tcgetattr(terminal.fd) == attrs
                assert received(folders[0]) == b"FIXED_TAB"
                assert received(folders[1]) == b"AFTER_DRAWSTILL"
                assert server.wait(timeout=12) == 0
            print("ok server shutdown during a blocked switch revoked the view and preserved the outer terminal", flush=True)


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    if len(sys.argv) == 3 and sys.argv[2] == "--isolated":
        subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
        main(binary)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
                        str(Path(__file__).resolve()), binary, "--isolated"], check=True)
