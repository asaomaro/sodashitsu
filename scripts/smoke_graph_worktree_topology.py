#!/usr/bin/env python3
"""Check shipped local graph geometry and terminal progress during Git discovery."""

from contextlib import ExitStack
import json
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import time

from smoke_graph_arrangement import arrangement, points
from smoke_operator_requests import call, login, server, setup_screen


def git(directory, *arguments):
    subprocess.run(
        ["/usr/bin/git", "-C", str(directory), "-c", "user.name=Fixture",
         "-c", "user.email=fixture@example.invalid", "-c", "commit.gpgsign=false", *arguments],
        env={"PATH": "/usr/bin:/bin", "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_NOSYSTEM": "1"},
        check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
    )


def create(url, cookie, directory):
    return call(url, "/api/v1/workspaces", {"cwd": str(directory), "shell": "/bin/cat"},
                cookie=cookie, expected=201)[1]["pane_id"]


def actual_worktrees(root):
    body = root / "main"
    linked = [root / "worker one", root / "worker two"]
    alias, outside = root / "same worktree", root / "ordinary"
    body.mkdir()
    outside.mkdir()
    git(body, "init", "-q", "-b", "main")
    git(body, "commit", "-qm", "initial", "--allow-empty")
    for index, folder in enumerate(linked):
        git(body, "worktree", "add", "-qb", f"job{index}", str(folder))
    alias.symlink_to(linked[0], target_is_directory=True)
    with server(root) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        viewer = setup_screen(stack, url, cookie)
        nodes = [create(url, cookie, directory) for directory in (linked[0], body, linked[1], alias, outside)]
        actual = arrangement(viewer, 1)
        coordinates = points(actual)
        assert set(coordinates) == set(nodes)
        assert actual["unplaced"] == []
        assert len(actual["frames"]) == len(nodes)
        assert [coordinates[node] for node in nodes] == [
            (20.0, -100.0), (40.0, 60.0), (20.0, 220.0),
            (20.0, -300.0), (20.0, 400.0),
        ], coordinates
        assert arrangement(viewer, 2) == actual
    print("ok worktree topology: actual Git main, two linked worktrees, duplicate and ordinary workspace")


def live_pty_during_git(root):
    fake_bin = root / "bin"
    fake_bin.mkdir()
    entered = root / "git-entered"
    probe = fake_bin / "git"
    probe.write_text(
        "#!/bin/sh\n"
        f"if [ ! -e {shlex.quote(str(entered))} ]; then\n"
        f"  : > {shlex.quote(str(entered))}\n"
        "  /bin/sleep 2\n"
        "fi\n"
        'exec /usr/bin/git "$@"\n'
    )
    probe.chmod(0o700)
    with server(root, search_path=f"{fake_bin}:{os.defpath}") as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        writer, viewer = (setup_screen(stack, url, cookie) for _ in range(2))
        pane = create(url, cookie, root)
        run = call(url, f"/api/v1/panes/{pane}/status", cookie=cookie)[1]["run_id"]
        viewer.subscribe(pane, run)
        while viewer.sequence is None:
            viewer.event()
        writer.send(1, json.dumps({"id": 9, "method": "graph_arrangement_get"}).encode())
        deadline = time.monotonic() + 3
        while not entered.exists():
            assert time.monotonic() < deadline, "the real server did not start Git discovery"
            time.sleep(.005)
        marker = "PTY_DURING_WORKTREE_DISCOVERY"
        started = time.monotonic()
        assert viewer.input(pane, run, (marker + "\n").encode())
        while marker not in viewer.text():
            viewer.event()
        elapsed = time.monotonic() - started
        assert elapsed < .45, f"PTY waited on Git discovery for {elapsed:.3f}s"
        while True:
            packet = writer.event()
            if packet.get("id") == 9:
                assert packet.get("result"), packet
                break
    print(f"ok worktree topology: ordinary terminal input and ACK during Git discovery ({elapsed:.3f}s)")


if __name__ == "__main__":
    assert len(sys.argv) == 2, "pass the absolute path to soda"
    for procedure in (actual_worktrees, live_pty_during_git):
        with tempfile.TemporaryDirectory(prefix="soda-worktree-topology-") as directory:
            procedure(Path(directory))
