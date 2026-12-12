#!/usr/bin/env python3
"""Real WSLg (DISPLAY=:0, GDK_BACKEND=x11) E2E verification for T10.01.linux-wsl:
- Isolated release soda + soda-desktop-assistant on live WSLg XWayland
- Isolated HOME / XDG_CONFIG_HOME / XDG_STATE_HOME / XDG_DATA_HOME (0700, umask 077)
- Unauthenticated POST /api/v1/workspaces -> 401
- All 7 native GTK windows observed via AT-SPI, connected ready-state verified on the 4 server-connected windows,
  closed normally via "閉じる" (exit 0), and server + same-run PTY continuity verified afterwards:
  1. portrait ("操舵室の立ち絵")
  2. portrait --live --url <URL> ("操舵室の立ち絵", Atspi.Text on "立ち絵の状態" == post-connection text)
  3. settings ("操舵室の設定")
  4. notices --url <URL> --workspace <W> ("操舵室の待機通知", "入力待ち 0件")
  5. conversation --url <URL> --workspace <W> --pane <P> --run <R> ("操舵室の会話", "現在の会話はありません")
  6. reminders --url <URL> ("リマインダー", "予約", "届いたお知らせ", sensitive "新しい予約", "接続中")
  7. screenshot ("操舵室のスクリーンショット", "取得")
"""
from contextlib import ExitStack
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

SCRIPTS_DIR = Path(__file__).resolve().parent
ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

import desktop_accessibility as gui
from smoke_wsl_desktop_webview import http_json, start_soda, until


def node_text(node) -> str:
    try:
        iface = node.get_text_iface()
        if iface is None:
            return ""
        return Atspi.Text.get_text(iface, 0, -1)
    except Exception:
        return ""


def close_assistant_window(screen, child, title: str):
    gui.WINDOW = title
    close_btn = screen.observe(child.pid, title, "閉じる")["閉じる"]
    assert close_btn.do_action(0), f"failed to invoke 閉じる on {title!r}"
    rc = child.wait(timeout=8)
    assert rc == 0, f"{title!r} exited with {rc}, expected 0"
    until(lambda: title not in screen.tree(child.pid), timeout=8.0, message=f"{title!r} still in AT-SPI tree")


def launch_assistant(assistant_bin: Path, args: list[str], base_env: dict[str, str], session: str | None = None):
    env = dict(base_env)
    if session is not None:
        env["SODA_SESSION"] = session
    else:
        env.pop("SODA_SESSION", None)
    return subprocess.Popen(
        [str(assistant_bin), *args],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )


def main():
    os.umask(0o077)
    bin_dir = Path(os.environ.get("SODA_TEST_FIXED_BIN_DIR", str(ROOT / "target/release")))
    soda_bin = Path(os.environ.get("SODA_BIN", str(bin_dir / "soda"))).resolve(strict=True)
    assistant_bin = Path(
        os.environ.get("SODA_DESKTOP_ASSISTANT_BIN", str(bin_dir / "soda-desktop-assistant"))
    ).resolve(strict=True)

    assert os.environ.get("DISPLAY"), "DISPLAY must be set on real WSLg"
    assert os.environ.get("WSL_INTEROP") or os.environ.get("WSL_DISTRO_NAME"), (
        "WSL_INTEROP or WSL_DISTRO_NAME must be set to verify WSLg environment"
    )
    os.environ["GDK_BACKEND"] = "x11"
    os.environ["NO_AT_BRIDGE"] = "0"

    screen = gui.Screen()

    with tempfile.TemporaryDirectory(prefix="soda-wsl-assistant-smoke-") as tmp, ExitStack() as stack:
        root = Path(tmp)
        state_dir = root / "soda-state"
        soda_home = root / "soda-home"
        work_dir = root / "work"
        app_home = root / "app-home"
        app_cfg = root / "app-xdg-config"
        app_state = root / "app-xdg-state"
        app_data = root / "app-xdg-data"
        for d in (state_dir, soda_home, work_dir, app_home, app_cfg, app_state, app_data):
            d.mkdir(mode=0o700, exist_ok=True)

        # Start isolated release soda & verify unauthenticated 401
        soda_proc, url, token = start_soda(soda_bin, state_dir, soda_home)
        stack.callback(
            lambda: (soda_proc.terminate(), soda_proc.wait(timeout=5)) if soda_proc.poll() is None else None
        )

        unauth_status, _, _ = http_json(url, "/api/v1/workspaces", method="POST", body={"cwd": str(work_dir)})
        assert unauth_status == 401, f"expected 401 for unauth workspace create, got {unauth_status}"

        # Login & create workspace + bash PTY pane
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

        # Isolated env for soda-desktop-assistant (never touches real user HOME/XDG)
        app_env = {k: v for k, v in os.environ.items() if not k.startswith("SODA_")}
        app_env.update(
            {
                "HOME": str(app_home),
                "XDG_CONFIG_HOME": str(app_cfg),
                "XDG_STATE_HOME": str(app_state),
                "XDG_DATA_HOME": str(app_data),
                "GDK_BACKEND": "x11",
                "NO_AT_BRIDGE": "0",
            }
        )

        # 1. portrait
        gui.WINDOW = "操舵室の立ち絵"
        p = launch_assistant(assistant_bin, ["portrait"], app_env)
        try:
            screen.observe(p.pid, "操舵室の立ち絵", "閉じる")
            close_assistant_window(screen, p, "操舵室の立ち絵")
        finally:
            if p.poll() is None:
                p.kill()
                p.wait(timeout=3)

        # 2. portrait --live --url <URL> (verify Atspi.Text on "立ち絵の状態" reaches post-connection state)
        gui.WINDOW = "操舵室の立ち絵"
        p = launch_assistant(assistant_bin, ["portrait", "--live", "--url", url], app_env, session=session)
        try:
            last_live = ""

            def live_connected():
                nonlocal last_live
                t = screen.tree(p.pid)
                node = t.get("立ち絵の状態")
                if node is None:
                    return None
                txt = node_text(node).strip()
                last_live = txt
                if txt and txt not in ("接続中", "認証が必要です", "接続が切断されました"):
                    return txt
                return None

            live_state = until(
                live_connected,
                timeout=15.0,
                message=f"portrait --live did not reach connected state (last={last_live!r})",
            )
            assert "認証" not in live_state and "切断" not in live_state, f"unexpected live portrait state: {live_state!r}"
            close_assistant_window(screen, p, "操舵室の立ち絵")
        finally:
            if p.poll() is None:
                p.kill()
                p.wait(timeout=3)

        # 3. settings
        gui.WINDOW = "操舵室の設定"
        p = launch_assistant(assistant_bin, ["settings"], app_env)
        try:
            screen.observe(p.pid, "操舵室の設定", "閉じる")
            close_assistant_window(screen, p, "操舵室の設定")
        finally:
            if p.poll() is None:
                p.kill()
                p.wait(timeout=3)

        # 4. notices --url <URL> --workspace <W>
        gui.WINDOW = "操舵室の待機通知"
        p = launch_assistant(assistant_bin, ["notices", "--url", url, "--workspace", ws_id], app_env, session=session)
        try:
            screen.observe(
                p.pid,
                "操舵室の待機通知",
                "入力待ち 0件",
                "閉じる",
                absent=("接続中", "認証が必要です", "接続が切断されました"),
            )
            close_assistant_window(screen, p, "操舵室の待機通知")
        finally:
            if p.poll() is None:
                p.kill()
                p.wait(timeout=3)

        # 5. conversation --url <URL> --workspace <W> --pane <P> --run <R>
        gui.WINDOW = "操舵室の会話"
        p = launch_assistant(
            assistant_bin,
            ["conversation", "--url", url, "--workspace", ws_id, "--pane", pane_id, "--run", run_id],
            app_env,
            session=session,
        )
        try:
            screen.observe(
                p.pid,
                "操舵室の会話",
                "現在の会話はありません",
                "閉じる",
                absent=(
                    "接続中",
                    "会話を取得中",
                    "認証が必要です",
                    "接続が切断されました",
                    "指定した実行の会話を取得できませんでした",
                ),
            )
            close_assistant_window(screen, p, "操舵室の会話")
        finally:
            if p.poll() is None:
                p.kill()
                p.wait(timeout=3)

        # 6. reminders --url <URL>
        gui.WINDOW = "リマインダー"
        p = launch_assistant(assistant_bin, ["reminders", "--url", url], app_env, session=session)
        try:
            def reminders_loaded():
                t = screen.tree(p.pid)
                if not all(k in t for k in ("リマインダー", "予約", "届いたお知らせ", "新しい予約", "接続中", "閉じる")):
                    return False
                for bad in ("認証が失効しました", "接続できません", "現在の一覧を確認できません"):
                    if any(bad in k for k in t):
                        raise AssertionError(f"reminders error observed: {k}")
                return t["新しい予約"].get_state_set().contains(Atspi.StateType.SENSITIVE)

            until(reminders_loaded, timeout=15.0, message="reminders did not complete initial snapshot load")
            close_assistant_window(screen, p, "リマインダー")
        finally:
            if p.poll() is None:
                p.kill()
                p.wait(timeout=3)

        # 7. screenshot
        gui.WINDOW = "操舵室のスクリーンショット"
        p = launch_assistant(assistant_bin, ["screenshot"], app_env)
        try:
            screen.observe(p.pid, "操舵室のスクリーンショット", "取得", "閉じる")
            close_assistant_window(screen, p, "操舵室のスクリーンショット")
        finally:
            if p.poll() is None:
                p.kill()
                p.wait(timeout=3)

        # Verify soda server & same-run PTY remain alive after all 7 GTK windows closed
        st_status2, st_body2, _ = http_json(url, f"/api/v1/panes/{pane_id}/status", cookie=session)
        assert st_status2 == 200 and st_body2.get("run_id") == run_id and st_body2.get("status") == "running", (
            f"pane did not stay alive after assistant windows closed: {st_status2} {st_body2}"
        )

    print(
        f"ok WSLg desktop assistant smoke (unauth=401, 7 GTK windows on DISPLAY={os.environ['DISPLAY']}: "
        f"portrait/portrait-live({live_state})/settings/notices/conversation/reminders/screenshot, "
        "all closed exit=0, server+same-run PTY alive)"
    )


if __name__ == "__main__":
    main()
