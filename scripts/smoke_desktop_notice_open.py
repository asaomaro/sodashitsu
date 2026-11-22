"""Open an exact real run from GTK waiting notices and observe the WebKit child."""
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from types import SimpleNamespace

import desktop_accessibility as gui
from smoke_agent_conversation import login
from smoke_agent_extra_detection import output, pane_status, with_socket
from smoke_desktop_agent_webview import AGENT_WINDOW, arguments, enter_target
from smoke_desktop_notices import EMPTY, LOGIN, ONE, WINDOW, assistant, report, row
from smoke_desktop_webview import ENTRY, TERMINAL, TOKEN, no_living_process, physical_type, processes_of, trace_browser
import smoke_machine_ssh as fixture
from smoke_notification_state import browser
from smoke_terminal_clipboard import x11
from smoke_terminal_cycle import stop
from smoke_terminal_input import payload, requests
from smoke_terminal_viewer import FrameGate
from smoke_web_preview_registration import pane

CHECKING = "通知の状態を確認中…"
STALE = "この通知の待機は終了しました。"
UNAVAILABLE = "通知の状態を確認できませんでした。"
MISSING = "端末ウィンドウを起動できませんでした。"
FAILED = "端末ウィンドウが異常終了しました。"


class HoldCurrent(FrameGate):
    block_following = False

    def __init__(self, tap):
        super().__init__(cut=False, suppress_following=False)
        self.tap = tap
        self.offset = len(tap.commands)
        self.notice_id = None

    def calls(self):
        return [request for request in self.tap.commands[self.offset:]
                if request.get("method") == "notification_confirm_open"]

    def takes(self, packet):
        if "result" not in packet or not any(request["id"] == packet.get("id") for request in self.calls()):
            return False
        self.notice_id = packet["result"]["notice"]["notice_id"]
        return True


def click(screen, child, target):
    gui.WINDOW = WINDOW
    action = f"端末を開く {target['pane_id'][:8]} {target['run_id'][:8]}"
    button = screen.observe(child.pid, action)[action]
    assert button.get_n_actions() > 0 and button.do_action(0)


def holds(screen, child, target, tap):
    gate = HoldCurrent(tap)
    assert tap.gate is None
    tap.gate = gate
    click(screen, child, target)
    assert gate.held.wait(4)
    screen.observe(child.pid, CHECKING)
    assert [call["params"] for call in gate.calls()] == [dict(target, notice_id=gate.notice_id)]
    return gate


def navs(tap):
    return tap.http_requests.count(b"GET / HTTP/1.1")


@contextmanager
def notice_browser(url, track_sessions=False):
    with trace_browser(url, capture_requests=True, track_sessions=track_sessions) as tap:
        # The notice socket's ordinary heartbeat is every 20 seconds.
        tap.idle_timeout = 25
        yield tap


def no_window(child, tap, before):
    expires = time.monotonic() + 0.3
    while time.monotonic() < expires:
        assert not processes_of(child.pid), "notice process started a WebView"
        assert navs(tap) == before, "WebView fetched the app without a valid click"
        time.sleep(0.02)


def use_webview(screen, notice, tap, desktop, token, target, project, other, name):
    offset = len(tap.commands)
    candidates = []

    def find_child():
        candidates.clear()
        for pid in processes_of(notice.pid):
            try:
                if os.path.samefile(f"/proc/{pid}/exe", desktop):
                    candidates.append(int(pid))
            except (FileNotFoundError, ProcessLookupError):
                continue
        assert len(candidates) <= 1, candidates
        return bool(candidates)

    fixture.until(find_child)
    agent = SimpleNamespace(pid=candidates[0])
    gui.WINDOW = AGENT_WINDOW
    screen.observe(agent.pid, AGENT_WINDOW, TOKEN, absent=(ENTRY, TERMINAL))
    directory = Path(f"/proc/{agent.pid}")
    args = directory.joinpath("cmdline").read_bytes().rstrip(b"\0").split(b"\0")
    exact = target["workspace_id"], target["pane_id"], target["run_id"]
    expected = [str(desktop), "--url", tap.url, *arguments(exact)]
    assert [os.fsdecode(arg) for arg in args] == expected, (args, expected)
    assert all(not item.startswith(b"SODA_SESSION=")
               for item in directory.joinpath("environ").read_bytes().split(b"\0"))
    assert not any(command.get("method") == "pane_subscribe" for command in tap.commands[offset:])
    surface = enter_target(screen, agent, token, "NOTICE_PANE_READY")
    subscriptions = [command["params"] for command in tap.commands[offset:]
                     if command.get("method") == "pane_subscribe"]
    assert subscriptions == [{"pane_id": exact[1], "run_id": exact[2]}]
    type_into_pane(surface, tap, target, project, other, name)
    return agent


def type_into_pane(surface, tap, target, project, other, name):
    start = len(tap.commands)
    command = f"touch {name}\n"
    physical_type(command, surface[TERMINAL], click=True)
    created = project / name
    fixture.until(created.exists)
    assert not (other / name).exists()
    traffic = requests(tap, start)
    assert b"".join(payload(item) for item in traffic) == command.replace("\n", "\r").encode()
    assert all((item["params"]["pane_id"], item["params"]["run_id"]) ==
               (target["pane_id"], target["run_id"]) for item in traffic)


def close_webview(screen, agent, socket_closed):
    gui.WINDOW = AGENT_WINDOW
    helpers = processes_of(agent.pid)
    assert any(name.startswith("WebKitWebProc") for name, _ in helpers.values())
    assert screen.observe(agent.pid, "閉じる")["閉じる"].do_action(0)
    assert socket_closed.wait(4)
    fixture.until(lambda: not Path(f"/proc/{agent.pid}").exists() and no_living_process(helpers))
    gui.WINDOW = WINDOW


def successful_rows(screen, desktop, companion, env, url, token, project, other, target, notice_cookie, mutate,
                    cli, terminal):
    with notice_browser(url) as tap, assistant(
            desktop, env, tap.url, target["workspace_id"], notice_cookie) as child:
        screen.observe(child.pid, ONE, row(target))
        no_window(child, tap, 0)
        original = mutate("state", {})
        gate = holds(screen, child, target, tap)
        try:
            click(screen, child, target)
            no_window(child, tap, 0)
            assert len(gate.calls()) == 1
        finally:
            gate.release.set()
        agent = use_webview(screen, child, tap, companion, token, target, project, other, "waiting")
        assert len(tap.browser_sockets) == 2 and navs(tap) == 1
        assert mutate("state", {}) == original
        close_webview(screen, agent, tap.browser_sockets[1])
        assert not tap.browser_sockets[0].is_set()
        screen.observe(child.pid, EMPTY, absent=(row(target),))
        report(cli, project, terminal, target, False)
        screen.observe(child.pid, ONE, row(target))

        live = mutate("current", target)["notice"]
        mutate("update", dict(target, notice_id=live["notice_id"], status="deferred"))
        screen.observe(child.pid, EMPTY, "先送り 1件", row(target))
        deferred = mutate("state", {})
        click(screen, child, target)
        agent = use_webview(screen, child, tap, companion, token, target, project, other, "deferred")
        gui.WINDOW = WINDOW
        screen.close(child)
        assert tap.browser_sockets[0].wait(3) and not tap.browser_sockets[2].is_set()
        assert mutate("state", {}) == deferred
        gui.WINDOW = AGENT_WINDOW
        surface = screen.observe(agent.pid, ENTRY, TERMINAL)
        type_into_pane(surface, tap, target, project, other, "survives")
        close_webview(screen, agent, tap.browser_sockets[2])
        assert navs(tap) == 2
    print("ok GTK opened waiting and deferred rows on demand with exact IDs and an independent login; either window closed without the other", flush=True)


def stale_clicks(screen, desktop, env, url, cli, project, token, terminal, target, operator, mutate, control):
    with notice_browser(url, track_sessions=True) as tap, assistant(
            desktop, env, tap.url, target["workspace_id"], login(url, token)) as child:
        scenarios = ("resolved", "cleared", "new_run", "new_connection", "closed")
        for change in scenarios:
            screen.observe(child.pid, ONE, row(target))
            gate = holds(screen, child, target, tap)
            try:
                if change == "resolved":
                    live = mutate("current", target)["notice"]
                    mutate("update", dict(target, notice_id=live["notice_id"], status="resolved"))
                    screen.observe(child.pid, EMPTY, absent=(row(target),))
                elif change == "cleared":
                    output(terminal, target, ":\n")
                    screen.observe(child.pid, EMPTY, absent=(row(target),))
                elif change == "new_run":
                    old = target["pane_id"], target["run_id"]
                    stop(url, operator, control, old)
                    status, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{old[0]}/start", cookie=operator)
                    assert status == 200
                    target["run_id"] = pane_status(url, operator, old[0])["run_id"]
                    assert target["run_id"] != old[1]
                    screen.observe(child.pid, EMPTY, absent=(row(dict(target, run_id=old[1])),))
                elif change == "new_connection":
                    tap.browser_connections[-1].shutdown(socket.SHUT_RDWR)
                    assert tap.browser_sockets[-1].wait(3)
                else:
                    screen.close(child)
                    assert tap.browser_sockets[-1].wait(3)
            finally:
                gate.release.set()
            if change in ("resolved", "cleared", "new_run"):
                assert gate.sent.wait(2)
                screen.observe(child.pid, STALE)
                no_window(child, tap, 0)
                if change == "resolved":
                    output(terminal, target, ":\n")
                report(cli, project, terminal, target, change == "new_run")
            elif change == "new_connection":
                screen.observe(child.pid, ONE, row(target), UNAVAILABLE)
                no_window(child, tap, 0)
            else:
                assert navs(tap) == 0
    print("ok late confirmation started no WebView after resolution, PTY input, a new run, a replaced socket or GTK closure", flush=True)


def authorization_and_missing(screen, desktop, env, url, token, target, root):
    cookie = login(url, token)
    with notice_browser(url) as tap, assistant(
            desktop, env, tap.url, target["workspace_id"], cookie) as child:
        gate = holds(screen, child, target, tap)
        try:
            status, _, _ = fixture.http(url, "POST", "/api/v1/logout", cookie=cookie)
            assert status == 200 and tap.browser_sockets[0].wait(3)
            screen.observe(child.pid, LOGIN, absent=(row(target),))
        finally:
            gate.release.set()
        no_window(child, tap, 0)
        screen.close(child)

    standalone = root / "standalone"
    standalone.mkdir()
    binary = Path(shutil.copy2(desktop, standalone))
    with notice_browser(url) as tap, assistant(
            binary, env, tap.url, target["workspace_id"], login(url, token)) as child:
        click(screen, child, target)
        screen.observe(child.pid, MISSING)
        no_window(child, tap, 0)
        screen.close(child)

    failed = standalone / "soda-desktop-webview"
    receipt = standalone / "executed"
    failed.write_text(f"#!/bin/sh\n: > {shlex.quote(str(receipt))}\nexit 7\n")
    failed.chmod(0o700)
    with notice_browser(url) as tap, assistant(
            binary, env, tap.url, target["workspace_id"], login(url, token)) as child:
        click(screen, child, target)
        screen.observe(child.pid, FAILED, absent=(MISSING,))
        assert receipt.is_file()
        no_window(child, tap, 0)
        screen.close(child)
    print("ok a revoked session started no WebView, and GTK reported a missing or unsuccessfully exited companion", flush=True)


def main(soda, cli, desktop, companion):
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix="soda-native-notice-open-") as directory, ExitStack() as stack:
        root = Path(directory)
        project, other, display = [root / name for name in ("selected", "other", "display")]
        for path in (project, other, display):
            path.mkdir(mode=0o700)
        display_env = stack.enter_context(x11(display))
        os.environ.update(display_env)
        os.environ.update({"GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"})
        screen = gui.Screen()
        env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        gui_env = {**env, **display_env, "DBUS_SESSION_BUS_ADDRESS": os.environ["DBUS_SESSION_BUS_ADDRESS"],
                   "GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"}
        _, url, token = stack.enter_context(fixture.server(root / "state", env, project))
        terminal, target = pane(stack, url, token, project)
        _, other_target = pane(stack, url, token, other)
        operator = login(url, token)
        _, mutate = browser(stack, url, operator)
        control = with_socket(url, operator)
        stack.callback(control.socket.close)

        # The terminal renders a real standalone line, independent of the echoed shell command.
        output(terminal, target, "printf '%s\\n' NOTICE_PANE_READY\n")
        report(cli, project, terminal, target, True)
        successful_rows(screen, desktop, companion, gui_env, url, token, project, other, target,
                        login(url, token), mutate, cli, terminal)
        assert pane_status(url, operator, target["pane_id"])["run_id"] == target["run_id"]
        assert pane_status(url, operator, other_target["pane_id"])["run_id"] == other_target["run_id"]
        output(terminal, target, ":\n")
        report(cli, project, terminal, target, False)
        stale_clicks(screen, desktop, gui_env, url, cli, project, token, terminal, target, operator, mutate, control)
        authorization_and_missing(screen, desktop, gui_env, url, token, target, root)
        sentinel = project / "still-running"
        output(terminal, target, f"echo alive > {shlex.quote(str(sentinel))}\n")
        fixture.until(lambda: sentinel.is_file() and sentinel.read_text() == "alive\n")


if __name__ == "__main__":
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:5]]
    namespaces = [os.readlink(f"/proc/self/ns/{kind}") for kind in ("mnt", "net", "pid")]
    if len(sys.argv) == 9 and sys.argv[5] == "--isolated":
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[6:], strict=True))
        main(*paths)
    else:
        assert len(sys.argv) == 5
        with tempfile.TemporaryDirectory(prefix="soda-notice-desktop-session-") as session:
            bus_env = dict(os.environ)
            for variable in ("DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS"):
                bus_env.pop(variable, None)
            for variable in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME",
                             "XDG_RUNTIME_DIR"):
                path = Path(session) / variable
                path.mkdir(mode=0o700)
                bus_env[variable] = str(path)
            bus_env["DBUS_SYSTEM_BUS_ADDRESS"] = f"unix:path={session}/no-system-bus"
            subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net",
                            "--pid", "--fork", "--kill-child", "--mount-proc", "dbus-run-session", "--",
                            sys.executable, str(Path(__file__).resolve()), *(str(path) for path in paths),
                            "--isolated", *namespaces], env=bus_env, check=True)
