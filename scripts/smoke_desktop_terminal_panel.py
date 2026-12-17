"""Headless X11 + AT-SPI smoke test for the WebView-free native Agent Terminal Panel."""
from contextlib import ExitStack, contextmanager
import ctypes as c
import http.client
import json
import os
from pathlib import Path
import secrets
import select
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.parse

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import desktop_accessibility as gui

WINDOW_TITLE = "操舵室の端末"
FORBIDDEN_WEBVIEW_TOKENS = (
    "soda-desktop-webview",
    "WebKitWebProcess",
    "WebKitNetworkProcess",
    "webkit2gtk",
)


def until(predicate, timeout=15.0, interval=0.05):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(interval)
    raise AssertionError("condition not met before timeout")


def read_json_line(stream):
    raw = stream.readline()
    assert raw, "unexpected EOF from soda serve"
    return json.loads(raw.decode("utf-8"))


@contextmanager
def start_server(soda_bin, state_dir, env, cwd):
    state_dir.mkdir(mode=0o700, exist_ok=True)
    proc = subprocess.Popen(
        [str(soda_bin), "serve", "--state-dir", str(state_dir)],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        bufsize=0,
        env=env,
        cwd=cwd,
    )
    try:
        ready = read_json_line(proc.stdout)
        assert ready.get("event") == "ready", f"unexpected ready event: {ready}"
        issued = read_json_line(proc.stderr)
        assert issued.get("event") == "token_created", f"unexpected token event: {issued}"
        yield proc, ready["url"], issued["token"]
    finally:
        if proc.poll() is None:
            proc.terminate()
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=5)
        for s in (proc.stdout, proc.stderr):
            if s:
                s.close()


def http_req(url, method, path, *, cookie=None, body=None, content_type=None):
    parsed = urllib.parse.urlparse(url)
    conn = http.client.HTTPConnection(parsed.hostname, parsed.port, timeout=10)
    headers = {"Origin": f"http://{parsed.hostname}:{parsed.port}"}
    if cookie:
        headers["Cookie"] = cookie
    if body is not None:
        if isinstance(body, (dict, list)):
            body = json.dumps(body).encode("utf-8")
            headers["Content-Type"] = content_type or "application/json"
        elif content_type:
            headers["Content-Type"] = content_type
    try:
        conn.request(method, path, body=body, headers=headers)
        resp = conn.getresponse()
        data = resp.read()
        return resp.status, dict(resp.getheaders()), data
    finally:
        conn.close()


def login(url, token):
    status, headers, _ = http_req(url, "POST", "/api/v1/login", body={"token": token})
    assert status == 200, f"login failed: {status}"
    cookie_header = headers.get("Set-Cookie") or headers.get("set-cookie")
    assert cookie_header and "soda_rust_session=" in cookie_header
    return cookie_header.split(";", 1)[0]


def create_running_pane(url, cookie, project_dir):
    status, _, data = http_req(
        url,
        "POST",
        "/api/v1/workspaces",
        cookie=cookie,
        body={"cwd": str(project_dir), "shell": "/bin/sh"},
    )
    assert status in (200, 201), f"create workspace failed: {status} {data}"
    ws = json.loads(data.decode("utf-8"))
    if "workspace_id" in ws and "pane_id" in ws:
        workspace_id = ws["workspace_id"]
        pane_id = ws["pane_id"]
    else:
        st_code, _, st_data = http_req(url, "GET", "/api/v1/state", cookie=cookie)
        assert st_code == 200, f"state failed: {st_code}"
        doc = json.loads(st_data.decode("utf-8"))
        ws_obj = doc["snapshot"]["workspaces"][0]
        workspace_id = ws_obj["id"]
        pane_id = ws_obj["tabs"][0]["panes"][0]["id"]

    st = pane_status(url, cookie, pane_id)
    if st.get("status") != "running":
        status, _, data = http_req(url, "POST", f"/api/v1/panes/{pane_id}/start", cookie=cookie)
        assert status == 200, f"start pane failed: {status} {data}"
        st = pane_status(url, cookie, pane_id)
    assert st["status"] == "running" and st["run_id"], f"pane not running: {st}"
    return {
        "workspace_id": workspace_id,
        "pane_id": pane_id,
        "run_id": st["run_id"],
        "pid": st["pid"],
    }


def pane_status(url, cookie, pane_id):
    status, _, data = http_req(url, "GET", f"/api/v1/panes/{pane_id}/status", cookie=cookie)
    assert status == 200, f"pane status failed: {status} {data}"
    return json.loads(data.decode("utf-8"))


@contextmanager
def launch_terminal(binary, env, url, target, cookie):
    args = [
        "terminal",
        "--url",
        url,
        "--workspace",
        target["workspace_id"],
        "--pane",
        target["pane_id"],
        "--run",
        target["run_id"],
    ]
    session_token = cookie.split("=", 1)[1]
    with subprocess.Popen(
        [str(binary), *args],
        env=dict(env, SODA_SESSION=session_token),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as process:
        try:
            yield process
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=4)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=4)


def child_processes(root_pid):
    """Collect descendant PIDs and cmdlines under root_pid via /proc."""
    found = {}
    queue = [root_pid]
    seen = {root_pid}
    while queue:
        pid = queue.pop()
        task_dir = Path(f"/proc/{pid}/task")
        if not task_dir.is_dir():
            continue
        for task in task_dir.iterdir():
            children_file = task / "children"
            try:
                raw = children_file.read_text().strip()
            except OSError:
                continue
            for item in raw.split():
                cpid = int(item)
                if cpid in seen:
                    continue
                seen.add(cpid)
                queue.append(cpid)
                try:
                    cmd = Path(f"/proc/{cpid}/cmdline").read_bytes().replace(b"\0", b" ").decode("utf-8", "replace")
                except OSError:
                    cmd = ""
                found[cpid] = cmd
    return found


def assert_no_webview_processes(root_pid):
    children = child_processes(root_pid)
    assert not children, f"unexpected child processes spawned by native terminal: {children}"
    for pid, cmd in children.items():
        for token in FORBIDDEN_WEBVIEW_TOKENS:
            assert token.lower() not in cmd.lower(), (
                f"forbidden WebView/WebKit process detected: pid={pid} cmd={cmd}"
            )


def type_ascii_line(line):
    """Send real X11 keyboard events via libXtst to the focused GTK3 window."""
    x = c.CDLL("libX11.so.6")
    xt = c.CDLL("libXtst.so.6")
    x.XOpenDisplay.argtypes = [c.c_char_p]
    x.XOpenDisplay.restype = c.c_void_p
    x.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
    x.XKeysymToKeycode.restype = c.c_ubyte
    x.XSync.argtypes = [c.c_void_p, c.c_int]
    x.XCloseDisplay.argtypes = [c.c_void_p]
    xt.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
    display = x.XOpenDisplay(None)
    assert display, "could not open X11 display for XTest"
    try:
        shift_code = x.XKeysymToKeycode(display, 0xffe1)
        special = {
            " ": (0x0020, False),
            "/": (0x002f, False),
            "-": (0x002d, False),
            "_": (0x005f, True),
            ".": (0x002e, False),
            ">": (0x003e, True),
        }
        for ch in line:
            if ch in special:
                keysym, need_shift = special[ch]
            elif "a" <= ch <= "z" or "0" <= ch <= "9":
                keysym, need_shift = ord(ch), False
            elif "A" <= ch <= "Z":
                keysym, need_shift = ord(ch), True
            else:
                raise ValueError(f"unsupported character in smoke input: {ch!r}")
            code = x.XKeysymToKeycode(display, keysym)
            assert code, f"no keycode for {ch!r}"
            if need_shift:
                assert xt.XTestFakeKeyEvent(display, shift_code, 1, 0)
            assert xt.XTestFakeKeyEvent(display, code, 1, 0)
            assert xt.XTestFakeKeyEvent(display, code, 0, 0)
            if need_shift:
                assert xt.XTestFakeKeyEvent(display, shift_code, 0, 0)
        enter_code = x.XKeysymToKeycode(display, 0xff0d)
        assert enter_code
        assert xt.XTestFakeKeyEvent(display, enter_code, 1, 0)
        assert xt.XTestFakeKeyEvent(display, enter_code, 0, 0)
        x.XSync(display, 0)
    finally:
        x.XCloseDisplay(display)


def click(screen, pid, name):
    widget = screen.observe(pid, name)[name]
    assert widget.get_n_actions() and widget.do_action(0), f"failed to click {name}"


def label_text(screen, pid, name):
    node = screen.tree(pid).get(name)
    if node is None:
        return ""
    iface = node.get_text_iface()
    if iface is None:
        return ""
    return screen.atspi.Text.get_text(iface, 0, -1) or ""


def terminal_description(screen, pid):
    node = screen.tree(pid).get("端末画面")
    if node is None:
        return ""
    return node.get_description() or ""


def focus_window_by_pid(target_pid):
    """Find the X11 window belonging to target_pid (_NET_WM_PID) and focus it."""
    x = c.CDLL("libX11.so.6")
    x.XOpenDisplay.argtypes = [c.c_char_p]
    x.XOpenDisplay.restype = c.c_void_p
    x.XDefaultRootWindow.argtypes = [c.c_void_p]
    x.XDefaultRootWindow.restype = c.c_ulong
    x.XInternAtom.argtypes = [c.c_void_p, c.c_char_p, c.c_int]
    x.XInternAtom.restype = c.c_ulong
    x.XGetWindowProperty.argtypes = [
        c.c_void_p,
        c.c_ulong,
        c.c_ulong,
        c.c_long,
        c.c_long,
        c.c_int,
        c.c_ulong,
        c.POINTER(c.c_ulong),
        c.POINTER(c.c_int),
        c.POINTER(c.c_ulong),
        c.POINTER(c.c_ulong),
        c.POINTER(c.POINTER(c.c_ubyte)),
    ]
    x.XGetWindowProperty.restype = c.c_int
    x.XQueryTree.argtypes = [
        c.c_void_p,
        c.c_ulong,
        c.POINTER(c.c_ulong),
        c.POINTER(c.c_ulong),
        c.POINTER(c.POINTER(c.c_ulong)),
        c.POINTER(c.c_uint),
    ]
    x.XQueryTree.restype = c.c_int
    x.XRaiseWindow.argtypes = [c.c_void_p, c.c_ulong]
    x.XSetInputFocus.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_ulong]
    x.XFree.argtypes = [c.c_void_p]
    x.XSync.argtypes = [c.c_void_p, c.c_int]
    x.XCloseDisplay.argtypes = [c.c_void_p]
    display = x.XOpenDisplay(None)
    if not display:
        return
    try:
        pid_atom = x.XInternAtom(display, b"_NET_WM_PID", 1)
        root = x.XDefaultRootWindow(display)

        def win_pid(win):
            actual_type = c.c_ulong()
            actual_fmt = c.c_int()
            nitems = c.c_ulong()
            bytes_after = c.c_ulong()
            prop = c.POINTER(c.c_ubyte)()
            if (
                x.XGetWindowProperty(
                    display,
                    win,
                    pid_atom,
                    0,
                    1,
                    0,
                    6,  # XA_CARDINAL
                    c.byref(actual_type),
                    c.byref(actual_fmt),
                    c.byref(nitems),
                    c.byref(bytes_after),
                    c.byref(prop),
                )
                == 0
                and nitems.value >= 1
                and prop
            ):
                val = c.cast(prop, c.POINTER(c.c_uint32))[0]
                x.XFree(prop)
                return val
            return None

        stack = [root]
        while stack:
            w = stack.pop()
            if win_pid(w) == target_pid:
                x.XRaiseWindow(display, w)
                x.XSetInputFocus(display, w, 2, 0)
                x.XSync(display, 0)
                return
            r = c.c_ulong()
            p = c.c_ulong()
            children = c.POINTER(c.c_ulong)()
            n = c.c_uint()
            if x.XQueryTree(display, w, c.byref(r), c.byref(p), c.byref(children), c.byref(n)):
                for i in range(n.value):
                    stack.append(children[i])
                if children:
                    x.XFree(children)
    finally:
        x.XCloseDisplay(display)


def free_tcp_port():
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


@contextmanager
def display_server(root):
    """Start an isolated Xvfb display if available, else GTK3's built-in headless broadwayd."""
    xvfb = os.environ.get("SODA_TEST_XVFB") or shutil.which("Xvfb")
    if xvfb:
        auth = root / "auth"
        auth.touch(mode=0o600)
        read_fd, write_fd = os.pipe()
        try:
            with (root / "xvfb.log").open("wb") as log:
                server = subprocess.Popen(
                    [
                        xvfb,
                        "-auth",
                        str(auth),
                        "-nolisten",
                        "tcp",
                        "-displayfd",
                        str(write_fd),
                        "-screen",
                        "0",
                        "1280x800x24",
                    ],
                    pass_fds=(write_fd,),
                    stdout=log,
                    stderr=log,
                )
        finally:
            os.close(write_fd)
        try:
            with os.fdopen(read_fd) as ready:
                assert select.select([ready], [], [], 5)[0], (root / "xvfb.log").read_text()
                num = ready.readline().strip()
                assert num.isdigit(), f"unexpected Xvfb displayfd output: {num!r}"
            display = f":{num}"
            subprocess.run(
                ["xauth", "-f", str(auth), "add", display, "MIT-MAGIC-COOKIE-1", secrets.token_hex(16)],
                check=False,
            )
            yield "x11", {"DISPLAY": display, "XAUTHORITY": str(auth), "GDK_BACKEND": "x11"}
        finally:
            if server.poll() is None:
                server.terminate()
                try:
                    server.wait(timeout=4)
                except subprocess.TimeoutExpired:
                    server.kill()
                    server.wait(timeout=4)
    else:
        broadway = shutil.which("broadwayd")
        assert broadway, "Xvfb or broadwayd is required for headless GTK3 smoke testing"
        port = free_tcp_port()
        display = f":{(port % 80) + 10}"
        server = subprocess.Popen(
            [broadway, f"--port={port}", display],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        try:
            time.sleep(0.4)
            yield "broadway", {"GDK_BACKEND": "broadway", "BROADWAY_DISPLAY": display}
        finally:
            if server.poll() is None:
                server.terminate()
                try:
                    server.wait(timeout=4)
                except subprocess.TimeoutExpired:
                    server.kill()
                    server.wait(timeout=4)


@contextmanager
def private_atspi_bus(_root):
    res = subprocess.run(
        [
            "dbus-send",
            "--session",
            "--print-reply=literal",
            "--dest=org.a11y.Bus",
            "/org/a11y/bus",
            "org.a11y.Bus.GetAddress",
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        check=True,
    )
    addr = res.stdout.strip()
    assert addr.startswith("unix:"), f"unexpected AT-SPI bus address: {addr!r}"
    yield {"AT_SPI_BUS_ADDRESS": addr}


def main(soda, desktop):
    gui.WINDOW = WINDOW_TITLE
    with tempfile.TemporaryDirectory(prefix="soda-terminal-panel-gtk-") as directory, ExitStack() as stack:
        root = Path(directory)
        project, display, home = [root / name for name in ("work", "display", "home")]
        for path in (project, display, home):
            path.mkdir(mode=0o700)
        backend, disp_env = stack.enter_context(display_server(display))
        atspi_env = stack.enter_context(private_atspi_bus(root))
        os.environ.update(disp_env)
        os.environ.update(atspi_env)
        os.environ["NO_AT_BRIDGE"] = "0"
        screen = gui.Screen()
        env = {
            "PATH": "/usr/bin:/bin",
            "HOME": str(home),
            "TMPDIR": str(root),
            "LANG": "C.UTF-8",
        }
        gui_env = {
            **env,
            **disp_env,
            **atspi_env,
            "XDG_RUNTIME_DIR": os.environ["XDG_RUNTIME_DIR"],
            "DBUS_SESSION_BUS_ADDRESS": os.environ["DBUS_SESSION_BUS_ADDRESS"],
            "NO_AT_BRIDGE": "0",
        }
        _, url, token = stack.enter_context(start_server(soda, root / "state", env, project))
        operator = login(url, token)
        target = create_running_pane(url, operator, project)

        with launch_terminal(desktop, gui_env, url, target, operator) as child:
            # 1. Observe native terminal window & connected status via AT-SPI.
            try:
                screen.observe(child.pid, "端末状態", "端末画面", "貼り付け", "閉じる")
            except AssertionError:
                poll = child.poll()
                err = child.stderr.read().decode("utf-8", "replace") if poll is not None else "<still running>"
                raise AssertionError(f"window not observed (poll={poll}, stderr={err!r})")
            try:
                until(lambda: "接続済み (" in label_text(screen, child.pid, "端末状態"))
            except AssertionError:
                raise AssertionError(
                    f"status label never connected; current={label_text(screen, child.pid, '端末状態')!r}"
                )
            until(lambda: len(terminal_description(screen, child.pid).strip()) > 0, timeout=10.0)
            assert_no_webview_processes(child.pid)
            print(f"ok native terminal window connected and rendered live PTY on {backend} (zero WebView/WebKit)", flush=True)

            # 2. On Xvfb/X11, also verify real X11 keyboard input via XTest.
            if backend == "x11":
                focus_window_by_pid(child.pid)
                time.sleep(0.2)
                typed_sentinel = project / "typed-ok"
                typed_sentinel.unlink(missing_ok=True)
                type_ascii_line(f"echo NATIVE_TERM_OK > {typed_sentinel}")
                type_ascii_line("echo VISIBLE_MARKER_42")
                try:
                    until(
                        lambda: typed_sentinel.is_file()
                        and typed_sentinel.read_text().strip() == "NATIVE_TERM_OK",
                        timeout=10.0,
                    )
                    until(
                        lambda: "VISIBLE_MARKER_42" in terminal_description(screen, child.pid),
                        timeout=10.0,
                    )
                except AssertionError as exc:
                    raise AssertionError(
                        f"terminal screen did not reflect typed command; screen={terminal_description(screen, child.pid)!r}"
                    ) from exc
                assert_no_webview_processes(child.pid)
                print("ok real X11 keyboard input executed on exact PTY and output rendered in GTK canvas", flush=True)

            # 3. Close cleanly -> exit 0.
            click(screen, child.pid, "閉じる")
            rc = child.wait(timeout=8)
            assert rc == 0, f"expected clean exit 0, got {rc}"
            print("ok native terminal window closed cleanly with exit 0", flush=True)

        # 4. Verify server PTY is still alive after closing the native terminal window.
        after = pane_status(url, operator, target["pane_id"])
        assert after["status"] == "running", f"pane stopped after closing window: {after}"
        assert after["run_id"] == target["run_id"], f"run_id changed: {after}"
        assert after["pid"] == target["pid"], f"pid changed: {after}"
        print("ok server PTY remained alive with identical run_id and pid", flush=True)


if __name__ == "__main__":
    if len(sys.argv) >= 3:
        soda_path = Path(sys.argv[1]).resolve(strict=True)
        desktop_path = Path(sys.argv[2]).resolve(strict=True)
    else:
        repo = SCRIPT_DIR.parent
        soda_path = (repo / "target/release/soda").resolve(strict=True)
        desktop_path = Path(
            os.environ.get(
                "SODA_DESKTOP_ASSISTANT_BIN",
                "/tmp/cargo-session-panel/release/soda-desktop-assistant",
            )
        ).resolve(strict=True)

    if "--isolated" in sys.argv:
        main(soda_path, desktop_path)
    else:
        with tempfile.TemporaryDirectory(prefix="soda-terminal-panel-env-") as session:
            env = dict(os.environ)
            for variable in ("DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS"):
                env.pop(variable, None)
            if env.get("SODA_TEST_XVFB") or shutil.which("Xvfb"):
                env.pop("WAYLAND_DISPLAY", None)
            for variable in (
                "HOME",
                "XDG_CONFIG_HOME",
                "XDG_DATA_HOME",
                "XDG_STATE_HOME",
                "XDG_CACHE_HOME",
                "XDG_RUNTIME_DIR",
            ):
                path = Path(session) / variable
                path.mkdir(mode=0o700)
                env[variable] = str(path)
            subprocess.run(
                [
                    "dbus-run-session",
                    "--",
                    sys.executable,
                    str(Path(__file__).resolve()),
                    str(soda_path),
                    str(desktop_path),
                    "--isolated",
                ],
                env=env,
                check=True,
            )
