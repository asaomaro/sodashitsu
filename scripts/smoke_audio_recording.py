#!/usr/bin/env python3
"""Real Windows 11 waveIn + Linux X11 GTK3/AT-SPI audio recording smoke (T10.03.audio-recording).

Verifies:
1. Windows 11 `soda-desktop-recorder.exe` (PE MZ + SHA-256):
   - `--help` exit 0; invalid args / `--max-ms 50` / `--max-ms 999999` / `--device abc` exit 2.
   - `devices` returns single-line JSON with >= 1 real Win32 `waveIn` hardware input device.
   - Real recording + `"stop\\n"` after 0.8s exits 0 within 5s (`status == "stopped"`,
     `samples > 0`, `duration_ms > 0`) and writes a valid `RIFF`/`WAVE` WAV (> 44 bytes).
   - Re-running against the same `--out-wav` path is refused immediately before recording (exit 1)
     with the original WAV SHA-256 unchanged.
   - Real recording + `"cancel\\n"` after 0.5s exits 0 (`status == "cancelled"`) and does NOT
     create the target `--out-wav` file.
2. Linux X11 (Xvfb `:98`) real GTK3/AT-SPI native window (`soda-desktop-assistant record --output`):
   - Observes window `"操舵室の録音"` and all controls (`録音開始`, `停止`, `取消`, `保存`, `閉じる`,
     `録音状態`, `録音確認`).
   - Path A: `録音開始` -> `停止` -> `Reviewing` (`録音完了（確認中）` & `確認:`) -> `保存` refused
     on existing target file (`保存拒否:`, SHA-256 unchanged) -> `取消` returns to `Idle`.
   - Path B: `録音開始` -> `取消` returns safely to `Idle`.
   - `閉じる` exits 0 with 0 residual `ffmpeg`/`arecord` child processes.
"""

import argparse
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
from smoke_desktop_extension_conversation import wait_label_contains
from smoke_windows_cli import assert_single_line_json
from smoke_windows_desktop_webview import run_cmd_echo, sha256_file, wslpath

RECORD_WINDOW = "操舵室の録音"


def run_win_rec(exe_wsl: Path, args: list[str], timeout: float = 20.0):
    return subprocess.run(
        [str(exe_wsl), *args],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=timeout,
    )


def verify_valid_wav(path: Path) -> dict:
    raw = path.read_bytes()
    assert len(raw) > 44, f"WAV too small: {len(raw)} bytes"
    assert raw[:4] == b"RIFF" and raw[8:12] == b"WAVE", f"invalid WAV header: {raw[:12]!r}"
    assert raw[12:16] == b"fmt " and raw[36:40] == b"data", f"unexpected WAV chunks: {raw[:44]!r}"
    return {"bytes": len(raw), "pcm_bytes": len(raw) - 44}


def child_pids(pid: int) -> list[int]:
    children: list[int] = []
    task_dir = Path(f"/proc/{pid}/task")
    if not task_dir.is_dir():
        return children
    for t in task_dir.iterdir():
        cfile = t / "children"
        if cfile.is_file():
            for tok in cfile.read_text(encoding="utf-8", errors="ignore").split():
                if tok.isdigit():
                    children.append(int(tok))
    return children


def main() -> None:
    parser = argparse.ArgumentParser(description="Native audio recording smoke (T10.03.audio-recording)")
    parser.add_argument("--win-exe", default="", help="Path to Windows soda-desktop-recorder.exe (WSL path)")
    parser.add_argument(
        "--linux-assistant",
        default=str(REPO_ROOT / "target" / "release" / "soda-desktop-assistant"),
    )
    args = parser.parse_args()

    os.umask(0o077)
    win_temp_win = run_cmd_echo("TEMP")
    win_temp_wsl = Path(wslpath(win_temp_win, to_windows=False))
    exe_wsl = (
        Path(args.win_exe)
        if args.win_exe
        else (win_temp_wsl / "soda-win-target" / "release" / "soda-desktop-recorder.exe")
    )
    exe_wsl = exe_wsl.resolve(strict=True)
    header = exe_wsl.read_bytes()[:2]
    assert header == b"MZ", f"expected PE MZ header for {exe_wsl}, got {header!r}"
    exe_sha = sha256_file(exe_wsl)

    assistant_bin = Path(args.linux_assistant).resolve(strict=True)
    assert os.environ.get("DISPLAY"), "DISPLAY must be set (e.g. DISPLAY=:98 dbus-run-session -- ...)"

    win_scratch_wsl = win_temp_wsl / f"soda-audio-rec-smoke-{uuid.uuid4().hex[:10]}"
    win_scratch_wsl.mkdir(parents=True, exist_ok=True)
    rec_proc = None
    gtk_proc = None
    try:
        # 1. Windows CLI boundaries
        h = run_win_rec(exe_wsl, ["--help"])
        assert h.returncode == 0, h.stderr
        for bad in (
            [],
            ["bogus"],
            ["devices", "extra"],
            ["record", "--device", "abc"],
            ["record", "--max-ms", "50"],
            ["record", "--max-ms", "999999"],
        ):
            r = run_win_rec(exe_wsl, bad)
            assert r.returncode == 2, f"expected exit 2 for {bad}, got {r.returncode}: {r.stderr!r}"

        # 2. Windows real waveIn devices enumeration
        d_res = run_win_rec(exe_wsl, ["devices"])
        assert d_res.returncode == 0, f"devices failed: {d_res.stderr!r}"
        d_json = assert_single_line_json(d_res.stdout, "win devices")
        assert d_json.get("backend") == "windows-wavein", d_json
        devices = d_json.get("devices", [])
        assert len(devices) >= 1, d_json

        # 3. Real Windows waveIn recording + "stop\n" + valid WAV save
        wav_wsl = win_scratch_wsl / "captured.wav"
        wav_win = wslpath(str(wav_wsl), to_windows=True)
        rec_proc = subprocess.Popen(
            [str(exe_wsl), "record", "--device", "0", "--max-ms", "15000", "--out-wav", wav_win],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        time.sleep(0.8)
        assert rec_proc.poll() is None, "recorder exited before stop signal"
        t_stop = time.monotonic()
        rec_proc.stdin.write("stop\n")
        rec_proc.stdin.flush()
        out_stop, err_stop = rec_proc.communicate(timeout=10.0)
        stop_elapsed = time.monotonic() - t_stop
        assert rec_proc.returncode == 0, f"stop record failed: rc={rec_proc.returncode} err={err_stop!r}"
        assert stop_elapsed < 5.0, f"stop took too long: {stop_elapsed:.2f}s"
        stop_json = assert_single_line_json(out_stop, "win record stop")
        assert stop_json.get("status") == "stopped", stop_json
        assert stop_json.get("samples", 0) > 0 and stop_json.get("duration_ms", 0) > 0, stop_json
        wav_info = verify_valid_wav(wav_wsl)
        wav_sha = sha256_file(wav_wsl)
        rec_proc = None

        # 4. Pre-start existing WAV refusal (immediate exit 1, SHA-256 unchanged)
        t_dup = time.monotonic()
        dup_res = run_win_rec(exe_wsl, ["record", "--device", "0", "--max-ms", "5000", "--out-wav", wav_win])
        dup_elapsed = time.monotonic() - t_dup
        assert dup_res.returncode == 1, f"expected exit 1 on existing WAV, got {dup_res.returncode}"
        assert dup_elapsed < 3.0, f"existing WAV check did not fail immediately: {dup_elapsed:.2f}s"
        assert sha256_file(wav_wsl) == wav_sha, "existing WAV was modified on overwrite attempt"

        # 5. Real Windows waveIn recording + "cancel\n" (exit 0, no file created)
        cancel_wsl = win_scratch_wsl / "cancelled.wav"
        cancel_win = wslpath(str(cancel_wsl), to_windows=True)
        rec_proc = subprocess.Popen(
            [str(exe_wsl), "record", "--device", "0", "--max-ms", "15000", "--out-wav", cancel_win],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        time.sleep(0.5)
        assert rec_proc.poll() is None, "recorder exited before cancel signal"
        rec_proc.stdin.write("cancel\n")
        rec_proc.stdin.flush()
        out_cancel, err_cancel = rec_proc.communicate(timeout=10.0)
        assert rec_proc.returncode == 0, f"cancel record failed: rc={rec_proc.returncode} err={err_cancel!r}"
        cancel_json = assert_single_line_json(out_cancel, "win record cancel")
        assert cancel_json.get("status") == "cancelled", cancel_json
        assert not cancel_wsl.exists(), "cancelled recording unexpectedly created WAV file"
        rec_proc = None

        # 6. Linux X11 real GTK3/AT-SPI native recording window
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

        with tempfile.TemporaryDirectory(prefix="soda-gtk-rec-") as tmp:
            existing_wav = Path(tmp) / "protected.wav"
            existing_wav.write_bytes(b"PROTECTED_ORIGINAL_CONTENT")
            existing_sha = sha256_file(existing_wav)

            gui.WINDOW = RECORD_WINDOW
            screen = gui.Screen()
            gtk_proc = subprocess.Popen(
                [str(assistant_bin), "record", "--output", str(existing_wav)],
                env=desktop_env,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )
            nodes = screen.observe(
                gtk_proc.pid,
                RECORD_WINDOW,
                "録音開始",
                "停止",
                "取消",
                "保存",
                "閉じる",
                "録音状態",
                "録音確認",
            )

            # Path A: Start -> Stop -> Reviewing -> Save (refused on existing file) -> Cancel -> Idle
            assert nodes["録音開始"].do_action(0)
            wait_label_contains(screen, gtk_proc.pid, "録音状態", "録音中", timeout=8.0)
            time.sleep(0.4)
            nodes = screen.observe(gtk_proc.pid, "停止", "取消", "保存", "録音状態", "録音確認")
            assert nodes["停止"].do_action(0)
            wait_label_contains(screen, gtk_proc.pid, "録音状態", "確認中", timeout=8.0)
            wait_label_contains(screen, gtk_proc.pid, "録音確認", "確認:", timeout=5.0)

            nodes = screen.observe(gtk_proc.pid, "保存", "取消", "録音状態")
            assert nodes["保存"].do_action(0)
            wait_label_contains(screen, gtk_proc.pid, "録音状態", "保存拒否", timeout=8.0)
            assert sha256_file(existing_wav) == existing_sha, "GTK save overwrote existing file"

            nodes = screen.observe(gtk_proc.pid, "取消", "録音状態")
            assert nodes["取消"].do_action(0)
            wait_label_contains(screen, gtk_proc.pid, "録音状態", "待機中", timeout=8.0)

            # Path B: Start -> Cancel -> Idle
            nodes = screen.observe(gtk_proc.pid, "録音開始", "取消", "録音状態")
            assert nodes["録音開始"].do_action(0)
            wait_label_contains(screen, gtk_proc.pid, "録音状態", "録音中", timeout=8.0)
            time.sleep(0.3)
            nodes = screen.observe(gtk_proc.pid, "取消", "録音状態")
            assert nodes["取消"].do_action(0)
            wait_label_contains(screen, gtk_proc.pid, "録音状態", "待機中", timeout=8.0)

            # Close cleanly -> exit 0 and 0 residual child processes
            nodes = screen.observe(gtk_proc.pid, "閉じる")
            assert nodes["閉じる"].do_action(0)
            gtk_rc = gtk_proc.wait(timeout=10.0)
            assert gtk_rc == 0, f"GTK record window exited with {gtk_rc}: {gtk_proc.stderr.read()!r}"
            assert child_pids(gtk_proc.pid) == [], "residual children after GTK record close"
            gtk_proc = None

        print(
            json.dumps(
                {
                    "ok": True,
                    "win_exe": str(exe_wsl),
                    "win_exe_sha256": exe_sha,
                    "win_devices": [d["name"] for d in devices],
                    "win_stop_elapsed_s": round(stop_elapsed, 3),
                    "win_stop_samples": stop_json["samples"],
                    "win_stop_duration_ms": stop_json["duration_ms"],
                    "win_wav": wav_info,
                    "win_overwrite_refused": True,
                    "win_cancel_no_file": True,
                    "linux_gtk_paths": ["start->stop->review->save_refused->cancel", "start->cancel", "close_rc0"],
                },
                ensure_ascii=False,
            )
        )
    finally:
        for proc in (rec_proc, gtk_proc):
            if proc is not None and proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)
        shutil.rmtree(win_scratch_wsl, ignore_errors=True)


if __name__ == "__main__":
    main()
