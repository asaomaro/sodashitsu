#!/usr/bin/env python3
"""Check one local Claude conversation fork using the distributed server and hook CLI."""

from contextlib import ExitStack
import base64
import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
import uuid

from smoke_graph_lineage import attach
from smoke_operator_requests import call, login, server, setup_screen

MANAGEMENT_POLL_INTERVAL = .25


def ready(path):
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        if path.is_file() and path.stat().st_size:
            return path.read_text()
        time.sleep(.02)
    raise AssertionError(f"terminal fixture did not publish {path.name}")


def send_fork(socket, request_id, params):
    socket.send(1, json.dumps({
        "id": request_id, "method": "agent_fork_start", "params": params,
    }).encode())


def fork_reply(socket, request_id, method="agent_fork_start"):
    while True:
        opcode, payload = socket.frame()
        if opcode == 9:
            socket.send(10, payload)
            continue
        if opcode == 10:
            continue
        assert opcode == 1, (method, "unexpected WebSocket frame", opcode, payload[:64])
        reply = json.loads(payload)
        if reply.get("id") == request_id:
            return reply


def panes(socket):
    return socket.state()["snapshot"]["workspaces"][0]["tabs"][0]["panes"]


def wait_for_count(socket, count):
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        if len(panes(socket)) == count:
            return
        time.sleep(MANAGEMENT_POLL_INTERVAL)
    raise AssertionError(f"expected {count} terminals after the fork changed state")


def readiness_command(root):
    directory = root / "child-fixture"
    directory.mkdir()
    binary = directory / "claude"
    shutil.copy2("/usr/bin/python3", binary)
    fixture = directory / "terminal.py"
    fixture.write_text(r'''
import sys

sys.stdout.write(
    '\x1b[2J\x1b[20;1HDo you want to proceed?'
    '\x1b[21;1H❯ 1. Yes\x1b[22;1H  2. No'
    '\x1b[23;1HEnter to confirm · Esc to cancel\x1b[21;3H'
)
sys.stdout.flush()
assert sys.stdin.readline() == 'ready\n'
sys.stdout.write(
    '\x1b[2J\x1b[21;1H────────────────\x1b[22;1H❯ '
    '\x1b[23;1H────────────────\x1b[24;3H? for shortcuts\x1b[22;3H'
)
sys.stdout.flush()
assert sys.stdin.readline() == 'return\n'
''')
    return f'exec {shlex.join([str(binary), str(fixture)])} "$@"\n'


def read_readiness(socket, query, stage):
    method = "agent_fork_status"
    deadline = time.monotonic() + 7
    last = None
    while time.monotonic() < deadline:
        socket.send(1, json.dumps({"id": 11, "method": method, "params": query}).encode())
        reply = fork_reply(socket, 11, method)
        assert "result" in reply, reply
        last = reply["result"]
        assert last["operation_id"] == query["operation_id"]
        assert last["child"] == {key: value for key, value in query.items() if key != "operation_id"}
        if last["status"] == stage:
            return
        assert last["status"] in ("detecting", "detected", "awaiting_input"), last
        time.sleep(MANAGEMENT_POLL_INTERVAL)
    raise AssertionError((method, stage, last))


def wait_for_cli_child(observer, previous, process, expected):
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        added = {item["id"] for item in panes(observer)} - previous
        if added:
            assert len(added) == 1, added
            return added.pop()
        if process.poll():
            _, stderr = process.communicate()
            if expected != "timeout" or json.loads(stderr)["error"]["name"] != "ForkWaitTimeout":
                raise AssertionError(f"fork CLI exited before creating a terminal: {stderr.strip()}")
        time.sleep(MANAGEMENT_POLL_INTERVAL)
    raise AssertionError("fork CLI did not create a terminal")


def verify_cli(stack, cli, url, token, cookie, observer, workspace, pane):
    def command(target, *flags):
        return [cli, "agent", "fork", target, "--url", url, "--json", *flags]

    def environment(selected_cookie):
        return {"PATH": os.defpath, "SODA_SESSION": selected_cookie.split("=", 1)[1]}

    for expected, flags in [
        ("ready", []),
        ("launched", ["--no-wait"]),
        ("timeout", ["--timeout", "0"]),
    ]:
        previous = {item["id"] for item in panes(observer)}
        with subprocess.Popen(command(pane[:8], *flags), env=environment(cookie), text=True,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
            try:
                child = wait_for_cli_child(observer, previous, process, expected)
                child_run = call(url, f"/api/v1/panes/{child}/status", cookie=cookie)[1]["run_id"]
                terminal = attach(stack, url, cookie, child, child_run)
                while "Do you want to proceed?" not in terminal.text():
                    terminal.event()
                if expected == "ready":
                    assert process.poll() is None, "default wait finished while the child was blocked"
                    assert terminal.input(child, child_run, b"ready\n")["accepted_bytes"] == 6
                stdout, stderr = process.communicate(timeout=10)
            finally:
                if process.poll() is None:
                    process.kill()
                    process.communicate()
        if expected == "timeout":
            assert process.returncode == 1 and not stdout
            error = json.loads(stderr)["error"]
            assert error["name"] == "ForkWaitTimeout", error
            assert all(value in error["message"] for value in (workspace, child, child_run)), error
        else:
            assert process.returncode == 0 and not stderr, (stdout, stderr)
            reply = json.loads(stdout)
            assert reply["status"] == expected and uuid.UUID(reply["operation_id"]).int != 0
            assert reply["child"] == {"workspace_id": workspace, "pane_id": child, "run_id": child_run}
        if expected != "ready":
            assert terminal.input(child, child_run, b"ready\n")["accepted_bytes"] == 6
        assert terminal.input(child, child_run, b"return\n")["accepted_bytes"] == 7
        assert {item["id"] for item in panes(observer)} == previous | {child}
        print(f"ok fork CLI: {expected} reports the exact child from a unique pane prefix")

    denied_cookie = login(url, token)
    call(url, "/api/v1/logout", cookie=denied_cookie, method="POST")
    previous = {item["id"] for item in panes(observer)}
    denied = subprocess.run(command(pane, "--no-wait"), env=environment(denied_cookie), text=True,
                            capture_output=True, timeout=8)
    assert denied.returncode == 3 and not denied.stdout, (denied.returncode, denied.stderr)
    assert json.loads(denied.stderr)["error"]["name"] == "AuthenticationError", denied.stderr
    assert {item["id"] for item in panes(observer)} == previous
    print("ok fork CLI: an expired session cannot start a child")


def verify_worktree_preview(root, place, observer, parent, params, preview, origin_input):
    method = "agent_fork_worktree_preview"

    def request(**fields):
        retry_by = time.monotonic() + 4
        while True:
            reply = observer.request(20, method, {**params, **fields})
            if reply.get("error", {}).get("code") != "capacity":
                return reply
            assert time.monotonic() < retry_by, reply
            time.sleep(MANAGEMENT_POLL_INTERVAL)

    def git(*args):
        return subprocess.check_output(
            ["/usr/bin/git", "-c", "user.name=fixture", "-c", "user.email=fixture@example.invalid", *args],
            cwd=place, env={"PATH": os.defpath, "LC_ALL": "C", "GIT_CONFIG_NOSYSTEM": "1",
                            "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_OPTIONAL_LOCKS": "0"},
            stderr=subprocess.PIPE, timeout=4,
        )

    reply = request()
    assert reply.get("result") == {"status": "unavailable", "reason": "not_git_repository"}, reply
    git("init", "-qb", "main")
    assert request()["result"] == {"status": "unavailable", "reason": "no_head"}
    (place / "tracked").write_text("committed")
    git("add", "tracked")
    git("commit", "-qm", "start")
    (place / "tracked").write_text("change")
    (place / "untracked").write_text("added")
    git("branch", "feature/Existing")
    git("branch", "parent")
    git("branch", "nested/leaf")
    git("pack-refs", "--all")
    refs = git("show-ref", "--heads")
    index = (place / ".git/index").read_bytes()
    persisted = (root / "state/session.json").read_bytes()
    expected_panes = panes(observer)
    candidate = request(branch="Feature/_Next")["result"]
    assert candidate["status"] == "available" and candidate["preview_id"] == preview["preview_id"]
    assert candidate["session_head"] == preview["session_head"]
    git_info = candidate["git"]
    target = root / "state/worktrees" / place.name / "feature-next"
    assert {key: value for key, value in git_info.items()
            if key not in ("suggested_branch", "checkout_revision")} == {
        "repo_root": str(place), "repo_name": place.name, "branch_exists": False,
        "target_path": str(target), "target_occupied": False, "dirty_count": 2,
    }, git_info
    assert git_info["suggested_branch"].startswith("worktree/")
    revision = git_info["checkout_revision"]
    assert len(revision) == 43 and len(base64.urlsafe_b64decode(revision + "=")) == 32
    assert request(branch="Feature/_Next")["result"]["git"]["checkout_revision"] == revision
    assert request(branch="feature/Existing")["result"]["git"]["branch_exists"] is True
    for branch in ("parent/leaf", "nested"):
        collision = request(branch=branch)
        assert collision.get("result") == {"status": "unavailable", "reason": "branch_name_conflict"}, collision
    assert request(branch="../outside")["result"] == {"status": "unavailable", "reason": "invalid_branch"}
    assert request(cwd=str(root))["error"]["code"] == "invalid_request"
    assert request(branch="a" * 129)["error"]["code"] == "invalid_request"
    assert request(run_id=str(uuid.uuid4()))["error"]["code"] in ("agent_changed", "agent_not_found")
    assert not (root / "state/worktrees").exists()
    target.mkdir(parents=True)
    clash = request(branch="feature-next")["result"]["git"]
    assert clash["target_path"] == str(target) and clash["target_occupied"] is True
    assert clash["branch_exists"] is False
    registered = target.with_name("registered")
    git("worktree", "add", "--detach", str(registered))
    registered.rename(root / "moved-registered")
    registration = request(branch="registered")["result"]["git"]
    assert not registered.exists() and registration["target_occupied"] is True

    sent = b"WORKTREE_PREVIEW_ORIGIN_STILL_LIVE\n"
    assert parent.input(params["pane_id"], params["run_id"], sent)["accepted_bytes"] == len(sent)
    assert ready(origin_input) == sent.decode()
    assert git("show-ref", "--heads") == refs and (place / ".git/index").read_bytes() == index
    assert panes(observer) == expected_panes and (root / "state/session.json").read_bytes() == persisted
    assert sorted(entry.name for entry in target.parent.iterdir()) == [target.name]
    assert not list(target.iterdir())
    print("ok worktree preview: physical cwd, unborn HEAD, refs, path and slug collisions, dirty count, no writes, real PTY input")


def exercise(root, cli, check_readiness, check_cli, check_worktree):
    launch_dir = root / "stand-in 'bin"
    launch_dir.mkdir()
    place = root / "actor directory"
    place.mkdir()
    entry = launch_dir / "claude"
    result = root / "argv-and-cwd"
    entry.write_text(
        "#!/bin/sh\n"
        + f"printf '%s\\n' \"$PWD\" \"$@\" > {shlex.quote(str(result))}\n"
        + (readiness_command(root) if check_readiness else "")
    )
    entry.chmod(0o700)
    hold = root / "hold-child-shell"
    held = root / "child-shell-held"
    shell = launch_dir / "sh"
    shell.write_text(
        "#!/bin/sh\n"
        + f'if [ "$PWD" = {shlex.quote(str(place))} ] && [ -f {shlex.quote(str(hold))} ]; then\n'
        + f"  printf held > {shlex.quote(str(held))}\n"
        + '  exec /bin/sleep 60\nfi\nexec /bin/sh "$@"\n'
    )
    shell.chmod(0o700)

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
        created = call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": str(shell)},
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
        preview = observer.request(5, "agent_fork_preview", params)["result"]
        assert set(preview) == {"status", "session_head", "preview_id"}
        assert preview["status"] == "available" and preview["session_head"] == session[:8]
        assert uuid.UUID(preview["preview_id"]).int != 0

        rejected = observer.request(6, "agent_fork_preview", {**params, "session_id": session})
        assert rejected.get("error", {}).get("code") == "invalid_request"
        assert [terminal["id"] for terminal in panes(observer)] == [pane]
        print("ok agent fork: real hook and strict management preview")

        if check_worktree:
            verify_worktree_preview(root, place, observer, parent, params, preview, origin_input)
            return

        send_fork(observer, 7, {**params, "preview_id": preview["preview_id"]})
        reply = fork_reply(observer, 7)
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
        if check_readiness:
            observer.close()
            observer = setup_screen(stack, url, cookie)
            query = {**child, "operation_id": started["operation_id"]}
            read_readiness(observer, query, "awaiting_input")
            sent_at = time.monotonic()
            ready_input = b"ready\n"
            assert child_socket.input(child["pane_id"], child["run_id"], ready_input)["accepted_bytes"] == len(ready_input)
            read_readiness(observer, query, "ready")
            assert time.monotonic() - sent_at >= .8
            assert len(panes(observer)) == 2
            return_input = b"return\n"
            assert child_socket.input(child["pane_id"], child["run_id"], return_input)["accepted_bytes"] == len(return_input)
            print("ok agent fork readiness: a new management socket observes blocked and stable idle after real PTY input")
        returned = root / "child-shell"
        command = f"printf ready > {shlex.quote(str(returned))}\n".encode()
        assert child_socket.input(child["pane_id"], child["run_id"], command)["accepted_bytes"] == len(command)
        assert ready(returned) == "ready"
        print("ok agent fork: same physical directory and fixed argv, both terminals remain usable")

        result.unlink()
        hold.touch()
        fork_cookie = login(url, token)
        revoked = setup_screen(stack, url, fork_cookie)
        send_fork(revoked, 4, params)
        assert ready(held) == "held"
        wait_for_count(observer, 3)
        call(url, "/api/v1/logout", cookie=fork_cookie, method="POST")
        revoked.closed()
        call(url, f"/api/v1/panes/{pane}/status", cookie=fork_cookie, expected=401)
        wait_for_count(observer, 2)
        assert not result.exists()
        print("ok agent fork: logout during shell preparation prevents launch and reclaims the unused child")

        held.unlink()
        observer.socket.settimeout(24)
        retry_until = time.monotonic() + 3
        while True:
            send_fork(observer, 9, params)
            reply = fork_reply(observer, 9)
            if reply.get("error", {}).get("code") != "capacity":
                break
            assert time.monotonic() < retry_until, reply
            time.sleep(MANAGEMENT_POLL_INTERVAL)
        assert "result" in reply, reply
        assert ready(held) == "held"
        expired = reply["result"]
        assert expired["status"] == "shell_not_ready", expired
        assert expired["child"]["pane_id"] in [terminal["id"] for terminal in panes(observer)]
        assert not result.exists()
        observer.socket.settimeout(6)
        print("ok agent fork: shell readiness deadline retains the exact child without launching")

        if check_cli:
            hold.unlink()
            verify_cli(stack, cli, url, token, cookie, observer, workspace, pane)

        place.rmdir()
        count = len(panes(observer))
        rejected = observer.request(10, "agent_fork_start", params)["result"]
        assert rejected == {"status": "unavailable", "reason": "working_directory_unavailable"}
        assert len(panes(observer)) == count
        print("ok agent fork: removed physical directory does not create a terminal")


if __name__ == "__main__":
    mode = sys.argv[3:]
    assert mode in ([], ["--readiness"], ["--cli-fork"], ["--worktree-preview"])
    with tempfile.TemporaryDirectory(prefix="soda-agent-fork-") as directory:
        exercise(Path(directory), Path(sys.argv[2]).resolve(strict=True),
                 mode in (["--readiness"], ["--cli-fork"]), mode == ["--cli-fork"],
                 mode == ["--worktree-preview"])
