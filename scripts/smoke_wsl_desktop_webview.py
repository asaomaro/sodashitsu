#!/usr/bin/env python3
"""Real WSLg (DISPLAY=:0, GDK_BACKEND=x11) E2E verification for T10.02.wsl:
- Isolated release soda + soda-desktop-webview on live WSLg XWayland
- Unauthenticated POST /api/v1/workspaces -> 401
- Same-origin navigation + window.ipc undefined + cross-origin/redirect/popup refusal + clean close (exit 0 + WebKit child reclamation)
- Normal WebView ("操舵室 WebView") on adopted Vue: real X11 login + real X11 terminal command -> real PTY execution proof,
  xclip real PNG -> "画像を貼り付け" button -> POST /api/v1/panes/{id}/clipboard-image saved + path pasted into real PTY,
  normal "閉じる" close (exit 0 + WebKit child reclamation + soda server & PTY remain alive)
- Fixed-run dedicated agent window ("エージェント端末 WebView") on same isolated soda/workspace/pane/run:
  real X11 login + real X11 terminal command -> same-run real PTY execution proof,
  normal "閉じる" close (exit 0 + WebKit child reclamation + soda server & same-run PTY remain alive)
"""
import base64
from contextlib import ExitStack
import ctypes as c
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request

SCRIPTS_DIR = Path(__file__).resolve().parent
ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

import desktop_accessibility as gui
import smoke_desktop_webview as webview_smoke
from smoke_desktop_webview import (
    TERMINAL,
    TOKEN,
    WINDOW,
    close as close_webview,
    no_living_process,
    policies,
    processes_of,
)

AGENT_WINDOW = "エージェント端末 WebView"
PASTE_BUTTON = "画像を貼り付け"

# Minimal valid 1x1 red RGBA PNG (68 bytes)
PNG_1X1_RED = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="
)


def until(predicate, timeout=15.0, interval=0.05, message="condition timed out"):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        val = predicate()
        if val:
            return val
        time.sleep(interval)
    raise AssertionError(message)


def start_soda(soda_bin: Path, state_dir: Path, home_dir: Path):
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith("SODA_") and k not in ("DISPLAY", "WAYLAND_DISPLAY")
    }
    env["HOME"] = str(home_dir)
    for sub in ("xdg-config", "xdg-state", "xdg-data"):
        p = state_dir.parent / sub
        p.mkdir(mode=0o700, exist_ok=True)
    env["XDG_CONFIG_HOME"] = str(state_dir.parent / "xdg-config")
    env["XDG_STATE_HOME"] = str(state_dir.parent / "xdg-state")
    env["XDG_DATA_HOME"] = str(state_dir.parent / "xdg-data")

    proc = subprocess.Popen(
        [str(soda_bin), "serve", "--state-dir", str(state_dir), "--listen", "127.0.0.1:0"],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    url = None
    token = None
    deadline = time.monotonic() + 15.0
    import select

    out_buf = ""
    err_buf = ""
    while time.monotonic() < deadline and (not url or not token):
        if proc.poll() is not None:
            raise AssertionError(f"soda exited early ({proc.returncode}): stdout={out_buf} stderr={err_buf}")
        rlist, _, _ = select.select([proc.stdout, proc.stderr], [], [], 0.1)
        for stream in rlist:
            line = stream.readline()
            if not line:
                continue
            if stream is proc.stdout:
                out_buf += line
            else:
                err_buf += line
            s = line.strip()
            if s.startswith("{"):
                try:
                    obj = json.loads(s)
                    if isinstance(obj.get("url"), str):
                        url = obj["url"]
                    if isinstance(obj.get("token"), str):
                        token = obj["token"]
                except Exception:
                    pass
    if not url or not token:
        proc.kill()
        raise AssertionError(f"soda startup timeout: stdout={out_buf} stderr={err_buf}")
    return proc, url, token


def http_json(url: str, path: str, method="GET", body=None, cookie=None):
    data = json.dumps(body).encode("utf-8") if body is not None else None
    headers = {}
    if data is not None:
        headers["Content-Type"] = "application/json"
    if cookie is not None:
        headers["Cookie"] = f"soda_rust_session={cookie}"
    req = urllib.request.Request(f"{url}{path}", data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=8) as resp:
            raw = resp.read().decode("utf-8")
            set_cookie = resp.headers.get("Set-Cookie") or ""
            return resp.status, (json.loads(raw) if raw else None), set_cookie
    except urllib.error.HTTPError as err:
        raw = err.read().decode("utf-8", errors="replace")
        return err.code, raw, ""


def find_node_by_role(screen, pid, roles, timeout=15.0):
    def search():
        tree = screen.tree(pid)
        for name, node in tree.items():
            try:
                role = node.get_role_name()
            except Exception:
                continue
            if role in roles:
                return node
        return None

    return until(search, timeout=timeout, message=f"node with roles {roles} not found in pid {pid}")


def find_viewable_window_id(window_title: str, timeout=10.0) -> int:
    def lookup():
        listing = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
        for raw in listing.splitlines():
            if f'"{window_title}"' not in raw:
                continue
            wid = int(raw.strip().split()[0], 16)
            info = subprocess.check_output(["xwininfo", "-id", hex(wid)], text=True)
            if "Map State: IsViewable" in info:
                return wid
        return None

    return until(lookup, timeout=timeout, message=f"viewable X11 window {window_title!r} not found")


def physical_type(text, node, click=False):
    # Ensure window is mapped & viewable on WSLg XWayland before XSetInputFocus
    find_viewable_window_id(gui.WINDOW)
    time.sleep(0.05)
    return _orig_physical_type(text, node, click=click)


_orig_physical_type = webview_smoke.physical_type
webview_smoke.physical_type = physical_type


def click_window_center(window_title: str, rel_x=0.5, rel_y=0.5):
    x11 = c.CDLL("libX11.so.6")
    xtst = c.CDLL("libXtst.so.6")
    x11.XOpenDisplay.argtypes = [c.c_char_p]
    x11.XOpenDisplay.restype = c.c_void_p
    x11.XCloseDisplay.argtypes = [c.c_void_p]
    x11.XSetInputFocus.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_ulong]
    x11.XSync.argtypes = [c.c_void_p, c.c_int]
    xtst.XTestFakeMotionEvent.argtypes = [c.c_void_p, c.c_int, c.c_int, c.c_int, c.c_ulong]
    xtst.XTestFakeButtonEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]

    wid = find_viewable_window_id(window_title)
    info = subprocess.check_output(["xwininfo", "-id", hex(wid)], text=True)
    vals = {}
    for row in info.splitlines():
        row = row.strip()
        for key in ("Absolute upper-left X:", "Absolute upper-left Y:", "Width:", "Height:"):
            if row.startswith(key):
                vals[key] = int(row.split(":", 1)[1].strip())
    cx = vals["Absolute upper-left X:"] + int(vals["Width:"] * rel_x)
    cy = vals["Absolute upper-left Y:"] + int(vals["Height:"] * rel_y)

    display = x11.XOpenDisplay(None)
    assert display
    try:
        assert x11.XSetInputFocus(display, wid, 1, 0)
        x11.XSync(display, 0)
        xtst.XTestFakeMotionEvent(display, -1, cx, cy, 0)
        xtst.XTestFakeButtonEvent(display, 1, 1, 0)
        xtst.XTestFakeButtonEvent(display, 1, 0, 0)
        x11.XSync(display, 0)
    finally:
        x11.XCloseDisplay(display)


def send_ctrl_c():
    x11 = c.CDLL("libX11.so.6")
    xtst = c.CDLL("libXtst.so.6")
    x11.XOpenDisplay.argtypes = [c.c_char_p]
    x11.XOpenDisplay.restype = c.c_void_p
    x11.XCloseDisplay.argtypes = [c.c_void_p]
    x11.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
    x11.XKeysymToKeycode.restype = c.c_ubyte
    x11.XSync.argtypes = [c.c_void_p, c.c_int]
    xtst.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]

    display = x11.XOpenDisplay(None)
    assert display, "XOpenDisplay failed"
    try:
        ctrl = x11.XKeysymToKeycode(display, 0xffe3)
        ckey = x11.XKeysymToKeycode(display, ord("c"))
        assert ctrl and ckey, "failed to map Ctrl+C keycodes"
        xtst.XTestFakeKeyEvent(display, ctrl, 1, 0)
        xtst.XTestFakeKeyEvent(display, ckey, 1, 0)
        xtst.XTestFakeKeyEvent(display, ckey, 0, 0)
        xtst.XTestFakeKeyEvent(display, ctrl, 0, 0)
        x11.XSync(display, 0)
    finally:
        x11.XCloseDisplay(display)


def launch_webview(desktop_bin: Path, args: list[str], extra_env: dict[str, str]):
    env = dict(os.environ)
    env.update(extra_env)
    env["GDK_BACKEND"] = "x11"
    env["NO_AT_BRIDGE"] = "0"
    return subprocess.Popen(
        [str(desktop_bin), *args],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )


def main():
    os.umask(0o077)
    bin_dir = Path(os.environ.get("SODA_TEST_FIXED_BIN_DIR", str(ROOT / "target/release")))
    soda_bin = Path(os.environ.get("SODA_BIN", str(bin_dir / "soda"))).resolve(strict=True)
    desktop_bin = Path(os.environ.get("SODA_DESKTOP_WEBVIEW_BIN", str(bin_dir / "soda-desktop-webview"))).resolve(strict=True)

    assert os.environ.get("DISPLAY"), "DISPLAY must be set on real WSLg"
    assert os.environ.get("WSL_INTEROP") or os.environ.get("WSL_DISTRO_NAME"), (
        "WSL_INTEROP or WSL_DISTRO_NAME must be set to exercise WSL clipboard path"
    )
    os.environ["GDK_BACKEND"] = "x11"
    os.environ["NO_AT_BRIDGE"] = "0"

    screen = gui.Screen()

    with tempfile.TemporaryDirectory(prefix="soda-wsl-webview-smoke-") as tmp, ExitStack() as stack:
        root = Path(tmp)
        state_dir = root / "soda-state"
        home_dir = root / "home"
        work_dir = root / "work"
        for d in (state_dir, home_dir, work_dir):
            d.mkdir(mode=0o700, exist_ok=True)

        # 1. Start isolated release soda & verify unauthenticated 401
        soda_proc, url, token = start_soda(soda_bin, state_dir, home_dir)
        stack.callback(lambda: (soda_proc.terminate(), soda_proc.wait(timeout=5)) if soda_proc.poll() is None else None)

        unauth_status, _, _ = http_json(url, "/api/v1/workspaces", method="POST", body={"cwd": str(work_dir)})
        assert unauth_status == 401, f"expected 401 for unauth workspace create, got {unauth_status}"

        # Login via API to create workspace/pane/run and observe server health
        login_status, _, set_cookie = http_json(url, "/api/v1/login", method="POST", body={"token": token})
        assert login_status == 200 and "soda_rust_session=" in set_cookie
        session = set_cookie.split("soda_rust_session=", 1)[1].split(";", 1)[0]

        ws_status, created, _ = http_json(
            url,
            "/api/v1/workspaces",
            method="POST",
            body={"cwd": str(work_dir), "shell": "/bin/bash"},
            cookie=session,
        )
        assert ws_status in (200, 201), f"workspace create failed: {ws_status} {created}"
        ws_id = created["workspace_id"]
        pane_id = created["pane_id"]
        st_status, st_body, _ = http_json(url, f"/api/v1/panes/{pane_id}/status", cookie=session)
        assert st_status == 200 and st_body.get("run_id"), f"pane status failed: {st_status} {st_body}"
        run_id = st_body["run_id"]

        # 2. Same-origin / cross-origin / redirect / popup / window.ipc refusal via existing policies()
        gui.WINDOW = WINDOW
        policies(desktop_bin, screen)

        # 3. Normal WebView ("操舵室 WebView") on adopted Vue: real X11 login + PTY command + xclip image paste + clean close
        gui.WINDOW = WINDOW
        child = launch_webview(desktop_bin, ["--url", url], {})
        try:
            # Wait for login button and token input in adopted Vue
            screen.observe(child.pid, WINDOW, PASTE_BUTTON, "ログイン")
            token_field = find_node_by_role(screen, child.pid, ("password text", "entry", "text"))
            physical_type(token + "\n", token_field, click=True)
            # Wait until login button disappears (authenticated app shell loaded)
            screen.observe(child.pid, WINDOW, PASTE_BUTTON, absent=("ログイン",))

            # Verify WebKit child processes exist
            helpers = until(
                lambda: (
                    h := processes_of(child.pid),
                    h if any(v[0].startswith("WebKitWebProc") for v in h.values())
                    and any(v[0].startswith("WebKitNetwork") for v in h.values())
                    else None,
                )[1],
                timeout=10.0,
                message="expected WebKitWebProcess & WebKitNetworkProcess",
            )

            # Wait for terminal input node in adopted Vue (dismissing first-run welcome "スキップ" if present)
            normal_proof = work_dir / "normal-pty-proof.txt"
            until(
                lambda: (
                    (t := screen.tree(child.pid)),
                    (t["スキップ"].do_action(0), False)[1] if "スキップ" in t else ("Terminal input" in t),
                )[1],
                timeout=15.0,
                message=f"Terminal input not ready after login; tree={list(screen.tree(child.pid).keys())}",
            )
            # Wait briefly for initial terminal_commit paint, then click inside terminal body & type via X11 XTest
            time.sleep(1.0)
            click_window_center(WINDOW, rel_x=0.6, rel_y=0.55)
            time.sleep(0.3)
            physical_type("touch normal-pty-proof.txt\n", None)
            until(
                lambda: normal_proof.exists(),
                timeout=15.0,
                message=f"real X11 command in normal WebView did not reach real PTY; tree={list(screen.tree(child.pid).keys())[24:]}",
            )

            # Prepare real PNG in X11 clipboard via xclip & start a PTY tee waiting for pasted image path
            paste_proof = work_dir / "paste-path-proof.txt"
            physical_type("tee paste-path-proof.txt\n", None)
            time.sleep(0.3)

            xclip_proc = subprocess.Popen(
                ["xclip", "-selection", "clipboard", "-t", "image/png", "-i"],
                stdin=subprocess.PIPE,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            xclip_proc.communicate(PNG_1X1_RED, timeout=5)
            assert xclip_proc.returncode == 0, f"xclip failed: {xclip_proc.returncode}"
            targets = subprocess.check_output(
                ["xclip", "-selection", "clipboard", "-target", "TARGETS", "-out"],
                text=True,
                timeout=5,
            )
            assert "image/png" in targets, f"expected image/png in X11 clipboard TARGETS, got {targets!r}"

            # Click native GTK "画像を貼り付け" button via real X11 mouse click (preserves focus on active xterm textarea)
            paste_btn = screen.observe(child.pid, WINDOW, PASTE_BUTTON)[PASTE_BUTTON]
            physical_type("", paste_btn, click=True)

            # Wait for clipboard image saved on server state dir AND path typed into PTY -> press Enter to flush `tee`
            img_dir = state_dir / "clipboard-images"
            saved_imgs = until(
                lambda: list(img_dir.glob("soda-image-*")),
                timeout=10.0,
                message=f"expected clipboard image saved in state/clipboard-images/; state_files={[str(p.relative_to(state_dir)) for p in state_dir.rglob('*')]} paste_proof_exists={paste_proof.exists()}",
            )
            time.sleep(0.3)
            physical_type("\n", None)
            pasted_path = until(
                lambda: paste_proof.read_text().strip() if paste_proof.exists() and paste_proof.read_text().strip() else None,
                timeout=10.0,
                message="pasted clipboard image path did not arrive in real PTY",
            )
            assert any(str(p) in pasted_path for p in saved_imgs), (
                f"PTY received {pasted_path!r}, expected one of {[str(p) for p in saved_imgs]}"
            )
            # Return bash to prompt cleanly so subsequent fixed-run agent window can run a command on the same PTY
            send_ctrl_c()

            # Normal close via "閉じる" button -> exit 0 + all WebKit children reclaimed
            close_webview(screen, child)
            assert no_living_process(helpers), "WebKit children survived normal WebView close"
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=3)

        # Verify soda server & same PTY run are still alive after normal WebView closed
        st_status2, st_body2, _ = http_json(url, f"/api/v1/panes/{pane_id}/status", cookie=session)
        assert st_status2 == 200 and st_body2.get("run_id") == run_id and st_body2.get("status") == "running", (
            f"pane did not stay alive after normal WebView close: {st_status2} {st_body2}"
        )

        # 4. Fixed-run dedicated agent window ("エージェント端末 WebView") on same workspace/pane/run
        gui.WINDOW = AGENT_WINDOW
        agent_child = launch_webview(
            desktop_bin,
            ["--url", url, "--workspace", ws_id, "--pane", pane_id, "--run", run_id],
            {},
        )
        try:
            form = screen.observe(agent_child.pid, AGENT_WINDOW, TOKEN, "ログイン")
            physical_type(token + "\n", form[TOKEN])
            term_view = screen.observe(agent_child.pid, AGENT_WINDOW, TERMINAL, absent=(TOKEN,))

            agent_helpers = until(
                lambda: (
                    h := processes_of(agent_child.pid),
                    h if any(v[0].startswith("WebKitWebProc") for v in h.values())
                    and any(v[0].startswith("WebKitNetwork") for v in h.values())
                    else None,
                )[1],
                timeout=10.0,
                message="expected WebKit children for fixed-run agent window",
            )

            agent_proof = work_dir / "agent-pty-proof.txt"
            physical_type(
                "touch agent-pty-proof.txt\n",
                term_view[TERMINAL],
                click=True,
            )
            until(
                lambda: agent_proof.exists(),
                timeout=15.0,
                message="real X11 command in fixed-run agent WebView did not reach real PTY",
            )

            close_webview(screen, agent_child)
            assert no_living_process(agent_helpers), "WebKit children survived agent WebView close"
        finally:
            if agent_child.poll() is None:
                agent_child.kill()
                agent_child.wait(timeout=3)

        # Verify soda server & same-run PTY are STILL alive after dedicated agent window closed
        st_status3, st_body3, _ = http_json(url, f"/api/v1/panes/{pane_id}/status", cookie=session)
        assert st_status3 == 200 and st_body3.get("run_id") == run_id and st_body3.get("status") == "running", (
            f"pane did not stay alive after agent WebView close: {st_status3} {st_body3}"
        )

    print(
        "ok WSLg desktop webview smoke (unauth=401, same-origin+no-ipc+refuse-cross/redirect/popup, "
        "normal WebView X11 login+PTY+xclip paste+close exit=0+WebKit reclaimed, "
        "fixed-run agent WebView X11 login+same-run PTY+close exit=0+WebKit reclaimed+server alive)"
    )


if __name__ == "__main__":
    main()
