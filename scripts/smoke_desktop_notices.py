"""Observe the native GTK window through AT-SPI over isolated X11 and real PTYs."""
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading

from smoke_agent_conversation import login
from smoke_agent_extra_detection import output, pane_status, with_socket
import smoke_machine_ssh as fixture
from smoke_notification_state import begin_report
from smoke_terminal_clipboard import x11
from smoke_terminal_cycle import stop
from smoke_terminal_viewer import ManagementHandler, ManagementTap
from smoke_web_preview_registration import pane

WINDOW = "操舵室の待機通知"
CONNECTING = "接続中"
EMPTY = "入力待ち 0件"
ONE = "入力待ち 1件"
LOST = "接続が切断されました"
LOGIN = "認証が必要です"


class NoticeRelay(ManagementHandler):
    def relay(self, local, upstream, websocket, requests, status_gate):
        assert websocket
        closed = threading.Event()
        self.server.connections.append((local, upstream, closed))
        try:
            if len(self.server.connections) == 1:
                assert self.server.allow_first.wait(5), "test did not release the first welcome"
            super().relay(local, upstream, websocket, requests, status_gate)
        finally:
            closed.set()


@contextmanager
def relay(origin):
    # The tap forwards frames unchanged and records only public JSON commands.
    with ManagementTap(origin) as tap:
        tap.RequestHandlerClass = NoticeRelay
        tap.connections = []
        tap.allow_first = threading.Event()
        listener = threading.Thread(target=tap.serve_forever, daemon=True)
        listener.start()
        try:
            yield tap
        finally:
            tap.allow_first.set()
            tap.shutdown()
            listener.join(timeout=5)


def cut(trace):
    local, upstream, closed = trace
    for stream in (local, upstream):
        try:
            stream.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
    assert closed.wait(3), "relay kept the cut connection"


class Screen:
    def __init__(self):
        import gi
        gi.require_version("Atspi", "2.0")
        from gi.repository import Atspi
        self.atspi = Atspi
        assert Atspi.init() == 0

    def tree(self, pid):
        def children(node):
            yield node
            for index in range(node.get_child_count()):
                yield from children(node.get_child_at_index(index))

        # GTK can dispose a row while AT-SPI traverses it.
        try:
            desktop = self.atspi.get_desktop(0)
            window = next(
                node for node in children(desktop)
                if node.get_name() == WINDOW and node.get_process_id() == pid
            )
            return {item.get_name(): item for item in children(window)}
        except (StopIteration, RuntimeError, AttributeError):
            return {}

    def observe(self, pid, *names, absent=()):
        frame = {}

        def check():
            nonlocal frame
            frame = self.tree(pid)
            return all(name in frame for name in names) and all(name not in frame for name in absent)

        try:
            fixture.until(check)
        except AssertionError as error:
            raise AssertionError(f"expected {names!r} and absence of {absent!r}; observed {list(frame)!r}") from error
        return frame

    def close(self, child):
        button = self.observe(child.pid, WINDOW, "閉じる")["閉じる"]
        assert button.get_n_actions() > 0 and button.do_action(0)
        stdout, stderr = child.communicate(timeout=5)
        assert child.returncode == 0 and not stdout and not stderr, (child.returncode, stdout, stderr)
        fixture.until(lambda: WINDOW not in self.tree(child.pid))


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

        with assistant(desktop, gui_env, watch_server.url, selected["workspace_id"], observer_cookie) as child:
            frame = screen.observe(child.pid, WINDOW, CONNECTING, absent=(EMPTY, ONE))
            assert all(observer_cookie.split("=", 1)[1] not in name for name in frame if name)
            watch_server.allow_first.set()
            screen.observe(child.pid, WINDOW, EMPTY)
            assert len(watch_server.connections) == 1
            report(cli, other, other_terminal, unselected, True)
            report(cli, project, terminal, selected, True)
            screen.observe(child.pid, ONE, row(selected), absent=(row(unselected),))

            output(terminal, selected, ":\n")
            screen.observe(child.pid, EMPTY, absent=(row(selected), row(unselected)))
            report(cli, project, terminal, selected, False)
            screen.observe(child.pid, ONE, row(selected), absent=(row(unselected),))

            previous = watch_server.connections[-1]
            cut(previous)
            screen.observe(child.pid, LOST, absent=(row(selected), row(unselected)))
            screen.observe(child.pid, ONE, row(selected), absent=(row(unselected),))
            assert len(watch_server.connections) == 2
            subscriptions = watch_server.commands
            assert len(subscriptions) == 2 and {request["method"] for request in subscriptions} == {
                "notification_live_subscribe"
            }
            scope = [request["params"] for request in subscriptions]
            assert all(item["workspace_id"] == selected["workspace_id"] for item in scope)
            assert scope[0]["watch_id"] != scope[1]["watch_id"]

            old = dict(selected)
            # This WS carries its own authenticated ownership for the real stop.
            control = with_socket(url, supervisor_cookie)
            stack.callback(control.socket.close)
            stop(url, supervisor_cookie, control, (old["pane_id"], old["run_id"]))
            screen.observe(child.pid, EMPTY, absent=(row(old), row(unselected)))
            started, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{old['pane_id']}/start",
                                         cookie=supervisor_cookie)
            assert started == 200
            selected["run_id"] = pane_status(url, supervisor_cookie, old["pane_id"])["run_id"]
            assert selected["run_id"] != old["run_id"]
            report(cli, project, terminal, selected, True)
            frame = screen.observe(child.pid, ONE, row(selected), absent=(row(old), row(unselected)))
            assert all(observer_cookie.split("=", 1)[1] not in name for name in frame if name)

            active = watch_server.connections[-1]
            screen.close(child)
            assert active[2].wait(3), "closed GTK window retained its management connection"
            assert pane_status(url, supervisor_cookie, selected["pane_id"])["run_id"] == selected["run_id"]
            assert pane_status(url, supervisor_cookie, unselected["pane_id"])["run_id"] == unselected["run_id"]
        print("ok native GTK shows real PTY waiting, clearing, run replacement and workspace isolation")

        with assistant(desktop, gui_env, watch_server.url, selected["workspace_id"], observer_cookie) as child:
            screen.observe(child.pid, ONE, row(selected), absent=(row(unselected),))
            status, _, _ = fixture.http(url, "POST", "/api/v1/logout", cookie=observer_cookie)
            assert status == 200
            screen.observe(child.pid, LOGIN, absent=(row(selected), row(unselected)))
            screen.close(child)
        assert pane_status(url, supervisor_cookie, selected["pane_id"])["run_id"] == selected["run_id"]
        print("ok native GTK drops obsolete rows on real disconnect and revocation, restores the live subscription, and closes only its socket")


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
