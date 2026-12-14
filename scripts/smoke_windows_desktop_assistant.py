#!/usr/bin/env python3
"""Real Windows 11 native display windows & settings smoke (T10.01.windows).

Verifies on Windows 11 `soda-desktop-assistant-win.exe` (PE MZ + SHA-256) against an isolated
`soda serve` + live bash PTY:
1. CLI & auth boundaries: `--help` exit 0; invalid args / non-loopback URL / missing `SODA_SESSION`
   exit 2; invalid 43-char `SODA_SESSION` for `notices` and `conversation` exit 3.
2. Settings persistence & fail-closed: `settings --config <cfg> --theme dark --window-layer
   always_on_top --tray-enabled true --save` writes schema 1 JSON and reloads cleanly; a
   corrupt `schema: 2` file is rejected with exit 1 while preserving its original SHA-256.
3. All 4 real Win32 top-level windows (`portrait`, `notices`, `conversation`, `settings`) open
   visibly on Windows 11 with their exact Japanese titles (`操舵室の立ち絵`, `操舵室の待機通知`,
   `操舵室の会話`, `操舵室の設定`), verified via Win32 `FindWindowW` + `IsWindowVisible`, and
   close cleanly with exit 0 on `PostMessageW(hwnd, WM_CLOSE, 0, 0)`.
4. Target server PTY stays running with the original `run_id`.
"""

import argparse
import base64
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

import smoke_machine_ssh as fixture
from smoke_agent_conversation import login
from smoke_agent_extra_detection import pane_status
from smoke_desktop_extension_conversation import extract_session
from smoke_web_preview_registration import pane
from smoke_windows_cli import assert_single_line_json
from smoke_windows_desktop_webview import run_cmd_echo, sha256_file, wslpath
from smoke_windows_tui import win_env


def run_win_once(exe_wsl: Path, args: list[str], secret_env: dict[str, str] | None = None):
    return subprocess.run(
        [str(exe_wsl), *args],
        env=win_env(secret_env),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=20,
    )


def wait_and_close_win32_window(title: str, timeout_s: float = 12.0) -> None:
    """Wait until a real visible Win32 top-level window with `title` appears, then send WM_CLOSE."""
    title_b64 = base64.b64encode(title.encode("utf-8")).decode("ascii")
    ps = (
        "Add-Type -TypeDefinition '"
        "using System; using System.Runtime.InteropServices; "
        "public class WinFind { "
        "[DllImport(\"user32.dll\", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(IntPtr cls, string title); "
        "[DllImport(\"user32.dll\")] public static extern bool IsWindowVisible(IntPtr h); "
        "[DllImport(\"user32.dll\")] public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l); "
        "}'; "
        f"$t = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String('{title_b64}')); "
        f"$deadline = [DateTime]::UtcNow.AddSeconds({timeout_s}); "
        "while ([DateTime]::UtcNow -lt $deadline) { "
        "  $h = [WinFind]::FindWindowW([IntPtr]::Zero, $t); "
        "  if ($h -ne [IntPtr]::Zero -and [WinFind]::IsWindowVisible($h)) { "
        "    [void][WinFind]::PostMessageW($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero); "
        "    Write-Output 'CLOSED_OK'; exit 0 "
        "  } "
        "  Start-Sleep -Milliseconds 100 "
        "}; "
        "Write-Error 'window not found'; exit 1"
    )
    res = subprocess.run(
        [
            "powershell.exe",
            "-NoProfile",
            "-NonInteractive",
            "-InputFormat",
            "None",
            "-Command",
            ps,
        ],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=int(timeout_s) + 15,
    )
    assert res.returncode == 0 and "CLOSED_OK" in res.stdout, (
        f"Win32 window {title!r} not observed/closed: rc={res.returncode} stdout={res.stdout!r} stderr={res.stderr!r}"
    )


def verify_win32_window(exe_wsl: Path, args: list[str], expected_title: str, secret_env: dict[str, str] | None = None) -> None:
    proc = subprocess.Popen(
        [str(exe_wsl), *args],
        env=win_env(secret_env),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        wait_and_close_win32_window(expected_title, timeout_s=12.0)
        out, err = proc.communicate(timeout=10.0)
        assert proc.returncode == 0, (
            f"window {expected_title!r} exited with {proc.returncode}: stdout={out!r} stderr={err!r}"
        )
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=5)


def main() -> None:
    parser = argparse.ArgumentParser(description="Windows 11 native desktop assistant smoke (T10.01.windows)")
    parser.add_argument("--soda", default=str(REPO_ROOT / "target" / "release" / "soda"))
    parser.add_argument("--win-exe", default="", help="Path to Windows soda-desktop-assistant-win.exe (WSL path)")
    args = parser.parse_args()

    os.umask(0o077)
    win_temp_win = run_cmd_echo("TEMP")
    win_temp_wsl = Path(wslpath(win_temp_win, to_windows=False))
    exe_wsl = (
        Path(args.win_exe)
        if args.win_exe
        else (win_temp_wsl / "soda-win-target" / "release" / "soda-desktop-assistant-win.exe")
    )
    exe_wsl = exe_wsl.resolve(strict=True)
    header = exe_wsl.read_bytes()[:2]
    assert header == b"MZ", f"expected PE MZ header for {exe_wsl}, got {header!r}"
    exe_sha = sha256_file(exe_wsl)

    soda_bin = Path(args.soda).resolve(strict=True)
    fixture.binary = soda_bin

    win_scratch_wsl = win_temp_wsl / f"soda-win-assistant-{uuid.uuid4().hex[:10]}"
    win_scratch_wsl.mkdir(parents=True, exist_ok=True)
    try:
        with ExitStack() as stack:
            tmp = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="soda-win-assistant-")))
            os.chmod(tmp, 0o700)
            home = tmp / "home"
            home.mkdir(mode=0o700)
            project = tmp / "project"
            project.mkdir(mode=0o700)
            env = {"PATH": "/usr/bin:/bin", "HOME": str(home), "TMPDIR": str(tmp), "LANG": "C.UTF-8"}

            _, url, token = stack.enter_context(fixture.server(tmp / "state", env, home))
            _, terminal = pane(stack, url, token, project)
            workspace_id = terminal["workspace_id"]
            pane_id = terminal["pane_id"]
            initial_run_id = terminal["run_id"]
            cookie = login(url, token)
            session = extract_session(cookie)

            # 1. CLI & auth exit boundaries
            assert run_win_once(exe_wsl, ["--help"]).returncode == 0
            for bad in (
                [],
                ["bogus"],
                ["notices", "--url", "https://example.com", "--workspace", workspace_id],
                ["notices", "--url", url, "--workspace", workspace_id],  # missing SODA_SESSION -> exit 2
                ["settings", "--theme", "neon", "--save"],
            ):
                r = run_win_once(exe_wsl, bad)
                assert r.returncode == 2, f"expected exit 2 for {bad}, got {r.returncode}: {r.stderr!r}"

            bad_auth = {"SODA_SESSION": "0" * 43}
            for unauth_argv in (
                ["notices", "--url", url, "--workspace", workspace_id],
                [
                    "conversation",
                    "--url",
                    url,
                    "--workspace",
                    workspace_id,
                    "--pane",
                    pane_id,
                    "--run",
                    initial_run_id,
                ],
            ):
                r = run_win_once(exe_wsl, unauth_argv, bad_auth)
                assert r.returncode == 3, f"expected exit 3 for {unauth_argv}, got {r.returncode}: {r.stderr!r}"

            # 2. Settings schema 1 save/reload & schema 2 fail-closed
            cfg_wsl = win_scratch_wsl / "desktop.json"
            cfg_win = wslpath(str(cfg_wsl), to_windows=True)
            save_res = run_win_once(
                exe_wsl,
                [
                    "settings",
                    "--config",
                    cfg_win,
                    "--theme",
                    "dark",
                    "--window-layer",
                    "always_on_top",
                    "--tray-enabled",
                    "true",
                    "--save",
                ],
            )
            assert save_res.returncode == 0, f"settings --save failed: {save_res.stderr!r}"
            save_json = assert_single_line_json(save_res.stdout, "settings save")
            assert save_json["settings"] == {
                "schema": 1,
                "theme": "dark",
                "window_layer": "always_on_top",
                "tray_enabled": True,
            }, save_json
            assert json.loads(cfg_wsl.read_text(encoding="utf-8")) == save_json["settings"]

            bad_cfg_wsl = win_scratch_wsl / "bad_schema2.json"
            bad_cfg_wsl.write_text(
                '{"schema":2,"theme":"dark","window_layer":"normal","tray_enabled":false}\n',
                encoding="utf-8",
            )
            bad_sha = sha256_file(bad_cfg_wsl)
            bad_cfg_win = wslpath(str(bad_cfg_wsl), to_windows=True)
            bad_save = run_win_once(
                exe_wsl,
                ["settings", "--config", bad_cfg_win, "--theme", "light", "--save"],
            )
            assert bad_save.returncode == 1, f"expected exit 1 on schema 2, got {bad_save.returncode}"
            assert sha256_file(bad_cfg_wsl) == bad_sha, "schema 2 file was modified on fail-closed"

            # 3. Real Win32 top-level windows x4 + WM_CLOSE exit 0
            auth_env = {"SODA_SESSION": session}
            windows_verified = []
            for label, argv, title, senv in [
                ("portrait", ["portrait", "--character", "default", "--always-on-top"], "操舵室の立ち絵", None),
                ("notices", ["notices", "--url", url, "--workspace", workspace_id], "操舵室の待機通知", auth_env),
                (
                    "conversation",
                    [
                        "conversation",
                        "--url",
                        url,
                        "--workspace",
                        workspace_id,
                        "--pane",
                        pane_id,
                        "--run",
                        initial_run_id,
                    ],
                    "操舵室の会話",
                    auth_env,
                ),
                ("settings", ["settings", "--config", cfg_win], "操舵室の設定", None),
            ]:
                verify_win32_window(exe_wsl, argv, title, senv)
                windows_verified.append(label)

            # 4. Target PTY stays running with the original run_id
            st = pane_status(url, cookie, pane_id)
            assert st["status"] == "running" and st["run_id"] == initial_run_id, (st, initial_run_id)

            print(
                json.dumps(
                    {
                        "ok": True,
                        "win_exe": str(exe_wsl),
                        "win_exe_sha256": exe_sha,
                        "windows_verified": windows_verified,
                        "settings_schema1_persisted": True,
                        "settings_schema2_fail_closed": True,
                        "run_id_preserved": initial_run_id,
                    },
                    ensure_ascii=False,
                )
            )
    finally:
        shutil.rmtree(win_scratch_wsl, ignore_errors=True)


if __name__ == "__main__":
    main()
