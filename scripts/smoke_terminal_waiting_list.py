"""Observe selected live waiting rows, focus, and input fences on real Linux PTYs."""
from contextlib import ExitStack
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from smoke_agent_extra_detection import output, with_socket
from smoke_notification_state import begin_report
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_tab_navigation import document, inner_sockets, received, started, wait_tty_input_drained
from smoke_terminal_viewer import COLUMNS, ROWS, fixture, login, resize, suspended_output
from smoke_terminal_waiting_notices import ready_tab
from smoke_terminal_zoom import send_when_ready
from smoke_web_preview_registration import pane

OPEN_LIST = b"\x02O"
HEADING = b"Waiting for input "
CLEAR = b"\x1b[2J"
PROBE = b"background-check"
PAINT = b"\x1b[2;1HWAIT_BACKGROUND"
EARLY = b"EARLY\r\x1b[200~PASTE\x1b[201~"


def focused(url, cookie):
    return document(url, cookie)["focus"]["pane_id"]


def row_drawn(terminal, label, after):
    row = terminal.until(label, terminal.until(HEADING + b"(1)", after))
    footer = terminal.until(b"Up/Down  Enter opens  Esc closes", row)
    time.sleep(.025)
    return footer


def main(soda, cli):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-native-waiting-list-") as directory, ExitStack() as stack:
        root = Path(directory)
        project, receipts = [root / name for name in ("work", "receipts")]
        project.mkdir()
        receipts.mkdir()
        program = root / "inner"
        program.write_text(INNER.replace(
            "    os.write(fd, data)",
            f"    if data == {PROBE!r}:\n"
            f"        os.write(1, {PAINT!r})\n"
            "        continue\n"
            "    os.write(fd, data)",
        ))
        program.chmod(0o700)
        state = root / "sodashitsu-rust"
        env = {"PATH": "/usr/bin:/bin", "HOME": directory, "LANG": "C.UTF-8",
               "TERM": "xterm-256color", "XDG_STATE_HOME": directory,
               "SODA_FIXTURE_RECEIPTS": str(receipts)}
        _, url, token = stack.enter_context(fixture.server(state, env, root))
        cookie = login(url, token)
        sender = with_socket(url, cookie)
        stack.callback(sender.socket.close)
        author, target = pane(stack, url, token, project)
        _, displayed = ready_tab(url, cookie, target["workspace_id"], project, program)
        author_pane = target["pane_id"]
        tabs = {pane["id"]: tab["id"] for workspace in document(url, cookie)["workspaces"]
                for tab in workspace["tabs"] for pane in tab["panes"]}
        displayed_tab, author_tab = tabs[displayed], tabs[author_pane]
        edit(url, cookie, {"op": "rename_pane", "pane_id": author_pane, "label": "WAIT_ORIGIN"})
        edit(url, cookie, {"op": "focus_pane", "pane_id": displayed})
        displayed_run = pane_run(url, cookie, displayed)
        record = receipts / displayed
        layout = root / "viewer.pid"

        with outer(soda, [], layout, root, env) as (terminal, attrs):
            os.write(terminal.fd, b"\n")
            start = started(terminal, marker(displayed))
            send_when_ready(terminal, record, b"A")
            pid = int(layout.read_text())
            sockets = inner_sockets(pid)
            begin_report(cli, project, author, target, True, False)
            end = terminal.until(b"waiting 1", start)

            with suspended_output(layout) as slave:
                os.write(terminal.fd, OPEN_LIST)
                wait_tty_input_drained(slave)
                os.write(terminal.fd, EARLY)
                wait_tty_input_drained(slave)
                assert received(record) == b"A"
            end = row_drawn(terminal, b"WAIT_ORIGIN", end)
            assert f"tab {author_tab[:8]}".encode() in terminal.data[terminal.data.rfind(HEADING, 0, end):end]
            resize(terminal.fd, 18, 8)
            end = terminal.until(f"t {author_tab[:8]}".encode(), end)
            resize(terminal.fd, COLUMNS, ROWS)
            end = row_drawn(terminal, b"WAIT_ORIGIN", end)
            assert focused(url, cookie) == displayed
            assert inner_sockets(pid) == sockets
            assert sender.input(displayed, displayed_run, PROBE)["accepted_bytes"] == len(PROBE)
            time.sleep(3.35)
            edit(url, cookie, {"op": "rename_pane", "pane_id": author_pane, "label": "WAIT_RENAMED"})
            end = terminal.until(b"WAIT_RENAMED", end)
            os.write(terminal.fd, b"\x1b")
            end = terminal.until(b"WAIT_BACKGROUND", terminal.until(CLEAR, end))
            send_when_ready(terminal, record, b"B")
            assert focused(url, cookie) == displayed
            print("ok live labels and a background update kept the same list, and physical restoration fenced old input", flush=True)

            os.write(terminal.fd, OPEN_LIST)
            end = row_drawn(terminal, b"WAIT_RENAMED", end)
            os.write(terminal.fd, b"\x1b[B")
            end = row_drawn(terminal, b"WAIT_RENAMED", end)
            os.write(terminal.fd, b"\x1b[13u")
            end = terminal.until(f"input {author_pane[:8]}".encode(), end)
            fixture.until(lambda: focused(url, cookie) == author_pane)
            assert pane_run(url, cookie, author_pane) == target["run_id"]

            os.write(terminal.fd, OPEN_LIST)
            end = row_drawn(terminal, b"WAIT_RENAMED", end)
            os.write(terminal.fd, b"\x1b[B")
            end = row_drawn(terminal, b"WAIT_RENAMED", end)
            os.write(terminal.fd, b"\r")
            end = terminal.until(f"input {author_pane[:8]}".encode(), end)
            result = project / "typed-in-current-run"
            # Wait for the new projection and server focus proof before input.
            terminal.until(b"\x1b[?25h", end)
            time.sleep(.10)
            os.write(terminal.fd, b"printf ok > typed-in-current-run\r")
            fixture.until(result.exists)
            assert result.read_bytes() == b"ok"
            assert received(record) == b"AB"
            print("ok Enter selected the same real waiting run across tabs and again within the selected tab", flush=True)

            end = len(terminal.data)
            os.write(terminal.fd, b"\x02n")
            end = terminal.until(marker(displayed), end)
            send_when_ready(terminal, record, b"C")
            begin_report(cli, project, author, target, False, False)
            end = terminal.until(b"waiting 1", end)
            os.write(terminal.fd, OPEN_LIST)
            end = row_drawn(terminal, b"WAIT_RENAMED", end)
            output(author, target, ":\n")
            end = terminal.until(HEADING + b"(0)", end)
            os.write(terminal.fd, b"\r")
            time.sleep(.15)
            assert focused(url, cookie) == displayed and received(record) == b"ABC"
            os.write(terminal.fd, b"\x1b")
            terminal.until(marker(displayed), end)
            send_when_ready(terminal, record, b"D")
            assert pane_run(url, cookie, displayed) == displayed_run
            leave(terminal, start, attrs)
            print("ok a retired wait could not activate an old row and retained the same displayed run", flush=True)

        arguments = ["tui", "--input", "--state-dir", str(state), "--tab", displayed_tab]
        with outer(soda, arguments, root / "fixed.pid", root, env) as (terminal, attrs):
            os.write(terminal.fd, b"\n")
            start = started(terminal, marker(displayed))
            os.write(terminal.fd, OPEN_LIST)
            send_when_ready(terminal, record, b"E")
            assert HEADING not in terminal.data and received(record) == b"ABCDE"
            leave(terminal, start, attrs)
        print("ok an explicit tab kept its scope and ordinary input", flush=True)


if __name__ == "__main__":
    binaries = [str(Path(value).resolve(strict=True)) for value in sys.argv[1:3]]
    if len(sys.argv) == 4 and sys.argv[3] == "--isolated":
        subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
        main(*binaries)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
                        str(Path(__file__).resolve()), *binaries, "--isolated"], check=True)
