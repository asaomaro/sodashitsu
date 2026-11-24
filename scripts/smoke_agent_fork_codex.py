#!/usr/bin/env python3
"""Exercise Codex forks through a normal management socket and Linux PTYs."""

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

from smoke_agent_fork import git_at, panes, read_readiness, ready
from smoke_graph_lineage import attach
from smoke_operator_requests import call, login, server, setup_screen


def fixture(root, cli):
    programs = root / "program 'files"
    programs.mkdir()
    actors = root / "actors"
    actors.mkdir()
    codex = actors / "codex"
    shutil.copy2("/usr/bin/python3", codex)
    parent = actors / "parent.py"
    parent.write_text(r"""
import json
import os
from pathlib import Path
import subprocess
import sys

cli, directory, session, state = sys.argv[1:]
state = Path(state)
os.chdir(directory)

def report(identifier):
    subprocess.run(
        [cli, 'agent', 'report-hook', '--engine', 'codex'],
        input=json.dumps({'hook_event_name': 'SessionStart', 'session_id': identifier, 'source': 'startup'}),
        text=True, check=True, capture_output=True,
    )

report(session)
state.with_suffix('.reported').write_text('reported')
print('CODEX_FORK_ORIGIN', flush=True)
for line in sys.stdin:
    change = json.loads(line)
    if 'cwd' in change:
        os.chdir(change['cwd'])
    if 'session' in change:
        report(change['session'])
    state.with_suffix('.changed').write_text(line.rstrip())
""")
    child = actors / "child.py"
    child.write_text(r"""
import json
import os
from pathlib import Path
import sys

record, *arguments = sys.argv[1:]
record = Path(record)
pending = record.with_suffix('.tmp')
pending.write_text(json.dumps([os.getcwd(), arguments]))
pending.rename(record)
rows = os.get_terminal_size(1).lines
os.write(1, (
    f'\x1b[2J\x1b[{rows - 5};1HWould you like to run the following command?'
    f'\x1b[{rows - 4};1H› 1. Yes, proceed (y)'
    f'\x1b[{rows - 3};1H  2. No, and tell Codex what to do differently (esc)'
    f'\x1b[{rows - 2};1HPress enter to confirm or esc to cancel\x1b[{rows - 4};3H'
).encode())
assert sys.stdin.readline() == 'ready\n'
os.write(1, f'\x1b[2J\x1b[{rows - 2};1H› \x1b[{rows - 1};1H? for shortcuts\x1b[{rows - 2};3H'.encode())
for line in sys.stdin:
    record.with_suffix('.input').write_text(line)
""")
    launcher = programs / "codex"
    launcher.write_text("#!/bin/sh\nexec " + shlex.join(
        [str(codex), str(child), str(root / "child-argv")]
    ) + ' "$@"\n')
    launcher.chmod(0o700)

    def parent_command(directory, session, name="parent"):
        return shlex.join([str(codex), str(parent), cli, str(directory), session, str(root / name)])

    return str(programs) + os.pathsep + os.defpath, parent_command


def current_preview(socket, params):
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        reply = socket.request(13, "agent_fork_preview", params)
        available = reply.get("result", {})
        if available.get("status") == "available":
            assert set(available) == {"status", "session_head", "preview_id", "engine"}
            assert available["engine"] == "codex"
            return available
        assert available.get("reason") in (None, "no_agent", "wrong_engine"), reply
        assert not reply.get("error") or reply["error"]["code"] == "capacity", reply
        time.sleep(.25)
    raise AssertionError(("Codex preview did not complete", reply))


def guarded_input(screen, pane, run, value):
    if isinstance(value, dict):
        value = json.dumps(value)
    data = (value + "\n").encode()
    assert screen.input(pane, run, data)["accepted_bytes"] == len(data)


def run_id(url, cookie, pane):
    return call(url, f"/api/v1/panes/{pane}/status", cookie=cookie)[1]["run_id"]


def exercise(root, cli, expect_rejected=False):
    place = root / "working 'directory"
    place.mkdir()
    moved = root / "second working 'directory"
    moved.mkdir()
    oversized = root
    for part in range(5):
        oversized /= str(part) + "'" * 225
        oversized.mkdir()
    git_at(moved, "init", "-qb", "main")
    git_at(moved, "commit", "-qm", "seed", "--allow-empty")
    search, parent_command = fixture(root, cli)
    session = str(uuid.uuid4())
    with server(root, search_path=search) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        created = call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": "/bin/sh"},
                       cookie=cookie, expected=201)[1]
        pane = created["pane_id"]
        run = run_id(url, cookie, pane)
        source = {"workspace_id": created["workspace_id"], "pane_id": pane, "run_id": run}
        parent = attach(stack, url, cookie, pane, run)
        manager = setup_screen(stack, url, cookie)
        guarded_input(parent, pane, run, parent_command(place, session))
        assert ready(root / "parent.reported") == "reported"
        if expect_rejected:
            reply = manager.request(10, "agent_fork_preview", source)
            assert reply["result"] == {"status": "unavailable", "reason": "wrong_engine"}
            assert len(panes(manager)) == 1
            print("ok Codex negative: previous distribution rejected the reported running Codex", flush=True)
            return
        earlier = current_preview(manager, source)
        assert earlier["session_head"] == session[:8]
        changed = root / "parent.changed"
        guarded_input(parent, pane, run, {"cwd": str(oversized)})
        assert json.loads(ready(changed)) == {"cwd": str(oversized)}
        quoted = current_preview(manager, source)
        rejected = manager.request(14, "agent_fork_start", {**source, "preview_id": quoted["preview_id"]})
        assert rejected["result"] == {"status": "unavailable", "reason": "working_directory_unavailable"}, rejected
        assert len(panes(manager)) == 1
        changed.unlink()
        guarded_input(parent, pane, run, {"cwd": str(moved)})
        assert json.loads(ready(changed)) == {"cwd": str(moved)}
        current = current_preview(manager, source)
        assert current["preview_id"] != earlier["preview_id"]
        rejected = manager.request(14, "agent_fork_start", {**source, "preview_id": earlier["preview_id"]})
        assert rejected["error"]["code"] == "agent_changed", rejected
        rejected = manager.request(15, "agent_fork_start", source)
        assert rejected["error"]["code"] == "invalid_request", rejected
        for method, extra in [
            ("agent_fork_worktree_preview", {}),
            ("agent_fork_worktree_start", {"preview_id": current["preview_id"],
                                           "checkout_revision": "A" * 43}),
        ]:
            reply = manager.request(16, method, {**source, "branch": "must-not-exist", **extra})
            assert reply["result"] == {"status": "unavailable", "reason": "wrong_engine"}, reply
        assert len(panes(manager)) == 1
        assert not (root / "state/worktrees").exists()
        assert git_at(moved, "branch", "--list", "must-not-exist") == b""

        launch = manager.request(17, "agent_fork_start", {**source, "preview_id": current["preview_id"]})["result"]
        assert launch["status"] == "launched", launch
        child = launch["child"]
        assert child["workspace_id"] == source["workspace_id"]
        assert child["pane_id"] != pane and child["run_id"] != run
        target = attach(stack, url, cookie, child["pane_id"], child["run_id"])
        query = {"operation_id": launch["operation_id"], **child}
        while "Would you like to run the following command?" not in target.text():
            target.event()
        try:
            read_readiness(manager, query, "awaiting_input")
        except AssertionError as error:
            raise AssertionError((error.args, target.text())) from None
        assert json.loads(ready(root / "child-argv")) == [str(moved), ["fork", session, "--cd", str(moved)]]
        guarded_input(target, child["pane_id"], child["run_id"], "ready")
        read_readiness(manager, query, "ready")
        guarded_input(target, child["pane_id"], child["run_id"], "CHILD_AFTER_READY")
        assert ready(root / "child-argv.input") == "CHILD_AFTER_READY\n"
        edges = manager.request(19, "graph_fork_origins_get")["result"]["origins"]
        assert edges == [{"source_pane_id": pane, "child_pane_id": child["pane_id"]}]
        print("ok Codex fork: physical cwd revisions, strict checkout rejection, quoted argv, readiness and real child input",
              flush=True)


if __name__ == "__main__":
    cli = str(Path(sys.argv[2]).resolve(strict=True))
    flags = sys.argv[3:]
    assert flags in ([], ["--expected-previous-rejection"])
    with tempfile.TemporaryDirectory(prefix="soda-codex-fork-") as directory:
        exercise(Path(directory), cli, bool(flags))
