#!/usr/bin/env python3
"""Real Windows 11 native `soda-tui.exe` media/clipboard/file/question/notice smoke (T9.03.windows).

Verifies on Windows 11 `soda-tui.exe` (PE MZ + SHA-256) against an isolated `soda serve`
+ live bash PTY + approved Rust extension (`examples/app --enable-notices`):
1. Unauth boundary: invalid 43-char `SODA_SESSION` -> exit 3 for `upload-image`,
   `upload-file`, `clipboard-paste`, `questions`, `notices`.
2. `--inline-images` attach -> paint observed -> clean `Ctrl+B q` detach (exit 0).
3. `upload-image` (minimal valid PNG in Windows temp) -> server `clipboard-images/` file exists.
4. `upload-file` (UTF-8 file in Windows temp) -> server `dropped-files/` file exists with exact bytes.
5. `clipboard-paste` from real Windows 11 clipboard (`Set-Clipboard` with UTF-8 Japanese command)
   -> target bash PTY executes command and writes `WIN_CLIP_日本語OK`.
6. `questions` & `answer` against live `sodactl ask` running inside the bash PTY ->
   `sodactl ask` completes with exit 0 and receives `opt_a`.
7. `notices` after approved extension publishes a notice via `notify` operation ->
   `soda-tui.exe notices` returns the published `notice_id` and title.
8. Target PTY stays running with the original `run_id` throughout.
"""

import argparse
from contextlib import ExitStack
import json
import os
from pathlib import Path
import shlex
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
import uuid
import zlib

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

import smoke_machine_ssh as fixture
from smoke_agent_conversation import login
from smoke_agent_extra_detection import pane_status, with_socket
from smoke_desktop_extension_conversation import extract_session
from smoke_desktop_extension_notification import call_plugin_op
from smoke_desktop_extension_webview import Operator, TITLE, prepare_project
from smoke_web_preview_registration import pane
from smoke_windows_cli import assert_single_line_json
from smoke_windows_desktop_webview import run_cmd_echo, sha256_file, wslpath
from smoke_windows_tui import run_tui_once, wait_for_condition, win_env


def minimal_png() -> bytes:
    """Build a valid 1x1 RGBA PNG without external dependencies."""
    def chunk(kind: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(kind + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", 1, 1, 8, 6, 0, 0, 0)
    idat = zlib.compress(b"\x00\x11\x22\x33\xff")
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")


def set_windows_clipboard_text(text: str) -> None:
    """Set real Windows 11 clipboard text via PowerShell Set-Clipboard (UTF-8 safe via base64)."""
    import base64
    b64 = base64.b64encode(text.encode("utf-8")).decode("ascii")
    ps_script = (
        "$b = [System.Convert]::FromBase64String('" + b64 + "'); "
        "$s = [System.Text.Encoding]::UTF8.GetString($b); "
        "Set-Clipboard -Value $s"
    )
    res = subprocess.run(
        [
            "powershell.exe",
            "-NoProfile",
            "-NonInteractive",
            "-InputFormat",
            "None",
            "-Command",
            ps_script,
        ],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=20,
    )
    assert res.returncode == 0, f"Set-Clipboard failed: rc={res.returncode} stderr={res.stderr!r}"


def main() -> None:
    parser = argparse.ArgumentParser(description="Real Windows 11 soda-tui.exe media smoke (T9.03.windows)")
    parser.add_argument("--soda", default=str(REPO_ROOT / "target" / "release" / "soda"))
    parser.add_argument("--sodactl", default=str(REPO_ROOT / "target" / "release" / "sodactl"))
    parser.add_argument("--app-example", default=str(REPO_ROOT / "target" / "release" / "examples" / "app"))
    parser.add_argument("--exe", default="", help="Path to Windows soda-tui.exe (WSL path)")
    args = parser.parse_args()

    os.umask(0o077)
    win_temp_win = run_cmd_echo("TEMP")
    win_temp_wsl = Path(wslpath(win_temp_win, to_windows=False))
    exe_wsl = Path(args.exe) if args.exe else (win_temp_wsl / "soda-win-target" / "release" / "soda-tui.exe")
    exe_wsl = exe_wsl.resolve(strict=True)
    header = exe_wsl.read_bytes()[:2]
    assert header == b"MZ", f"expected PE MZ header for {exe_wsl}, got {header!r}"
    exe_sha = sha256_file(exe_wsl)

    soda_bin = Path(args.soda).resolve(strict=True)
    sodactl_bin = Path(args.sodactl).resolve(strict=True)
    app_bin = Path(args.app_example).resolve(strict=True)
    fixture.binary = soda_bin

    win_scratch_wsl = win_temp_wsl / f"soda-win-tui-media-{uuid.uuid4().hex[:10]}"
    win_scratch_wsl.mkdir(parents=True, exist_ok=True)
    tui_proc = None
    try:
        with ExitStack() as stack:
            tmp = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="soda-win-tui-media-")))
            os.chmod(tmp, 0o700)
            home = tmp / "home"
            home.mkdir(mode=0o700)
            project = tmp / "project"
            env = {"PATH": "/usr/bin:/bin", "HOME": str(home), "TMPDIR": str(tmp), "LANG": "C.UTF-8"}
            extension_id = "win-tui-notice-rust"
            execution = {"kind": "native", "program": str(app_bin), "args": ["--enable-notices"]}
            prepare_project(project, execution, extension_id, env)

            _, url, token = stack.enter_context(fixture.server(tmp / "state", env, home))
            _, terminal = pane(stack, url, token, project)
            workspace_id = terminal["workspace_id"]
            pane_id = terminal["pane_id"]
            initial_run_id = terminal["run_id"]
            cookie = login(url, token)
            session = extract_session(cookie)
            sock = with_socket(url, cookie)
            stack.callback(sock.socket.close)
            operator = Operator(url, cookie, sock)

            # Prepare real Windows-side PNG and UTF-8 drop file
            png_bytes = minimal_png()
            png_wsl = win_scratch_wsl / "sample.png"
            png_wsl.write_bytes(png_bytes)
            png_win = wslpath(str(png_wsl), to_windows=True)

            drop_bytes = "Windows TUI ドロップファイル確認\nline2\n".encode("utf-8")
            drop_wsl = win_scratch_wsl / "note.txt"
            drop_wsl.write_bytes(drop_bytes)
            drop_win = wslpath(str(drop_wsl), to_windows=True)

            # 1. Unauthenticated boundary checks (invalid 43-char SODA_SESSION -> exit 3)
            bad_env = {"SODA_SESSION": "0" * 43}
            unauth_cases = [
                ("upload-image", ["upload-image", "--url", url, "--pane", pane_id, "--file", png_win]),
                ("upload-file", ["upload-file", "--url", url, "--pane", pane_id, "--file", drop_win]),
                ("clipboard-paste", ["clipboard-paste", "--url", url, "--pane", pane_id]),
                ("questions", ["questions", "--url", url]),
                ("notices", ["notices", "--url", url]),
            ]
            set_windows_clipboard_text("unauth_probe_text")
            for label, argv in unauth_cases:
                res = run_tui_once(exe_wsl, argv, bad_env)
                assert res.returncode == 3, (
                    f"unauth {label} expected exit 3, got {res.returncode}: "
                    f"stdout={res.stdout!r} stderr={res.stderr!r}"
                )

            auth_env = {"SODA_SESSION": session}

            # 2. --inline-images attach -> paint -> Ctrl+B q clean exit 0
            tui_proc = subprocess.Popen(
                [
                    str(exe_wsl),
                    "--url",
                    url,
                    "--pane",
                    pane_id,
                    "--cols",
                    "80",
                    "--rows",
                    "24",
                    "--inline-images",
                ],
                env=win_env(auth_env),
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )
            out_buf = bytearray()
            out_lock = threading.Lock()

            def drain_stdout():
                fd = tui_proc.stdout.fileno()
                while True:
                    chunk = os.read(fd, 4096)
                    if not chunk:
                        break
                    with out_lock:
                        out_buf.extend(chunk)

            t_out = threading.Thread(target=drain_stdout, daemon=True)
            t_out.start()

            def has_paint() -> bool:
                with out_lock:
                    return len(out_buf) > 0

            wait_for_condition(has_paint, timeout=15.0, message="no paint from --inline-images attach")
            tui_proc.stdin.write(b"\x02q")
            tui_proc.stdin.flush()
            tui_rc = tui_proc.wait(timeout=15)
            t_out.join(timeout=3.0)
            stderr_attach = tui_proc.stderr.read().decode("utf-8", errors="replace")
            assert tui_rc == 0, f"--inline-images attach detach failed: rc={tui_rc} stderr={stderr_attach!r}"
            tui_proc = None

            # 3. upload-image -> server clipboard-images/ file exists
            up_img = run_tui_once(
                exe_wsl,
                ["upload-image", "--url", url, "--pane", pane_id, "--file", png_win],
                auth_env,
            )
            assert up_img.returncode == 0, f"upload-image failed: rc={up_img.returncode} stderr={up_img.stderr!r}"
            img_json = assert_single_line_json(up_img.stdout, "upload-image")
            img_path = Path(img_json["path"])
            assert img_path.is_file(), f"uploaded image missing on server: {img_path}"
            assert "clipboard-images" in img_path.parts, img_path
            assert img_path.read_bytes() == png_bytes, "uploaded PNG bytes mismatch"

            # 4. upload-file -> server dropped-files/ file exists with exact bytes
            up_file = run_tui_once(
                exe_wsl,
                ["upload-file", "--url", url, "--pane", pane_id, "--file", drop_win],
                auth_env,
            )
            assert up_file.returncode == 0, f"upload-file failed: rc={up_file.returncode} stderr={up_file.stderr!r}"
            file_json = assert_single_line_json(up_file.stdout, "upload-file")
            dropped_path = Path(file_json["path"])
            assert dropped_path.is_file(), f"dropped file missing on server: {dropped_path}"
            assert "dropped-files" in dropped_path.parts, dropped_path
            assert dropped_path.read_bytes() == drop_bytes, "dropped file bytes mismatch"

            # 5. clipboard-paste from real Windows 11 clipboard -> UTF-8 Japanese written in live PTY
            clip_out = tmp / "clip_out.txt"
            clip_cmd = f"printf 'WIN_CLIP_日本語OK\\n' > {shlex.quote(str(clip_out))}\n"
            set_windows_clipboard_text(clip_cmd)
            paste_res = run_tui_once(
                exe_wsl,
                ["clipboard-paste", "--url", url, "--pane", pane_id],
                auth_env,
            )
            assert paste_res.returncode == 0, f"clipboard-paste failed: rc={paste_res.returncode} stderr={paste_res.stderr!r}"
            paste_json = assert_single_line_json(paste_res.stdout, "clipboard-paste")
            assert paste_json.get("pasted_bytes") == len(clip_cmd.encode("utf-8")), paste_json
            wait_for_condition(
                lambda: clip_out.is_file() and "WIN_CLIP_日本語OK" in clip_out.read_text(encoding="utf-8", errors="replace"),
                timeout=15.0,
                message="clipboard-paste did not execute Japanese command in live PTY",
            )

            # 6. questions & answer against real `sodactl ask` inside the live bash PTY
            # Hold a question subscriber WS so the server keeps the question open while
            # one-shot `soda-tui.exe questions` / `answer` commands run.
            q_sub_sock = with_socket(url, cookie)
            stack.callback(q_sub_sock.socket.close)
            q_sub_sock.send(1, b'{"id":1,"method":"question_subscribe_text"}')
            while True:
                ev = q_sub_sock.event()
                if ev.get("id") == 1:
                    assert "result" in ev, ev
                    break

            form_path = tmp / "ask_form.json"
            ask_out = tmp / "ask_out.json"
            ask_err = tmp / "ask_err.txt"
            ask_rc_path = tmp / "ask_rc.txt"
            form_path.write_text(
                json.dumps(
                    {
                        "title": "Windows TUI Question Smoke",
                        "questions": [
                            {
                                "id": "q1",
                                "label": "Select option",
                                "type": "single",
                                "required": True,
                                "options": [
                                    {"value": "opt_a", "label": "Option A"},
                                    {"value": "opt_b", "label": "Option B"},
                                ],
                            }
                        ],
                    }
                ),
                encoding="utf-8",
            )
            ask_cmd = (
                f"({shlex.quote(str(sodactl_bin))} ask --timeout 30000 "
                f"< {shlex.quote(str(form_path))} > {shlex.quote(str(ask_out))} 2> {shlex.quote(str(ask_err))}; "
                f"printf '%s\\n' \"$?\" > {shlex.quote(str(ask_rc_path))}) &\n"
            )
            set_windows_clipboard_text(ask_cmd)
            ask_trigger = run_tui_once(
                exe_wsl,
                ["clipboard-paste", "--url", url, "--pane", pane_id],
                auth_env,
            )
            assert ask_trigger.returncode == 0, f"failed to launch sodactl ask in PTY: {ask_trigger.stderr!r}"

            last_q = {}

            def find_open_question():
                res = run_tui_once(exe_wsl, ["questions", "--url", url], auth_env)
                last_q["rc"] = res.returncode
                last_q["stdout"] = res.stdout
                last_q["stderr"] = res.stderr
                if res.returncode != 0:
                    return None
                data = assert_single_line_json(res.stdout, "questions")
                items = data.get("questions", [])
                for item in items:
                    origin = item.get("origin", {})
                    if origin.get("pane_id") == pane_id:
                        return item
                return None

            try:
                q_item = wait_for_condition(
                    find_open_question,
                    timeout=15.0,
                    message="soda-tui.exe questions did not observe sodactl ask question",
                )
            except AssertionError as exc:
                err_txt = ask_err.read_text(encoding="utf-8", errors="replace") if ask_err.is_file() else "<none>"
                rc_txt = ask_rc_path.read_text(encoding="utf-8", errors="replace") if ask_rc_path.is_file() else "<running>"
                raise AssertionError(f"{exc}: last_q={last_q!r} ask_rc={rc_txt!r} ask_err={err_txt!r}") from exc
            q_id = q_item["id"]
            q_run = q_item["origin"]["run_id"]
            assert q_run == initial_run_id, (q_run, initial_run_id)

            ans_res = run_tui_once(
                exe_wsl,
                [
                    "answer",
                    "--url",
                    url,
                    "--question",
                    q_id,
                    "--run",
                    q_run,
                    "--answers",
                    '{"q1":"opt_a"}',
                ],
                auth_env,
            )
            assert ans_res.returncode == 0, f"answer failed: rc={ans_res.returncode} stderr={ans_res.stderr!r}"
            ans_json = assert_single_line_json(ans_res.stdout, "answer")
            assert ans_json.get("accepted") is True, ans_json

            wait_for_condition(
                lambda: ask_rc_path.is_file() and ask_rc_path.read_text(encoding="utf-8").strip() != "",
                timeout=15.0,
                message="sodactl ask did not complete after soda-tui.exe answer",
            )
            assert ask_rc_path.read_text(encoding="utf-8").strip() == "0", (
                f"sodactl ask exited non-zero: rc={ask_rc_path.read_text()!r} out={ask_out.read_text()!r}"
            )
            ask_result = json.loads(ask_out.read_text(encoding="utf-8"))
            assert ask_result.get("answers", {}).get("q1") == "opt_a", ask_result

            # 7. notices after approved extension publishes a notice via `notify`
            operator.app(workspace_id, {"kind": "set_project", "workspace_id": workspace_id, "project_dir": str(project)})
            operator.call("POST", "extensions/reload")
            fixture.until(lambda: operator.extension(extension_id))
            row = operator.extension(extension_id)
            operator.change("extensions", {"key": row["key"], "digest": row["digest"], "change": {"kind": "approve"}})
            fixture.until(lambda: (operator.extension(extension_id) or {}).get("run_id") is not None)
            row = operator.extension(extension_id)
            catalogue = operator.call("POST", "apps/catalog", {"workspace_id": workspace_id})
            candidate = next(e for e in catalogue["candidates"] if e["selection"]["extension_key"] == row["key"])
            operator.app(
                workspace_id,
                {
                    "kind": "create",
                    "label": TITLE,
                    "workspace_id": workspace_id,
                    "selection": candidate["selection"],
                },
            )

            def ext_ready() -> bool:
                try:
                    call_plugin_op(url, cookie, row["key"], workspace_id, "echo", {})
                    return True
                except AssertionError:
                    return False

            fixture.until(ext_ready)
            notice_title = "Windows TUI 拡張通知テスト"
            pub = call_plugin_op(
                url,
                cookie,
                row["key"],
                workspace_id,
                "notify",
                {"title": notice_title, "body": "Windows TUI から確認", "workspace_id": workspace_id},
            )
            notice_id = pub["notice_id"]

            notices_res = run_tui_once(exe_wsl, ["notices", "--url", url], auth_env)
            assert notices_res.returncode == 0, f"notices failed: rc={notices_res.returncode} stderr={notices_res.stderr!r}"
            notices_json = assert_single_line_json(notices_res.stdout, "notices")
            matched = [n for n in notices_json.get("notices", []) if n.get("notice_id") == notice_id]
            assert len(matched) == 1, notices_json
            assert matched[0].get("title") == notice_title, matched[0]

            # 8. Target PTY stays running with the original run_id
            st = pane_status(url, cookie, pane_id)
            assert st["status"] == "running", st
            assert st["run_id"] == initial_run_id, (st, initial_run_id)

            print(
                json.dumps(
                    {
                        "ok": True,
                        "exe": str(exe_wsl),
                        "exe_sha256": exe_sha,
                        "unauth_cases_exit3": len(unauth_cases),
                        "inline_images_detach_rc": 0,
                        "uploaded_image": img_path.name,
                        "uploaded_file": dropped_path.name,
                        "clipboard_pasted_bytes": paste_json["pasted_bytes"],
                        "question_id": q_id,
                        "question_answer": ask_result["answers"]["q1"],
                        "notice_id": notice_id,
                        "run_id_preserved": initial_run_id,
                    },
                    ensure_ascii=False,
                )
            )
    finally:
        if tui_proc is not None and tui_proc.poll() is None:
            tui_proc.kill()
            tui_proc.wait(timeout=5)
        shutil.rmtree(win_scratch_wsl, ignore_errors=True)


if __name__ == "__main__":
    main()
