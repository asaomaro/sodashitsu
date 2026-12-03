#!/usr/bin/env python3
"""Verify the default Linux TUI by driving an outer PTY and reading its inner terminals."""

from contextlib import ExitStack, contextmanager
from itertools import count
import json
import os
from pathlib import Path
import select
import shlex
import shutil
import signal
import socket
import struct
import sys
import tempfile
import termios
import time
import uuid

from smoke_agent_fork import captured_notice_bytes, git_at, notice_command, readiness_command, ready
from smoke_graph_lineage import attach
from smoke_operator_requests import call, login, server
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import outer
from smoke_terminal_input import restored
from smoke_terminal_tab_navigation import active, document, started, wait_tty_input_drained
from smoke_terminal_viewer import (FrameGate, ManagementHandler, ManagementTap, fixture,
                                   management_tap, resize, screen as outer_screen)


def verify_worktree(root, project, terminal, url, cookie, daemon, pane, run,
                    at, start, attrs, receipt, accepted, returned, hold, held, session):
    def workspaces():
        return document(url, cookie)["workspaces"]

    def key(value):
        os.write(terminal.fd, value)

    def open_branch(at, session):
        key(b"\x02F")
        at = terminal.until(f"Fork Claude {session[:8]} from {pane[:8]}".encode(), at)
        at = terminal.until(b"W worktree", at)
        key(b"W")
        at = terminal.until(b"Worktree fork from Claude", at)
        at = terminal.until(b"Branch: worktree/", at)
        return terminal.until(b"Enter checks branch", at)

    def replace_branch(text):
        key(b"\x15\x1b[200~" + text.encode() + b"\x1b[201~")

    def verified_branch(at, branch):
        replace_branch(branch)
        at = terminal.until(f"Branch: {branch}".encode(), at)
        key(b"\r\r")
        at = terminal.until(b"Enter creates worktree", at)
        path = root / "state/worktrees/project" / branch.replace("/", "-")
        at = terminal.until(str(path).encode(), at)
        assert not path.exists()
        return at, path

    at = open_branch(at, session)
    resize(terminal.fd, 124, 31)
    at = terminal.until(b"Enter checks branch", at)
    replace_branch("日本語")
    at = terminal.until("Branch: 日本語".encode(), at)
    key(b"\x7f")
    at = terminal.until("Branch: 日本".encode(), at)
    replace_branch("bad\nbranch")
    at = terminal.until(b"Enter a single valid branch name", at)
    replace_branch("prefix/nested")
    at = terminal.until(b"Branch: prefix/nested", at)
    key(b"\r")
    at = terminal.until(b"conflicts with the hierarchy of existing branches", at)
    replace_branch("registered")
    at = terminal.until(b"Branch: registered", at)
    key(b"\r")
    at = terminal.until(b"destination is already occupied", at)
    key(b"\x1b")
    at = terminal.until(b"FORK_TUI_ORIGIN", at)
    at = terminal.until(b"\x1b[?25h", at)
    assert len(workspaces()) == 1 and not receipt.exists()
    key(b"ORIGIN_BEFORE_FORK\r")
    assert ready(receipt) == "ORIGIN_BEFORE_FORK\n"
    print("ok TUI worktree: Unicode editing, rejected multiline paste, Git conflicts and Escape stay local", flush=True)

    at = open_branch(at, session)
    at, stale = verified_branch(at, "tui/stale")
    changed = str(uuid.uuid4())
    clear = f"clear {changed}\n".encode()
    with ExitStack() as screens:
        control = attach(screens, url, cookie, pane, run)
        assert control.input(pane, run, clear)["accepted_bytes"] == len(clear)
    fixture.until((root / "changed").is_file)
    key(b"\r")
    at = terminal.until(b"The selected fork source has changed", at)
    at = terminal.until(b"\x1b[?25h", at)
    assert not stale.exists() and len(workspaces()) == 1
    session = changed
    print("ok TUI worktree: changing a live conversation invalidates a confirmed branch", flush=True)

    at = open_branch(at, session)
    at, target = verified_branch(at, "tui/new")
    at = terminal.until(b"Uncommitted changes stay in the origin: 1", at)
    resize(terminal.fd, 48, 3)
    at = terminal.until(b"Resize to show Git details", at)
    key(b"\r")
    at = terminal.until(b"Resize to show Git details", at)
    assert not target.exists() and len(workspaces()) == 1
    resize(terminal.fd, 48, 5)
    at = terminal.until(b"PageDown for Git details", at)
    for _ in range((len("Planned path: " + str(target)) - 1) // 48):
        key(b"\x1b[6~")
        at = terminal.until(b"PageDown for Git details", at)
    key(b"\x1b[6~")
    at = terminal.until(b"Enter creates worktree", at)
    at = terminal.until(b"Uncommitted changes stay in the origin: 1", at)
    resize(terminal.fd, 124, 31)
    at = terminal.until(str(target).encode(), at)
    assert len(workspaces()) == 1
    key(b"\r\r")
    at = terminal.until(b"Starting worktree fork", at)
    fixture.until(lambda: len(workspaces()) == 2)
    created = next(workspace for workspace in workspaces() if workspace["cwd"] == str(target))
    child = created["tabs"][0]["panes"][0]["id"]
    child_run = call(url, f"/api/v1/panes/{child}/status", cookie=cookie)[1]["run_id"]
    assert child_run != run
    at = terminal.until(f"input {child[:8]}".encode(), at)
    at = terminal.until(b"Do you want to proceed?", at)
    at = terminal.until(b"\x1b[?25h", at)
    for attempt in range(6):
        key(b"ready\r")
        try:
            fixture.until(accepted.is_file, timeout=.4)
            break
        except AssertionError:
            if attempt == 5:
                raise
    at = terminal.until(b"Fork child is ready", at)
    assert git_at(target, "branch", "--show-current").strip() == b"tui/new"
    assert git_at(target, "rev-parse", "HEAD") == git_at(project, "rev-parse", "HEAD")
    assert (target / "tracked").read_text() == "committed"
    assert (project / "tracked").read_text() == "dirty"
    assert ready(receipt) == "ORIGIN_BEFORE_FORK\n"
    key(b"return\r")
    fixture.until(returned.is_file)
    key(b"printf ok > child-received\r")
    fixture.until((target / "child-received").is_file)
    assert not (project / "child-received").exists()
    assert (target / "child-received").read_text() == "ok"
    assert len(workspaces()) == 2
    print("ok TUI worktree: resize and paged Git review preserve one checkout and input to the exact child", flush=True)

    key(b"\x02u")
    at = terminal.until(b"Choose workspace", at)
    at = terminal.until(b"1. project", at)
    key(b"1")
    at = terminal.until(f"input {pane[:8]}".encode(), at)
    at = terminal.until(b"FORK_TUI_ORIGIN", at)
    at = terminal.until(b"\x1b[?25h", at)
    git_at(project, "config", "filter.review.smudge", "/usr/bin/git")
    git_at(project, "config", "filter.review.required", "true")
    at = open_branch(at, session)
    at, unconfirmed = verified_branch(at, "tui/filter")
    key(b"\r")
    at = terminal.until(b"Git checkout could not be confirmed", at)
    at = terminal.until(str(unconfirmed).encode(), at)
    at = terminal.until(b"FORK_TUI_ORIGIN", at)
    at = terminal.until(b"\x1b[?25h", at)
    assert git_at(project, "show-ref", "--verify", "refs/heads/tui/filter")
    assert len(workspaces()) == 2
    git_at(project, "config", "--unset", "filter.review.required")
    git_at(project, "config", "--unset", "filter.review.smudge")
    print("ok TUI worktree: partial Git checkout reports its planned path and restores the origin", flush=True)

    delay = root / "delay-worktree-shell"
    delayed = root / "worktree-shell-delayed"
    at = open_branch(at, session)
    at, changed_child_path = verified_branch(at, "tui/replaced-child")
    delay.touch()
    key(b"\r")
    at = terminal.until(b"Starting worktree fork", at)
    assert ready(delayed) == "held"
    viewer = int(ready(root / "viewer.pid"))
    os.kill(viewer, signal.SIGSTOP)
    try:
        delay.unlink()
        fixture.until(lambda: len(workspaces()) == 3)
        workspace = next(row for row in workspaces() if row["cwd"] == str(changed_child_path))
        other_child = workspace["tabs"][0]["panes"][0]["id"]
        child_status_path = f"/api/v1/panes/{other_child}/status"
        retired_run = call(url, child_status_path, cookie=cookie)[1]["run_id"]
        with ExitStack() as screens:
            observed = attach(screens, url, cookie, other_child, retired_run)
            while "Do you want to proceed?" not in observed.text():
                observed.event()
            call(url, f"/api/v1/panes/{other_child}/stop", cookie=cookie, method="POST",
                 connection=observed.connection, run=retired_run)
        call(url, f"/api/v1/panes/{other_child}/start", cookie=cookie, method="POST")
        assert call(url, child_status_path, cookie=cookie)[1]["run_id"] != retired_run
        key(b"RETIRED_CHILD_INPUT\r")
    finally:
        os.kill(viewer, signal.SIGCONT)
    at = terminal.until(b"Fork launched; child changed", at, forbidden=f"input {other_child[:8]}".encode())
    at = terminal.until(b"FORK_TUI_ORIGIN", at)
    at = terminal.until(b"\x1b[?25h", at)
    assert ready(receipt) == "ORIGIN_BEFORE_FORK\n"
    key(b"ORIGIN_AFTER_REPLACEMENT\r")
    fixture.until(lambda: ready(receipt) == "ORIGIN_AFTER_REPLACEMENT\n")
    print("ok TUI worktree: a replaced child run is never selected and the exact origin is restored", flush=True)

    hold.touch()
    at = open_branch(at, session)
    at, disconnected = verified_branch(at, "tui/disconnect")
    key(b"\r")
    at = terminal.until(b"Starting worktree fork", at)
    assert ready(held) == "held"
    assert git_at(disconnected, "branch", "--show-current").strip() == b"tui/disconnect"
    daemon.kill()
    at = terminal.until(b"Fork outcome unknown; inspect the panes", at)
    terminal.until(str(disconnected).encode(), at)
    restored(terminal, start, attrs, 1, owned=True)
    print("ok TUI worktree: a lost start retains the planned path and restores the outer terminal", flush=True)


def verify_first_notice(root, project, terminal, url, cookie, pane, session, at, start, attrs, mode, tap):
    def key(value):
        os.write(terminal.fd, value)

    def workspaces():
        return document(url, cookie)["workspaces"]

    def sent(at):
        try:
            return terminal.until(b"First notice sent", at)
        except AssertionError:
            rendered = outer_screen(terminal.data, (80, 31))["lines"]
            statuses = [(row.get("result") or row.get("error", {})).get("status", "error")
                        for _, row in tap.fork_replies]
            raise AssertionError((rendered[:3], rendered[-4:], statuses)) from None

    def open_branch(at):
        key(b"\x02F")
        at = terminal.until(f"Fork Claude {session[:8]} from {pane[:8]}".encode(), at)
        at = terminal.until(b"W worktree", at)
        key(b"W")
        return terminal.until(b"[ ] First notice (Ctrl+N)", at)

    resize(terminal.fd, 80, 31)
    at = open_branch(at)
    if mode == "--first-notice":
        at = terminal.until(b"\x1b[?25h", at)
        key(b"\x0e")
        at = terminal.until(b"[x] First notice (Ctrl+N)", at)
        at = terminal.until(b"\x1b[?25h", at)
        key(b"\x1b")
        at = terminal.until(b"FORK_TUI_ORIGIN", at)
        at = terminal.until(b"\x1b[?25h", at)
        assert len(workspaces()) == 1
        assert not any(row.get("method") == "agent_fork_worktree_start" for _, row in tap.physical_commands)
        at = open_branch(at)
    branch = "tui/first-notice"
    key(b"\x15\x1b[200~" + branch.encode() + b"\x1b[201~")
    at = terminal.until(f"Branch: {branch}".encode(), at)
    key(b"\r")
    at = terminal.until(b"Enter creates worktree", at)
    checkout = root / "state/worktrees/project" / branch.replace("/", "-")
    if mode == "--first-notice":
        key(b"\x0e\r")
        at = terminal.until(b"[x] First notice (Ctrl+N)", at, forbidden=b"Starting worktree fork")
        at = terminal.until(b"\x1b[?25h", at, forbidden=b"Starting worktree fork")
        with paused_terminal_output(root / "viewer.pid") as tty:
            key(b"\x0e")
            wait_tty_input_drained(tty)
            key(b"\r")
            wait_tty_input_drained(tty)
        at = terminal.until(b"[ ] First notice (Ctrl+N)", at, forbidden=b"Starting worktree fork")
        at = terminal.until(b"\x1b[?25h", at, forbidden=b"Starting worktree fork")
        assert not checkout.exists() and len(workspaces()) == 1
    first_notice = mode != "--first-notice-off"
    if first_notice:
        key(b"\x0e")
        at = terminal.until(b"Enter creates worktree", at)
        at = terminal.until(b"[x] First notice (Ctrl+N)", at)
    at = terminal.until(b"\x1b[?25h", at)
    key(b"\r")
    at = terminal.until(b"Starting worktree fork", at)
    fixture.until(lambda: len(workspaces()) == 2)
    created = next(workspace for workspace in workspaces() if workspace["cwd"] == str(checkout))
    child = created["tabs"][0]["panes"][0]["id"]
    run = call(url, f"/api/v1/panes/{child}/status", cookie=cookie)[1]["run_id"]
    try:
        at = terminal.until(f"input {child[:8]}".encode(), at)
    except AssertionError:
        rendered = outer_screen(terminal.data, (80, 31))["lines"]
        commands = [row.get("method") for _, row in tap.physical_commands] if tap else []
        tail = terminal.data[terminal.data.rfind(b"\x1b[?1049l"):]
        raise AssertionError((rendered[:3], rendered[-4:], commands[-25:], tail[-400:])) from None
    at = terminal.until(b"Do you want to proceed?", at)
    at = terminal.until(b"\x1b[?25h", at)
    record = root / "notice-fixture" / (checkout.name + ".input")
    assert record.read_bytes() == b""
    if tap is not None:
        [(peer, request)] = [(peer, row) for peer, row in tap.physical_commands
                             if row.get("method") == "agent_fork_worktree_start"]
        assert (request["params"].get("first_notice") is True) == first_notice
        if not first_notice:
            assert "first_notice" not in request["params"]
        assert request["params"]["branch"] == branch
        if mode == "--first-notice-reconnect":
            wait_for_permission(tap, peer)
            display_peer = displayed_on(tap, child)
            gate = ForkReplyGate(tap.physical_commands, peer, "agent_fork_notice_status", "sent")
            tap.gate = gate
            with ExitStack() as screens:
                control = attach(screens, url, cookie, child, run)
                assert control.input(child, run, b"ready\n")["accepted_bytes"] == 6
                assert gate.held.wait(6), "the start connection did not receive the sent receipt"
                with paused_terminal_output(root / "viewer.pid"):
                    gate.release.set()
                    fixture.until(lambda: peer in tap.closed_connections, timeout=.35)
                    # Leave one interval for the viewer to queue its now-unwritable result.
                    time.sleep(.08)
                    tap.connections[display_peer].shutdown(socket.SHUT_RDWR)
                    fixture.until(lambda: display_peer in tap.closed_connections, timeout=.15)
            at = terminal.until(b"Reconnecting to the same tab", at, forbidden=b"First notice sent")
            sent(at)
            check_notice_connection(tap, peer, created["id"], child, run, child, old_display=display_peer)
        elif mode == "--first-notice-display":
            wait_for_permission(tap, peer)
            edit(url, cookie, {"op": "add_tab", "workspace_id": created["id"],
                               "cwd": str(project), "shell": "/bin/sh"})
            updated = next(workspace for workspace in workspaces() if workspace["id"] == created["id"])
            other = updated["tabs"][1]
            other_pane = other["panes"][0]["id"]
            other_run = call(url, f"/api/v1/panes/{other_pane}/status", cookie=cookie)[1]["run_id"]
            gate = ForkReplyGate(tap.physical_commands, peer, "agent_fork_notice_status", "sent")
            tap.gate = gate
            with ExitStack() as screens:
                display = attach(screens, url, cookie, other_pane, other_run)
                command = b"printf 'OTHER_DISPLAY\\n'\n"
                assert display.input(other_pane, other_run, command)["accepted_bytes"] == len(command)
                control = attach(screens, url, cookie, child, run)
                assert control.input(child, run, b"ready\n")["accepted_bytes"] == 6
                assert gate.held.wait(6), "the start connection did not receive the sent receipt"
                try:
                    key(b"\x02n")
                    at = terminal.until(f"input {other_pane[:8]}".encode(), at, forbidden=b"First notice sent")
                    at = terminal.until(b"OTHER_DISPLAY", at, forbidden=b"First notice sent")
                    fixture.until(lambda: active(url, cookie, other["id"]))
                finally:
                    gate.release.set()
            fixture.until(record.with_suffix(".ready").is_file)
            sent(at)
            check_notice_connection(tap, peer, created["id"], child, run, other_pane)
        elif mode == "--first-notice-cut":
            gate = ForkReplyGate(tap.physical_commands, peer, "agent_fork_status", "awaiting_input", cut=True)
            tap.gate = gate
            assert gate.held.wait(6), "the start connection did not query readiness"
            at = terminal.until(b"First notice status unavailable", at)
            check_notice_connection(tap, peer, created["id"], child, run)
            displayed_on(tap, child)
            approve_in_tui(terminal, record)
            key(b"manual")
            assert captured_notice_bytes(record, b"manual") == b"manual"
            key(b"\x02q")
            restored(terminal, start, attrs, 0, owned=True)
            check_notice_connection(tap, peer, created["id"], child, run)
            print("ok TUI first notice: cutting the start socket keeps ordinary input and never retries", flush=True)
            return
        else:
            wait_for_permission(tap, peer)
            displayed_on(tap, child)
            approve_in_tui(terminal, record)
            if not first_notice:
                terminal.until(b"Fork child is ready", at)
                key(b"manual")
                assert captured_notice_bytes(record, b"manual") == b"manual"
                key(b"\x02q")
                restored(terminal, start, attrs, 0, owned=True)
                assert not any(row.get("method") == "agent_fork_notice_status" for _, row in tap.physical_commands)
                print("ok TUI first notice: initial off omits the flag, writes zero bytes and keeps ordinary input", flush=True)
                return
            sent(at)
            check_notice_connection(tap, peer, created["id"], child, run)
    if mode == "--first-notice-exit":
        key(b"\x02q")
        restored(terminal, start, attrs, 0, owned=True)
        assert b"First notice status unavailable" in terminal.data[at:]
        assert b"Created path:" in terminal.data[at:] and os.fsencode(checkout) in terminal.data[at:]
        assert record.read_bytes() == b""
        print("ok TUI first notice: exit restores the outer TTY and reports the unknown receipt", flush=True)
        return
    captured = captured_notice_bytes(record, b"\x1b[201~\r")
    assert captured.count(b"\x1b[200~") == captured.count(b"\x1b[201~") == 1, captured
    notice = captured.removeprefix(b"\x1b[200~").removesuffix(b"\x1b[201~\r").decode()
    assert f"作業フォルダは `{checkout}`" in notice and f"元のフォルダ `{project}`" in notice
    if mode in ("--first-notice-display", "--first-notice-reconnect"):
        with ExitStack() as screens:
            control = attach(screens, url, cookie, child, run)
            assert control.input(child, run, b"manual")["accepted_bytes"] == 6
    else:
        key(b"manual")
    assert captured_notice_bytes(record, b"manual") == captured + b"manual"
    key(b"\x02q")
    restored(terminal, start, attrs, 0, owned=True)
    if mode == "--first-notice-display":
        print("ok TUI first notice: delayed receipt reaches new display on the original start socket", flush=True)
    elif mode == "--first-notice-reconnect":
        print("ok TUI first notice: receipt survives a display disconnect before the result can be drawn", flush=True)
    else:
        print("ok TUI first notice: cancellation, guarded confirmation and one framed paste after permission", flush=True)


class ForkReplyGate(FrameGate):
    def __init__(self, commands, peer, method, status, cut=False):
        super().__init__(cut=cut, suppress_following=False)
        self.connection = peer
        self.commands = commands
        self.method = method
        self.status = status
        if cut:
            self.release.set()

    def takes(self, packet):
        return packet.get("result", {}).get("status") == self.status and any(
            peer == self.connection and row.get("method") == self.method
            and row.get("id") == packet.get("id") for peer, row in self.commands
        )


def wait_for_permission(tap, peer):
    fixture.until(lambda: any(socket == peer and row.get("result", {}).get("status") == "awaiting_input"
                             for socket, row in tap.fork_replies))


def approve_in_tui(terminal, record):
    os.write(terminal.fd, b"ready\r")
    fixture.until(record.with_suffix(".ready").is_file)


@contextmanager
def paused_terminal_output(pid_file):
    pid = int(ready(pid_file))
    fd = os.open(f"/proc/{pid}/fd/1", os.O_RDWR | os.O_NOCTTY)
    try:
        termios.tcflow(fd, termios.TCOOFF)
        try:
            yield fd
        finally:
            termios.tcflow(fd, termios.TCOON)
    finally:
        os.close(fd)


def displayed_on(tap, pane, excluding=None):
    def find():
        matches = [peer for peer, row in tap.physical_commands if peer != excluding
                   and row.get("method") == "pane_ack" and row["params"]["pane_id"] == pane]
        return matches[-1] if matches else None

    fixture.until(lambda: find() is not None)
    return find()


def scope(state, instance):
    metadata = state.stat()
    return instance.bytes + struct.pack(">QQ", metadata.st_dev, metadata.st_ino)


class LocalTap(ManagementTap):
    address_family = socket.AF_UNIX

    def __init__(self, origin, state, proxy_state):
        actual = uuid.UUID(json.loads((state / "bridge.json").read_text())["server_instance_id"])
        instance = uuid.uuid4()
        proxy_state.mkdir(mode=0o700)
        bridge = proxy_state / "bridge.json"
        bridge.touch(mode=0o600)
        bridge.write_text(json.dumps({"version": 1, "server_instance_id": str(instance),
                                      "address": f"soda-bridge-{instance}"}))
        self.upstream_address = f"\0soda-tui-{actual}"
        self.upstream_scope = scope(state, actual)
        self.proxy_scope = scope(proxy_state, instance)
        self.connection_ids = count()
        self.fork_replies = []
        self.connections = {}
        self.closed_connections = set()
        self.capture_local_session = False
        self.local_session = None
        self.lease_peer = None
        super().__init__(origin, f"\0soda-tui-{instance}", LocalTapHandler)
        self.idle_timeout = 45

    def get_request(self):
        connection, _ = super().get_request()
        return connection, next(self.connection_ids)


class LocalTapHandler(ManagementHandler):
    def setup(self):
        self.server.connections[self.client_address] = self.request

    def finish(self):
        self.server.connections.pop(self.client_address)
        self.server.closed_connections.add(self.client_address)

    def response_seen(self, packet):
        if "id" in packet and isinstance(packet.get("result"), dict) and "operation_id" in packet["result"]:
            self.server.fork_replies.append((self.client_address, packet))

    @contextmanager
    def open_upstream(self, local):
        _, uid, _ = struct.unpack("iii", local.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
        if uid != os.geteuid():
            yield None
            return
        preamble = bytearray()
        while len(preamble) < 37:
            part = local.recv(37 - len(preamble))
            if not part:
                yield None
                return
            preamble.extend(part)
        assert preamble[:4] == b"SDT1" and preamble[5:] == self.server.proxy_scope
        assert preamble[4] in (1, 2)
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as upstream:
            upstream.settimeout(4)
            upstream.connect(self.server.upstream_address)
            upstream.sendall(preamble[:5] + self.server.upstream_scope)
            if preamble[4] == 2:
                accepted = upstream.recv(1)
                assert accepted == b"\x01"
                local.sendall(accepted)
                yield upstream
                return
            # The actual server issues and owns the private terminal session lease.
            bootstrap = bytearray()
            while True:
                readers, _, _ = select.select([local, upstream], [], [], 45)
                if not readers:
                    break
                for source in readers:
                    content = source.recv(512)
                    if not content:
                        yield None
                        return
                    if self.server.capture_local_session and source is upstream and self.server.local_session is None:
                        bootstrap.extend(content)
                        if len(bootstrap) >= 2:
                            assert bootstrap[0] == 1
                            length = 2 + bootstrap[1] + 43
                            if len(bootstrap) >= length:
                                self.server.local_session = bytes(bootstrap[length - 43:length]).decode('ascii')
                                self.server.lease_peer = self.client_address
                                bootstrap.clear()
                    target = upstream if source is local else local
                    target.sendall(content)
            yield None


def check_notice_connection(tap, start_peer, workspace, child, run, other_pane=None, old_display=None):
    commands = tap.physical_commands[:]
    assert sum(row.get("method") == "agent_fork_worktree_start" for _, row in commands) == 1
    checks = [(peer, row) for peer, row in commands
              if row.get("method") in ("agent_fork_status", "agent_fork_notice_status")]
    assert checks and all(peer == start_peer for peer, _ in checks)
    queries = [row["params"] for _, row in checks]
    assert len({row["operation_id"] for row in queries}) == 1
    assert all((row["workspace_id"], row["pane_id"], row["run_id"]) == (workspace, child, run)
               for row in queries)
    if other_pane is not None:
        assert any(row.get("method") == "agent_fork_notice_status" for _, row in checks)
        assert displayed_on(tap, other_pane, excluding=old_display) != start_peer


def exercise(root, soda, cli, mode=""):
    worktree = bool(mode)
    first_notice = mode.startswith("--first-notice")
    launch = root / "launch"
    actor = root / "actor"
    project = root / "project"
    for folder in (launch, actor, project):
        folder.mkdir(mode=0o700)
    if worktree:
        git_at(project, "init", "-qb", "main")
        (project / "tracked").write_text("committed")
        (project / ".gitattributes").write_text("tracked filter=review\n")
        git_at(project, "add", ".")
        git_at(project, "commit", "-qm", "seed")
        (project / "tracked").write_text("dirty")
        git_at(project, "branch", "prefix")
        git_at(project, "pack-refs", "--all")
    wrapper = launch / "claude"
    wrapper.write_text("#!/bin/sh\n" + (notice_command(root) if first_notice else readiness_command(root)))
    wrapper.chmod(0o700)
    hold = root / "hold-shell"
    held = root / "shell-held"
    delay = root / "delay-worktree-shell"
    delayed = root / "worktree-shell-delayed"
    shell = launch / "sh"
    shell.write_text(
        "#!/bin/sh\n"
        + f"if [ -f {shlex.quote(str(hold))} ]; then\n"
        + f"  printf held > {shlex.quote(str(held))}\n"
        + "  exec /bin/sleep 8\nfi\n"
        + f"if [ -f {shlex.quote(str(delay))} ]; then\n"
        + f"  printf held > {shlex.quote(str(delayed))}\n"
        + "  retries=100\n"
        + f"  while [ -f {shlex.quote(str(delay))} ] && [ \"$retries\" -gt 0 ]; do\n"
        + "    retries=$((retries - 1))\n    sleep .05\n  done\nfi\nexec /bin/sh \"$@\"\n"
    )
    shell.chmod(0o700)
    accepted = root / "child-ready-input"
    returned = root / "child-return-input"
    child_script = root / "child-fixture" / "terminal.py"
    if not first_notice:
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
        if worktree:
            registered = root / "state/worktrees/project/registered"
            registered.parent.parent.mkdir(mode=0o700)
            registered.parent.mkdir(mode=0o700)
            git_at(project, "worktree", "add", "--detach", str(registered))
            registered.rename(root / "moved-worktree")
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

        tap = None
        state = root / "state"
        if first_notice and mode != "--first-notice-exit":
            proxy_state = root / "terminal-state"
            tap = stack.enter_context(management_tap(url, lambda endpoint: LocalTap(endpoint, state, proxy_state)))
            state = proxy_state
        with outer(soda, ["--state-dir", str(state)], root / "viewer.pid", project, env) as (terminal, attrs):
            key(terminal, b"\n")
            first = b"printf 'INITIAL_SHELL\\n'\n"
            assert screen.input(pane, run, first)["accepted_bytes"] == len(first)
            start = started(terminal, b"INITIAL_SHELL")
            at = terminal.until(b"\x1b[?25h", start)
            heading = f"Fork Claude {session[:8]} from {pane[:8]}".encode()
            if not first_notice:
                key(terminal, b"\x02F")
                at = terminal.until(b"No valid current conversation was reported", at)
                assert len(panes()) == 1
                print("ok TUI fork: the no-session reason is visible in a 48-column real terminal", flush=True)
            assert screen.input(pane, run, line)["accepted_bytes"] == len(line)
            assert ready(marker) == "yes"
            at = terminal.until(b"FORK_TUI_ORIGIN", at)
            at = terminal.until(b"\x1b[?25h", at)
            if first_notice:
                verify_first_notice(root, project, terminal, url, cookie, pane, session, at, start, attrs, mode, tap)
                return
            if worktree:
                verify_worktree(root, project, terminal, url, cookie, daemon, pane, run,
                                at, start, attrs, receipt, accepted, returned, hold, held, session)
                return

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
            hold.touch()
            key(terminal, b"\x02F")
            at = terminal.until(heading, at)
            at = terminal.until(b"Same directory: Enter confirms, Esc cancels", at)
            key(terminal, b"\r")
            at = terminal.until(b"Starting the fork", at)
            assert ready(held) == "held"
            daemon.kill()
            terminal.until(b"Fork outcome unknown; inspect the panes", at)
            restored(terminal, start, attrs, 1, owned=True)
            print("ok TUI fork: cutting both sockets during start reports the unknown result on exit", flush=True)


if __name__ == "__main__":
    soda, cli = [str(Path(arg).resolve(strict=True)) for arg in sys.argv[1:3]]
    flags = sys.argv[3:]
    assert flags in ([], ["--worktree"], ["--first-notice"], ["--first-notice-exit"],
                     ["--first-notice-display"], ["--first-notice-cut"], ["--first-notice-off"],
                     ["--first-notice-reconnect"])
    with tempfile.TemporaryDirectory(prefix="soda-tui-fork-") as directory:
        exercise(Path(directory), soda, cli, flags[0] if flags else "")
