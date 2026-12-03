"""Exercise the native WebKitGTK window through real X11 input and private HTTP."""
from contextlib import ExitStack, contextmanager
import ctypes as c
from html import escape
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import os
from pathlib import Path
import subprocess
import shlex
import sys
import tempfile
import threading
import time
from urllib.request import urlopen

import desktop_accessibility as gui
from smoke_agent_conversation import login
from smoke_agent_extra_detection import output, pane_status, terminal_view, with_socket
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import x11
from smoke_terminal_viewer import ManagementHandler, ManagementTap
from smoke_web_preview_registration import pane

WINDOW = "操舵室 WebView"
TOKEN = "ログイントークン"
TERMINAL = "端末の出力と入力"
ENTRY = "端末への入力"


def physical_type(text, node, click=False):
    x11 = c.CDLL("libX11.so.6")
    xtst = c.CDLL("libXtst.so.6")
    x11.XOpenDisplay.argtypes = [c.c_char_p]
    x11.XOpenDisplay.restype = c.c_void_p
    x11.XCloseDisplay.argtypes = [c.c_void_p]
    x11.XSetInputFocus.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_ulong]
    x11.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
    x11.XKeysymToKeycode.restype = c.c_ubyte
    x11.XSync.argtypes = [c.c_void_p, c.c_int]
    xtst.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
    xtst.XTestFakeMotionEvent.argtypes = [c.c_void_p, c.c_int, c.c_int, c.c_int, c.c_ulong]
    xtst.XTestFakeButtonEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
    display = x11.XOpenDisplay(None)
    assert display
    try:
        listing = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
        found = next(line.strip().split()[0] for line in listing.splitlines() if f'"{gui.WINDOW}"' in line)
        assert x11.XSetInputFocus(display, int(found, 16), 1, 0)
        x11.XSync(display, 0)
        if click:
            from gi.repository import Atspi
            rect = node.get_component_iface().get_extents(Atspi.CoordType.SCREEN)
            assert rect.width > 10 and rect.height > 10
            xtst.XTestFakeMotionEvent(display, -1, rect.x + rect.width // 2, rect.y + rect.height // 2, 0)
            xtst.XTestFakeButtonEvent(display, 1, 1, 0)
            xtst.XTestFakeButtonEvent(display, 1, 0, 0)
            x11.XSync(display, 0)
            time.sleep(0.30)
        elif node is not None:
            assert node.get_component_iface().grab_focus()
        shift = x11.XKeysymToKeycode(display, 0xffe1)
        for char in text:
            shifted = char.isupper() or char == "_"
            code = x11.XKeysymToKeycode(display, 0xff0d if char == "\n" else ord("-" if char == "_" else char.lower()))
            assert code, "unmapped test key"
            if shifted:
                xtst.XTestFakeKeyEvent(display, shift, 1, 0)
            xtst.XTestFakeKeyEvent(display, code, 1, 0)
            xtst.XTestFakeKeyEvent(display, code, 0, 0)
            if shifted:
                xtst.XTestFakeKeyEvent(display, shift, 0, 0)
            x11.XSync(display, 0)
            time.sleep(0.02)
        x11.XSync(display, 0)
    finally:
        x11.XCloseDisplay(display)


@contextmanager
def window(binary, url, args=()):
    with subprocess.Popen([binary, "--url", url, *args], stdin=subprocess.DEVNULL) as child:
        try:
            yield child
        finally:
            if child.poll() is None:
                child.terminate()
                child.wait(timeout=5)


class WebViewTrace(ManagementHandler):
    http_keep_alive = False

    def local_response(self, start):
        return self.server.local_http(start) if self.server.local_http else None

    def request_seen(self, start, headers):
        if self.server.http_requests is not None:
            self.server.http_requests.append(start)
        if self.server.track_sessions and start.startswith(b"GET /api/v1/ws "):
            cookie = next(value.split(b":", 1)[1].strip().decode() for value in headers
                          if value.lower().startswith(b"cookie:"))
            self.server.browser_sessions.append(cookie)

    def relay(self, local, upstream, websocket, requests, status_gate):
        closed = threading.Event() if websocket else None
        if closed is not None:
            self.server.browser_sockets.append(closed)
            if self.server.track_sessions:
                self.server.browser_connections.append(local)
        try:
            super().relay(local, upstream, websocket, requests, status_gate)
        finally:
            if closed is not None:
                closed.set()


@contextmanager
def trace_browser(origin, local_http=None, track_sessions=False, capture_requests=False):
    with ManagementTap(origin) as tap:
        tap.RequestHandlerClass = WebViewTrace
        tap.browser_sockets = []
        tap.local_http = local_http
        tap.track_sessions = track_sessions
        tap.browser_connections = []
        tap.browser_sessions = []
        tap.http_requests = [] if capture_requests else None
        listener = threading.Thread(target=tap.serve_forever, daemon=True)
        listener.start()
        try:
            yield tap
        finally:
            tap.shutdown()
            listener.join(timeout=5)


def observe_vue(origin, script, prefixes):
    """Add a same-origin observer to the isolated Vue page served by the test relay."""
    with urlopen(origin, timeout=3) as response:
        csp = response.headers["Content-Security-Policy"].encode()
        html = response.read()
    script_path = b"/soda-smoke-observer.js"
    assert b"</head>" in html
    index = html.replace(b"</head>", b'<script src="' + script_path + b'"></script></head>', 1)
    arrivals = []

    def serve(start):
        method, path, _ = start.split()
        if method != b"GET":
            return None
        if path == b"/":
            content = index
            headers = b"Content-Type: text/html; charset=utf-8\r\nContent-Security-Policy: " + csp + b"\r\n"
        elif path == script_path:
            content = script
            headers = b"Content-Type: application/javascript\r\n"
        elif path.startswith(prefixes):
            arrivals.append(path)
            content = headers = b""
        else:
            return None
        return (b"HTTP/1.1 200 OK\r\nConnection: close\r\nCache-Control: no-store\r\n" + headers
                + f"Content-Length: {len(content)}\r\n\r\n".encode() + content)

    return serve, arrivals


def processes_of(parent):
    """Snapshot the immediate and nested engine PIDs before closing the window."""
    pending = [parent]
    children = {}
    while pending:
        pid = pending.pop()
        try:
            entries = Path(f"/proc/{pid}/task/{pid}/children").read_text().split()
        except (FileNotFoundError, ProcessLookupError):
            continue
        for entry in entries:
            try:
                status = Path(f"/proc/{entry}/stat").read_text()
            except (FileNotFoundError, ProcessLookupError):
                continue
            name, payload = status.split("(", 1)[1].rsplit(") ", 1)
            children[entry] = (name, payload.split()[19])  # comm and process start time
            pending.append(entry)
    return children


def no_living_process(children):
    for pid, (_, start) in children.items():
        try:
            status = Path(f"/proc/{pid}/stat").read_text()
        except (FileNotFoundError, ProcessLookupError):
            continue
        fields = status.rsplit(") ", 1)[1].split()
        if fields[19] == start:
            return False
    return True


def close(screen, child):
    helpers = processes_of(child.pid)
    names = {item[0] for item in helpers.values()}
    assert any(name.startswith("WebKitWebProc") for name in names), names
    assert any(name.startswith("WebKitNetwork") for name in names), names
    button = screen.observe(child.pid, gui.WINDOW, "閉じる")["閉じる"]
    assert button.do_action(0)
    assert child.wait(timeout=6) == 0
    fixture.until(lambda: no_living_process(helpers))
    fixture.until(lambda: gui.WINDOW not in screen.tree(child.pid))


def connect(screen, child, token):
    form = screen.observe(child.pid, WINDOW, TOKEN, "ログイン")
    physical_type(token + "\n", form[TOKEN])
    return screen.observe(child.pid, ENTRY, "#", "ログアウト", absent=(TOKEN,))


def visible_terminal_line(screen, child, text):
    def seen():
        for name, node in screen.tree(child.pid).items():
            if name and name.strip() == text and node.get_role_name() == "list item":
                return True
        return False

    fixture.until(seen)


def terminal_output(url, cookie, target, expected):
    try:
        fixture.until(lambda: any(row.strip() == expected for row in terminal_view(
            url, cookie, target)["screen"]))
    except AssertionError as error:
        rows = [line.strip() for line in terminal_view(url, cookie, target)["screen"] if line.strip()]
        raise AssertionError(f"expected actual terminal line {expected!r}, observed {rows!r}") from error

def real_vue(soda, desktop, screen, root, stack, sodactl=None):
    fixture.binary = str(soda)
    home, project = root / "home", root / "project"
    for path in (home, project):
        path.mkdir(mode=0o700)
    server_env = {"PATH": "/usr/bin:/bin", "HOME": str(home), "TMPDIR": str(root), "LANG": "C.UTF-8"}
    server, url, token = stack.enter_context(fixture.server(root / "state", server_env, project))
    _, target = pane(stack, url, token, project)
    other_session = login(url, token)
    observer = with_socket(url, other_session)
    stack.callback(observer.socket.close)
    trace = stack.enter_context(trace_browser(url))

    with window(desktop, trace.url) as first:
        current = connect(screen, first, token)
        physical_type("pwd\n", current[TERMINAL], click=True)
        visible_terminal_line(screen, first, str(project))
        terminal_output(url, other_session, target, str(project))
        output(observer, target, "echo ws-before-close\r")
        visible_terminal_line(screen, first, "ws-before-close")
        if sodactl is not None:
            command = f"{shlex.quote(str(sodactl))} display set gtk-layout --dock left --title GTK_LAYOUT --text webview\r"
            output(observer, target, command)
            controls = screen.observe(first.pid, "表示面", "GTK_LAYOUT")
            assert controls["表示面"].do_action(0)
            menu = screen.observe(first.pid, "端末に戻る", "たたむ")
            assert menu["たたむ"].do_action(0)
            assert menu["端末に戻る"].do_action(0)
            physical_type("echo gtk_after_layout\n", None)
            visible_terminal_line(screen, first, "gtk_after_layout")
            terminal_output(url, other_session, target, "gtk_after_layout")
            assert pane_status(url, other_session, target["pane_id"])["run_id"] == target["run_id"]
        assert len(trace.browser_sockets) == 1 and not trace.browser_sockets[0].is_set()
        close(screen, first)
        assert trace.browser_sockets[0].wait(3), "closed WebView retained its management WebSocket"

    assert server.poll() is None
    assert pane_status(url, other_session, target["pane_id"])["run_id"] == target["run_id"]
    output(observer, target, "echo pty-alive\r")
    terminal_output(url, other_session, target, "pty-alive")
    with window(desktop, trace.url) as reopened:
        screen.observe(reopened.pid, WINDOW, TOKEN, "ログイン", absent=(ENTRY,))
        connect(screen, reopened, token)
        visible_terminal_line(screen, reopened, "pty-alive")
        assert len(trace.browser_sockets) == 2 and not trace.browser_sockets[1].is_set()
        close(screen, reopened)
        assert trace.browser_sockets[1].wait(3), "reopened WebView retained its management WebSocket"
    assert pane_status(url, other_session, target["pane_id"])["run_id"] == target["run_id"]
    print("ok GTK WebView runs ordinary Vue login and real PTY keys, then releases WebKit while the server and PTY continue")


@contextmanager
def fixture_http(responder):
    requests = []

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            requests.append(self.path)
            status, headers, html = responder(self.path)
            body = html.encode("utf-8")
            self.send_response(status)
            for key, value in headers.items():
                self.send_header(key, value)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *_):
            pass

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        owner = threading.Thread(target=server.serve_forever, daemon=True)
        owner.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}", requests
        finally:
            server.shutdown()
            owner.join(timeout=4)


def policies(desktop, screen):
    with fixture_http(lambda _: (200, {}, "<h1>Other origin reached</h1>")) as (other, forbidden):
        initial = '<h1>WebView scope fixture</h1><a href="/same">Same origin</a>'
        second = (f'<h1>Same origin loaded</h1>'
                  f'<a href="{escape(other)}/cross">Other origin</a>'
                  '<a href="/redirect">Redirect to other origin</a>'
                  '<a href="/popup" target="_blank">Open new window</a>'
                  '<h3 id="action">No activation</h3>'
                  '<h2 id="bridge"></h2>'
                  '<script>document.querySelector("#bridge").textContent=typeof window.ipc === "undefined"'
                  '?"No native bridge":"Unexpected native bridge";'
                  'for(const link of document.querySelectorAll("a")){link.addEventListener("click",()=>{'
                  'document.querySelector("#action").textContent="Activated "+link.textContent;});}'
                  '</script>')

        def route(path):
            if path == "/redirect":
                return 302, {"Location": other + "/via-redirect"}, ""
            return 200, {}, second if path == "/same" else initial

        with fixture_http(route) as (origin, requests), window(desktop, origin) as child:
            visible = screen.observe(child.pid, WINDOW, "Same origin")
            physical_type("\n", visible["Same origin"])
            screen.observe(child.pid, "Same origin loaded", "No native bridge", absent=("Unexpected native bridge",))
            for name in ("Other origin", "Redirect to other origin", "Open new window"):
                visible = screen.observe(child.pid, "Same origin loaded", name)
                physical_type("\n", visible[name])
                screen.observe(child.pid, "Activated " + name)
                if name == "Redirect to other origin":
                    fixture.until(lambda: "/redirect" in requests)
                end = time.monotonic() + 0.25
                while time.monotonic() < end:
                    assert not forbidden and "/popup" not in requests, "WebView left its chosen origin or opened a popup"
                    assert "Same origin loaded" in screen.tree(child.pid)
                    time.sleep(0.015)
            close(screen, child)
        assert not forbidden and "/popup" not in requests
    print("ok GTK WebView follows same-origin links and refuses cross-origin navigation, redirects, new windows and native IPC")


def main(soda, desktop, sodactl=None):
    gui.WINDOW = WINDOW
    with tempfile.TemporaryDirectory(prefix="soda-native-webview-smoke-") as directory, ExitStack() as stack:
        root = Path(directory)
        display_dir = root / "display"
        display_dir.mkdir(mode=0o700)
        display = stack.enter_context(x11(display_dir))
        os.environ.update(display)
        os.environ.update({"GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"})
        screen = gui.Screen()
        real_vue(soda, desktop, screen, root, stack, sodactl)
        policies(desktop, screen)


if __name__ == "__main__":
    isolated = "--isolated" in sys.argv
    marker = sys.argv.index("--isolated") if isolated else len(sys.argv)
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:marker]]
    assert len(paths) in (2, 3)
    namespaces = [os.readlink(f"/proc/self/ns/{kind}") for kind in ("mnt", "net")]
    if isolated:
        assert len(sys.argv) == marker + 3
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[marker + 1:], strict=True))
        main(*paths)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private",
                        "--net", "dbus-run-session", "--", sys.executable, str(Path(__file__).resolve()),
                        *(str(path) for path in paths), "--isolated", *namespaces], check=True)
