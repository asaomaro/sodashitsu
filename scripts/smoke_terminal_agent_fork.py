#!/usr/bin/env python3
"""Verify the default Linux TUI by driving an outer PTY and reading its inner terminals."""

from contextlib import ExitStack
import os
from pathlib import Path
import shlex
import shutil
import signal
import sys
import tempfile
import termios
import uuid

from smoke_agent_fork import readiness_command, ready
from smoke_graph_lineage import attach
from smoke_operator_requests import call, login, server
from smoke_terminal_default_launch import outer
from smoke_terminal_input import restored
from smoke_terminal_tab_navigation import document, inner_sockets, started
from smoke_terminal_viewer import fixture, resize, screen as outer_screen


def exercise(root, soda, cli, quit_after_receipt=False):
    launch = root / "launch"
    actor = root / "actor"
    project = root / "project"
    for folder in (launch, actor, project):
        folder.mkdir(mode=0o700)
    wrapper = launch / "claude"
    wrapper.write_text("#!/bin/sh\n" + readiness_command(root))
    wrapper.chmod(0o700)
    hold = root / "hold-shell"
    held = root / "shell-held"
    shell = launch / "sh"
    shell.write_text(
        "#!/bin/sh\n"
        + f"if [ -f {shlex.quote(str(hold))} ]; then\n"
        + f"  printf held > {shlex.quote(str(held))}\n"
        + "  exec /bin/sleep 8\nfi\nexec /bin/sh \"$@\"\n"
    )
    shell.chmod(0o700)
    accepted = root / "child-ready-input"
    returned = root / "child-return-input"
    child_script = root / "child-fixture" / "terminal.py"
    child_code = child_script.read_text().replace("import sys", "import sys\nfrom pathlib import Path")
    for text, marker_path in (("ready", accepted), ("return", returned)):
        assertion = f"assert sys.stdin.readline() == '{text}\\n'"
        assert assertion in child_code
        child_code = child_code.replace(assertion, assertion + f"\nPath({str(marker_path)!r}).touch()")
    child_script.write_text(child_code)
    parent = actor / "claude"
    shutil.copy2("/usr/bin/python3", parent)
    script = actor / "report.py"
    marker = root / "reported"
    receipt = root / "parent-input"
    script.write_text("""
import json
from pathlib import Path
import subprocess
import sys

cli, session, marker, receipt = sys.argv[1:]
def report(session, source):
    subprocess.run([cli, 'agent', 'report-hook', '--engine', 'claude'],
                   input=json.dumps({'hook_event_name': 'SessionStart', 'session_id': session, 'source': source}),
                   text=True, check=True, capture_output=True)
report(session, 'startup')
Path(marker).write_text('yes')
print('FORK_TUI_ORIGIN', flush=True)
for line in sys.stdin:
    if line.startswith('clear '):
        report(line.split()[1], 'clear')
        Path(marker).with_name('changed').touch()
    else:
        Path(receipt).write_text(line)
""")
    search = str(launch) + os.pathsep + os.defpath
    env = {"PATH": search, "HOME": str(root), "LANG": "C.UTF-8", "TERM": "xterm-256color",
           "XDG_STATE_HOME": str(root)}
    with server(root, search_path=search, observe_disconnect=True) as (url, token, daemon), ExitStack() as stack:
        cookie = login(url, token)
        created = call(url, "/api/v1/workspaces", {"cwd": str(project), "shell": str(shell)},
                       cookie=cookie, expected=201)[1]
        pane = created["pane_id"]
        run = call(url, f"/api/v1/panes/{pane}/status", cookie=cookie)[1]["run_id"]
        session = str(uuid.uuid4())
        screen = attach(stack, url, cookie, pane, run)
        line = shlex.join([str(parent), str(script), cli, session, str(marker), str(receipt)]).encode() + b"\n"

        def panes():
            return document(url, cookie)["workspaces"][0]["tabs"][0]["panes"]

        def key(terminal, value):
            os.write(terminal.fd, value)

        with outer(soda, ["--state-dir", str(root / "state")], root / "viewer.pid", project, env) as (terminal, attrs):
            key(terminal, b"\n")
            first = b"printf 'INITIAL_SHELL\\n'\n"
            assert screen.input(pane, run, first)["accepted_bytes"] == len(first)
            start = started(terminal, b"INITIAL_SHELL")
            heading = f"Fork Claude {session[:8]} from {pane[:8]}".encode()
            at = len(terminal.data)
            key(terminal, b"\x02F")
            at = terminal.until(b"No valid current conversation was reported", at)
            assert len(panes()) == 1
            assert screen.input(pane, run, line)["accepted_bytes"] == len(line)
            assert ready(marker) == "yes"
            at = terminal.until(b"FORK_TUI_ORIGIN", at)
            at = terminal.until(b"\x1b[?25h", at)
            print("ok TUI fork: the no-session reason is visible in a 48-column real terminal", flush=True)

            key(terminal, b"\x02F")
            at = terminal.until(heading, at)
            at = terminal.until(b"Same directory: Enter confirms, Esc cancels", at)
            key(terminal, b"UNSENT\x1b[200~PASTE\x1b[201~")
            key(terminal, b"\x1b")
            at = terminal.until(b"FORK_TUI_ORIGIN", at)
            assert len(panes()) == 1 and not receipt.exists()
            at = terminal.until(b"\x1b[?25h", at)
            key(terminal, b"PARENT_READY\r")
            assert ready(receipt) == "PARENT_READY\n"
            print("ok TUI fork: preview and Escape create no terminal and keep overlay input local", flush=True)

            key(terminal, b"\x02F")
            at = terminal.until(heading, at)
            at = terminal.until(b"Same directory: Enter confirms, Esc cancels", at)
            changed = str(uuid.uuid4())
            clear = f"clear {changed}\n".encode()
            assert screen.input(pane, run, clear)["accepted_bytes"] == len(clear)
            fixture.until((root / "changed").is_file)
            key(terminal, b"\r")
            at = terminal.until(b"The selected fork source has changed", at)
            assert len(panes()) == 1
            # The original layout has been repainted and input is valid again.
            at = terminal.until(b"\x1b[?25h", at)
            print("ok TUI fork: the prior confirmation cannot fork a replacement conversation", flush=True)

            resize(terminal.fd, 124, 31)
            heading = f"Fork Claude {changed[:8]} from {pane[:8]}".encode()
            key(terminal, b"\x02F")
            at = terminal.until(heading, at)
            at = terminal.until(b"Same directory: Enter confirms, Esc cancels", at)
            key(terminal, b"\r\r")
            at = terminal.until(b"Starting the fork", at)
            launched_at = at
            fixture.until(lambda: len(panes()) == 2)
            child = next(item["id"] for item in panes() if item["id"] != pane)
            child_state = call(url, f"/api/v1/panes/{child}/status", cookie=cookie)[1]
            assert child_state["run_id"] != run
            at = terminal.until(f"input {child[:8]}".encode(), at)
            at = terminal.until(b"Do you want to proceed?", at)
            at = terminal.until(b"\x1b[?25h", at)
            for attempt in range(6):
                key(terminal, b"ready\r")
                try:
                    fixture.until(accepted.is_file, timeout=.4)
                    break
                except AssertionError:
                    if attempt == 5:
                        raise
            try:
                at = terminal.until(b"Fork child is ready", at)
            except AssertionError:
                trace = terminal.data[launched_at:]
                known = (b"Fork launched", b"Fork child did not", b"readiness could not", b"outcome unknown")
                rendered = outer_screen(terminal.data, (124, 31))["lines"]
                raise AssertionError((tuple(text for text in known if text in trace), rendered[0],
                                      tuple(row for row in rendered if "shortcuts" in row))) from None
            assert len(panes()) == 2 and receipt.read_text() == "PARENT_READY\n"
            resize(terminal.fd, 48, 24)
            at = terminal.until(b"Fork child is ready", at)
            resize(terminal.fd, 124, 31)
            key(terminal, b"return\r")
            fixture.until(returned.is_file)
            result = project / "child-received"
            key(terminal, b"printf ok > child-received\r")
            fixture.until(result.is_file)
            assert result.read_text() == "ok"
            print("ok TUI fork: one current child received regular input and reached readiness", flush=True)

            key(terminal, b"\x02\t")
            at = terminal.until(f"input {pane[:8]}".encode(), at)
            at = terminal.until(b"\x1b[?25h", at)
            if not quit_after_receipt:
                hold.touch()
            key(terminal, b"\x02F")
            at = terminal.until(heading, at)
            at = terminal.until(b"Same directory: Enter confirms, Esc cancels", at)
            key(terminal, b"\r")
            at = terminal.until(b"Starting the fork", at)
            if quit_after_receipt:
                pid = int((root / "viewer.pid").read_text())
                sockets = inner_sockets(pid)
                terminal_path = os.readlink(f"/proc/{pid}/fd/1")
                fd = os.open(terminal_path, os.O_RDWR | os.O_NOCTTY)
                try:
                    termios.tcflow(fd, termios.TCOOFF)
                    fixture.until(lambda: len(panes()) == 3)
                    # A new display socket is opened only after the start
                    # receipt has been decoded on the existing fork socket.
                    fixture.until(lambda: bool(inner_sockets(pid) - sockets))
                    os.kill(pid, signal.SIGTERM)
                finally:
                    termios.tcflow(fd, termios.TCOON)
                    os.close(fd)
                end = restored(terminal, start, attrs, 0, owned=True)
                terminal.until(b"Fork launched", end)
                print("ok TUI fork: exiting during display restoration preserves the confirmed launch", flush=True)
                return
            assert ready(held) == "held"
            daemon.kill()
            terminal.until(b"Fork outcome unknown; inspect the panes", at)
            restored(terminal, start, attrs, 1, owned=True)
            print("ok TUI fork: cutting both sockets during start reports the unknown result on exit", flush=True)


if __name__ == "__main__":
    soda, cli = [str(Path(arg).resolve(strict=True)) for arg in sys.argv[1:3]]
    assert sys.argv[3:] in ([], ["--quit-after-receipt"])
    with tempfile.TemporaryDirectory(prefix="soda-tui-fork-") as directory:
        exercise(Path(directory), soda, cli, sys.argv[3:] == ["--quit-after-receipt"])
