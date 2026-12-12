#!/usr/bin/env python3
"""WSL2 + WSLg real E2E verification for T7.14.linux-wsl:
- --mode xvfb: Under real WSL_INTEROP/WSL_DISTRO_NAME with isolated X11 (xvfb-run + dbus-run-session + GDK_BACKEND=x11 + NO_AT_BRIDGE=0):
  1. Unauthenticated GET /api/v1/extensions and POST /api/v1/extensions/reload -> HTTP 401
  2. Both Rust extension (target/release/examples/app) and Node.js JS extension (packages/extension-sdk/examples/app.mjs):
     - Register in isolated project -> before approval: decision=="pending" and run_id is None
     - Approve -> run_id issued & app created
     - Launch soda-desktop-webview through ExtensionTrace -> observe pre-login state -> real X11 login -> dismiss welcome modal if shown -> open app tab -> observe "SDK app count 0" & "増やす" -> click/activate "増やす" -> observe "SDK app count 1"
     - Observe WebKitWebProcess & WebKitNetworkProcess -> close via "閉じる" (exit 0 + full WebKit child reclamation)
     - Prove separate-session real PTY continues running
     - Relaunch soda-desktop-webview -> real X11 re-login -> open app tab -> observe persisted state "SDK app count 1" (same run_id)
     - Hold a real browser POST /api/v1/displays/action via HeldAction -> disable extension -> observe UI reflects disable ("増やす" disappears) and API run_id becomes None -> release held stale-run action -> server rejects with HTTP 404 or 409
     - Close via "閉じる" (exit 0 + full WebKit child reclamation) -> prove soda server and separate-session real PTY remain alive
- --mode wslg: Directly on live WSLg DISPLAY=:0 (GDK_BACKEND=x11 + NO_AT_BRIDGE=0 + dbus-run-session):
  - Launch soda-desktop-webview against isolated soda with approved Rust extension + live PTY
  - Observe "操舵室 WebView", "ログイン", "閉じる" and WebKit child processes via AT-SPI
  - Close via "閉じる" (exit 0 + full WebKit child reclamation)
  - Prove approved extension (same run_id) and separate-session real PTY remain alive
"""
import argparse
from contextlib import ExitStack
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import uuid

SCRIPTS_DIR = Path(__file__).resolve().parent
ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

import desktop_accessibility as gui
import smoke_desktop_extension_webview as ext_smoke
from smoke_desktop_extension_webview import (
    BUTTON,
    COUNT,
    ExtensionTrace,
    HeldAction,
    Operator,
    TITLE,
    active_registration,
    increment,
    positive,
    prepare_project,
)
from smoke_desktop_webview import (
    WINDOW,
    close as close_webview,
    no_living_process,
    physical_type,
    processes_of,
    terminal_output,
    trace_browser,
    window,
)
import smoke_machine_ssh as fixture
from smoke_agent_conversation import login
from smoke_agent_extra_detection import output, pane_status, with_socket
from smoke_web_preview_registration import pane


def until(predicate, timeout=15.0, interval=0.05, message="condition timed out"):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        val = predicate()
        if val:
            return val
        time.sleep(interval)
    raise AssertionError(message)


def require_wsl_env():
    if not (os.environ.get("WSL_INTEROP") or os.environ.get("WSL_DISTRO_NAME")):
        raise AssertionError("WSL_INTEROP or WSL_DISTRO_NAME must be set (real WSL2 environment required)")
    if not os.environ.get("DISPLAY"):
        raise AssertionError("DISPLAY must be set")


def apply_isolated_gui_env(root: Path):
    """Apply isolated HOME/XDG_* and required GTK/AT-SPI env vars while preserving WSL markers."""
    for key in list(os.environ.keys()):
        if key.startswith("SODA_"):
            os.environ.pop(key, None)
    home = root / "gui-home"
    home.mkdir(mode=0o700, exist_ok=True)
    for sub, var in (
        ("xdg-config", "XDG_CONFIG_HOME"),
        ("xdg-state", "XDG_STATE_HOME"),
        ("xdg-data", "XDG_DATA_HOME"),
    ):
        d = root / sub
        d.mkdir(mode=0o700, exist_ok=True)
        os.environ[var] = str(d)
    os.environ["HOME"] = str(home)
    os.environ["GDK_BACKEND"] = "x11"
    os.environ["NO_AT_BRIDGE"] = "0"
    gui.WINDOW = WINDOW


def find_node_by_role(screen, pid, roles, timeout=12.0):
    def search():
        from gi.repository import Atspi
        desktop = Atspi.get_desktop(0)
        for i in range(desktop.get_child_count()):
            app = desktop.get_child_at_index(i)
            if not app:
                continue
            try:
                if app.get_process_id() != pid:
                    continue
            except Exception:
                continue
            stack = [app]
            while stack:
                node = stack.pop()
                if not node:
                    continue
                try:
                    role = node.get_role_name()
                except Exception:
                    role = ""
                if role in roles:
                    return node
                try:
                    n = min(node.get_child_count(), 64)
                    for idx in range(n - 1, -1, -1):
                        stack.append(node.get_child_at_index(idx))
                except Exception:
                    pass
        return None

    return until(search, timeout=timeout, message=f"node with roles {roles} not found for pid {pid}")


def observe_webkit_helpers(pid, timeout=12.0):
    return until(
        lambda: (
            h := processes_of(pid),
            h
            if any(v[0].startswith("WebKitWebProc") for v in h.values())
            and any(v[0].startswith("WebKitNetwork") for v in h.values())
            else None,
        )[1],
        timeout=timeout,
        message="expected WebKitWebProcess & WebKitNetworkProcess",
    )


def login_adopted_vue(screen, child, token):
    screen.observe(child.pid, WINDOW, "ログイン", absent=(BUTTON,))
    token_field = find_node_by_role(screen, child.pid, ("password text", "entry", "text"))
    physical_type(token + "\n", token_field, click=True)
    screen.observe(child.pid, WINDOW, "閉じる", absent=("ログイン",))

    # Dismiss first-run welcome modal ("スキップ") if present, and wait for shell chrome
    def ready():
        t = screen.tree(child.pid)
        if "スキップ" in t:
            t["スキップ"].do_action(0)
            return False
        # Shell ready when we see either the app title, a tab containing TITLE, or Terminal input
        return any(
            k == TITLE or TITLE in k or k == "Terminal input" or k == "ログアウト" or "タブ 2" in k
            for k in t.keys()
        )

    until(ready, timeout=15.0, message=f"adopted Vue shell not ready; tree={list(screen.tree(child.pid).keys())}")


def open_extension_app(screen, child):
    """Open the extension app tab in adopted Vue via X11 click on its tab."""
    last_click = 0.0

    def try_open():
        nonlocal last_click
        t = screen.tree(child.pid)
        if "スキップ" in t:
            t["スキップ"].do_action(0)
            return False
        if BUTTON in t:
            return True
        now = time.monotonic()
        if now - last_click < 1.0:
            return False
        for key, node in t.items():
            if key == TITLE or TITLE in key or "タブ 2" in key:
                last_click = now
                physical_type("", node, click=True)
                return False
        return False

    until(
        try_open,
        timeout=15.0,
        message=f"could not open extension app tab ({TITLE!r} / {BUTTON!r}); tree={list(screen.tree(child.pid).keys())}",
    )


def verify_pty_alive(url, cookie, third_party_terminal, terminal, expected_run_id, marker):
    st = pane_status(url, cookie, terminal["pane_id"])
    assert st["status"] == "running" and st["run_id"] == expected_run_id, st
    output(third_party_terminal, terminal, f"echo {marker}\r")
    terminal_output(url, cookie, terminal, marker)


def run_extension_case(desktop_bin: Path, screen, root: Path, execution, name: str, check_unauth: bool):
    with ExitStack() as stack:
        root.mkdir(mode=0o700)
        home = root / "home"
        home.mkdir(mode=0o700)
        project = root / "project"
        env = {
            "PATH": "/usr/bin:/bin",
            "HOME": str(home),
            "TMPDIR": str(root),
            "LANG": "C.UTF-8",
        }
        extension_id = "wsl-" + name
        prepare_project(project, execution, extension_id, env)
        _, url, token = stack.enter_context(fixture.server(root / "state", env, home))

        if check_unauth:
            code_get, _, _ = fixture.http(url, "GET", "/api/v1/extensions")
            assert code_get == 401, f"unauth GET /api/v1/extensions expected 401, got {code_get}"
            code_post, _, _ = fixture.http(url, "POST", "/api/v1/extensions/reload")
            assert code_post == 401, f"unauth POST /api/v1/extensions/reload expected 401, got {code_post}"
            print("unauth extension API: GET=401 POST reload=401", flush=True)

        third_party_terminal, terminal = pane(stack, url, token, project)
        workspace = terminal["workspace_id"]
        cookie = login(url, token)
        pty_run_id = pane_status(url, cookie, terminal["pane_id"])["run_id"]
        assert pty_run_id, "expected running PTY run_id"

        sock = with_socket(url, cookie)
        stack.callback(sock.socket.close)
        operator = Operator(url, cookie, sock)
        operator.app(workspace, {"kind": "set_project", "workspace_id": workspace, "project_dir": str(project)})
        operator.call("POST", "extensions/reload")
        try:
            fixture.until(lambda: operator.extension(extension_id))
        except AssertionError as err:
            raise AssertionError(f"extension {extension_id!r} not found: {operator.call('GET', 'extensions')}") from err

        # Pre-approval: pending and not started
        row = operator.extension(extension_id)
        assert row["decision"] == "pending" and row["run_id"] is None, row

        # Approve and create main app
        operator.change(
            "extensions",
            {"key": row["key"], "digest": row["digest"], "change": {"kind": "approve"}},
        )
        until(
            lambda: (operator.extension(extension_id) or {}).get("run_id") is not None,
            timeout=15.0,
            message=f"extension {extension_id!r} run_id did not appear: {operator.extension(extension_id)}",
        )
        row = active_registration(operator.extension(extension_id))
        initial_run_id = row["run_id"]

        last_create_state = None

        def create_app():
            nonlocal last_create_state
            cat = operator.call("POST", "apps/catalog", {"workspace_id": workspace})
            cand = next(
                (e for e in cat["candidates"] if e["selection"]["extension_key"] == row["key"] and e["main"]["available"]),
                None,
            )
            if not cand:
                last_create_state = ("no_cand", cat, operator.extension(extension_id))
                return False
            op_id = str(uuid.uuid4())
            operator.call(
                "POST",
                "apps/change",
                {
                    "operation_id": op_id,
                    "expected_revision": cat["source_revision"],
                    "change": {
                        "kind": "create",
                        "label": TITLE,
                        "workspace_id": workspace,
                        "selection": cand["selection"],
                    },
                },
                status=202,
            )
            res = until(
                lambda: (
                    v := operator.call("POST", "apps/operation", {"operation_id": op_id}),
                    v if v["status"] not in ("queued", "running") else None,
                )[1],
                timeout=10.0,
                message="apps/change operation did not finish",
            )
            if res["status"] == "rejected" and res.get("error") == "conflict":
                last_create_state = ("conflict", cat, res)
                return False
            assert res["status"] == "succeeded", res
            return res

        try:
            until(create_app, timeout=15.0)
        except AssertionError as err:
            raise AssertionError(f"could not create extension app: {last_create_state!r}") from err

        observer = stack.enter_context(trace_browser(url))
        observer.RequestHandlerClass = ExtensionTrace
        observer.action_gate = None
        observer.idle_timeout = 35

        # Session 1: login -> open app -> count 0 -> increment -> count 1 -> clean close
        with window(desktop_bin, observer.url) as child:
            login_adopted_vue(screen, child, token)
            observe_webkit_helpers(child.pid)
            open_extension_app(screen, child)
            positive(screen, child, 0)
            increment(screen, child, 0)
            positive(screen, child, 1)
            close_webview(screen, child)

        # Verify separate-session real PTY continues after first close
        verify_pty_alive(url, cookie, third_party_terminal, terminal, pty_run_id, f"WSL_EXT_{name.upper()}_ALIVE_1")
        assert operator.extension(extension_id)["run_id"] == initial_run_id

        # Session 2: relaunch -> re-login -> persisted count 1 -> hold stale action -> disable -> 404/409 -> clean close
        with window(desktop_bin, observer.url) as child:
            login_adopted_vue(screen, child, token)
            observe_webkit_helpers(child.pid)
            open_extension_app(screen, child)
            positive(screen, child, 1)

            gate = observer.action_gate = HeldAction()
            try:
                increment(screen, child, 1)
                assert gate.seen.wait(5), "real WebKit action was not captured by ExtensionTrace"
                operator.change(
                    "extensions",
                    {
                        "key": row["key"],
                        "digest": row["digest"],
                        "change": {"kind": "enabled", "enabled": False},
                    },
                )
                # UI reflects disable ("増やす" disappears) and API run_id becomes None
                screen.observe(child.pid, WINDOW, absent=(BUTTON,))
                fixture.until(lambda: operator.extension(extension_id)["run_id"] is None)
                disabled_row = operator.extension(extension_id)
                assert disabled_row["disabled_by_user"] is True and disabled_row["run_id"] is None, disabled_row
            finally:
                gate.release.set()

            assert gate.completed.wait(5), "server did not answer delayed stale-run action"
            assert gate.status in (404, 409), f"expected 404/409 for stale run action, got {gate.status}"
            print(f"{name}: count 0->1, persist=1, disable stale-run action HTTP {gate.status}", flush=True)
            close_webview(screen, child)

        # Verify soda server and separate-session real PTY remain alive after final close
        verify_pty_alive(url, cookie, third_party_terminal, terminal, pty_run_id, f"WSL_EXT_{name.upper()}_ALIVE_2")


def run_xvfb_mode(soda_bin: Path, desktop_bin: Path, rust_ext: Path, node_bin: str, js_ext: Path):
    require_wsl_env()
    fixture.binary = str(soda_bin)
    with tempfile.TemporaryDirectory(prefix="soda-wsl-ext-xvfb-") as tmp:
        root = Path(tmp)
        os.chmod(root, 0o700)
        apply_isolated_gui_env(root)
        screen = gui.Screen()
        run_extension_case(
            desktop_bin,
            screen,
            root / "rust",
            {"kind": "native", "program": str(rust_ext), "args": []},
            "rust",
            check_unauth=True,
        )
        run_extension_case(
            desktop_bin,
            screen,
            root / "node",
            {"kind": "javascript", "node": str(node_bin), "script": str(js_ext), "args": []},
            "node",
            check_unauth=False,
        )
    print("PASS: WSL2 xvfb extension WebView E2E (Rust + Node.js)", flush=True)


def run_wslg_mode(soda_bin: Path, desktop_bin: Path, rust_ext: Path):
    require_wsl_env()
    fixture.binary = str(soda_bin)
    display = os.environ.get("DISPLAY", "")
    assert display.startswith(":"), f"expected local WSLg DISPLAY=:N, got {display!r}"
    with tempfile.TemporaryDirectory(prefix="soda-wsl-ext-wslg-") as tmp:
        root = Path(tmp)
        os.chmod(root, 0o700)
        apply_isolated_gui_env(root)
        screen = gui.Screen()

        with ExitStack() as stack:
            srv_root = root / "srv"
            srv_root.mkdir(mode=0o700)
            home = srv_root / "home"
            home.mkdir(mode=0o700)
            project = srv_root / "project"
            env = {
                "PATH": "/usr/bin:/bin",
                "HOME": str(home),
                "TMPDIR": str(srv_root),
                "LANG": "C.UTF-8",
            }
            extension_id = "wslg-rust"
            prepare_project(project, {"kind": "native", "program": str(rust_ext), "args": []}, extension_id, env)
            _, url, token = stack.enter_context(fixture.server(srv_root / "state", env, home))
            third_party_terminal, terminal = pane(stack, url, token, project)
            workspace = terminal["workspace_id"]
            cookie = login(url, token)
            pty_run_id = pane_status(url, cookie, terminal["pane_id"])["run_id"]
            sock = with_socket(url, cookie)
            stack.callback(sock.socket.close)
            operator = Operator(url, cookie, sock)
            operator.app(workspace, {"kind": "set_project", "workspace_id": workspace, "project_dir": str(project)})
            operator.call("POST", "extensions/reload")
            fixture.until(lambda: operator.extension(extension_id))
            row = operator.extension(extension_id)
            operator.change("extensions", {"key": row["key"], "digest": row["digest"], "change": {"kind": "approve"}})
            until(
            lambda: (operator.extension(extension_id) or {}).get("run_id") is not None,
            timeout=15.0,
            message=f"extension {extension_id!r} run_id did not appear: {operator.extension(extension_id)}",
        )
            approved_run_id = operator.extension(extension_id)["run_id"]

            with window(desktop_bin, url) as child:
                screen.observe(child.pid, WINDOW, "ログイン", "閉じる")
                observe_webkit_helpers(child.pid)
                close_webview(screen, child)

            # Approved extension and real PTY remain alive after WSLg window close
            after_row = operator.extension(extension_id)
            assert after_row["run_id"] == approved_run_id, after_row
            verify_pty_alive(url, cookie, third_party_terminal, terminal, pty_run_id, "WSLG_EXT_ALIVE")
    print(f"PASS: WSLg live DISPLAY={display} extension WebView launch/AT-SPI/close/continuity", flush=True)


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser()
    parser.add_argument("--mode", choices=("xvfb", "wslg"), required=True)
    args = parser.parse_args()

    soda_bin = ROOT / "target/release/soda"
    desktop_bin = ROOT / "target/release/soda-desktop-webview"
    rust_ext = ROOT / "target/release/examples/app"
    js_ext = ROOT / "packages/extension-sdk/examples/app.mjs"
    node_bin = shutil.which("node")
    assert soda_bin.is_file(), f"missing {soda_bin}"
    assert desktop_bin.is_file(), f"missing {desktop_bin}"
    assert rust_ext.is_file(), f"missing {rust_ext}"
    assert js_ext.is_file(), f"missing {js_ext}"
    assert node_bin, "node binary not found"

    if args.mode == "xvfb":
        run_xvfb_mode(soda_bin, desktop_bin, rust_ext, node_bin, js_ext)
    else:
        run_wslg_mode(soda_bin, desktop_bin, rust_ext)


if __name__ == "__main__":
    main()
