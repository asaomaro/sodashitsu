"""Observe multipane input and switching through actual Linux PTYs and management WS."""
from contextlib import ExitStack, contextmanager
import fcntl
import os
from pathlib import Path
import select
import signal
import struct
import sys
import tempfile
import termios
import time

from native_ws import WebSocket
from smoke_terminal_cycle import NEXT, PREVIOUS, QUIT, edit, stop
from smoke_terminal_input import BEGIN_PASTE, END_PASTE, payload, requests, restored, start_probe
from smoke_terminal_reconnect import reconnect_tap
from smoke_terminal_tab import DIMENSIONS, INNER, make_tab
from smoke_terminal_viewer import OPEN, fixture, login, outer, query_session, screen


def leaves(layout):
    if layout["kind"] == "pane":
        return [layout["pane_id"]]
    return leaves(layout["first"]) + leaves(layout["second"])


def order(control, tab):
    current = next(item for workspace in control.state()["snapshot"]["workspaces"]
                   for item in workspace["tabs"] if item["id"] == tab)
    return leaves(current["layout"])


@contextmanager
def operate(soda, tap, tab, cookie, root, dimensions=DIMENSIONS, *, extra_env=None, cursor=2):
    first = len(tap.commands)
    with outer(soda, tap.url, tab, cookie, root / "viewer.pid",
               interactive=True, selector="--tab", dimensions=dimensions, extra_env=extra_env) as (terminal, attrs):
        baseline = start_probe(terminal, cursor=cursor)
        terminal.until(OPEN, baseline)
        yield terminal, attrs, baseline, first


def focused(terminal, pane, projects, after):
    terminal.until(f"input {pane[:8]}".encode(), after)
    for project in projects.values():
        terminal.until(project.name.upper().encode(), after)
    output = screen(terminal.data, DIMENSIONS)
    assert output["active"] == "alternate"
    assert f"input {pane[:8]}" in output["lines"][0]
    assert any(f"> {pane[:8]}" in line or f"{pane[:8]} active" in line for line in output["lines"][1:])
    for project in projects.values():
        marker = project.name.upper()
        assert sum(line.count(marker) for line in output["lines"]) == 1


def painted(tap, terminal, pane, targets, projects, first, baseline):
    focused(terminal, pane, projects, baseline)
    fixture.until(lambda: {(event["params"]["pane_id"], event["params"]["run_id"])
                           for event in tap.commands[first:] if event["method"] == "pane_ack"}
                          == set(targets.items()))


def read(project):
    return (project / "received").read_bytes()


def delivered(project, expected):
    fixture.until(lambda: len(read(project)) >= len(expected))
    assert read(project) == expected


def observe_for(terminal, seconds):
    deadline = time.monotonic() + seconds
    while (remaining := deadline - time.monotonic()) > 0:
        if not select.select([terminal.fd], [], [], remaining)[0]:
            return
        chunk = os.read(terminal.fd, 65536)
        assert chunk
        terminal.data.extend(chunk)
        assert len(terminal.data) < 2 * 1024 * 1024


def verify_targets(tap, first, targets, expected):
    actual = {}
    for request in requests(tap, first):
        params = request["params"]
        assert targets[params["pane_id"]] == params["run_id"]
        actual.setdefault(params["pane_id"], bytearray()).extend(payload(request))
    assert actual == expected


def exercise(soda, tap, group, control, url, cookie, root):
    tab, targets, projects = group
    visible = order(control, tab)
    active, following = visible[-1], visible[0]
    edit(url, cookie, {"op": "focus_pane", "pane_id": active})
    confirm = tap.hold_confirmation(active) if len(visible) == 1 else None
    with operate(soda, tap, tab, cookie, root) as (terminal, attrs, baseline, first):
        if confirm is not None:
            assert confirm.held.wait(3)
            try:
                os.write(terminal.fd, b"BEFORE FIRST DRAW")
                time.sleep(0.17)
                assert not requests(tap, first) and not read(projects[active])
            finally:
                confirm.release.set()
        painted(tap, terminal, active, targets, projects, first, baseline)
        text = "日本".encode()
        pasted = "貼り付け".encode()
        actual = b"a" + text + pasted + b"\x16"
        os.write(terminal.fd, b"a" + text + BEGIN_PASTE + pasted + END_PASTE + b"\x16")
        delivered(projects[active], actual)
        expected = {active: actual}
        if len(visible) > 1:
            after = len(terminal.data)
            os.write(terminal.fd, NEXT)
            focused(terminal, following, projects, after)
            os.write(terminal.fd, b"new")
            delivered(projects[following], b"new")
            expected[following] = b"new"
            after = len(terminal.data)
            os.write(terminal.fd, PREVIOUS)
            focused(terminal, active, projects, after)
            os.write(terminal.fd, b"back")
            delivered(projects[active], actual + b"back")
            expected[active] += b"back"
        verify_targets(tap, first, targets, expected)
        assert all(read(project) == expected.get(pane, b"") for pane, project in projects.items())
        os.write(terminal.fd, QUIT)
        restored(terminal, baseline, attrs, 0, owned=True)
    print(f"ok {len(visible)} actual panes stayed visible during scoped key, UTF-8, paste and selection", flush=True)


def held_input(soda, tap, group, control, url, cookie, root):
    tab, targets, projects = group
    active, next_pane, *_ = order(control, tab)
    edit(url, cookie, {"op": "focus_pane", "pane_id": active})
    before_active, before_next = read(projects[active]), read(projects[next_pane])
    with operate(soda, tap, tab, cookie, root) as (terminal, attrs, baseline, first):
        painted(tap, terminal, active, targets, projects, first, baseline)
        gate = tap.hold_input_reply()
        os.write(terminal.fd, b"sent")
        assert gate.held.wait(3)
        delivered(projects[active], before_active + b"sent")
        after = len(terminal.data)
        try:
            os.write(terminal.fd, b"old pending" + NEXT + b"discard tail")
            observe_for(terminal, 0.12)
            os.write(terminal.fd, b"discard during")
            observe_for(terminal, 0.12)
            assert f"input {next_pane[:8]}".encode() not in terminal.data[after:]
            verify_targets(tap, first, targets, {active: b"sent"})
            assert read(projects[next_pane]) == before_next
        finally:
            gate.release.set()
        focused(terminal, next_pane, projects, after)
        os.write(terminal.fd, b"after")
        delivered(projects[next_pane], before_next + b"after")
        verify_targets(tap, first, targets, {active: b"sent", next_pane: b"after"})
        os.write(terminal.fd, QUIT)
        restored(terminal, baseline, attrs, 0, owned=True)
    print("ok a held input reply delayed selection and discarded old queued and physical input", flush=True)


def lifecycle(soda, tap, group, control, url, operator, token, root):
    tab, targets, projects = group
    active = order(control, tab)[0]
    edit(url, operator, {"op": "focus_pane", "pane_id": active})
    for reason in ("logout", "transport", "run"):
        cookie = login(url, token)
        with operate(soda, tap, tab, cookie, root) as (terminal, attrs, baseline, first):
            painted(tap, terminal, active, targets, projects, first, baseline)
            before = read(projects[active])
            gate = tap.hold_input_reply()
            os.write(terminal.fd, b"accepted")
            assert gate.held.wait(3)
            delivered(projects[active], before + b"accepted")
            try:
                os.write(terminal.fd, b"pending")
                if reason == "logout":
                    assert fixture.http(url, "POST", "/api/v1/logout", cookie=cookie)[0] == 200
                elif reason == "transport":
                    tap.disconnect_viewer()
                else:
                    stop(url, operator, control, (active, targets[active]))
                    assert fixture.http(url, "POST", f"/api/v1/panes/{active}/start", cookie=operator)[0] == 200
                restored(terminal, baseline, attrs, 0 if reason == "run" else 1, owned=True)
            finally:
                gate.release.set()
            verify_targets(tap, first, targets, {active: b"accepted"})
            assert read(projects[active]) == before + b"accepted"
        if reason == "run":
            code, _, status = fixture.http(url, "GET", f"/api/v1/panes/{active}/status", cookie=operator)
            assert code == 200 and status["run_id"] != targets[active]
    print("ok logout, transport cut and replacement of a run restored the real TTY without replay", flush=True)


def no_running_pane(soda, tap, group, control, url, operator, token, root):
    tab, targets, projects = group
    pane, run = next(iter(targets.items()))
    old_input = read(projects[pane])
    stop(url, operator, control, (pane, run))
    fixture.until(lambda: fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=operator)
                  [2]["status"] != "running")
    with operate(soda, tap, tab, login(url, token), root) as (terminal, attrs, baseline, first):
        terminal.until(b"no running pane", baseline)
        os.write(terminal.fd, b"inert" + NEXT)
        observe_for(terminal, 0.17)
        assert not requests(tap, first) and read(projects[pane]) == old_input
        os.write(terminal.fd, QUIT)
        restored(terminal, baseline, attrs, 0, owned=True)
    print("ok a tab with only stopped terminals explained why input was unavailable", flush=True)


def narrow_focus(soda, tap, group, control, url, operator, token, root):
    tab, targets, projects = group
    left, right = order(control, tab)
    edit(url, operator, {"op": "focus_pane", "pane_id": left})
    dimensions = (18, 43)
    with operate(soda, tap, tab, login(url, token), root, dimensions) as (terminal, attrs, baseline, first):
        after = baseline
        for index, pane in enumerate((left, right)):
            for project in projects.values():
                terminal.until(project.name.upper().encode(), after)
            rows = screen(terminal.data, dimensions)["lines"]
            assert f"input {pane[:8]}" in rows[0], "narrow screen hides the active pane ID"
            assert rows[1][index * 9] == ">" and rows[1][(1-index) * 9] != ">"
            value = b"L" if index == 0 else b"R"
            os.write(terminal.fd, value)
            delivered(projects[pane], value)
            if index == 0:
                after = len(terminal.data)
                os.write(terminal.fd, NEXT)
        verify_targets(tap, first, targets, {left: b"L", right: b"R"})
        os.write(terminal.fd, QUIT)
        restored(terminal, baseline, attrs, 0, owned=True)
    print("ok an 18-column terminal kept the active pane visible before accepting its input", flush=True)


def scope_preempts_input(soda, tap, group, control, url, operator, token, root):
    tab, targets, projects = group
    active, other = order(control, tab)
    edit(url, operator, {"op": "focus_pane", "pane_id": active})
    before = read(projects[active])
    with operate(soda, tap, tab, login(url, token), root) as (terminal, attrs, baseline, first):
        painted(tap, terminal, active, targets, projects, first, baseline)
        pid = int((root / "viewer.pid").read_text())
        gate = tap.hold_tab_zoom(tab, other)
        os.kill(pid, signal.SIGSTOP)
        try:
            fixture.until(lambda: Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[0] == "T")
            edit(url, operator, {"op": "zoom_pane", "pane_id": other, "enabled": True})
            assert gate.held.wait(3)
            os.write(terminal.fd, b"NOT WHILE HIDDEN")
            fd = os.open(f"/proc/{pid}/fd/0", os.O_RDONLY | os.O_NOCTTY)
            try:
                def pending():
                    size = fcntl.ioctl(fd, termios.FIONREAD, bytes(4))
                    return struct.unpack("i", size)[0] >= len(b"NOT WHILE HIDDEN")
                fixture.until(pending)
            finally:
                os.close(fd)
            gate.release.set()
            assert gate.sent.wait(3)
        finally:
            gate.release.set()
            os.kill(pid, signal.SIGCONT)
        restored(terminal, baseline, attrs, 1, owned=True)
        assert not requests(tap, first), "sent a key before processing the queued tab change"
        assert read(projects[active]) == before
    print("ok a queued tab change stopped input even with bytes already on the physical TTY", flush=True)


def main(soda, case=None):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-native-tui-tab-input-") as directory, ExitStack() as stack:
        root = Path(directory)
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        env = {"PATH": "/usr/bin:/bin", "HOME": directory, "TMPDIR": directory, "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(root / "state", env, root))
        operator = login(url, token)
        control = WebSocket(url, query_session(operator))
        stack.callback(control.socket.close)
        tap = stack.enter_context(reconnect_tap(url))
        tap.idle_timeout = 25
        narrow = make_tab(root, url, operator, control, program, 2)
        if case is not None:
            function = {"narrow": narrow_focus, "scope": scope_preempts_input}[case]
            function(soda, tap, narrow, control, url, operator, token, root)
            return
        groups = {}
        for count in (1, 9, 32):
            group = make_tab(root, url, operator, control, program, count)
            groups[count] = group
            exercise(soda, tap, group, control, url, login(url, token), root)
        held_input(soda, tap, groups[9], control, url, login(url, token), root)
        lifecycle(soda, tap, groups[9], control, url, operator, token, root)
        no_running_pane(soda, tap, groups[1], control, url, operator, token, root)
        narrow_focus(soda, tap, narrow, control, url, operator, token, root)
        scope_preempts_input(soda, tap, narrow, control, url, operator, token, root)


if __name__ == "__main__":
    main(str(Path(sys.argv[1]).resolve(strict=True)), *sys.argv[2:])
