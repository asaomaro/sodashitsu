"""Observe shared decisions and interrupted writes in a real workspace TUI."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from smoke_agent_extra_detection import output
from smoke_notification_state import begin_report, browser, event_at
from smoke_terminal_cycle import edit
from smoke_terminal_default_launch import leave, outer, pane_run
from smoke_terminal_pane_split import INNER, marker
from smoke_terminal_reconnect import reconnect_tap
from smoke_terminal_tab_input import observe_for
from smoke_terminal_tab_navigation import document, inner_sockets, received, started
from smoke_terminal_viewer import FrameGate, fixture, login, query_session, resize
from smoke_terminal_waiting_list import HEADING, OPEN_LIST
from smoke_terminal_waiting_notices import ready_tab
from smoke_terminal_zoom import send_when_ready
from smoke_web_preview_registration import pane

READY = b"d defer r resolve"
UNKNOWN = b"decision outcome unknown"
SELECT = b"\x1b[B"
ESC = b"\x1b"


class DecisionReply(FrameGate):
    block_following = False

    def __init__(self, commands):
        super().__init__(False, False)
        self.commands = commands
        self.first = len(commands)

    def takes(self, packet):
        return any(command.get("method") == "notification_update" and command["id"] == packet.get("id")
                   for command in self.commands[self.first:])


def wait_new(cli, origin, author, target, authority, initial=False):
    if not initial:
        output(author, target, ":\n")
        fixture.until(lambda: authority("current", target)["notice"] is None)
    begin_report(cli, origin, author, target, initial, False)
    return authority("current", target)["notice"]["notice_id"]


def open_waits(terminal, offset, help_text=READY):
    os.write(terminal.fd, OPEN_LIST)
    return terminal.until(help_text, terminal.until(HEADING + b"(1)", offset))


def select_wait(terminal, offset, pane_id, help_text=READY):
    os.write(terminal.fd, SELECT)
    selected = terminal.until(f"> {pane_id[:8]}".encode(), offset)
    return terminal.until(help_text, selected)


def ordinary(terminal, record, action, expected):
    send_when_ready(terminal, record, action)
    assert received(record) == expected


def live_client(soda, cli, root, env, record, rendered, t_origin, p_origin, origin, author, target, probe, watcher):
    notice = wait_new(cli, origin, author, target, probe, initial=True)
    pid_path = root / "local.pid"
    with outer(soda, [], pid_path, root, env) as (terminal, attrs):
        os.write(terminal.fd, b"\n")
        start = started(terminal, marker(rendered))
        ordinary(terminal, record, b"A", b"A")
        pid = int(pid_path.read_text())
        sockets = inner_sockets(pid)
        after = open_waits(terminal, start)
        os.write(terminal.fd, b"\x1b[200~dr\x1b[201~\x16x")
        observe_for(terminal, 0.12)
        assert probe("state", {}) == {"revision": "0", "notices": []}
        after = select_wait(terminal, after, p_origin)
        os.write(terminal.fd, b"ddd")
        fixture.until(lambda: probe("state", {})["revision"] == "1")
        first = event_at(watcher, "1")["notices"][0]
        assert first["notice_id"] == notice and first["status"] == "deferred"
        assert inner_sockets(pid) == sockets
        after = terminal.until(f"{p_origin[:8]} deferred tab {t_origin[:8]}".encode(), after)
        resize(terminal.fd, 23, 8)
        after = terminal.until(f"D {t_origin[:8]}".encode(), after)
        assert f"> {p_origin[:8]}".encode() in terminal.data[terminal.data.rfind(HEADING, 0, after):after]
        resize(terminal.fd, 90, 24)
        after = terminal.until(READY, after)
        assert probe("state", {})["revision"] == "1"
        second = probe("update", dict(target, notice_id=notice, status="resolved"))
        assert second["revision"] == "2" and second["record"]["status"] == "resolved"
        after = terminal.until(HEADING + b"(0)", after)
        os.write(terminal.fd, b"r\r")
        assert received(record) == b"A"
        os.write(terminal.fd, ESC)
        terminal.until(marker(rendered), after)
        ordinary(terminal, record, b"B", b"AB")
        assert probe("state", {})["revision"] == "2"

        following = wait_new(cli, origin, author, target, probe)
        assert following != notice
        third = probe("update", dict(target, notice_id=following, status="deferred"))
        assert third["revision"] == "3"
        after = open_waits(terminal, len(terminal.data))
        assert f"{p_origin[:8]} deferred tab {t_origin[:8]}".encode() in terminal.data[terminal.data.rfind(HEADING, 0, after):after]
        after = select_wait(terminal, after, p_origin)
        os.write(terminal.fd, b"\x1b[114u")
        fourth = event_at(watcher, "4")["notices"][-1]
        assert fourth["notice_id"] == following and fourth["status"] == "resolved"
        terminal.until(HEADING + b"(0)", after)
        leave(terminal, start, attrs)
    print("ok real default TUI and another authenticated screen each deferred and resolved an exact notice, narrow IDs and input fences held", flush=True)
    return notice, following


def relay_client(example, cli, root, env, url, cookie, tab, record, rendered, origin, author, target, probe):
    notice = wait_new(cli, origin, author, target, probe)
    pid_path = root / "relay.pid"
    authentic = dict(env, SODA_SESSION=query_session(cookie))
    with reconnect_tap(url) as tap, outer(example, [tap.url, tab], pid_path, root, authentic) as (terminal, attrs):
        tap.idle_timeout = 30
        os.write(terminal.fd, b"\n")
        start = started(terminal, marker(rendered))
        ordinary(terminal, record, b"C", b"ABC")
        resize(terminal.fd, 90, 24)
        after_resize = terminal.until(marker(rendered), start)

        tap.disconnect_viewer()
        after = terminal.until(b"Reconnecting to the same tab", after_resize)
        after = terminal.until(marker(rendered), after)
        ordinary(terminal, record, b"D", b"ABCD")
        after = open_waits(terminal, after)
        after = select_wait(terminal, after, target["pane_id"])
        gate = DecisionReply(tap.commands)
        tap.gate = gate
        try:
            os.write(terminal.fd, b"\x1b[100u")
            assert gate.held.wait(5)
            after = terminal.until(b"Outcome unconfirmed", after)
            assert probe("state", {})["revision"] == "5"
            after = select_wait(terminal, after, target["pane_id"], b"Outcome unconfirmed")
            os.write(terminal.fd, b"rdr\r")
            observe_for(terminal, 0.18)
            writes = [value for value in tap.commands[gate.first:] if value.get("method") == "notification_update"]
            assert len(writes) == 1 and writes[0]["params"] == dict(target, notice_id=notice, status="deferred")
            tap.disconnect_viewer()
            after = terminal.until(b"Reconnecting to the same tab", after)
            after = max(terminal.until(UNKNOWN, after), terminal.until(marker(rendered), after))
            ordinary(terminal, record, b"E", b"ABCDE")
            after = open_waits(terminal, after, b"Outcome unknown")
            os.write(terminal.fd, b"rd")
            observe_for(terminal, 0.18)
            assert len([value for value in tap.commands[gate.first:] if value.get("method") == "notification_update"]) == 1
            final = probe("update", dict(target, notice_id=notice, status="resolved"))
            assert final["revision"] == "6"
            after = terminal.until(HEADING + b"(0)", after)
            os.write(terminal.fd, ESC)
            terminal.until(marker(rendered), after)
            ordinary(terminal, record, b"F", b"ABCDEF")
        except AssertionError:
            print(repr(bytes(terminal.data[-4200:])), file=sys.stderr)
            raise
        finally:
            gate.release.set()
        leave(terminal, start, attrs)
    print("ok idle reconnect retained decisions; a lost receipt kept d/r disabled, another screen still updated the same live view, and ordinary input recovered", flush=True)
    return notice


def main(soda, cli, example):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-native-waiting-decisions-") as directory:
        root = Path(directory)
        origin, receipts = [root / name for name in ("work", "receipts")]
        origin.mkdir()
        receipts.mkdir()
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        state = root / "sodashitsu-rust"
        env = {"PATH": "/usr/bin:/bin", "HOME": directory, "LANG": "C.UTF-8", "TERM": "xterm-256color",
               "XDG_STATE_HOME": directory, "SODA_FIXTURE_RECEIPTS": str(receipts)}
        with ExitStack() as stack:
            server, url, token = stack.enter_context(fixture.server(state, env, root))
            cookie = login(url, token)
            author, target = pane(stack, url, token, origin)
            t_origin = next(tab["id"] for workspace in document(url, cookie)["workspaces"]
                            for tab in workspace["tabs"] if any(p["id"] == target["pane_id"] for p in tab["panes"]))
            tab, rendered = ready_tab(url, cookie, target["workspace_id"], origin, program)
            edit(url, cookie, {"op": "focus_pane", "pane_id": rendered})
            record = receipts / rendered
            run = pane_run(url, cookie, rendered)
            _, probe = browser(stack, url, cookie)
            watcher, subscribe = browser(stack, url, login(url, token))
            assert subscribe("subscribe", {})["revision"] == "0"
            old = live_client(soda, cli, root, env, record, rendered, t_origin, target["pane_id"], origin, author, target, probe, watcher)
            current = relay_client(example, cli, root, env, url, cookie, tab, record, rendered, origin, author, target, probe)
            assert current not in old and pane_run(url, cookie, rendered) == run
            saved = probe("state", {})
            assert {entry["notice_id"]: entry["status"] for entry in saved["notices"]} == {
                key: "resolved" for key in (*old, current)
            }
            assert json.loads((state / "notifications.json").read_bytes())["notices"] == saved["notices"]
            fixture.stop_a(server)
        with ExitStack() as stack:
            _, url, _ = stack.enter_context(fixture.server(state, env, root))
            _, probe = browser(stack, url, login(url, token))
            assert probe("state", {}) == saved
        print("ok the three exact waiting decisions persisted across a real server restart", flush=True)


if __name__ == "__main__":
    paths = [str(Path(value).resolve(strict=True)) for value in sys.argv[1:4]]
    if len(sys.argv) == 5 and sys.argv[4] == "--isolated":
        subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
        main(*paths)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--net", sys.executable,
                        str(Path(__file__).resolve()), *paths, "--isolated"], check=True)
