#!/usr/bin/env python3
"""Check one local Claude conversation fork using the distributed server and hook CLI."""

from contextlib import ExitStack
import json
import os
from pathlib import Path
import shlex
import shutil
import sys
import tempfile
import time
import uuid

from smoke_graph_lineage import attach
from smoke_operator_requests import call, login, server, setup_screen


def ready(path):
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        if path.is_file() and path.stat().st_size:
            return path.read_text()
        time.sleep(.02)
    raise AssertionError(f"terminal fixture did not publish {path.name}")


def exercise(root, cli):
    launch_dir = root / "stand-in 'bin"
    launch_dir.mkdir()
    place = root / "actor directory"
    place.mkdir()
    entry = launch_dir / "claude"
    result = root / "argv-and-cwd"
    entry.write_text(
        "#!/bin/sh\n"
        + f"printf '%s\\n' \"$PWD\" \"$@\" > {shlex.quote(str(result))}\n"
    )
    entry.chmod(0o700)

    actor_dir = root / "actor"
    actor_dir.mkdir()
    actor = actor_dir / "claude"
    shutil.copy2("/usr/bin/python3", actor)
    actor_script = actor_dir / "report.py"
    marker = root / "report-accepted"
    origin_input = root / "origin-input"
    actor_script.write_text("""
import json
import os
from pathlib import Path
import subprocess
import sys

cli, directory, marker, recorded, session = sys.argv[1:]
os.chdir(directory)
subprocess.run(
    [cli, 'agent', 'report-hook', '--engine', 'claude'],
    input=json.dumps({'hook_event_name': 'SessionStart', 'session_id': session, 'source': 'startup'}),
    text=True, check=True, capture_output=True,
)
Path(marker).write_text('accepted')
for line in sys.stdin:
    Path(recorded).write_text(line)
""")
    session = str(uuid.uuid4())

    with server(root, search_path=f"{launch_dir}{os.pathsep}{os.defpath}") as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        created = call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": "/bin/sh"},
                       cookie=cookie, expected=201)[1]
        workspace, pane = created["workspace_id"], created["pane_id"]
        run = call(url, f"/api/v1/panes/{pane}/status", cookie=cookie)[1]["run_id"]
        parent = attach(stack, url, cookie, pane, run)
        observer = setup_screen(stack, url, cookie)
        params = {"workspace_id": workspace, "pane_id": pane, "run_id": run}
        assert observer.request(4, "agent_fork_preview", params)["result"] == {
            "status": "unavailable", "reason": "no_session_id",
        }
        command = shlex.join([str(actor), str(actor_script), str(cli), str(place), str(marker),
                              str(origin_input), session]).encode() + b"\n"
        assert parent.input(pane, run, command)["accepted_bytes"] == len(command)
        assert ready(marker) == "accepted"
        assert observer.request(5, "agent_fork_preview", params)["result"] == {
            "status": "available", "session_head": session[:8],
        }

        rejected = observer.request(6, "agent_fork_preview", {**params, "session_id": session})
        assert rejected.get("error", {}).get("code") == "invalid_request"
        panes = observer.state()["snapshot"]["workspaces"][0]["tabs"][0]["panes"]
        assert [terminal["id"] for terminal in panes] == [pane]
        print("ok agent fork: real hook and strict management preview")

        observer.send(1, json.dumps({"id": 7, "method": "agent_fork_start", "params": params}).encode())
        while True:
            opcode, payload = observer.frame()
            assert opcode == 1, ("agent_fork_start", "WebSocket closed", opcode)
            reply = json.loads(payload)
            if reply.get("id") == 7:
                break
        assert "result" in reply, reply
        started = reply["result"]
        assert started["status"] == "launched" and uuid.UUID(started["operation_id"]).int != 0
        child = started["child"]
        assert child["workspace_id"] == workspace and child["pane_id"] != pane and child["run_id"] != run
        assert ready(result).splitlines() == [str(place), "--resume", session, "--fork-session"]
        assert observer.request(8, "graph_links_get")["result"]["links"] == []

        sent = b"SODA_ORIGIN_REMAINS_LIVE\n"
        assert parent.input(pane, run, sent)["accepted_bytes"] == len(sent)
        assert ready(origin_input) == sent.decode()
        child_socket = attach(stack, url, cookie, child["pane_id"], child["run_id"])
        returned = root / "child-shell"
        command = f"printf ready > {shlex.quote(str(returned))}\n".encode()
        assert child_socket.input(child["pane_id"], child["run_id"], command)["accepted_bytes"] == len(command)
        assert ready(returned) == "ready"
        print("ok agent fork: same physical directory and fixed argv, both terminals remain usable")

        place.rmdir()
        count = len(observer.state()["snapshot"]["workspaces"][0]["tabs"][0]["panes"])
        rejected = observer.request(9, "agent_fork_start", params)["result"]
        assert rejected == {"status": "unavailable", "reason": "working_directory_unavailable"}
        assert len(observer.state()["snapshot"]["workspaces"][0]["tabs"][0]["panes"]) == count
        print("ok agent fork: removed physical directory does not create a terminal")


if __name__ == "__main__":
    assert len(sys.argv) == 3, "pass the absolute paths to soda and sodactl"
    with tempfile.TemporaryDirectory(prefix="soda-agent-fork-") as directory:
        exercise(Path(directory), Path(sys.argv[2]).resolve(strict=True))
