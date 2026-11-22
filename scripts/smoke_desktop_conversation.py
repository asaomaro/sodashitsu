"""Observe the native GTK conversation with real pane reports and record pages."""
from contextlib import ExitStack, contextmanager
import json
import os
from pathlib import Path
import shlex
import socket
import subprocess
import sys
import tempfile

import desktop_accessibility as gui
from smoke_agent_conversation import login, write_report
from smoke_agent_extra_detection import output, pane_status, with_socket
from smoke_desktop_webview import processes_of, trace_browser
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import x11
from smoke_terminal_cycle import edit, stop
from smoke_terminal_viewer import FrameGate
from smoke_web_preview_registration import pane

WINDOW = "操舵室の会話"
BODY = "会話本文"
LOADING = "会話を取得中"
WAITING = "現在の会話はありません"
DISCONNECTED = "接続が切断されました"
UNAVAILABLE = "指定した実行の会話を取得できませんでした"
UNAUTHORIZED = "認証が必要です"
PARTIAL = "一部のメッセージを表示しています"
PAGES = "agent_conversation"
WATCH = "agent_conversation_source_watch"


class HoldResponse(FrameGate):
    block_following = False

    def __init__(self, tap, method):
        super().__init__(cut=False, suppress_following=False)
        self.tap = tap
        self.method = method
        self.offset = len(tap.commands)
        self.response = None

    def takes(self, packet):
        if "result" not in packet:
            return False
        if not any(call["id"] == packet.get("id") and call["method"] == self.method
                   for call in self.tap.commands[self.offset:]):
            return False
        self.response = packet["result"]
        return True


class HoldTopology(FrameGate):
    def __init__(self):
        super().__init__(cut=False, suppress_following=False)

    def takes(self, packet):
        return packet.get("event") == "state_changed"


@contextmanager
def window(binary, env, url, target, cookie):
    args = ["conversation", "--url", url]
    for key, flag in (("workspace_id", "--workspace"), ("pane_id", "--pane"), ("run_id", "--run")):
        args.extend((flag, target[key]))
    with subprocess.Popen([binary, *args], env=dict(env, SODA_SESSION=cookie.split("=", 1)[1]),
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
        try:
            yield process
        finally:
            if process.poll() is None:
                process.terminate()
                process.wait(timeout=4)


def record_file(home, session):
    return home / ".claude/projects/private-fixture" / f"{session}.jsonl"


def write_lines(path, session, lines, mode):
    with path.open(mode) as stream:
        for role, text in lines:
            row = {"sessionId": session, "message": {"role": role, "content": text}}
            stream.write(json.dumps(row, ensure_ascii=False) + "\n")


def report(home, project, cli, terminal, target, session, lines):
    script = write_report(home, project, cli, "seed", session)
    write_lines(record_file(home, session), session, lines, "w")
    output(terminal, target, "./" + script.name + "\n")


def text(screen, child):
    node = screen.tree(child.pid).get(BODY)
    if node is None:
        return None
    accessible = node.get_text_iface()
    if accessible is not None:
        return screen.atspi.Text.get_text(accessible, 0, -1)
    return None


def observe_text(screen, child, expected):
    try:
        fixture.until(lambda: text(screen, child) == expected)
    except AssertionError as error:
        raise AssertionError((expected, text(screen, child), list(screen.tree(child.pid)))) from error


def format_lines(lines):
    role_name = {"user": "あなた", "assistant": "エージェント"}
    return "\n\n".join(f"{role_name[role]}\n{content}" for role, content in lines)


def click(screen, child, name):
    widget = screen.observe(child.pid, name)[name]
    assert widget.get_n_actions() and widget.do_action(0)


def calls(tap, method):
    return [command for command in tap.commands if command["method"] == method]


def verify_progress(screen, child, tap, target, home, project, cli, terminal, url, operator):
    screen.observe(child.pid, WAITING, BODY, "更新")
    observe_text(screen, child, "")
    assert not processes_of(child.pid), "conversation opened a renderer process"
    original = [("user" if i % 2 == 0 else "assistant", f"会話-{i:03}") for i in range(101)]
    original.append(("assistant", "<b>文字列</b> & 安全な表示"))
    report(home, project, cli, terminal, target, "conversation-a", original)
    screen.observe(child.pid, PARTIAL)
    observe_text(screen, child, format_lines(original[-100:]))
    first, second = calls(tap, PAGES)
    assert "cursor" not in first["params"] and second["params"]["cursor"]["offset"] > 0
    assert all(call["params"][key] == value for call in (first, second) for key, value in target.items())
    assert all(call["params"]["session_id"] == "conversation-a" for call in (first, second))

    topology = HoldTopology()
    assert tap.gate is None
    tap.gate = topology
    try:
        edit(url, operator, {"op": "rename_pane", "pane_id": target["pane_id"], "label": "same conversation"})
        assert topology.held.wait(3)
    finally:
        topology.release.set()
    assert topology.sent.wait(3)
    extra = ("user", "実記録に追加した指示")
    write_lines(record_file(home, "conversation-a"), "conversation-a", [extra], "a")
    click(screen, child, "更新")
    observe_text(screen, child, format_lines((original + [extra])[-100:]))
    assert len(tap.browser_sockets) == 1
    assert calls(tap, PAGES)[-1]["params"]["cursor"]["offset"] > second["params"]["cursor"]["offset"]
    print("ok real GTK paged an isolated conversation, showed roles and literal text, and refreshed through a topology broadcast", flush=True)


def replace_source(screen, child, tap, target, home, project, cli, terminal):
    late = ("assistant", "消去後に届く旧会話")
    write_lines(record_file(home, "conversation-a"), "conversation-a", [late], "a")
    gate = HoldResponse(tap, PAGES)
    assert tap.gate is None
    tap.gate = gate
    click(screen, child, "更新")
    assert gate.held.wait(4)
    assert [row["text"] for row in gate.response["messages"]] == [late[1]]
    fresh = [("user", "新しい現在の会話"), ("assistant", "新しい返答")]
    fresh_gate = HoldResponse(tap, PAGES)
    assert tap.gate is None
    tap.gate = fresh_gate
    try:
        report(home, project, cli, terminal, target, "conversation-b", fresh)
        screen.observe(child.pid, LOADING)
        observe_text(screen, child, "")
        gate.release.set()
        assert gate.sent.wait(3)
        assert fresh_gate.held.wait(4)
        assert fresh_gate.response["session_id"] == "conversation-b"
        screen.observe(child.pid, LOADING)
        observe_text(screen, child, "")
    finally:
        gate.release.set()
        fresh_gate.release.set()
    observe_text(screen, child, format_lines(fresh))
    watches = calls(tap, WATCH)
    assert len(tap.browser_sockets) == 1 and len(watches) >= 3
    assert len({call["params"]["subscription_id"] for call in watches}) == len(watches)
    assert all(call["params"]["run_id"] == target["run_id"] for call in watches)
    print("ok a held page from the previous conversation never reappeared after the current source changed", flush=True)
    return fresh


def disconnect_and_revoke(screen, child, tap, fresh, origin, cookie):
    previous = tap.browser_sockets[0]
    tap.browser_connections[0].shutdown(socket.SHUT_RDWR)
    assert previous.wait(3)
    screen.observe(child.pid, DISCONNECTED)
    observe_text(screen, child, "")
    fixture.until(lambda: len(tap.browser_sockets) == 2)
    observe_text(screen, child, format_lines(fresh))

    status, _, _ = fixture.http(origin, "POST", "/api/v1/logout", cookie=cookie)
    assert status == 200 and tap.browser_sockets[1].wait(3)
    screen.observe(child.pid, UNAUTHORIZED)
    observe_text(screen, child, "")
    screen.close(child)
    print("ok reconnect requalified the exact run, and logout cleared the GTK conversation", flush=True)


def confirm_still_running(terminal, project, target):
    sentinel = project / "still-running"
    sentinel.unlink(missing_ok=True)
    output(terminal, target, f"echo alive > {shlex.quote(str(sentinel))}\n")
    fixture.until(lambda: sentinel.is_file() and sentinel.read_text() == "alive\n")


def replaced_run(screen, desktop, env, url, token, operator, target, fresh, terminal, home, project, cli):
    control = with_socket(url, operator)
    try:
        with trace_browser(url) as tap, window(desktop, env, tap.url, target, login(url, token)) as child:
            observe_text(screen, child, format_lines(fresh))
            stop(url, operator, control, (target["pane_id"], target["run_id"]))
            screen.observe(child.pid, UNAVAILABLE)
            observe_text(screen, child, "")

            status, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{target['pane_id']}/start", cookie=operator)
            replacement = pane_status(url, operator, target["pane_id"])["run_id"]
            assert status == 200 and replacement != target["run_id"]
            target_new = dict(target, run_id=replacement)
            report(home, project, cli, terminal, target_new, "conversation-c", [("user", "別の実行の本文")])
            confirm_still_running(terminal, project, target_new)
            before = len(calls(tap, WATCH))
            click(screen, child, "更新")
            fixture.until(lambda: len(calls(tap, WATCH)) == before + 1)
            screen.observe(child.pid, UNAVAILABLE)
            observe_text(screen, child, "")
            assert all(call["params"]["run_id"] == target["run_id"] for call in [*calls(tap, PAGES), *calls(tap, WATCH)])
            screen.close(child)
    finally:
        control.socket.close()


def main(soda, cli, desktop):
    fixture.binary = str(soda)
    gui.WINDOW = WINDOW
    with tempfile.TemporaryDirectory(prefix="soda-native-conversation-gtk-") as directory, ExitStack() as stack:
        root = Path(directory)
        project, display, home = [root / name for name in ("work", "display", "home")]
        for path in (project, display, home):
            path.mkdir(mode=0o700)
        xdisplay = stack.enter_context(x11(display))
        os.environ.update(xdisplay)
        os.environ.update({"GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"})
        screen = gui.Screen()
        env = {"PATH": "/usr/bin:/bin", "HOME": str(home), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        gui_env = {**env, **xdisplay, "DBUS_SESSION_BUS_ADDRESS": os.environ["DBUS_SESSION_BUS_ADDRESS"],
                   "GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"}
        _, url, token = stack.enter_context(fixture.server(root / "state", env, project))
        terminal, target = pane(stack, url, token, project)
        operator = login(url, token)
        cookie = login(url, token)

        with trace_browser(url, track_sessions=True) as tap:
            tap.idle_timeout = 25
            with window(desktop, gui_env, tap.url, target, cookie) as child:
                verify_progress(screen, child, tap, target, home, project, cli, terminal, url, operator)
                fresh = replace_source(screen, child, tap, target, home, project, cli, terminal)
                disconnect_and_revoke(screen, child, tap, fresh, url, cookie)
        confirm_still_running(terminal, project, target)

        with trace_browser(url) as tap:
            with window(desktop, gui_env, tap.url, target, login(url, token)) as child:
                observe_text(screen, child, format_lines(fresh))
                gate = HoldResponse(tap, PAGES)
                tap.gate = gate
                click(screen, child, "更新")
                try:
                    assert gate.held.wait(4)
                    screen.close(child)
                    assert tap.browser_sockets[0].wait(3)
                finally:
                    gate.release.set()
        confirm_still_running(terminal, project, target)

        replaced_run(screen, desktop, gui_env, url, token, operator, target, fresh, terminal, home, project, cli)
        print("ok close released a held read and kept the same PTY alive; a painted conversation cleared on run replacement", flush=True)


if __name__ == "__main__":
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:4]]
    namespaces = [os.readlink(f"/proc/self/ns/{kind}") for kind in ("mnt", "net", "pid")]
    if len(sys.argv) == 8 and sys.argv[4] == "--isolated":
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[5:], strict=True))
        main(*paths)
    else:
        assert len(sys.argv) == 4
        with tempfile.TemporaryDirectory(prefix="soda-conversation-gtk-session-") as session:
            env = dict(os.environ)
            for variable in ("DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS"):
                env.pop(variable, None)
            for variable in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME",
                             "XDG_RUNTIME_DIR"):
                path = Path(session) / variable
                path.mkdir(mode=0o700)
                env[variable] = str(path)
            env["DBUS_SYSTEM_BUS_ADDRESS"] = f"unix:path={session}/no-system-bus"
            subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net",
                            "--pid", "--fork", "--kill-child", "--mount-proc", "dbus-run-session", "--",
                            sys.executable, str(Path(__file__).resolve()), *(str(path) for path in paths),
                            "--isolated", *namespaces], env=env, check=True)
