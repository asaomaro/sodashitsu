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


def notice_command(root):
    directory = root / "notice-fixture"
    directory.mkdir()
    binary = directory / "claude"
    fixture = directory / "terminal.py"
    replacement = directory / "replacement.py"
    shutil.copy2("/usr/bin/python3", binary)
    replacement.write_text(r'''
import os
import sys

assert sys.stdin.readline() == 'replace\n'
os.execv(sys.argv[1], sys.argv[1:])
''')
    fixture.write_text(r'''
import os
from pathlib import Path
import select
import sys
import tty

record = Path(sys.argv[1]) / (Path.cwd().name + '.input')
record.touch()
os.write(1, (
    '\x1b[2J\x1b[20;1HDo you want to proceed?'
    '\x1b[21;1H❯ 1. Yes\x1b[22;1H  2. No'
    '\x1b[23;1HEnter to confirm · Esc to cancel\x1b[21;3H'
).encode())
assert sys.stdin.readline() == 'ready\n'
tty.setraw(0)
rows = os.get_terminal_size(1).lines
composer = (
    f'\x1b[{rows - 3};1H────────────────\x1b[{rows - 2};1H❯ '
    f'\x1b[{rows - 1};1H────────────────\x1b[{rows};3H? for shortcuts\x1b[{rows - 2};3H'
)
authorization = 'notice-selected' in Path.cwd().name
if authorization:
    assert rows == 40, rows
banner = '\x1b[2;1HAuthorization required' if authorization else ''
os.write(1, ('\x1b[?2004h\x1b[2J' + banner + composer).encode())
record.with_suffix('.ready').touch()
with record.open('ab', buffering=0) as recorded:
    while True:
        if authorization and record.with_suffix('.clear').exists():
            os.write(1, ('\x1b[2J' + composer).encode())
            authorization = False
        if select.select([0], [], [], .1)[0]:
            data = os.read(0, 1024)
            if not data:
                break
            recorded.write(data)
''')
    command = shlex.join([str(binary), str(fixture), str(directory)])
    return (
        'case "$PWD" in\n'
        f'  *notice-replaced*) exec /usr/bin/python3 {shlex.quote(str(replacement))} {command} "$@" ;;\n'
        f'  *) exec {command} "$@" ;;\n'
        'esac\n'
    )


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


def git_at(place, *args):
    return subprocess.check_output(
        ["/usr/bin/git", "-c", "user.name=fixture", "-c", "user.email=fixture@example.invalid", *args],
        cwd=place, env={"PATH": os.defpath, "LC_ALL": "C", "GIT_CONFIG_NOSYSTEM": "1",
                        "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_OPTIONAL_LOCKS": "0"},
        stderr=subprocess.PIPE, timeout=4,
    )


def read_worktree(observer, params, **fields):
    retry_by = time.monotonic() + 4
    while True:
        reply = observer.request(20, "agent_fork_worktree_preview", {**params, **fields})
        if reply.get("error", {}).get("code") != "capacity":
            return reply
        assert time.monotonic() < retry_by, reply
        time.sleep(MANAGEMENT_POLL_INTERVAL)


def verify_worktree_preview(root, place, observer, parent, params, preview, origin_input):
    def request(**fields):
        return read_worktree(observer, params, **fields)

    def git(*args):
        return git_at(place, *args)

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


def verify_worktree_start(root, place, stack, observer, params, url, token, cookie, argv, origin_input, session):
    method = "agent_fork_worktree_start"
    branch = "worktree/Smoke"
    git_at(place, "init", "-qb", "main")
    (place / "tracked").write_text("committed")
    (place / ".gitattributes").write_text("tracked filter=review\n")
    git_at(place, "add", ".gitattributes", "tracked")
    git_at(place, "commit", "-qm", "seed")
    git_at(place, "config", "filter.review.smudge", "/usr/bin/git")
    (place / "tracked").write_text("modified")
    (place / "untracked").write_text("local only")
    before = read_worktree(observer, params, branch=branch)["result"]
    assert before["status"] == "available"
    git_at(place, "commit", "-qm", "new-head", "--allow-empty")
    current_head = git_at(place, "rev-parse", "HEAD")
    index = (place / ".git/index").read_bytes()
    state = root / "state/worktrees"
    observer.socket.settimeout(22)

    def start(preview, selected_branch=branch):
        return observer.request(22, method, {
            **params, "branch": selected_branch, "preview_id": preview["preview_id"],
            "checkout_revision": preview["git"]["checkout_revision"],
        })

    stale = start(before)
    assert stale.get("result") == {"status": "checkout_rejected", "reason": "changed"}, stale
    assert not state.exists()
    assert len(observer.state()["snapshot"]["workspaces"]) == 1
    print("ok worktree fork: changed HEAD invalidates the confirmed checkout without writes")

    current = read_worktree(observer, params, branch=branch)["result"]
    assert current["git"]["checkout_revision"] != before["git"]["checkout_revision"]
    reply = start(current)
    assert reply.get("result", {}).get("status") == "checkout_created", reply
    result = reply["result"]
    assert result["fork"]["status"] == "launched", result
    assert result["fork"]["operation_id"] == result["operation_id"]
    expected = state / place.name / "worktree-smoke"
    assert result["worktree_path"] == str(expected)
    child = result["fork"]["child"]
    origins = {"revision": 1, "origins": [{"source_pane_id": params["pane_id"], "child_pane_id": child["pane_id"]}]}
    assert observer.request(31, "graph_fork_origins_get")["result"] == origins
    assert all(child[field] != params[field] for field in ("workspace_id", "pane_id", "run_id"))
    assert ready(argv).splitlines() == [str(expected), "--resume", session, "--fork-session"]
    assert git_at(expected, "rev-parse", "HEAD") == current_head
    assert git_at(expected, "branch", "--show-current").decode().strip() == branch
    assert (expected / "tracked").read_text() == "committed" and not (expected / "untracked").exists()
    assert (place / "tracked").read_text() == "modified" and (place / ".git/index").read_bytes() == index
    assert git_at(place, "branch", "--show-current") == b"main\n"
    workspaces = observer.state()["snapshot"]["workspaces"]
    assert len(workspaces) == 2
    [new_workspace] = [row for row in workspaces if row["id"] == child["workspace_id"]]
    assert new_workspace["cwd"] == str(expected) and new_workspace["label"] == branch

    terminal = attach(stack, url, cookie, child["pane_id"], child["run_id"])
    while "Do you want to proceed?" not in terminal.text():
        terminal.event()
    search = {**child, "operation_id": result["operation_id"]}
    read_readiness(observer, search, "awaiting_input")
    assert terminal.input(child["pane_id"], child["run_id"], b"ready\n")["accepted_bytes"] == 6
    read_readiness(observer, search, "ready")
    assert terminal.input(child["pane_id"], child["run_id"], b"return\n")["accepted_bytes"] == 7
    text = b"WORKTREE_SOURCE_STILL_LIVE\n"
    parent = attach(stack, url, cookie, params["pane_id"], params["run_id"])
    assert parent.input(params["pane_id"], params["run_id"], text)["accepted_bytes"] == len(text)
    assert ready(origin_input) == text.decode()
    print("ok worktree fork: Git checkout, separate workspace and child PTY, fixed argv, child readiness and origin input")

    duplicate = read_worktree(observer, params, branch=branch)["result"]
    assert duplicate["git"]["branch_exists"] is True
    rejected = start(duplicate)
    assert rejected.get("result") == {"status": "checkout_rejected", "reason": "branch_exists"}, rejected
    assert len(observer.state()["snapshot"]["workspaces"]) == 2
    print("ok worktree fork: duplicate branch is rejected without another workspace")

    denied_branch = "worktree/Revoked"
    delayed = read_worktree(observer, params, branch=denied_branch)["result"]
    separate_cookie = login(url, token)
    pending = setup_screen(stack, url, separate_cookie)
    argv.unlink()
    (root / "hold-child-shell").touch()
    pending.send(1, json.dumps({"id": 22, "method": method, "params": {
        **params, "branch": denied_branch, "preview_id": delayed["preview_id"],
        "checkout_revision": delayed["git"]["checkout_revision"],
    }}).encode())
    assert ready(root / "child-shell-held") == "held"
    published_by = time.monotonic() + 4
    while len(observer.state()["snapshot"]["workspaces"]) != 3:
        assert time.monotonic() < published_by, "prepared fork workspace was not published"
        time.sleep(MANAGEMENT_POLL_INTERVAL)
    concurrent = start(delayed, denied_branch)
    assert concurrent.get("error", {}).get("code") == "capacity", concurrent
    assert len(observer.state()["snapshot"]["workspaces"]) == 3
    print("ok worktree fork: a second connection cannot start the same source while the first shell is pending")
    call(url, "/api/v1/logout", cookie=separate_cookie, method="POST")
    while True:
        opcode, data = pending.frame()
        if opcode == 8:
            break
        if opcode == 9:
            pending.send(10, data)
        elif opcode == 1:
            assert json.loads(data).get("id") != 22, "revoked session received a response"
    deadline = time.monotonic() + 9
    while len(observer.state()["snapshot"]["workspaces"]) != 2:
        assert time.monotonic() < deadline, "unused fork workspace did not retire"
        time.sleep(MANAGEMENT_POLL_INTERVAL)
    path = state / place.name / "worktree-revoked"
    assert git_at(path, "branch", "--show-current").decode().strip() == denied_branch
    assert not argv.exists(), "revoked fork ran a child command"
    assert observer.request(32, "graph_fork_origins_get")["result"] == origins
    print("ok worktree fork: logout after Git creation retains the checkout and reclaims the unused terminal")

    (root / "hold-child-shell").unlink()
    git_at(place, "config", "filter.review.required", "true")
    failed_branch = "worktree/Filter"
    filtered = read_worktree(observer, params, branch=failed_branch)["result"]
    failure = start(filtered, failed_branch)["result"]
    assert failure["status"] == "checkout_unconfirmed", failure
    assert failure["worktree_path"] == str(state / place.name / "worktree-filter")
    assert uuid.UUID(failure["operation_id"]).int != 0
    assert git_at(place, "show-ref", "--verify", f"refs/heads/{failed_branch}")
    assert (place / "tracked").read_text() == "modified" and (place / ".git/index").read_bytes() == index
    assert len(observer.state()["snapshot"]["workspaces"]) == 2 and not argv.exists()
    assert observer.request(33, "graph_fork_origins_get")["result"] == origins
    print("ok worktree fork: a required external filter cannot run and the retained Git path is reported")


def verify_cli_worktree(root, place, stack, observer, pane, cli, url, token, cookie):
    from smoke_terminal_viewer import FrameGate, management_tap

    git_at(place, "init", "-qb", "main")
    (place / "tracked").write_text("seed")
    git_at(place, "add", "tracked")
    git_at(place, "commit", "-qm", "seed")
    head = git_at(place, "rev-parse", "HEAD")

    def workspaces():
        return {item["id"]: item for item in observer.state()["snapshot"]["workspaces"]}

    def command(branch, *flags, endpoint=url):
        return [cli, "agent", "fork", pane[:8], "--url", endpoint, "--worktree", branch, "--json", *flags]

    def environment(session):
        return {"PATH": os.defpath, "SODA_SESSION": session.split("=", 1)[1]}

    for expected, flags in [("ready", []), ("launched", ["--no-wait"]), ("timeout", ["--timeout", "0"])]:
        branch = "cli-" + expected
        target = root / "state/worktrees" / place.name / branch
        before = set(workspaces())
        with subprocess.Popen(command(branch, *flags), env=environment(cookie), text=True,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
            try:
                deadline = time.monotonic() + 10
                while True:
                    visible = workspaces()
                    added = set(visible) - before
                    if added:
                        [workspace] = added
                        break
                    if process.poll() is not None:
                        _, stderr = process.communicate()
                        raise AssertionError(f"worktree CLI exited before creating a workspace: {stderr.strip()}")
                    assert time.monotonic() < deadline, "CLI did not publish the worktree workspace"
                    time.sleep(MANAGEMENT_POLL_INTERVAL)
                row = visible[workspace]
                assert row["cwd"] == str(target) and row["label"] == branch
                child = row["tabs"][0]["panes"][0]["id"]
                child_run = call(url, f"/api/v1/panes/{child}/status", cookie=cookie)[1]["run_id"]
                screen = attach(stack, url, cookie, child, child_run)
                while "Do you want to proceed?" not in screen.text():
                    screen.event()
                if expected == "ready":
                    assert process.poll() is None
                    assert screen.input(child, child_run, b"ready\n")["accepted_bytes"] == 6
                stdout, stderr = process.communicate(timeout=10)
            finally:
                if process.poll() is None:
                    process.kill()
                    process.communicate()
        if expected == "timeout":
            assert process.returncode == 1 and not stdout
            error = json.loads(stderr)["error"]
            assert error["name"] == "ForkWaitTimeout" and str(target) in error["message"], error
            assert all(value in error["message"] for value in (workspace, child, child_run)), error
        else:
            assert process.returncode == 0 and not stderr, (stdout, stderr)
            reply = json.loads(stdout)
            assert reply["status"] == expected and reply["worktree_path"] == str(target)
            assert reply["child"] == {"workspace_id": workspace, "pane_id": child, "run_id": child_run}
        assert git_at(target, "rev-parse", "HEAD") == head
        if expected != "ready":
            assert screen.input(child, child_run, b"ready\n")["accepted_bytes"] == 6
        assert screen.input(child, child_run, b"return\n")["accepted_bytes"] == 7
        assert set(workspaces()) == before | {workspace}
        print(f"ok CLI worktree fork: {expected} preserves the exact checkout and child")

    count = len(workspaces())
    duplicate = subprocess.run(command("cli-ready"), env=environment(cookie), text=True,
                               capture_output=True, timeout=10)
    assert duplicate.returncode == 1 and not duplicate.stdout
    assert json.loads(duplicate.stderr)["error"]["name"] == "ForkWorktreeRejected"
    assert len(workspaces()) == count
    print("ok CLI worktree fork: an existing branch is rejected before a second start")

    expired = login(url, token)
    call(url, "/api/v1/logout", cookie=expired, method="POST")
    denied = subprocess.run(command("cli-expired"), env=environment(expired), text=True,
                            capture_output=True, timeout=10)
    assert denied.returncode == 3 and not denied.stdout, denied.stderr
    assert json.loads(denied.stderr)["error"]["name"] == "AuthenticationError"
    assert len(workspaces()) == count
    assert not (root / "state/worktrees" / place.name / "cli-expired").exists()
    print("ok CLI worktree fork: an expired session cannot prepare a checkout")

    class CutReply(FrameGate):
        def __init__(self, requests, method):
            super().__init__(cut=True, suppress_following=False)
            self.requests = requests
            self.method = method
            self.release.set()

        def takes(self, packet):
            return "result" in packet and any(
                request.get("method") == self.method and request.get("id") == packet.get("id")
                for request in self.requests
            )

    def diagnose(result, name):
        assert result.returncode == 1 and not result.stdout, (result.returncode, result.stdout, result.stderr)
        error = json.loads(result.stderr)["error"]
        assert error["name"] == name, error
        return error["message"]

    target_root = root / "state/worktrees" / place.name
    for branch, method, error, expected_starts in [
        ("cli-before-start", "agent_fork_worktree_preview", "ForkPreviewUnavailable", 0),
        ("cli-after-start", "agent_fork_worktree_start", "ForkOutcomeUnknown", 1),
    ]:
        target = target_root / branch
        with management_tap(url) as tap:
            gate = CutReply(tap.commands, method)
            tap.gate = gate
            result = subprocess.run(command(branch, "--no-wait", endpoint=tap.url), env=environment(cookie),
                                    text=True, capture_output=True, timeout=15)
            assert gate.held.is_set(), tap.commands
            message = diagnose(result, error)
            assert sum(row.get("method") == "agent_fork_worktree_start" for row in tap.commands) == expected_starts
        if expected_starts:
            assert str(target) in message and git_at(target, "rev-parse", "HEAD") == head
        else:
            assert not target.exists() and len(workspaces()) == count
        print(f"ok CLI worktree fork: {error} after cutting {method} reply, start requests {expected_starts}")

    (root / "hold-child-shell").touch()
    try:
        shell_branch = "cli-shell-failed"
        failed = subprocess.run(command(shell_branch, "--no-wait"), env=environment(cookie), text=True,
                                capture_output=True, timeout=42)
        message = diagnose(failed, "ForkShellNotReady")
        target = target_root / shell_branch
        assert str(target) in message and "created worktree" in message
        assert git_at(target, "rev-parse", "HEAD") == head
        print("ok CLI worktree fork: a child shell failure reports the confirmed checkout")
    finally:
        (root / "hold-child-shell").unlink()

    (place / ".gitattributes").write_text("tracked filter=review\n")
    git_at(place, "add", ".gitattributes")
    git_at(place, "commit", "-qm", "fixture filter")
    git_at(place, "config", "filter.review.smudge", "/usr/bin/git")
    git_at(place, "config", "filter.review.required", "true")
    count = len(workspaces())
    filter_branch = "cli-filter-failed"
    failed = subprocess.run(command(filter_branch), env=environment(cookie), text=True,
                            capture_output=True, timeout=16)
    message = diagnose(failed, "ForkWorktreeUnconfirmed")
    target = target_root / filter_branch
    assert "planned worktree" in message and str(target) in message
    assert git_at(place, "show-ref", "--verify", f"refs/heads/{filter_branch}")
    assert len(workspaces()) == count
    print("ok CLI worktree fork: the required-filter failure reports the unconfirmed checkout path")


def graph_revision(observer, subscription, revision):
    while True:
        opcode, raw = observer.frame()
        if opcode == 9:
            observer.send(10, raw)
        elif opcode == 1:
            packet = json.loads(raw)
            if packet.get("event") == "graph_settings_changed":
                assert packet["subscription_id"] == subscription["subscription_id"], packet
                assert packet["state"] == {"kind": "current", "revision": revision}, packet
                return
        else:
            assert opcode != 8, "graph watch connection closed"


def verify_fork_origins(place, stack, observer, params, url, token, cookie, preview, argv, session, in_worktree):
    peer = setup_screen(stack, url, login(url, token))
    assert observer.request(11, "graph_fork_origins_get")["result"] == {"revision": 0, "origins": []}
    first = observer.request(10, "graph_settings_watch")["result"]
    second = peer.request(10, "graph_settings_watch")["result"]
    assert first["state"] == second["state"] == {"kind": "current", "revision": 0}
    assert observer.request(12, "graph_fork_origins_get", {"child": params["pane_id"]})["error"]["code"] == "invalid_request"
    control = setup_screen(stack, url, cookie)
    if in_worktree:
        git_at(place, "init", "-qb", "main")
        (place / "seed").write_text("fixture checkout")
        git_at(place, "add", "seed")
        git_at(place, "commit", "-qm", "initial")
        branch = "origins/graph"
        git = read_worktree(control, params, branch=branch)["result"]
        method = "agent_fork_worktree_start"
        start_fields = {**params, "preview_id": git["preview_id"], "branch": branch,
                        "checkout_revision": git["git"]["checkout_revision"]}
    else:
        method = "agent_fork_start"
        start_fields = {**params, "preview_id": preview["preview_id"]}

    invalid = {**start_fields, "preview_id": str(uuid.uuid4())}
    stale = control.request(16, method, invalid)
    assert stale["error"]["code"] == "agent_changed", stale
    assert observer.request(13, "graph_fork_origins_get")["result"] == {"revision": 0, "origins": []}
    control.send(1, json.dumps({"id": 17, "method": method, "params": start_fields}).encode())
    actual = fork_reply(control, 17, method)["result"]
    cwd = str(place)
    if in_worktree:
        assert actual["status"] == "checkout_created", actual
        assert git_at(Path(actual["worktree_path"]), "branch", "--show-current").strip() == branch.encode()
        cwd = actual["worktree_path"]
        actual = actual["fork"]
    assert actual["status"] == "launched", actual
    assert ready(argv).splitlines() == [cwd, "--resume", session, "--fork-session"]
    child = actual["child"]
    assert child["pane_id"] != params["pane_id"] and child["run_id"] != params["run_id"]
    graph_revision(observer, first, 1)
    graph_revision(peer, second, 1)
    row = {"source_pane_id": params["pane_id"], "child_pane_id": child["pane_id"]}
    for connection in (observer, peer):
        assert connection.request(14, "graph_fork_origins_get")["result"] == {"revision": 1, "origins": [row]}
        assert connection.request(15, "graph_links_get")["result"]["links"] == []
        assert connection.request(16, "graph_history")["result"]["runs"] == []
    print(f"ok fork annotations: {'worktree' if in_worktree else 'same directory'} publishes one origin to two connections without any delivery")
    return token, child, row


def verify_origin_after_restart(root, observation, in_worktree):
    token, child, row = observation
    with server(root) as (url, _), ExitStack() as stack:
        cookie = login(url, token)
        observer = setup_screen(stack, url, cookie)
        assert observer.request(2, "graph_fork_origins_get")["result"] == {"revision": 1, "origins": [row]}
        if in_worktree:
            call(url, f"/api/v1/workspaces/{child['workspace_id']}", cookie=cookie, method="DELETE")
        else:
            call(url, "/api/v1/workspace-operations", {"op": "close_pane", "pane_id": child["pane_id"]}, cookie=cookie)
        assert observer.request(3, "graph_fork_origins_get")["result"] == {"revision": 1, "origins": []}
        print("ok fork annotations: a normal restart retains the annotation and removing a terminal hides it")


def worktree_notice_repository(place):
    repository = place.parent
    git_at(repository, "init", "-qb", "main")
    (place / "tracked").write_text("isolated fixture")
    git_at(repository, "add", "nested/tracked")
    git_at(repository, "commit", "-qm", "initial")
    return repository


def captured_notice_bytes(record, suffix):
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        captured = record.read_bytes()
        if captured.endswith(suffix):
            return captured
        time.sleep(MANAGEMENT_POLL_INTERVAL)
    raise AssertionError(("missing PTY input", captured))


def verify_worktree_notice(root, place, stack, observer, params, url, token, cookie):
    repository = worktree_notice_repository(place)
    method = "agent_fork_notice_status"

    def read_notice(query, expected):
        deadline = time.monotonic() + 7
        while time.monotonic() < deadline:
            result = observer.request(30, method, query)["result"]
            assert result["operation_id"] == query["operation_id"]
            assert result["child"] == {key: value for key, value in query.items() if key != "operation_id"}
            if result["status"] == expected:
                return result
            assert result["status"] == "waiting", result
            time.sleep(MANAGEMENT_POLL_INTERVAL)
        raise AssertionError(("first notice", expected, result))

    branches = {
        "notice-selected": (True, "sent"),
        "notice-off": (False, "off"),
        "notice-disconnected": (True, "skipped"),
        "notice-replaced": (True, "skipped"),
    }
    for branch, (notice, expected) in branches.items():
        control = setup_screen(stack, url, login(url, token))
        preview = read_worktree(control, params, branch=branch)["result"]
        start = {**params, "preview_id": preview["preview_id"], "branch": branch,
                 "checkout_revision": preview["git"]["checkout_revision"]}
        if notice:
            start["first_notice"] = True
        result = control.request(17, "agent_fork_worktree_start", start)["result"]
        assert result["status"] == "checkout_created" and result["fork"]["status"] == "launched", result
        child = result["fork"]["child"]
        query = {"operation_id": result["operation_id"], **child}
        terminal = attach(stack, url, cookie, child["pane_id"], child["run_id"])
        read_notice(query, "waiting" if notice else "off")
        if branch == "notice-replaced":
            read_readiness(observer, query, "detecting")
            assert terminal.input(child["pane_id"], child["run_id"], b"replace\n")["accepted_bytes"] == 8
            terminal.close()
            ending = read_notice(query, "skipped")
            assert ending["reason"] == "agent_changed", ending
            terminal = attach(stack, url, cookie, child["pane_id"], child["run_id"])
        read_readiness(observer, query, "awaiting_input")
        wrong = observer.request(29, method, {**query, "run_id": str(uuid.uuid4())})
        assert wrong.get("error", {}).get("code") == "agent_not_found", wrong
        checkout = Path(result["worktree_path"])
        record = root / "notice-fixture" / (checkout.name + ".input")
        assert record.read_bytes() == b"", "wrote notice bytes while the child was asking for permission"

        if branch == "notice-disconnected":
            control.close()
            ending = read_notice(query, "skipped")
            assert ending["reason"] == "authority_lost", ending
            replacement = setup_screen(stack, url, login(url, token))
            assert replacement.request(41, method, query)["result"] == ending

        if branch == "notice-selected":
            resized = call(url, f"/api/v1/panes/{child['pane_id']}/resize",
                           {"cols": 80, "rows": 40, "pixel_width": 0, "pixel_height": 0},
                           cookie=cookie, connection=terminal.connection, run=child["run_id"])[1]
            assert resized == {"resized": True}, resized
        assert terminal.input(child["pane_id"], child["run_id"], b"ready\n")["accepted_bytes"] == 6
        if branch == "notice-selected":
            while "Authorization required" not in terminal.text():
                terminal.event()
        terminal.close()
        if branch == "notice-selected":
            read_readiness(observer, query, "detected")
            time.sleep(2.25)
            status = observer.request(31, method, query)["result"]
            assert status["status"] == "waiting", status
            assert record.read_bytes() == b"", "wrote notice bytes while authorization was visible"
            record.with_suffix(".clear").touch()
        read_readiness(observer, query, "ready")
        if branch == "notice-selected":
            read_notice(query, "sent")
            captured = captured_notice_bytes(record, b"\x1b[201~\r")
            assert captured.startswith(b"\x1b[200~"), captured
            text = captured.removeprefix(b"\x1b[200~").removesuffix(b"\x1b[201~\r").decode()
            assert f"作業フォルダは `{checkout}`" in text
            assert f"元のフォルダ `{repository}`" in text and str(place) not in text
        else:
            read_notice(query, expected)
            captured = b""
        terminal = attach(stack, url, cookie, child["pane_id"], child["run_id"])
        assert terminal.input(child["pane_id"], child["run_id"], b"manual")["accepted_bytes"] == 6
        assert captured_notice_bytes(record, b"manual") == captured + b"manual"
        call(url, f"/api/v1/workspaces/{child['workspace_id']}", cookie=cookie, method="DELETE")
        read_notice(query, expected)
        print(f"ok worktree first notice: {branch} after real Git, permissions and terminal input")


def verify_cli_worktree_notice(root, place, stack, observer, pane, cli, url, cookie):
    from smoke_terminal_viewer import FrameGate, management_tap

    repository = worktree_notice_repository(place)
    env = {"PATH": os.defpath, "SODA_SESSION": cookie.split("=", 1)[1]}
    start_method = "agent_fork_worktree_start"
    readiness_method = "agent_fork_status"
    notice_method = "agent_fork_notice_status"
    legacy = os.environ.get("SODA_TEST_LEGACY_SODACTL")

    def command(executable, endpoint, *flags):
        return [executable, "agent", "fork", pane[:8], "--url", endpoint, *flags]

    rejected = [["--first-notice"], ["--worktree", "cli-invalid", "--first-notice", "--no-wait"]]
    with management_tap(url) as tap:
        for flags in rejected:
            result = subprocess.run(command(cli, tap.url, *flags), env=env, capture_output=True, timeout=8)
            assert result.returncode == 2 and not result.stdout and not tap.commands
        if legacy:
            result = subprocess.run(command(legacy, tap.url, "--worktree", "cli-legacy", "--first-notice"),
                                    env=env, capture_output=True, timeout=8)
            assert result.returncode == 2 and not result.stdout and not tap.commands
            print("ok CLI worktree first notice: fixed old CLI rejected opt-in before sending a request")

    class ReadGate(FrameGate):
        def __init__(self, requests, method, wanted, cut):
            super().__init__(cut=cut, suppress_following=False)
            self.requests = requests
            self.method = method
            self.wanted = wanted
            self.response = None
            if cut:
                self.release.set()

        def takes(self, packet):
            result = packet.get("result", {})
            matched = (self.wanted is None or result.get("status") == self.wanted) and bool(result) and any(
                row.get("method") == self.method and row.get("id") == packet.get("id") for row in self.requests
            )
            if matched:
                self.response = result
            return matched

    for mode in ("sent", "off", "status-cut", "deadline", "readiness-cut", "text"):
        branch = "cli-" + mode
        checkout = root / "state/worktrees" / repository.name / branch
        flags = ["--worktree", branch]
        if mode != "text":
            flags.append("--json")
        if mode != "off":
            flags.append("--first-notice")
        if mode == "deadline":
            flags.extend(["--timeout", "5000"])
        with management_tap(url) as tap:
            interception = {
                "sent": (notice_method, "sent", False),
                "status-cut": (notice_method, None, True),
                "deadline": (notice_method, None, False),
                "readiness-cut": (readiness_method, "awaiting_input", True),
            }.get(mode)
            gate = ReadGate(tap.commands, *interception) if interception is not None else None
            if gate:
                tap.gate = gate
            with subprocess.Popen(command(cli, tap.url, *flags), env=env, text=True,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
                try:
                    stop = time.monotonic() + 10
                    while True:
                        workspaces = observer.state()["snapshot"]["workspaces"]
                        matched = next((row for row in workspaces if row["cwd"] == str(checkout)), None)
                        if matched is not None:
                            break
                        assert process.poll() is None and time.monotonic() < stop, tap.commands
                        time.sleep(MANAGEMENT_POLL_INTERVAL)
                    child = matched["tabs"][0]["panes"][0]["id"]
                    run = call(url, f"/api/v1/panes/{child}/status", cookie=cookie)[1]["run_id"]
                    location = {"workspace_id": matched["id"], "pane_id": child, "run_id": run}
                    terminal = attach(stack, url, cookie, child, run)
                    while "Do you want to proceed?" not in terminal.text():
                        terminal.event()
                    record = root / "notice-fixture" / (checkout.name + ".input")
                    assert record.read_bytes() == b""
                    if mode != "readiness-cut":
                        assert process.poll() is None
                        assert terminal.input(child, run, b"ready\n")["accepted_bytes"] == 6
                    terminal.close()

                    if gate is not None:
                        assert gate.held.wait(6), tap.commands
                        if mode == "sent":
                            captured_notice_bytes(record, b"\x1b[201~\r")
                            assert process.poll() is None, "CLI accepted readiness without waiting for the notice"
                            gate.release.set()
                    stdout, stderr = process.communicate(timeout=12)
                finally:
                    if gate is not None:
                        gate.release.set()
                    if process.poll() is None:
                        process.kill()
                        process.communicate()

            starts = [row for row in tap.commands if row.get("method") == start_method]
            assert len(starts) == 1 and starts[0]["params"]["branch"] == branch, tap.commands
            if mode == "off":
                assert "first_notice" not in starts[0]["params"]
            else:
                assert starts[0]["params"]["first_notice"] is True
            query = next(row["params"] for row in tap.commands if row.get("method") == readiness_method)
            assert query == {"operation_id": query["operation_id"], **location}, query
            reads = [row["params"] for row in tap.commands if row.get("method") == notice_method]
            if mode in ("off", "readiness-cut"):
                assert not reads and record.read_bytes() == b""
            else:
                assert reads and all(read == query for read in reads), reads
            if mode == "readiness-cut":
                assert process.returncode == 1 and not stdout, (stdout, stderr)
                error = json.loads(stderr)["error"]
                assert error["name"] == "ForkStatusUnavailable", error
                assert all(value in error["message"] for value in (str(checkout), *query.values())), error
            else:
                assert process.returncode == 0 and not stderr, (stdout, stderr)
                expected = {"operation_id": query["operation_id"], "child": location,
                            "status": "ready", "worktree_path": str(checkout)}
                if mode == "text":
                    assert str(checkout) in stdout and "first notice: sent\n" in stdout, stdout
                else:
                    if mode != "off":
                        expected["first_notice"] = {"status": "sent" if mode == "sent" else "unavailable"}
                    assert json.loads(stdout) == expected, stdout
            if mode in ("sent", "text"):
                written = captured_notice_bytes(record, b"\x1b[201~\r")
                assert written.startswith(b"\x1b[200~") and written.endswith(b"\x1b[201~\r"), written
                assert written.count(b"\x1b[200~") == 1
                assert f"`{checkout}`".encode() in written and f"`{repository}`".encode() in written
            assert git_at(checkout, "branch", "--show-current").decode().strip() == branch
            call(url, f"/api/v1/workspaces/{location['workspace_id']}", cookie=cookie, method="DELETE")
            print(f"ok CLI worktree first notice: {mode} retained the same start and checkout")

    launcher = root / "stand-in 'bin" / "claude"
    hidden = launcher.with_name("unavailable")
    launcher.rename(hidden)
    try:
        with management_tap(url) as tap:
            gate = ReadGate(tap.commands, start_method, "checkout_created", False)
            gate.release.set()
            tap.gate = gate
            branch = "cli-executable-missing"
            result = subprocess.run(command(cli, tap.url, "--worktree", branch, "--json", "--first-notice"),
                                    env=env, text=True, capture_output=True, timeout=12)
            assert result.returncode == 1 and not result.stdout, (result.returncode, result.stdout, result.stderr)
            assert gate.response and gate.response["fork"] == {
                "status": "unavailable", "reason": "executable_unavailable",
            }, gate.response
            assert sum(row["method"] == start_method for row in tap.commands) == 1
            assert not any(row["method"] == notice_method for row in tap.commands)
            error = json.loads(result.stderr)["error"]
            assert error["name"] == "ForkUnavailable", error
            assert gate.response["worktree_path"] in error["message"], error
            assert gate.response["operation_id"] in error["message"], error
            assert git_at(gate.response["worktree_path"], "branch", "--show-current").decode().strip() == branch
            print("ok CLI worktree first notice: missing executable reports the confirmed checkout and operation")
    finally:
        hidden.rename(launcher)


def exercise(root, cli, check_readiness, check_cli, worktree_mode):
    launch_dir = root / "stand-in 'bin"
    launch_dir.mkdir()
    for_notice = worktree_mode in ("--worktree-notice", "--cli-worktree-notice")
    place = root / "notice repository" / "nested" if for_notice else root / "actor directory"
    place.mkdir(parents=True)
    entry = launch_dir / "claude"
    result = root / "argv-and-cwd"
    entry.write_text(
        "#!/bin/sh\n"
        + f"printf '%s\\n' \"$PWD\" \"$@\" > {shlex.quote(str(result))}\n"
        + (notice_command(root) if for_notice
           else readiness_command(root) if check_readiness else "")
    )
    entry.chmod(0o700)
    hold = root / "hold-child-shell"
    held = root / "child-shell-held"
    shell = launch_dir / "sh"
    shell.write_text(
        "#!/bin/sh\n"
        + 'case "$PWD" in\n'
        + f'  {shlex.quote(str(place))}|{shlex.quote(str(root / "state/worktrees"))}/*)\n'
        + f'    if [ -f {shlex.quote(str(hold))} ]; then\n'
        + f"      printf held > {shlex.quote(str(held))}\n"
        + '      exec /bin/sleep 60\n    fi;;\nesac\nexec /bin/sh "$@"\n'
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
        assert set(preview) == {"status", "session_head", "preview_id", "engine"} and preview["engine"] == "claude"
        assert preview["status"] == "available" and preview["session_head"] == session[:8]
        assert uuid.UUID(preview["preview_id"]).int != 0

        rejected = observer.request(6, "agent_fork_preview", {**params, "session_id": session})
        assert rejected.get("error", {}).get("code") == "invalid_request"
        assert [terminal["id"] for terminal in panes(observer)] == [pane]
        print("ok agent fork: real hook and strict management preview")

        if worktree_mode in ("--fork-origins", "--fork-origins-worktree"):
            return verify_fork_origins(place, stack, observer, params, url, token, cookie,
                                       preview, result, session, worktree_mode == "--fork-origins-worktree")

        if worktree_mode == "--worktree-preview":
            verify_worktree_preview(root, place, observer, parent, params, preview, origin_input)
            return
        if worktree_mode == "--worktree-start":
            verify_worktree_start(root, place, stack, observer, params, url, token, cookie, result, origin_input, session)
            return
        if worktree_mode == "--worktree-notice":
            verify_worktree_notice(root, place, stack, observer, params, url, token, cookie)
            return
        if worktree_mode == "--cli-worktree":
            verify_cli_worktree(root, place, stack, observer, pane, cli, url, token, cookie)
            return
        if worktree_mode == "--cli-worktree-notice":
            verify_cli_worktree_notice(root, place, stack, observer, pane, cli, url, cookie)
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
    flags = mode[0] if mode else None
    assert flags in (None, "--readiness", "--cli-fork", "--worktree-preview", "--worktree-start",
                     "--cli-worktree", "--fork-origins", "--fork-origins-worktree", "--worktree-notice",
                     "--cli-worktree-notice") and len(mode) <= 1
    with tempfile.TemporaryDirectory(prefix="soda-agent-fork-") as directory:
        root = Path(directory)
        observation = exercise(root, Path(sys.argv[2]).resolve(strict=True),
                               flags in ("--readiness", "--cli-fork", "--worktree-start", "--cli-worktree"),
                               flags == "--cli-fork", flags)
        if flags in ("--fork-origins", "--fork-origins-worktree"):
            verify_origin_after_restart(root, observation, flags == "--fork-origins-worktree")
