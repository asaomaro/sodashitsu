"""Observe tab reconnection across actual Linux terminal sessions."""
from contextlib import ExitStack, contextmanager
import fcntl
import os
from pathlib import Path
import signal
import struct
import sys
import tempfile
import termios

from native_ws import WebSocket
from smoke_terminal_cycle import NEXT, QUIT, edit, stop
from smoke_terminal_input import BEGIN_PASTE, END_PASTE, requests, restored
from smoke_terminal_reconnect import reconnect_tap
from smoke_terminal_tab import DIMENSIONS, INNER, make_tab, positions, viewer
from smoke_terminal_tab_cursor import visible_cursor
from smoke_terminal_tab_input import delivered, focused, observe_for, operate, order, painted, read, verify_targets
from smoke_terminal_viewer import OPEN, fixture, login, query_session, screen, suspended_output

WAITING = b"Reconnecting to the same tab"


def disconnect(tap, terminal):
    before = len(terminal.data)
    tap.disconnect_viewer()
    pending = terminal.until(WAITING, before, forbidden=b"management connection closed or unavailable")
    frame = screen(terminal.data[:pending], DIMENSIONS)
    assert frame["lines"][0].rstrip() == WAITING.decode()
    assert not any(row.strip() for row in frame["lines"][1:])
    return pending


def open_tab(soda, tap, group, visible, active, cookie, root, input_mode):
    tab, targets, projects = group
    if not input_mode:
        return viewer(soda, tap, tab, targets, projects, cookie, root / "viewer.pid")

    @contextmanager
    def input_view():
        with operate(soda, tap, tab, cookie, root) as (terminal, attrs, baseline, first):
            painted(tap, terminal, visible[0], targets, projects, first, baseline)
            if active != visible[0]:
                before = len(terminal.data)
                os.write(terminal.fd, NEXT)
                focused(terminal, active, projects, before)
            yield terminal, attrs, baseline, first

    return input_view()


def hold_final_output(tap, terminal, pid_path, confirm, commit, after, first, marker):
    with suspended_output(pid_path):
        confirm.release.set()
        assert confirm.replied.wait(3)
        # Let the forwarded confirmation reach the blocked writer before typing.
        observe_for(terminal, 0.12)
        # The viewer must consume input while its physical output is stopped.
        # Otherwise a pre-ACK readiness bug could be masked by discarding
        # unread kernel bytes when the final frame becomes visible.
        pid = int(pid_path.read_text())
        fd = os.open(f"/proc/{pid}/fd/0", os.O_RDONLY | os.O_NOCTTY)
        try:
            queued = b"AFTER CONFIRM BEFORE DRAW"
            os.kill(pid, signal.SIGSTOP)
            try:
                wait_stopped(pid)
                os.write(terminal.fd, queued)
                fixture.until(lambda: pending_bytes(fd) == len(queued), timeout=0.3)
            finally:
                os.kill(pid, signal.SIGCONT)
            fixture.until(lambda: pending_bytes(fd) == 0, timeout=0.3)
        finally:
            os.close(fd)
        observe_for(terminal, 0.06)
        assert marker not in terminal.data[after:]
        assert not tap.acked(commit) and not requests(tap, first)


def wait_stopped(pid):
    fixture.until(lambda: Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[0] == "T",
                  timeout=0.3)


def pending_bytes(fd):
    return struct.unpack("i", fcntl.ioctl(fd, termios.FIONREAD, bytes(4)))[0]


def recover(soda, tap, group, control, url, operator, token, root, input_mode):
    tab, targets, projects = group
    visible = order(control, tab)
    active = visible[1] if len(visible) > 2 else visible[0]
    last = visible[-1]
    edit(url, operator, {"op": "focus_pane", "pane_id": visible[0]})
    previous = {pane: read(project) for pane, project in projects.items()}
    with open_tab(soda, tap, group, visible, active, login(url, token), root, input_mode) as (
            terminal, attrs, baseline, _):
        first = len(tap.commands)
        sockets = len(tap.sockets)
        confirm = tap.hold_confirmation(last)
        marker = projects[last].name.upper().encode()
        commit = tap.hold_commit(marker.decode()) if input_mode and len(visible) == 9 else None
        http = tap.hold_status(visible[0]) if input_mode else None
        try:
            pending = disconnect(tap, terminal)
            if http is not None:
                assert http.held.wait(4)
                if len(visible) > 2:
                    edit(url, operator, {"op": "focus_pane", "pane_id": last})
                os.write(terminal.fd, b"BEFORE CONNECTION" + NEXT)
                observe_for(terminal, 0.10)
                assert not requests(tap, first)
                http.release.set()
            for pane in visible[:-1]:
                terminal.until(projects[pane].name.upper().encode(), pending)
            if commit is not None:
                assert commit.held.wait(3) and commit.projection[:2] == (last, targets[last])
                commit.release.set()
                assert commit.sent.wait(3)
            assert confirm.held.wait(8)
            os.write(terminal.fd, b"BEFORE LAST DRAW" + BEGIN_PASTE + b"EARLY PASTE" + END_PASTE)
            observe_for(terminal, 0.20)
            assert marker not in terminal.data[pending:]
            assert not requests(tap, first), "the active run received input before the last pane was restored"
            assert {pane: read(project) for pane, project in projects.items()} == previous
            if commit is not None:
                hold_final_output(tap, terminal, root / "viewer.pid", confirm, commit, pending, first, marker)
        finally:
            if http is not None:
                http.release.set()
            confirm.release.set()
            if commit is not None:
                commit.release.set()

        if input_mode:
            painted(tap, terminal, active, targets, projects, first, pending)
            visible_cursor(terminal, projects[active].name.upper())
        else:
            for project in projects.values():
                terminal.until(project.name.upper().encode(), pending)
        steps = {"pane_subscribe", "pane_confirm", "pane_ack"}
        fixture.until(lambda: sum(event["method"] == "pane_ack" for event in tap.commands[first:]) == len(targets))
        if commit is not None:
            assert tap.acked(commit)
        by_pane = {}
        for event in tap.commands[first:]:
            if event["method"] in steps:
                pane = event["params"]["pane_id"]
                assert targets[pane] == event["params"]["run_id"]
                by_pane.setdefault(pane, []).append(event["method"])
        assert by_pane == {pane: ["pane_subscribe", "pane_confirm", "pane_ack"] for pane in targets}
        if not input_mode:
            assert len(positions(terminal.data, DIMENSIONS, tab, targets, projects)) == len(targets)
        assert len(tap.sockets) == sockets + 1
        assert terminal.data.count(OPEN) == 1
        os.write(terminal.fd, b"RESTORED")
        if input_mode:
            delivered(projects[active], previous[active] + b"RESTORED")
            verify_targets(tap, first, targets, {active: b"RESTORED"})
            previous[active] += b"RESTORED"
        else:
            observe_for(terminal, 0.1)
            assert not requests(tap, first)
        assert {pane: read(project) for pane, project in projects.items()} == previous
        os.write(terminal.fd, QUIT)
        restored(terminal, baseline, attrs, 0, owned=input_mode)
    mode = "interactive" if input_mode else "read-only"
    print(f"ok {len(visible)} actual {mode} panes restored the same runs after the management socket cut", flush=True)
    if commit is not None:
        print("ok no input or matching ACK passed while the last confirmed frame was physically blocked", flush=True)


def interrupted(soda, tap, group, control, url, operator, token, root, reason):
    tab, targets, projects = group
    visible = order(control, tab)
    active = visible[0]
    edit(url, operator, {"op": "focus_pane", "pane_id": active})
    cookie = login(url, token)
    with open_tab(soda, tap, group, visible, active, cookie, root, True) as (
            terminal, attrs, baseline, _):
        before = len(tap.commands)
        pending_input = {pane: read(project) for pane, project in projects.items()}
        original_sockets = len(tap.sockets)
        if reason == "logout":
            checked = tap.hold_status(active)
            pending = disconnect(tap, terminal)
            try:
                assert checked.held.wait(4)
                assert fixture.http(url, "POST", "/api/v1/logout", cookie=cookie)[0] == 200
            finally:
                checked.release.set()
            status, message = 3, b"authentication rejected"
        else:
            attempts = len(tap.cut_status_requests)
            tap.drop_status.set()
            try:
                pending = disconnect(tap, terminal)
                if reason == "quit":
                    os.write(terminal.fd, QUIT)
                    status, message = 0, None
                elif reason == "timeout":
                    fixture.until(lambda: len(tap.cut_status_requests) >= attempts + 3, timeout=9)
                    status, message = 1, b"terminal reconnection timed out"
                else:
                    fixture.until(lambda: len(tap.cut_status_requests) > attempts, timeout=4)
                    if reason == "zoom":
                        edit(url, operator, {"op": "zoom_pane", "pane_id": visible[-1], "enabled": True})
                        status, message = 1, b"selected tab is unavailable or has changed"
                    else:
                        control.subscribe(active, targets[active])
                        stop(url, operator, control, (active, targets[active]))
                        assert fixture.http(url, "POST", f"/api/v1/panes/{active}/start", cookie=operator)[0] == 200
                        code, _, current = fixture.http(url, "GET", f"/api/v1/panes/{active}/status", cookie=operator)
                        assert code == 200 and current["run_id"] != targets[active]
                        status, message = 1, b"selected pane is unavailable or not running"
                if reason in ("quit", "timeout"):
                    end = restored(terminal, baseline, attrs, status, owned=True)
            finally:
                tap.drop_status.clear()
        if reason not in ("quit", "timeout"):
            end = restored(terminal, baseline, attrs, status, owned=True)
        if message is not None:
            assert message in terminal.data[end:]
        assert not any(project.name.upper().encode() in terminal.data[pending:end]
                       for project in projects.values())
        assert not any(command["method"] == "pane_subscribe" for command in tap.commands[before:])
        assert len(tap.sockets) >= original_sockets + (reason != "quit")
        assert {pane: read(project) for pane, project in projects.items()} == pending_input
    if reason == "zoom":
        edit(url, operator, {"op": "zoom_pane", "pane_id": visible[-1], "enabled": False})
    print(f"ok {reason} during recovery restored the original TTY with no replacement subscriptions", flush=True)


def unfinished(soda, tap, group, control, url, operator, token, root):
    tab, targets, projects = group
    visible = order(control, tab)
    active = visible[0]
    edit(url, operator, {"op": "focus_pane", "pane_id": active})
    with open_tab(soda, tap, group, visible, active, login(url, token), root, True) as (
            terminal, attrs, baseline, first):
        pid = int((root / "viewer.pid").read_text())
        fd = os.open(f"/proc/{pid}/fd/0", os.O_RDONLY | os.O_NOCTTY)
        try:
            os.kill(pid, signal.SIGSTOP)
            try:
                wait_stopped(pid)
                partial = "日".encode()[:1]
                os.write(terminal.fd, partial)
                fixture.until(lambda: pending_bytes(fd) == len(partial))
            finally:
                os.kill(pid, signal.SIGCONT)
            fixture.until(lambda: pending_bytes(fd) == 0)
        finally:
            os.close(fd)
        sockets = len(tap.sockets)
        after = len(terminal.data)
        previous = read(projects[active])
        tap.disconnect_viewer()
        end = restored(terminal, baseline, attrs, 1, owned=True)
        assert b"management connection closed or unavailable" in terminal.data[end:]
        assert WAITING not in terminal.data[after:end]
        assert not requests(tap, first) and read(projects[active]) == previous
        assert len(tap.sockets) == sockets
    print("ok a partial UTF-8 character at disconnection left the TTY without replay", flush=True)


def uncommitted(soda, tap, group, control, url, operator, token, root):
    tab, targets, projects = group
    visible = order(control, tab)
    active = visible[0]
    edit(url, operator, {"op": "focus_pane", "pane_id": active})
    with open_tab(soda, tap, group, visible, active, login(url, token), root, True) as (
            terminal, attrs, baseline, _):
        observer = WebSocket(url, query_session(operator))
        marker = "UPD" + projects[active].name[-2:]
        gate = tap.hold_commit(marker, cut=True)
        after = len(terminal.data)
        sockets = len(tap.sockets)
        try:
            observer.subscribe(active, targets[active])
            observer.input(active, targets[active], b"u")
            assert gate.held.wait(3)
            assert gate.projection[:2] == (active, targets[active])
        finally:
            gate.release.set()
            observer.socket.close()
        end = restored(terminal, baseline, attrs, 1, owned=True)
        assert WAITING not in terminal.data[after:end]
        assert marker.encode() not in terminal.data[after:end] and not tap.acked(gate)
        assert len(tap.sockets) == sockets
    print("ok cutting an uncommitted update did not paint, acknowledge or reconnect", flush=True)


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-native-tui-tab-reconnect-") as directory, ExitStack() as stack:
        root = Path(directory)
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(root / "state", env, root))
        operator = login(url, token)
        control = WebSocket(url, query_session(operator))
        stack.callback(control.socket.close)
        tap = stack.enter_context(reconnect_tap(url))
        tap.idle_timeout = 25
        groups = {count: make_tab(root, url, operator, control, program, count) for count in (1, 9, 32)}
        for group in groups.values():
            for input_mode in (False, True):
                recover(soda, tap, group, control, url, operator, token, root, input_mode)
        unfinished(soda, tap, groups[9], control, url, operator, token, root)
        for reason in ("quit", "timeout", "logout", "zoom", "run"):
            interrupted(soda, tap, groups[9], control, url, operator, token, root, reason)
        uncommitted(soda, tap, groups[1], control, url, operator, token, root)


if __name__ == "__main__":
    main(str(Path(sys.argv[1]).resolve(strict=True)))
