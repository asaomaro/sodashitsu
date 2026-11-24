#!/usr/bin/env python3
"""Verify the default Linux TUI by driving an outer PTY and reading its inner terminals."""

from contextlib import ExitStack
import os
from pathlib import Path
import shlex
import shutil
import sys
import tempfile
import uuid

from smoke_agent_fork import readiness_command, ready
from smoke_graph_lineage import attach
from smoke_operator_requests import call, login, server
from smoke_terminal_default_launch import leave, outer
from smoke_terminal_tab_navigation import document, started
from smoke_terminal_viewer import fixture, resize


def exercise(root, soda, cli):
    launch = root / "launch"
    actor = root / "actor"
    project = root / "project"
    for folder in (launch, actor, project):
        folder.mkdir(mode=0o700)
    wrapper = launch / "claude"
    wrapper.write_text("#!/bin/sh\n" + readiness_command(root))
    wrapper.chmod(0o700)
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
subprocess.run([cli, 'agent', 'report-hook', '--engine', 'claude'],
               input=json.dumps({'hook_event_name': 'SessionStart', 'session_id': session, 'source': 'startup'}),
               text=True, check=True, capture_output=True)
Path(marker).write_text('yes')
print('FORK_TUI_ORIGIN', flush=True)
for line in sys.stdin:
    Path(receipt).write_text(line)
""")
    search = str(launch) + os.pathsep + os.defpath
    env = {"PATH": search, "HOME": str(root), "LANG": "C.UTF-8", "TERM": "xterm-256color",
           "XDG_STATE_HOME": str(root)}
    with server(root, search_path=search) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        created = call(url, "/api/v1/workspaces", {"cwd": str(project), "shell": "/bin/sh"},
                       cookie=cookie, expected=201)[1]
        pane = created["pane_id"]
        run = call(url, f"/api/v1/panes/{pane}/status", cookie=cookie)[1]["run_id"]
        session = str(uuid.uuid4())
        screen = attach(stack, url, cookie, pane, run)
        line = shlex.join([str(parent), str(script), cli, session, str(marker), str(receipt)]).encode() + b"\n"
        assert screen.input(pane, run, line)["accepted_bytes"] == len(line)
        assert ready(marker) == "yes"

        def panes():
            return document(url, cookie)["workspaces"][0]["tabs"][0]["panes"]

        def key(terminal, value):
            os.write(terminal.fd, value)

        with outer(soda, ["--state-dir", str(root / "state")], root / "viewer.pid", project, env) as (terminal, attrs):
            resize(terminal.fd, 124, 31)
            key(terminal, b"\n")
            start = started(terminal, b"FORK_TUI_ORIGIN")
            heading = f"Fork Claude {session[:8]} from {pane[:8]}".encode()
            at = len(terminal.data)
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
            key(terminal, b"\r\r")
            at = terminal.until(b"Starting the fork", at)
            fixture.until(lambda: len(panes()) == 2)
            child = next(item["id"] for item in panes() if item["id"] != pane)
            child_state = call(url, f"/api/v1/panes/{child}/status", cookie=cookie)[1]
            assert child_state["run_id"] != run
            at = terminal.until(f"input {child[:8]}".encode(), at)
            at = terminal.until(b"Do you want to proceed?", at)
            at = terminal.until(b"Fork launched", at)
            key(terminal, b"ready\r")
            at = terminal.until(b"Fork child is ready", at)
            assert len(panes()) == 2 and receipt.read_text() == "PARENT_READY\n"
            key(terminal, b"return\r")
            result = project / "child-received"
            key(terminal, b"printf ok > child-received\r")
            fixture.until(result.is_file)
            assert result.read_text() == "ok"
            leave(terminal, start, attrs)
            print("ok TUI fork: one current child received regular input and reached readiness", flush=True)


if __name__ == "__main__":
    soda, cli = [str(Path(arg).resolve(strict=True)) for arg in sys.argv[1:3]]
    with tempfile.TemporaryDirectory(prefix="soda-tui-fork-") as directory:
        exercise(Path(directory), soda, cli)
