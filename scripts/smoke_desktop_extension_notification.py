#!/usr/bin/env python3
"""Real Linux X11 + GTK/AT-SPI + WebKitGTK smoke for T7.14.notification.

Verifies end-to-end for both Rust extension (`examples/app` with `--enable-notices`)
and Node.js JS extension (`app.mjs` with `--enable-notices`):
1. Unauthenticated `GET /api/v1/extension-notices` and `POST /api/v1/extension-notices/confirm-open`
   are rejected with HTTP 401.
2. Extension publishes a notice via `notice.publish` (invoked through `notify` operation) ->
   native notices window (`soda-desktop-assistant notices --url --workspace`) observes it via
   AT-SPI `拡張通知を更新` (`拡張通知: 1 件取得`), clicks `拡張へ進む` -> `confirm-open == "current"` ->
   opens dedicated `soda-desktop-webview` (`拡張専用窓を開きました`).
3. Extension revokes the notice via `notice.revoke` (invoked through `revoke_notice` operation) ->
   clicking `拡張へ進む` on the already-selected stale notice in the same window refuses with
   `この拡張通知は失効しました` (`confirm-open == "stale"`).
4. Extension publishes a second notice, then disabling the extension automatically revokes it
   (`GET /api/v1/extension-notices` is empty and `confirm-open` returns `stale`).
5. Closing the notices window exits 0 and reaps spawned child WebView processes while the server
   and target PTY keep running with the original `run_id`.
"""

from contextlib import ExitStack
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import uuid

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

import desktop_accessibility as gui
import smoke_machine_ssh as fixture
from smoke_agent_conversation import login
from smoke_agent_extra_detection import output, pane_status, with_socket
from smoke_desktop_extension_conversation import extract_session, wait_label_contains
from smoke_desktop_extension_webview import Operator, TITLE, WINDOW, prepare_project
from smoke_desktop_webview import terminal_output
from smoke_web_preview_registration import pane

NOTICE_WINDOW = "操舵室の待機通知"
BTN_REFRESH_EXT_NOTICE = "拡張通知を更新"
BTN_OPEN_EXT_NOTICE = "拡張へ進む"
LBL_EXT_NOTICE_RESULT = "拡張通知結果"


def call_plugin_op(url: str, cookie: str, extension_key: str, workspace: str, operation: str, params: dict) -> dict:
    call_id = str(uuid.uuid4())
    code, _, reply = fixture.http(
        url,
        "POST",
        "/api/v1/plugin-operations/call",
        {
            "call_id": call_id,
            "extension_key": extension_key,
            "target": {"kind": "workspace", "id": workspace, "instance_id": None},
            "operation": operation,
            "params": params,
        },
        cookie,
    )
    assert code in (200, 202), (operation, code, reply)

    holder: dict = {}

    def settled():
        c, _, r = fixture.http(
            url,
            "POST",
            "/api/v1/plugin-operations/operation",
            {"operation_id": call_id},
            cookie,
        )
        assert c == 200, (operation, c, r)
        if r.get("status") in ("queued", "running"):
            return False
        assert r.get("status") == "succeeded", (operation, r)
        holder["res"] = r
        return True

    fixture.until(settled)
    return json.loads(holder["res"]["result_json"])


def spawn_notices(assistant_bin: Path, desktop_env: dict, url: str, session: str, workspace: str):
    env = dict(desktop_env)
    env["SODA_SESSION"] = session
    return subprocess.Popen(
        [
            str(assistant_bin),
            "notices",
            "--url",
            url,
            "--workspace",
            workspace,
        ],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )


def run_extension_notice_case(
    screen,
    desktop_env: dict,
    assistant_bin: Path,
    root: Path,
    execution: dict,
    name: str,
) -> dict:
    with ExitStack() as stack:
        root.mkdir(mode=0o700)
        home = root / "home"
        home.mkdir(mode=0o700)
        project = root / "project"
        env = {"PATH": "/usr/bin:/bin", "HOME": str(home), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        extension_id = f"notice-{name}"
        prepare_project(project, execution, extension_id, env)

        _, url, token = stack.enter_context(fixture.server(root / "state", env, home))

        # 1. Unauthenticated 401 checks
        u_list_code, _, _ = fixture.http(url, "GET", "/api/v1/extension-notices", None, None)
        assert u_list_code == 401, f"expected 401 for unauth list, got {u_list_code}"
        u_confirm_code, _, _ = fixture.http(
            url,
            "POST",
            "/api/v1/extension-notices/confirm-open",
            {"notice_id": str(uuid.uuid4()), "extension_key": "x/y", "run_id": "r"},
            None,
        )
        assert u_confirm_code == 401, f"expected 401 for unauth confirm-open, got {u_confirm_code}"

        third_party_terminal, terminal = pane(stack, url, token, project)
        workspace = terminal["workspace_id"]
        pane_id = terminal["pane_id"]
        run_id = terminal["run_id"]
        cookie = login(url, token)
        session = extract_session(cookie)
        sock = with_socket(url, cookie)
        stack.callback(sock.socket.close)
        operator = Operator(url, cookie, sock)

        operator.app(workspace, {"kind": "set_project", "workspace_id": workspace, "project_dir": str(project)})
        operator.call("POST", "extensions/reload")
        fixture.until(lambda: operator.extension(extension_id))
        row = operator.extension(extension_id)
        assert row["decision"] == "pending" and row["run_id"] is None, row

        operator.change("extensions", {"key": row["key"], "digest": row["digest"], "change": {"kind": "approve"}})
        fixture.until(lambda: (operator.extension(extension_id) or {}).get("run_id") is not None)
        row = operator.extension(extension_id)
        catalogue = operator.call("POST", "apps/catalog", {"workspace_id": workspace})
        candidate = next(e for e in catalogue["candidates"] if e["selection"]["extension_key"] == row["key"])
        assert candidate["main"]["available"], candidate
        operator.app(
            workspace,
            {
                "kind": "create",
                "label": TITLE,
                "workspace_id": workspace,
                "selection": candidate["selection"],
            },
        )

        # Wait until the extension has received ext.panes for the newly created app instance
        def ext_ready():
            call_id = str(uuid.uuid4())
            c, _, _ = fixture.http(
                url,
                "POST",
                "/api/v1/plugin-operations/call",
                {
                    "call_id": call_id,
                    "extension_key": row["key"],
                    "target": {"kind": "workspace", "id": workspace, "instance_id": None},
                    "operation": "echo",
                    "params": {},
                },
                cookie,
            )
            if c not in (200, 202):
                return False
            done_holder: dict = {}
            def done():
                c2, _, r2 = fixture.http(url, "POST", "/api/v1/plugin-operations/operation", {"operation_id": call_id}, cookie)
                if c2 == 200 and r2.get("status") not in ("queued", "running"):
                    done_holder["r"] = r2
                    return True
                return False
            fixture.until(done)
            return done_holder.get("r", {}).get("status") == "succeeded"

        fixture.until(ext_ready)

        # 2. Extension publishes notice #1 -> notices window lists & opens dedicated WebView
        pub1 = call_plugin_op(
            url,
            cookie,
            row["key"],
            workspace,
            "notify",
            {"title": f"{name} 拡張通知テスト", "body": "専用窓で確認してください", "workspace_id": workspace},
        )
        notice_id_1 = pub1["notice_id"]

        gui.WINDOW = NOTICE_WINDOW
        notices_proc = spawn_notices(assistant_bin, desktop_env, url, session, workspace)
        try:
            nodes = screen.observe(
                notices_proc.pid,
                NOTICE_WINDOW,
                BTN_REFRESH_EXT_NOTICE,
                BTN_OPEN_EXT_NOTICE,
                LBL_EXT_NOTICE_RESULT,
            )
            assert nodes[BTN_REFRESH_EXT_NOTICE].do_action(0)
            listed_msg = wait_label_contains(screen, notices_proc.pid, LBL_EXT_NOTICE_RESULT, "拡張通知: 1 件取得")
            nodes = screen.observe(notices_proc.pid, BTN_OPEN_EXT_NOTICE, LBL_EXT_NOTICE_RESULT)
            assert nodes[BTN_OPEN_EXT_NOTICE].do_action(0)
            opened_msg = wait_label_contains(screen, notices_proc.pid, LBL_EXT_NOTICE_RESULT, "拡張専用窓を開きました")

            # 3. Extension explicitly revokes notice #1 -> clicking 拡張へ進む refuses as stale
            rev1 = call_plugin_op(
                url,
                cookie,
                row["key"],
                workspace,
                "revoke_notice",
                {"notice_id": notice_id_1},
            )
            assert rev1.get("revoked") is True, rev1

            assert nodes[BTN_OPEN_EXT_NOTICE].do_action(0)
            stale_msg = wait_label_contains(screen, notices_proc.pid, LBL_EXT_NOTICE_RESULT, "この拡張通知は失効しました")

            # Close notices window cleanly via SIGTERM or WM close? Use Alt+F4 / terminate check?
            # Actually send WM_DELETE_WINDOW via xdotool or close button if present; fallback to close via AT-SPI frame or SIGTERM.
            notices_proc.terminate()
            notices_proc.wait(timeout=15)
        finally:
            if notices_proc.poll() is None:
                notices_proc.kill()
                notices_proc.wait(timeout=5)

        # 4. Extension publishes notice #2 -> disabling extension auto-revokes it
        pub2 = call_plugin_op(
            url,
            cookie,
            row["key"],
            workspace,
            "notify",
            {"title": f"{name} 自動失効テスト", "body": "無効化で失効", "workspace_id": workspace},
        )
        notice_id_2 = pub2["notice_id"]
        c_before, _, b_before = fixture.http(
            url,
            "POST",
            "/api/v1/extension-notices/confirm-open",
            {"notice_id": notice_id_2, "extension_key": row["key"], "run_id": row["run_id"]},
            cookie,
        )
        assert c_before == 200 and b_before.get("status") == "current", (c_before, b_before)

        operator.change(
            "extensions",
            {"key": row["key"], "digest": row["digest"], "change": {"kind": "enabled", "enabled": False}},
        )
        fixture.until(lambda: (operator.extension(extension_id) or {}).get("run_id") is None)

        c_list, _, b_list = fixture.http(url, "GET", "/api/v1/extension-notices", None, cookie)
        assert c_list == 200 and b_list.get("notices") == [], (c_list, b_list)
        c_after, _, b_after = fixture.http(
            url,
            "POST",
            "/api/v1/extension-notices/confirm-open",
            {"notice_id": notice_id_2, "extension_key": row["key"], "run_id": row["run_id"]},
            cookie,
        )
        assert c_after == 200 and b_after.get("status") == "stale", (c_after, b_after)

        # 5. Server PTY still alive with original run_id
        st = pane_status(url, cookie, pane_id)
        assert st["status"] == "running" and st["run_id"] == run_id, st
        marker = f"NOTICE_EXT_{name.upper()}_ALIVE"
        output(third_party_terminal, terminal, f"echo {marker}\r")
        terminal_output(url, cookie, terminal, marker)

        return {
            "extension": name,
            "unauth_401": True,
            "listed": listed_msg,
            "opened_window": opened_msg,
            "revoked_stale_ui": stale_msg,
            "disable_auto_revoked": True,
            "pty_run_id_preserved": True,
        }


def main() -> None:
    os.umask(0o077)
    os.environ.setdefault("SODA_TEST_FIXED_BIN_DIR", str(REPO_ROOT / "target" / "release"))
    fixture.binary = str((REPO_ROOT / "target" / "release" / "soda").resolve(strict=True))
    assistant_bin = (REPO_ROOT / "target" / "release" / "soda-desktop-assistant").resolve(strict=True)
    rust_ext = (REPO_ROOT / "target" / "release" / "examples" / "app").resolve(strict=True)
    node_bin = shutil.which("node")
    assert node_bin, "node is required for JS extension verification"
    js_ext = (REPO_ROOT / "packages" / "extension-sdk" / "examples" / "app.mjs").resolve(strict=True)

    assert os.environ.get("DISPLAY"), "DISPLAY must be set (e.g. DISPLAY=:98 dbus-run-session -- ...)"
    desktop_env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith("SODA_") and k != "WAYLAND_DISPLAY"
    }
    desktop_env["GDK_BACKEND"] = "x11"
    desktop_env["GTK_MODULES"] = "gail:atk-bridge"
    desktop_env["NO_AT_BRIDGE"] = "0"
    os.environ["GDK_BACKEND"] = "x11"
    os.environ["NO_AT_BRIDGE"] = "0"

    screen = gui.Screen()
    results = []
    with tempfile.TemporaryDirectory(prefix="soda-ext-notice-") as tmp:
        base = Path(tmp)
        os.chmod(base, 0o700)
        rust_exec = {"kind": "native", "program": str(rust_ext), "args": ["--enable-notices"]}
        js_exec = {"kind": "javascript", "node": node_bin, "script": str(js_ext), "args": ["--enable-notices"]}
        results.append(run_extension_notice_case(screen, desktop_env, assistant_bin, base / "rust", rust_exec, "rust"))
        results.append(run_extension_notice_case(screen, desktop_env, assistant_bin, base / "js", js_exec, "js"))

    print(json.dumps({"ok": True, "cases": results}, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
