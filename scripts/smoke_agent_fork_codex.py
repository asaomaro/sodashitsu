#!/usr/bin/env python3
"""Exercise Codex forks through a normal management socket and Linux PTYs."""

from contextlib import ExitStack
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

from smoke_agent_fork import captured_notice_bytes, git_at, panes, read_readiness, read_worktree, ready, send_fork, wait_for_count
from smoke_graph_lineage import attach
from smoke_operator_requests import call, login, server, setup_screen
from smoke_terminal_default_launch import outer
from smoke_terminal_tab_navigation import started
from smoke_terminal_viewer import FrameGate, management_tap, resize


def fixture(root, cli, notice=False):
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
import signal
import sys
import select
import subprocess
import tty

record, cli, notice, *arguments = sys.argv[1:]
record = Path(record)
pending = record.with_suffix('.tmp')
pending.write_text(json.dumps([os.getcwd(), arguments]))
record.with_suffix('.pid').write_text(str(os.getpid()))
if notice == 'yes':
    record.with_suffix('.bytes').touch()
pending.rename(record)
blocked = True
def draw(*_):
    rows = os.get_terminal_size(1).lines
    if blocked:
        data = (f'\x1b[2J\x1b[{rows - 5};1HWould you like to run the following command?'
                f'\x1b[{rows - 4};1H› 1. Yes, proceed (y)'
                f'\x1b[{rows - 3};1H  2. No, and tell Codex what to do differently (esc)'
                f'\x1b[{rows - 2};1HPress enter to confirm or esc to cancel\x1b[{rows - 4};3H')
    else:
        data = f'\x1b[2J\x1b[{rows - 2};1H› \x1b[{rows - 1};1H? for shortcuts\x1b[{rows - 2};3H'
    if notice == 'yes' and not blocked:
        data = '\x1b[?2004h' + data
    os.write(1, data.encode())
signal.signal(signal.SIGWINCH, draw)
if notice == 'yes':
    os.write(1, b'\x1b[?1049h')
draw()
assert sys.stdin.readline() == 'ready\n'
record.with_suffix('.accepted').write_text('ready')
blocked = False
draw()
if notice == 'yes':
    tty.setraw(0)
    captured = record.with_suffix('.bytes')
    captured.touch()
    reported = None
    while True:
        marker = record.with_suffix('.session')
        if marker.exists() and marker.read_text() != reported:
            reported = marker.read_text()
            subprocess.run([cli, 'agent', 'report-hook', '--engine', 'codex'],
                input=json.dumps({'hook_event_name': 'SessionStart', 'session_id': reported, 'source': 'startup'}),
                text=True, check=True, capture_output=True)
            record.with_suffix('.reported').write_text(reported)
        if select.select([0], [], [], .1)[0]:
            data = os.read(0, 4096)
            if not data:
                break
            with captured.open('ab') as out:
                out.write(data)
            if 'notice-partial' in os.getcwd() and b'\x1b[201~' in captured.read_bytes() and not blocked:
                blocked = True
                draw()
                record.with_suffix('.blocked').write_text(str(os.getpid()))
    sys.exit()
for line in sys.stdin:
    record.with_suffix('.input').write_text(line)
""")
    launcher = programs / "codex"
    launcher.write_text("#!/bin/sh\nexec " + shlex.join(
        [str(codex), str(child), str(root / "child-argv"), cli, "yes" if notice else "no"]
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


def exercise_clients(root, soda, cli):
    place = root / "working 'directory"
    place.mkdir()
    search, parent_command = fixture(root, cli)
    session = str(uuid.uuid4())
    with server(root, search_path=search) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        created = call(url, "/api/v1/workspaces", {"cwd": str(place), "shell": "/bin/sh"},
                       cookie=cookie, expected=201)[1]
        pane = created["pane_id"]
        run = run_id(url, cookie, pane)
        parent = attach(stack, url, cookie, pane, run)
        manager = setup_screen(stack, url, cookie)
        guarded_input(parent, pane, run, parent_command(place, session))
        assert ready(root / "parent.reported") == "reported"
        current_preview(manager, {"workspace_id": created["workspace_id"], "pane_id": pane, "run_id": run})
        # The CLI performs its own preview; allow the preceding read-only probe to retire.
        time.sleep(.5)
        env = {"PATH": os.defpath, "SODA_SESSION": cookie.split("=", 1)[1]}
        result = subprocess.run([cli, "agent", "fork", pane[:8], "--url", url, "--json", "--no-wait"],
                                env=env, capture_output=True, text=True, timeout=20)
        assert result.returncode == 0, (result.stdout, result.stderr)
        receipt = json.loads(result.stdout)
        assert receipt["status"] == "launched"
        child = receipt["child"]
        assert child["workspace_id"] == created["workspace_id"] and child["pane_id"] != pane
        assert run_id(url, cookie, child["pane_id"]) == child["run_id"]
        target = attach(stack, url, cookie, child["pane_id"], child["run_id"])
        while "Would you like to run the following command?" not in target.text():
            target.event()
        assert json.loads(ready(root / "child-argv")) == [str(place), ["fork", session, "--cd", str(place)]]
        guarded_input(target, child["pane_id"], child["run_id"], "ready")
        guarded_input(target, child["pane_id"], child["run_id"], "CLI_CHILD_INPUT")
        assert ready(root / "child-argv.input") == "CLI_CHILD_INPUT\n"
        print("ok Codex CLI: confirmed same-directory child and normal input", flush=True)

        env = {"PATH": search, "HOME": str(root), "LANG": "C.UTF-8", "TERM": "xterm-256color",
               "XDG_STATE_HOME": str(root)}
        with outer(soda, ["--state-dir", str(root / "state")], root / "viewer.pid", place, env) as (terminal, _):
            os.write(terminal.fd, b"\n")
            at = started(terminal, b"CODEX_FORK_ORIGIN")
            at = terminal.until(b"\x1b[?25h", at)
            os.write(terminal.fd, b"\x02\x1b[Z")
            at = terminal.until(f"input {pane[:8]}".encode(), at)
            resize(terminal.fd, 124, 31)
            at = terminal.until(b"\x1b[?25h", at)
            os.write(terminal.fd, b"\x02F")
            try:
                at = terminal.until(f"Fork Codex {session[:8]} from {pane[:8]}".encode(), at)
            except AssertionError:
                raise AssertionError(terminal.data[-4000:]) from None
            at = terminal.until(b"Same directory: Enter confirms, Esc cancels", at)
            os.write(terminal.fd, b"\r")
            try:
                at = terminal.until(b"Starting the fork", at)
            except AssertionError:
                raise AssertionError(terminal.data[-4000:]) from None
            deadline = time.monotonic() + 10
            while len(panes(manager)) != 3:
                assert time.monotonic() < deadline
                time.sleep(.1)
            added = {item["id"] for item in panes(manager)} - {pane, child["pane_id"]}
            assert len(added) == 1
            tui_child = added.pop()
            tui_run = run_id(url, cookie, tui_child)
            at = terminal.until(f"input {tui_child[:8]}".encode(), at)
            at = terminal.until(b"Would you like to run", at)
            assert json.loads(ready(root / "child-argv")) == [str(place), ["fork", session, "--cd", str(place)]]
            at = terminal.until(b"\x1b[?25h", at)
            (root / "child-argv.accepted").unlink()
            deadline = time.monotonic() + 5
            while not (root / "child-argv.accepted").exists():
                assert time.monotonic() < deadline
                os.write(terminal.fd, b"ready\r")
                time.sleep(.4)
            at = terminal.until(b"Fork child is ready", at)
            os.write(terminal.fd, b"TUI_CHILD_INPUT\r")
            deadline = time.monotonic() + 5
            while (root / "child-argv.input").read_text() != "TUI_CHILD_INPUT\n":
                assert time.monotonic() < deadline
                time.sleep(.05)
            assert run_id(url, cookie, tui_child) == tui_run
            print("ok Codex TUI: same-directory fork selects exact child and accepts normal input", flush=True)


def exercise_worktree(root, cli, expect_rejected=False):
    repo = root / "repository 'quoted"
    repo.mkdir()
    subdir = repo / "nested 'directory"
    subdir.mkdir()
    git_at(repo, "init", "-qb", "main")
    (repo / "tracked").write_text("committed")
    git_at(repo, "add", "tracked")
    git_at(repo, "commit", "-qm", "seed")
    (repo / "tracked").write_text("dirty")
    (repo / "untracked").write_text("local")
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
        guarded_input(parent, pane, run, parent_command(subdir, session))
        assert ready(root / "parent.reported") == "reported"
        same = current_preview(manager, source)
        branch = "codex/new"
        preview = read_worktree(manager, source, branch=branch)["result"]
        if expect_rejected:
            assert preview == {"status": "unavailable", "reason": "wrong_engine"}, preview
            assert len(manager.state()["snapshot"]["workspaces"]) == 1
            assert git_at(repo, "branch", "--list", branch) == b""
            print("ok fixed previous distribution rejects Codex worktree without Git or child effects", flush=True)
            return
        assert preview["status"] == "available" and preview["preview_id"] == same["preview_id"], preview
        def start(checked):
            return manager.request(28, "agent_fork_worktree_start", {**source, "branch": branch,
                "preview_id": checked["preview_id"], "checkout_revision": checked["git"]["checkout_revision"]})
        changed = root / "parent.changed"
        guarded_input(parent, pane, run, {"cwd": str(repo)})
        assert json.loads(ready(changed)) == {"cwd": str(repo)}
        assert start(preview)["error"]["code"] == "agent_changed"
        assert git_at(repo, "branch", "--list", branch) == b""
        changed.unlink()
        guarded_input(parent, pane, run, {"cwd": str(subdir)})
        assert json.loads(ready(changed)) == {"cwd": str(subdir)}
        changed.unlink()
        replacement = str(uuid.uuid4())
        guarded_input(parent, pane, run, {"session": replacement})
        assert json.loads(ready(changed)) == {"session": replacement}
        assert start(preview)["error"]["code"] == "agent_changed"
        assert git_at(repo, "branch", "--list", branch) == b""
        session = replacement
        same = current_preview(manager, source)
        preview = read_worktree(manager, source, branch=branch)["result"]
        assert preview["preview_id"] == same["preview_id"]
        git_at(repo, "commit", "-qm", "changed-head", "--allow-empty")
        index = (repo / ".git/index").read_bytes()
        stale = start(preview)
        assert stale.get("result") == {"status": "checkout_rejected", "reason": "changed"}, stale
        assert git_at(repo, "branch", "--list", branch) == b""
        assert len(manager.state()["snapshot"]["workspaces"]) == 1
        current = read_worktree(manager, source, branch=branch)["result"]
        assert current["preview_id"] == same["preview_id"]
        result = start(current)["result"]
        assert result["status"] == "checkout_created" and result["fork"]["status"] == "launched", result
        child = result["fork"]["child"]
        target = Path(result["worktree_path"])
        assert child["workspace_id"] != source["workspace_id"] and child["run_id"] != run
        workspaces = manager.state()["snapshot"]["workspaces"]
        assert len(workspaces) == 2
        assert next(row for row in workspaces if row["id"] == child["workspace_id"])["cwd"] == str(target)
        assert git_at(target, "branch", "--show-current").strip() == branch.encode()
        assert git_at(target, "rev-parse", "HEAD") == git_at(repo, "rev-parse", "HEAD")
        assert (target / "tracked").read_text() == "committed" and not (target / "untracked").exists()
        assert (repo / "tracked").read_text() == "dirty" and (repo / ".git/index").read_bytes() == index
        terminal = attach(stack, url, cookie, child["pane_id"], child["run_id"])
        while "Would you like to run the following command?" not in terminal.text():
            terminal.event()
        assert json.loads(ready(root / "child-argv")) == [str(target), ["fork", session, "--cd", str(target)]]
        query = {"operation_id": result["operation_id"], **child}
        read_readiness(manager, query, "awaiting_input")
        guarded_input(terminal, child["pane_id"], child["run_id"], "ready")
        read_readiness(manager, query, "ready")
        guarded_input(terminal, child["pane_id"], child["run_id"], "CODEX_WORKTREE_INPUT")
        assert ready(root / "child-argv.input") == "CODEX_WORKTREE_INPUT\n"
        origins = manager.request(29, "graph_fork_origins_get")["result"]["origins"]
        assert origins == [{"source_pane_id": pane, "child_pane_id": child["pane_id"]}]
        duplicate = read_worktree(manager, source, branch=branch)["result"]
        assert duplicate["git"]["branch_exists"]
        assert start(duplicate)["result"] == {"status": "checkout_rejected", "reason": "branch_exists"}
        assert len(manager.state()["snapshot"]["workspaces"]) == 2
        print("ok Codex worktree: shared preview, stale cwd/session/Git rejection, checkout root argv, dirty origin and one child", flush=True)



def exercise_worktree_notice(root, cli, partial=False):
    repo = root / "repository"
    repo.mkdir()
    git_at(repo, "init", "-qb", "main")
    git_at(repo, "commit", "-qm", "seed", "--allow-empty")
    search, parent_command = fixture(root, cli, notice=True)
    session = str(uuid.uuid4())
    with server(root, search_path=search) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        created = call(url, "/api/v1/workspaces", {"cwd": str(repo), "shell": "/bin/sh"},
                       cookie=cookie, expected=201)[1]
        pane = created["pane_id"]
        run = run_id(url, cookie, pane)
        source = {"workspace_id": created["workspace_id"], "pane_id": pane, "run_id": run}
        parent = attach(stack, url, cookie, pane, run)
        manager = setup_screen(stack, url, cookie)
        guarded_input(parent, pane, run, parent_command(repo, session))
        ready(root / "parent.reported")
        current_preview(manager, source)
        branches = (("notice-partial", True),) if partial else (("notice-selected", True), ("notice-off", False), ("notice-disconnected", True))
        for branch, enabled in branches:
            preview = read_worktree(manager, source, branch=branch)["result"]
            params = {**source, "branch": branch, "preview_id": preview["preview_id"],
                      "checkout_revision": preview["git"]["checkout_revision"]}
            if enabled:
                params["first_notice"] = True
            control = setup_screen(stack, url, login(url, token))
            result = control.request(28, "agent_fork_worktree_start", params)["result"]
            assert result["status"] == "checkout_created" and result["fork"]["status"] == "launched", result
            child = result["fork"]["child"]
            query = {"operation_id": result["operation_id"], **child}
            checkout = Path(result["worktree_path"])
            terminal = attach(stack, url, cookie, child["pane_id"], child["run_id"])
            read_readiness(manager, query, "awaiting_input")
            record = root / "child-argv"
            assert json.loads(ready(record)) == [str(checkout), ["fork", session, "--cd", str(checkout)]]
            pid = int(ready(record.with_suffix('.pid')))
            assert manager.request(30, "agent_fork_notice_status", query)["result"]["status"] == ("waiting" if enabled else "off")
            captured = record.with_suffix('.bytes')
            terminal.close()
            time.sleep(2.25)
            assert captured.read_bytes() == b""
            assert manager.request(30, "agent_fork_notice_status", query)["result"]["status"] == ("waiting" if enabled else "off")
            terminal = attach(stack, url, cookie, child["pane_id"], child["run_id"])
            guarded_input(terminal, child["pane_id"], child["run_id"], "ready")
            ready(record.with_suffix('.accepted'))
            while '? for shortcuts' not in terminal.text():
                terminal.event()
            terminal.close()
            read_readiness(manager, query, 'detected' if enabled else 'ready')
            # No report and then the inherited UUID must not authorize a notice.
            for identifier in (None, session):
                if identifier:
                    record.with_suffix('.session').write_text(identifier)
                    assert ready(record.with_suffix('.reported')) == identifier
                time.sleep(2.25)
                assert captured.read_bytes() == b""
                assert manager.request(30, "agent_fork_notice_status", query)["result"]["status"] == ("waiting" if enabled else "off")
            if branch == "notice-disconnected":
                control.close()
                deadline = time.monotonic() + 7
                while True:
                    status = manager.request(30, "agent_fork_notice_status", query)["result"]
                    if status["status"] == "skipped":
                        break
                    assert status["status"] == "waiting" and time.monotonic() < deadline, status
                    time.sleep(.1)
                assert status["reason"] == "authority_lost", status
            replacement = str(uuid.uuid4())
            record.with_suffix('.reported').unlink()
            record.with_suffix('.session').write_text(replacement)
            assert ready(record.with_suffix('.reported')) == replacement
            try:
                read_readiness(manager, query, "ready")
            except AssertionError as error:
                raise AssertionError((error.args, replacement, terminal.text(), manager.request(72, "agent_fork_preview", child))) from None
            deadline = time.monotonic() + 10
            while enabled and branch != "notice-disconnected":
                status = manager.request(30, "agent_fork_notice_status", query)["result"]
                if status["status"] == ("partial" if partial else "sent"):
                    break
                assert status["status"] == "waiting" and time.monotonic() < deadline, status
                time.sleep(.1)
            if enabled and branch != "notice-disconnected":
                suffix = b"\x1b[201~" if partial else b"\x1b[201~\r"
                data = captured_notice_bytes(captured, suffix)
                assert data.startswith(b"\x1b[200~") and data.count(b"\x1b[200~") == 1 and data.count(suffix) == 1, data
                if partial:
                    assert int(ready(record.with_suffix(".blocked"))) == pid
                    terminal = attach(stack, url, cookie, child["pane_id"], child["run_id"])
                    while "Would you like to run the following command?" not in terminal.text():
                        terminal.event()
                    terminal.close()
                    for _ in range(4):
                        time.sleep(.6)
                        assert manager.request(30, "agent_fork_notice_status", query)["result"]["status"] == "partial"
                        assert captured.read_bytes() == data and b"\r" not in data
                text = data[6:-len(suffix)].decode()
                assert f"作業フォルダは `{checkout}`" in text and f"元のフォルダ `{repo}`" in text
            else:
                time.sleep(2.25)
                assert captured.read_bytes() == b""
                expected = "skipped" if branch == "notice-disconnected" else "off"
                assert manager.request(30, "agent_fork_notice_status", query)["result"]["status"] == expected
                data = b""
            os.kill(pid, 0)
            assert int(record.with_suffix('.pid').read_text()) == pid
            assert git_at(checkout, "branch", "--show-current").strip() == branch.encode()
            assert git_at(checkout, "rev-parse", "HEAD") == git_at(repo, "rev-parse", "HEAD")
            terminal = attach(stack, url, cookie, child["pane_id"], child["run_id"])
            assert terminal.input(child["pane_id"], child["run_id"], b"manual")["accepted_bytes"] == 6
            assert captured_notice_bytes(captured, b"manual") == data + b"manual"
            call(url, f"/api/v1/workspaces/{child['workspace_id']}", cookie=cookie, method="DELETE")
            for suffix in ("", ".pid", ".accepted", ".bytes", ".session", ".reported", ".blocked"):
                record.with_suffix(suffix).unlink(missing_ok=True)
            print(f"ok Codex worktree notice: {branch}, real hook, Git and PTY", flush=True)


def exercise_worktree_notice_client(root, soda, cli, tui=False):
    repo = root / "project"
    repo.mkdir()
    git_at(repo, "init", "-qb", "main")
    git_at(repo, "commit", "-qm", "seed", "--allow-empty")
    search, parent_command = fixture(root, cli, notice=True)
    session = str(uuid.uuid4())
    branch = "tui/notice" if tui else "cli/notice"
    checkout = root / "state/worktrees/project" / branch.replace("/", "-")
    with server(root, search_path=search) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        created = call(url, "/api/v1/workspaces", {"cwd": str(repo), "shell": "/bin/sh"}, cookie=cookie, expected=201)[1]
        pane = created["pane_id"]
        run = run_id(url, cookie, pane)
        parent = attach(stack, url, cookie, pane, run)
        manager = setup_screen(stack, url, cookie)
        guarded_input(parent, pane, run, parent_command(repo, session))
        ready(root / "parent.reported")
        current_preview(manager, {"workspace_id": created["workspace_id"], "pane_id": pane, "run_id": run})
        process = None
        terminal = None
        with management_tap(url) as tap:
            if tui:
                env = {"PATH": search, "HOME": str(root), "LANG": "C.UTF-8", "TERM": "xterm-256color", "XDG_STATE_HOME": str(root)}
                terminal, _ = stack.enter_context(outer(soda, ["--state-dir", str(root / "state")], root / "viewer.pid", repo, env))
                os.write(terminal.fd, b"\n")
                at = started(terminal, b"CODEX_FORK_ORIGIN")
                at = terminal.until(b"\x1b[?25h", at)
                os.write(terminal.fd, b"\x02F")
                at = terminal.until(f"Fork Codex {session[:8]} from {pane[:8]}".encode(), at)
                at = terminal.until(b"W worktree", at)
                os.write(terminal.fd, b"W")
                at = terminal.until(b"[ ] First notice (Ctrl+N)", at)
                os.write(terminal.fd, b"\x15\x1b[200~" + branch.encode() + b"\x1b[201~")
                at = terminal.until(f"Branch: {branch}".encode(), at)
                os.write(terminal.fd, b"\r")
                at = terminal.until(b"Enter creates worktree", at)
                os.write(terminal.fd, b"\x0e")
                at = terminal.until(b"[x] First notice (Ctrl+N)", at)
                at = terminal.until(b"\x1b[?25h", at)
                os.write(terminal.fd, b"\r")
                at = terminal.until(b"Starting worktree fork", at)
            else:
                env = {"PATH": os.defpath, "SODA_SESSION": cookie.split("=", 1)[1]}
                process = subprocess.Popen([cli, "agent", "fork", pane[:8], "--url", tap.url, "--worktree", branch, "--first-notice", "--json"], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            try:
                deadline = time.monotonic() + 15
                while True:
                    workspaces = manager.state()["snapshot"]["workspaces"]
                    match = next((row for row in workspaces if row["cwd"] == str(checkout)), None)
                    if match:
                        break
                    assert (process is None or process.poll() is None) and time.monotonic() < deadline
                    time.sleep(.1)
                child_pane = match["tabs"][0]["panes"][0]["id"]
                child_run = run_id(url, cookie, child_pane)
                child = {"workspace_id": match["id"], "pane_id": child_pane, "run_id": child_run}
                if tui:
                    at = terminal.until(f"input {child_pane[:8]}".encode(), at)
                    at = terminal.until(b"Would you like to run the following command?", at)
                child_terminal = attach(stack, url, cookie, child_pane, child_run)
                while "Would you like to run the following command?" not in child_terminal.text():
                    child_terminal.event()
                record = root / "child-argv"
                assert json.loads(ready(record)) == [str(checkout), ["fork", session, "--cd", str(checkout)]]
                captured = record.with_suffix(".bytes")
                assert captured.read_bytes() == b""
                assert process is None or process.poll() is None
                if not tui:
                    deadline = time.monotonic() + 10
                    while True:
                        queries = [row["params"] for row in tap.commands
                                   if row.get("method") == "agent_fork_status"
                                   and all(row.get("params", {}).get(key) == value for key, value in child.items())]
                        if queries:
                            query = queries[0]
                            assert set(query) == {"operation_id", *child}
                            break
                        assert process.poll() is None and time.monotonic() < deadline, tap.commands
                        time.sleep(.1)
                    child_terminal.close()
                    read_readiness(manager, query, "awaiting_input")
                    child_terminal = attach(stack, url, cookie, child_pane, child_run)
                guarded_input(child_terminal, child_pane, child_run, "ready")
                child_terminal.close()
                ready(record.with_suffix(".accepted"))
                time.sleep(1.5)
                assert captured.read_bytes() == b""
                replacement = str(uuid.uuid4())
                record.with_suffix(".session").write_text(replacement)
                assert ready(record.with_suffix(".reported")) == replacement
                data = captured_notice_bytes(captured, b"\x1b[201~\r")
                assert data.startswith(b"\x1b[200~") and data.count(b"\x1b[200~") == 1 and data.count(b"\x1b[201~\r") == 1, data
                assert f"`{checkout}`".encode() in data and f"`{repo}`".encode() in data
                if tui:
                    at = terminal.until(b"First notice sent", at)
                else:
                    stdout, stderr = process.communicate(timeout=15)
                    assert process.returncode == 0 and not stderr, (stdout, stderr)
                    receipt = json.loads(stdout)
                    assert receipt["child"] == child and receipt["status"] == "ready" and receipt["worktree_path"] == str(checkout)
                    assert receipt["first_notice"] == {"status": "sent"}, receipt
                    starts = [row for row in tap.commands if row.get("method") == "agent_fork_worktree_start"]
                    assert len(starts) == 1 and starts[0]["params"]["first_notice"] is True and starts[0]["params"]["branch"] == branch
                assert git_at(checkout, "branch", "--show-current").strip() == branch.encode()
                assert git_at(checkout, "rev-parse", "HEAD") == git_at(repo, "rev-parse", "HEAD")
                child_terminal = attach(stack, url, cookie, child_pane, child_run)
                assert child_terminal.input(child_pane, child_run, b"manual")["accepted_bytes"] == 6
                assert captured_notice_bytes(captured, b"manual") == data + b"manual"
                print(f"ok Codex {'TUI' if tui else 'CLI'} worktree notice: exact child, checkout, sent once and input", flush=True)
            finally:
                if process is not None and process.poll() is None:
                    process.kill()
                    process.communicate()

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
    hold = root / "hold-shell"
    held = root / "shell-held"
    shell = root / "sh"
    shell.write_text("#!/bin/sh\n" + f"if [ -f {shlex.quote(str(hold))} ]; then\n"
                     + f"  printf held > {shlex.quote(str(held))}\n  exec /bin/sleep 10\nfi\nexec /bin/sh \"$@\"\n")
    shell.chmod(0o700)
    session = str(uuid.uuid4())
    with server(root, search_path=search) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        created = call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": str(shell)},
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
        guarded_input(parent, pane, run, {"session": "not-a-uuid"})
        assert json.loads(ready(changed)) == {"session": "not-a-uuid"}
        invalid = manager.request(12, "agent_fork_preview", source)
        assert invalid["result"] == {"status": "unavailable", "reason": "bad_session_id"}, invalid
        assert len(panes(manager)) == 1
        print("ok Codex fork: invalid reported conversation UUID is rejected without a child", flush=True)
        changed.unlink()
        guarded_input(parent, pane, run, {"session": session})
        assert json.loads(ready(changed)) == {"session": session}
        earlier = current_preview(manager, source)
        changed.unlink()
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
        changed.unlink()
        replacement = str(uuid.uuid4())
        guarded_input(parent, pane, run, {"session": replacement})
        assert json.loads(ready(changed)) == {"session": replacement}
        rejected = manager.request(15, "agent_fork_start", {**source, "preview_id": current["preview_id"]})
        assert rejected["error"]["code"] == "agent_changed", rejected
        session = replacement
        current = current_preview(manager, source)
        assert current["session_head"] == session[:8]
        worktree = read_worktree(manager, source, branch="must-not-exist")["result"]
        assert worktree["status"] == "available" and worktree["preview_id"] == current["preview_id"]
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
        print("ok Codex fork: physical cwd revisions, shared preview, quoted argv, readiness and real child input",
              flush=True)

        (root / "child-argv").unlink()
        hold.touch()
        revoked_cookie = login(url, token)
        revoked = setup_screen(stack, url, revoked_cookie)
        send_fork(revoked, 21, {**source, "preview_id": current["preview_id"]})
        assert ready(held) == "held"
        wait_for_count(manager, 3)
        call(url, "/api/v1/logout", cookie=revoked_cookie, method="POST")
        revoked.closed()
        wait_for_count(manager, 2)
        assert not (root / "child-argv").exists()
        hold.unlink()
        print("ok Codex fork: revoked start connection reclaims child before launch", flush=True)

        class CutReply(FrameGate):
            def __init__(self, requests):
                super().__init__(cut=True, suppress_following=False)
                self.requests = requests
                self.release.set()

            def takes(self, packet):
                return "result" in packet and any(row.get("method") == "agent_fork_start"
                    and row.get("id") == packet.get("id") for row in self.requests)

        with management_tap(url) as tap:
            gate = CutReply(tap.commands)
            tap.gate = gate
            result = subprocess.run([cli, "agent", "fork", pane[:8], "--url", tap.url, "--json", "--no-wait"],
                                    env={"PATH": os.defpath, "SODA_SESSION": cookie.split("=", 1)[1]},
                                    text=True, capture_output=True, timeout=30)
            assert gate.held.is_set(), tap.commands
            assert result.returncode == 1 and not result.stdout, (result.stdout, result.stderr)
            assert json.loads(result.stderr)["error"]["name"] == "ForkOutcomeUnknown", result.stderr
            assert sum(row.get("method") == "agent_fork_start" for row in tap.commands) == 1
        print("ok Codex CLI: lost start reply reports unknown without a second start", flush=True)


if __name__ == "__main__":
    cli = str(Path(sys.argv[2]).resolve(strict=True))
    flags = sys.argv[3:]
    assert flags in ([], ["--expected-previous-rejection"], ["--expected-previous-worktree-rejection"], ["--clients"], ["--worktree-notice"], ["--worktree-notice-partial"], ["--cli-worktree-notice"], ["--tui-worktree-notice"])
    with tempfile.TemporaryDirectory(prefix="soda-codex-fork-") as directory:
        if flags in (["--cli-worktree-notice"], ["--tui-worktree-notice"]):
            exercise_worktree_notice_client(Path(directory), str(Path(sys.argv[1]).resolve(strict=True)), cli, flags == ["--tui-worktree-notice"])
        elif flags in (["--worktree-notice"], ["--worktree-notice-partial"]):
            exercise_worktree_notice(Path(directory), cli, flags == ["--worktree-notice-partial"])
        elif flags == ["--clients"]:
            exercise_clients(Path(directory), str(Path(sys.argv[1]).resolve(strict=True)), cli)
        elif flags == ["--expected-previous-worktree-rejection"]:
            exercise_worktree(Path(directory), cli, True)
        else:
            exercise(Path(directory), cli, bool(flags))
    if not flags:
        with tempfile.TemporaryDirectory(prefix="soda-codex-worktree-") as directory:
            exercise_worktree(Path(directory), cli)
