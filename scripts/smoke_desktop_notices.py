"""Observe the native GTK window through AT-SPI over isolated X11 and real PTYs."""
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading
import time
from uuid import UUID

from desktop_accessibility import Screen, WINDOW
from native_ws import buffered_frames, buffered_text_frames
from smoke_agent_conversation import login
from smoke_agent_extra_detection import output, pane_status, with_socket
import smoke_machine_ssh as fixture
from smoke_notification_state import begin_report, browser as notification_client
from smoke_terminal_clipboard import x11
from smoke_terminal_cycle import stop
from smoke_terminal_viewer import FrameGate, ManagementHandler, ManagementTap
from smoke_web_preview_registration import pane

CONNECTING = "接続中"
EMPTY = "入力待ち 0件"
ONE = "入力待ち 1件"
LOST = "接続が切断されました"
LOGIN = "認証が必要です"
UNKNOWN = "判断の保存結果を確認しています。"
BLOCKED = "判断の保存結果が不明です。追加の判断には通知ウィンドウを開き直してください。"


class HoldSharedReply(FrameGate):
    block_following = False

    def __init__(self):
        super().__init__(cut=False, suppress_following=False)

    def takes(self, packet):
        return packet.get("id") == 2 and "result" in packet


class HoldDecisionReply(FrameGate):
    block_following = False

    def __init__(self, commands):
        super().__init__(cut=False, suppress_following=False)
        self.commands = commands
        self.offset = len(commands)

    def updates(self):
        return [call for call in self.commands[self.offset:] if call.get("method") == "notification_update"]

    def takes(self, packet):
        return "result" in packet and any(call["id"] == packet.get("id") for call in self.updates())


class ClientFrames:
    def __init__(self, stream, pongs):
        self.stream = stream
        self.received = bytearray()
        self.pongs = pongs

    def fileno(self):
        return self.stream.fileno()

    def recv(self, size):
        chunk = self.stream.recv(size)
        self.received.extend(chunk)
        for opcode, data in buffered_frames(self.received):
            if opcode == 10:
                self.pongs.add(data)
        return chunk

    def sendall(self, data):
        self.stream.sendall(data)


class NoticeRelay(ManagementHandler):
    def relay(self, local, upstream, websocket, requests, status_gate):
        assert websocket
        closed = threading.Event()
        self.server.connections.append((local, upstream, closed))
        try:
            if len(self.server.connections) == 1:
                assert self.server.allow_first.wait(5), "test did not release the first welcome"
            client = ClientFrames(local, self.server.pongs)
            super().relay(client, upstream, websocket, requests, status_gate)
        finally:
            closed.set()

    def forward(self, local, frames):
        pending = bytes(frames)
        result = super().forward(local, frames)
        if result:
            # The live response can share a TCP packet with the held reply.
            assert super().forward(local, frames) is None
        forwarded = bytearray(pending[:len(pending) - len(frames)])
        for packet in buffered_text_frames(forwarded):
            if packet.get("id") == 1 and "result" in packet:
                watch = UUID(packet["result"]["watch_id"]).bytes
                self.server.live_replies.append(watch)
                # Matching Pong fences consumption of the preceding live reply.
                local.sendall(bytes([0x89, len(watch)]) + watch)
        return result


@contextmanager
def relay(origin):
    # The tap forwards frames unchanged and records only public JSON commands.
    with ManagementTap(origin) as tap:
        tap.RequestHandlerClass = NoticeRelay
        tap.connections = []
        tap.live_replies = []
        tap.pongs = set()
        tap.allow_first = threading.Event()
        listener = threading.Thread(target=tap.serve_forever, daemon=True)
        listener.start()
        try:
            yield tap
        finally:
            tap.allow_first.set()
            tap.shutdown()
            listener.join(timeout=5)


def observe_partial(screen, child, tap, number, *old_rows):
    fixture.until(lambda: len(tap.live_replies) == number and tap.live_replies[-1] in tap.pongs)
    end = time.monotonic() + 0.25
    while time.monotonic() < end:
        names = screen.tree(child.pid)
        assert CONNECTING in names, f"GTK published before shared reply: {list(names)!r}"
        assert not any(name.startswith(("入力待ち ", "先送り ")) for name in names if name), list(names)
        assert all(row not in names for row in old_rows), list(names)
        time.sleep(0.015)


def cut(trace):
    local, upstream, closed = trace
    for stream in (local, upstream):
        try:
            stream.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
    assert closed.wait(3), "relay kept the cut connection"



def row(target):
    return f"ペイン {target['pane_id'][:8]}  実行 {target['run_id'][:8]}"


@contextmanager
def assistant(binary, env, url, workspace, cookie):
    value = cookie.split("=", 1)[1]
    subprocess_env = {**env, "SODA_SESSION": value}
    with subprocess.Popen(
        [binary, "notices", "--url", url, "--workspace", workspace],
        env=subprocess_env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    ) as child:
        try:
            yield child
        finally:
            if child.poll() is None:
                child.terminate()
                child.wait(timeout=4)


def report(cli, project, terminal, target, initial):
    _, done = begin_report(cli, project, terminal, target, initial, False)
    fixture.until(done.exists)


def decision_button(label, target):
    return f"{label} {target['pane_id'][:8]} {target['run_id'][:8]}"


def interrupted_decision(screen, desktop, gui_env, watch_server, cookie, cli, project, terminal, target, mutate):
    resolve = decision_button("対応済み", target)
    defer = decision_button("先送り", target)
    sensitive = screen.atspi.StateType.SENSITIVE
    old = mutate("current", target)["notice"]["notice_id"]
    with assistant(desktop, gui_env, watch_server.url, target["workspace_id"], cookie) as child:
        button = screen.observe(child.pid, ONE, row(target), defer)[defer]
        gate = HoldDecisionReply(watch_server.commands)
        assert watch_server.gate is None
        watch_server.gate = gate
        try:
            assert button.do_action(0)
            assert gate.held.wait(4), "desktop did not send its choice"
            delayed = screen.observe(child.pid, UNKNOWN, "先送り 1件", resolve)
            assert not delayed[resolve].get_state_set().contains(sensitive)
            assert [call["params"] for call in gate.updates()] == [dict(target, status="deferred", notice_id=old)]
            cut(watch_server.connections[-1])
            replacement = screen.observe(child.pid, BLOCKED, "先送り 1件", resolve)
            assert not replacement[resolve].get_state_set().contains(sensitive)
            assert replacement[decision_button("端末を開く", target)].get_state_set().contains(sensitive)
            assert len(gate.updates()) == 1

            mutate("update", dict(target, status="resolved", notice_id=old))
            screen.observe(child.pid, BLOCKED, EMPTY, "先送り 0件", absent=(row(target),))
            output(terminal, target, ":\n")
            fixture.until(lambda: mutate("current", target)["notice"] is None)
            report(cli, project, terminal, target, False)
            fresh = mutate("current", target)["notice"]["notice_id"]
            assert fresh != old
            blocked = screen.observe(child.pid, BLOCKED, ONE, defer, resolve)
            assert all(not blocked[name].get_state_set().contains(sensitive) for name in (defer, resolve))
            assert len(gate.updates()) == 1
            screen.close(child)
        finally:
            gate.release.set()

    with assistant(desktop, gui_env, watch_server.url, target["workspace_id"], cookie) as child:
        action = screen.observe(child.pid, ONE, resolve, absent=(BLOCKED,))[resolve]
        assert action.get_state_set().contains(sensitive) and action.do_action(0)
        screen.observe(child.pid, EMPTY, "先送り 0件", absent=(row(target),))
        assert [call["params"] for call in gate.updates()] == [
            dict(target, status="deferred", notice_id=old), dict(target, status="resolved", notice_id=fresh),
        ]
        records = {record["notice_id"]: record["status"] for record in mutate("state", {})["notices"]}
        assert records[old] == records[fresh] == "resolved"
        screen.close(child)
    print("ok real GTK kept one write during a delayed reply, locked decisions on socket loss, and restored them only on a new window", flush=True)


def main(soda, cli, desktop):
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix="soda-native-desktop-notices-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        project, other, display = [root / name for name in ("selected", "other", "display")]
        for path in (project, other, display):
            path.mkdir(mode=0o700)
        gui = stack.enter_context(x11(display))
        os.environ.update(gui)
        os.environ.update({"GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"})
        screen = Screen()
        env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        gui_env = {**env, **gui, "DBUS_SESSION_BUS_ADDRESS": os.environ["DBUS_SESSION_BUS_ADDRESS"],
                   "GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"}
        _, url, token = stack.enter_context(fixture.server(root / "state", env, project))
        terminal, selected = pane(stack, url, token, project)
        other_terminal, unselected = pane(stack, url, token, other)
        observer_cookie = login(url, token)
        supervisor_cookie = login(url, token)
        watch_server = stack.enter_context(relay(url))
        first_shared = HoldSharedReply()
        watch_server.gate = first_shared

        with assistant(desktop, gui_env, watch_server.url, selected["workspace_id"], observer_cookie) as child:
            frame = screen.observe(child.pid, WINDOW, CONNECTING, absent=(EMPTY, ONE))
            assert all(observer_cookie.split("=", 1)[1] not in name for name in frame if name)
            watch_server.allow_first.set()
            assert first_shared.held.wait(4), "missing first shared subscription result"
            observe_partial(screen, child, watch_server, 1)
            first_shared.release.set()
            screen.observe(child.pid, WINDOW, EMPTY)
            assert len(watch_server.connections) == 1
            report(cli, other, other_terminal, unselected, True)
            _, mutate = notification_client(stack, url, supervisor_cookie)
            peer_notice = mutate("current", unselected)["notice"]
            decision = mutate("update", dict(unselected, notice_id=peer_notice["notice_id"], status="resolved"))
            assert decision["record"]["status"] == "resolved"
            report(cli, project, terminal, selected, True)
            screen.observe(child.pid, ONE, row(selected), absent=(row(unselected),))

            output(terminal, selected, ":\n")
            screen.observe(child.pid, EMPTY, absent=(row(selected), row(unselected)))
            report(cli, project, terminal, selected, False)
            screen.observe(child.pid, ONE, row(selected), absent=(row(unselected),))

            previous = watch_server.connections[-1]
            reconnect_shared = HoldSharedReply()
            watch_server.gate = reconnect_shared
            cut(previous)
            screen.observe(child.pid, LOST, absent=(row(selected), row(unselected), "先送り 0件"))
            assert reconnect_shared.held.wait(4), "missing replacement shared subscription result"
            observe_partial(screen, child, watch_server, 2, row(selected), row(unselected))
            reconnect_shared.release.set()
            screen.observe(child.pid, ONE, row(selected), absent=(row(unselected),))
            assert len(watch_server.connections) == 2
            subscriptions = watch_server.commands
            assert [request["method"] for request in subscriptions] == [
                "notification_live_subscribe", "notification_subscribe",
                "notification_live_subscribe", "notification_subscribe",
            ]
            scope = [request["params"] for request in subscriptions[::2]]
            assert all(item["workspace_id"] == selected["workspace_id"] for item in scope)
            assert all(request["params"] == {} for request in subscriptions[1::2])
            assert scope[0]["watch_id"] != scope[1]["watch_id"]

            old = dict(selected)
            old_notice = mutate("current", old)["notice"]
            old_decision = mutate("update", dict(old, notice_id=old_notice["notice_id"], status="deferred"))
            screen.observe(child.pid, EMPTY, "先送り 1件", row(old), absent=(row(unselected),))
            # This WS carries its own authenticated ownership for the real stop.
            control = with_socket(url, supervisor_cookie)
            stack.callback(control.socket.close)
            stop(url, supervisor_cookie, control, (old["pane_id"], old["run_id"]))
            screen.observe(child.pid, EMPTY, "先送り 0件", absent=(row(old), row(unselected)))
            assert old_decision["record"] in mutate("state", {})["notices"]
            started, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{old['pane_id']}/start",
                                         cookie=supervisor_cookie)
            assert started == 200
            selected["run_id"] = pane_status(url, supervisor_cookie, old["pane_id"])["run_id"]
            assert selected["run_id"] != old["run_id"]
            report(cli, project, terminal, selected, True)
            frame = screen.observe(child.pid, ONE, "先送り 0件", row(selected),
                                   absent=(row(old), row(unselected)))
            assert old_decision["record"] in mutate("state", {})["notices"]
            assert all(observer_cookie.split("=", 1)[1] not in name for name in frame if name)

            active = watch_server.connections[-1]
            screen.close(child)
            assert active[2].wait(3), "closed GTK window retained its management connection"
            assert pane_status(url, supervisor_cookie, selected["pane_id"])["run_id"] == selected["run_id"]
            assert pane_status(url, supervisor_cookie, unselected["pane_id"])["run_id"] == unselected["run_id"]
        print("ok native GTK shows real PTY waiting, clears rows, isolates workspaces, and ignores decisions from the replaced run")

        with assistant(desktop, gui_env, watch_server.url, selected["workspace_id"], observer_cookie) as child:
            screen.observe(child.pid, ONE, row(selected), absent=(row(unselected),))
            status, _, _ = fixture.http(url, "POST", "/api/v1/logout", cookie=observer_cookie)
            assert status == 200
            screen.observe(child.pid, LOGIN, absent=(row(selected), row(unselected)))
            screen.close(child)
        assert pane_status(url, supervisor_cookie, selected["pane_id"])["run_id"] == selected["run_id"]
        print("ok native GTK waits for both feeds on initial and replacement sockets, clears on revocation, and closes only its socket")
        interrupted_decision(screen, desktop, gui_env, watch_server, login(url, token), cli, project, terminal, selected, mutate)


if __name__ == "__main__":
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:4]]
    namespaces = [os.readlink(f"/proc/self/ns/{kind}") for kind in ("mnt", "net")]
    if len(sys.argv) == 7 and sys.argv[4] == "--isolated":
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[5:], strict=True))
        main(*paths)
    else:
        assert len(sys.argv) == 4
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private",
                        "--net", "dbus-run-session", "--", sys.executable, str(Path(__file__).resolve()),
                        *(str(path) for path in paths), "--isolated", *namespaces], check=True)
