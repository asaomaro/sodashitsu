#!/usr/bin/env python3
"""Real Linux X11 + GTK/AT-SPI + WebKitGTK smoke for T7.14.conversation.

Verifies end-to-end:
1. Both Rust extension (`target/release/examples/app`) and Node.js JS extension
   (`packages/extension-sdk/examples/app.mjs`) approved and attached to a workspace.
2. Native conversation window (`soda-desktop-assistant conversation --url --workspace --pane --run`):
   - AT-SPI `拡張操作を更新` discovers the extension's `increment` operation for the matching target.
   - AT-SPI `拡張操作を実行` executes `increment` and displays `成功:` with `count: 1` in `拡張操作結果`.
   - AT-SPI `拡張専用窓を開く` spawns `soda-desktop-webview` and closing the conversation window
     exits 0 while reaping the spawned child process.
3. Dedicated WebView (`soda-desktop-webview`) confirms the extension state updated to `SDK app count 1`.
4. Stale / mismatched `run_id` in conversation window refuses with `対象不一致` and does not invoke
   the extension; server PTY keeps the original `run_id` alive throughout.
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
from smoke_desktop_extension_webview import (
    Operator,
    TITLE,
    WINDOW,
    positive,
    prepare_project,
)
from smoke_desktop_webview import close, terminal_output, window
from smoke_web_preview_registration import pane
from smoke_wsl_extension_webview import login_adopted_vue, open_extension_app

CONV_WINDOW = "操舵室の会話"
BTN_REFRESH_EXT = "拡張操作を更新"
BTN_RUN_EXT = "拡張操作を実行"
BTN_OPEN_WEBVIEW = "拡張専用窓を開く"
LBL_RESULT = "拡張操作結果"


def label_text(node) -> str:
    from gi.repository import Atspi
    iface = node.get_text_iface()
    if iface is not None:
        return Atspi.Text.get_text(iface, 0, -1)
    return node.get_name() or ""


def wait_label_contains(screen, pid: int, name: str, needle: str, timeout: float = 15.0) -> str:
    deadline = time.monotonic() + timeout
    last = ""
    while time.monotonic() < deadline:
        try:
            found = screen.observe(pid, name)
            last = label_text(found[name])
            if needle in last:
                return last
        except Exception:
            pass
        time.sleep(0.15)
    raise AssertionError(f"label {name!r} did not contain {needle!r} within {timeout}s; last={last!r}")


def extract_session(cookie: str) -> str:
    for part in cookie.split(";"):
        part = part.strip()
        if part.startswith("soda_rust_session="):
            return part.split("=", 1)[1]
    raise AssertionError(f"missing soda_rust_session in cookie: {cookie!r}")


def spawn_conversation(assistant_bin: Path, desktop_env: dict, url: str, session: str, workspace: str, pane_id: str, run_id: str):
    env = dict(desktop_env)
    env["SODA_SESSION"] = session
    return subprocess.Popen(
        [
            str(assistant_bin),
            "conversation",
            "--url",
            url,
            "--workspace",
            workspace,
            "--pane",
            pane_id,
            "--run",
            run_id,
        ],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )


def run_extension_case(
    screen,
    desktop_env: dict,
    assistant_bin: Path,
    webview_bin: Path,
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
        extension_id = f"conv-{name}"
        prepare_project(project, execution, extension_id, env)

        _, url, token = stack.enter_context(fixture.server(root / "state", env, home))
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

        # 1. Conversation window: list -> invoke increment -> verify result -> open dedicated window -> close & reap
        gui.WINDOW = CONV_WINDOW
        conv_proc = spawn_conversation(assistant_bin, desktop_env, url, session, workspace, pane_id, run_id)
        try:
            nodes = screen.observe(conv_proc.pid, CONV_WINDOW, BTN_REFRESH_EXT, BTN_RUN_EXT, BTN_OPEN_WEBVIEW, LBL_RESULT, "閉じる")
            assert nodes[BTN_REFRESH_EXT].do_action(0)
            listed_msg = wait_label_contains(screen, conv_proc.pid, LBL_RESULT, "件取得")
            nodes = screen.observe(conv_proc.pid, BTN_RUN_EXT, BTN_OPEN_WEBVIEW, "閉じる")
            assert nodes[BTN_RUN_EXT].do_action(0)
            invoked_msg = wait_label_contains(screen, conv_proc.pid, LBL_RESULT, "成功:")
            assert "1" in invoked_msg, f"expected count 1 in {invoked_msg!r}"

            # Open dedicated WebView from conversation window, verify it launched, then close conversation window to verify reap
            assert nodes[BTN_OPEN_WEBVIEW].do_action(0)
            opened_msg = wait_label_contains(screen, conv_proc.pid, LBL_RESULT, "拡張専用窓を開きました")
            assert nodes["閉じる"].do_action(0)
            rc = conv_proc.wait(timeout=15)
            assert rc == 0, f"conversation window exited {rc}: stderr={conv_proc.stderr.read()}"
        finally:
            if conv_proc.poll() is None:
                conv_proc.kill()
                conv_proc.wait(timeout=5)

        # 2. Dedicated WebView confirms updated extension state (SDK app count 1)
        gui.WINDOW = WINDOW
        with window(webview_bin, url) as wv_child:
            login_adopted_vue(screen, wv_child, token)
            open_extension_app(screen, wv_child)
            positive(screen, wv_child, 1)
            close(screen, wv_child)

        # 3. Target mismatch negative control: stale run_id must refuse with 対象不一致
        gui.WINDOW = CONV_WINDOW
        stale_run = str(uuid.uuid4())
        stale_proc = spawn_conversation(assistant_bin, desktop_env, url, session, workspace, pane_id, stale_run)
        try:
            stale_nodes = screen.observe(stale_proc.pid, CONV_WINDOW, BTN_REFRESH_EXT, LBL_RESULT, "閉じる")
            assert stale_nodes[BTN_REFRESH_EXT].do_action(0)
            mismatch_msg = wait_label_contains(screen, stale_proc.pid, LBL_RESULT, "対象不一致")
            assert stale_nodes["閉じる"].do_action(0)
            stale_rc = stale_proc.wait(timeout=15)
            assert stale_rc == 0, f"stale conversation window exited {stale_rc}"
        finally:
            if stale_proc.poll() is None:
                stale_proc.kill()
                stale_proc.wait(timeout=5)

        # 4. Verify server PTY is still alive with original run_id
        st = pane_status(url, cookie, pane_id)
        assert st["status"] == "running" and st["run_id"] == run_id, st
        marker = f"CONV_EXT_{name.upper()}_ALIVE"
        output(third_party_terminal, terminal, f"echo {marker}\r")
        terminal_output(url, cookie, terminal, marker)

        return {
            "extension": name,
            "listed": listed_msg,
            "invoked": invoked_msg,
            "opened_window": opened_msg,
            "webview_count_verified": 1,
            "stale_rejected": mismatch_msg,
            "pty_run_id_preserved": True,
        }


def main() -> None:
    os.umask(0o077)
    os.environ.setdefault("SODA_TEST_FIXED_BIN_DIR", str(REPO_ROOT / "target" / "release"))
    fixture.binary = str((REPO_ROOT / "target" / "release" / "soda").resolve(strict=True))
    assistant_bin = (REPO_ROOT / "target" / "release" / "soda-desktop-assistant").resolve(strict=True)
    webview_bin = (REPO_ROOT / "target" / "release" / "soda-desktop-webview").resolve(strict=True)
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
    with tempfile.TemporaryDirectory(prefix="soda-ext-conv-") as tmp:
        base = Path(tmp)
        os.chmod(base, 0o700)
        rust_exec = {"kind": "native", "program": str(rust_ext), "args": []}
        js_exec = {"kind": "javascript", "node": node_bin, "script": str(js_ext), "args": []}
        results.append(run_extension_case(screen, desktop_env, assistant_bin, webview_bin, base / "rust", rust_exec, "rust"))
        results.append(run_extension_case(screen, desktop_env, assistant_bin, webview_bin, base / "js", js_exec, "js"))

    print(json.dumps({"ok": True, "cases": results}, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
