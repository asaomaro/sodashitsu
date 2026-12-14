#!/usr/bin/env python3
"""Real Windows 11 SAPI + Linux OS speech synthesis smoke test (T10.03.os-speech).

Verifies:
1. Windows 11 `soda-desktop-speech.exe` (PE MZ + SHA-256):
   - `--help` exit 0, invalid args / empty text / out-of-range `--rate` & `--volume` exit 2,
     nonexistent voice exit 1.
   - `voices` returns single-line JSON with real installed SAPI voices (e.g. Microsoft Haruka Desktop).
   - Real default audio device speech (`テスト`, `--volume 10 --rate 4`) completes with `status == "completed"`.
   - Long Japanese text speech interrupted via stdin `"stop\\n"` after 0.8s exits 0 with
     `status == "stopped"` within 5s of stop request, and leaves 0 residual `powershell.exe`
     child processes matching the test-specific Base64 text marker.
   - `--out-wav` synthesizes a valid non-silent PCM WAV (`RIFF`/`WAVE`, >= 1000 bytes, non-zero PCM),
     and re-running against the same path is refused (exit 1) without altering the original SHA-256.
2. Linux `target/release/soda-desktop-speech` and `target/release/soda-desktop-assistant os-speech`:
   - `--help` exit 0, invalid args exit 2, and `voices` either returns valid single-line JSON
     (when a Linux TTS engine is installed) or fails honestly with exit 1 + structured JSON error.
"""

import argparse
import base64
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import time
import uuid

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

from smoke_windows_cli import assert_single_line_json
from smoke_windows_desktop_webview import run_cmd_echo, sha256_file, wslpath


def run_win_speech(exe_wsl: Path, args: list[str], timeout: float = 30.0):
    return subprocess.run(
        [str(exe_wsl), *args],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=timeout,
    )


def count_win_powershell_matching(marker: str) -> int:
    ps = (
        f"$m = '{marker}'; "
        "$n = @(Get-CimInstance Win32_Process -Filter \"Name='powershell.exe'\" "
        "| Where-Object { $_.CommandLine -and $_.CommandLine.Contains($m) -and -not $_.CommandLine.Contains('Win32_Process') }).Count; "
        "Write-Output $n"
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
        timeout=20,
    )
    assert res.returncode == 0, f"Win32_Process query failed: {res.stderr!r}"
    return int(res.stdout.strip().splitlines()[-1])


def verify_non_silent_wav(path: Path) -> dict:
    raw = path.read_bytes()
    assert len(raw) >= 1000, f"WAV too small: {len(raw)} bytes"
    assert raw[:4] == b"RIFF" and raw[8:12] == b"WAVE", f"invalid WAV header: {raw[:12]!r}"
    # Find 'data' chunk
    offset = 12
    data_payload = None
    while offset + 8 <= len(raw):
        chunk_id = raw[offset : offset + 4]
        chunk_size = struct.unpack("<I", raw[offset + 4 : offset + 8])[0]
        offset += 8
        if chunk_id == b"data":
            data_payload = raw[offset : offset + chunk_size]
            break
        offset += chunk_size + (chunk_size & 1)
    assert data_payload is not None and len(data_payload) >= 512, "WAV missing data chunk"
    non_zero = sum(1 for b in data_payload if b != 0)
    assert non_zero > 0, "WAV PCM payload is completely silent (all zeros)"
    return {"bytes": len(raw), "data_bytes": len(data_payload), "non_zero_bytes": non_zero}


def check_linux_binary(cmd_prefix: list[str], label: str) -> dict:
    help_res = subprocess.run(
        [*cmd_prefix, "--help"],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=15,
    )
    assert help_res.returncode == 0, f"{label} --help failed: {help_res.stderr!r}"

    bad_res = subprocess.run(
        [*cmd_prefix, "speak", "--text", "ok", "--rate", "99"],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=15,
    )
    assert bad_res.returncode == 2, f"{label} invalid rate expected exit 2, got {bad_res.returncode}"

    voices_res = subprocess.run(
        [*cmd_prefix, "voices"],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=15,
    )
    if voices_res.returncode == 0:
        data = assert_single_line_json(voices_res.stdout, f"{label} voices")
        assert isinstance(data.get("voices"), list), data
        return {"mode": "installed", "voice_count": len(data["voices"])}
    assert voices_res.returncode == 1, f"{label} voices expected exit 0 or 1, got {voices_res.returncode}"
    err_data = assert_single_line_json(voices_res.stderr, f"{label} voices error")
    assert err_data.get("error", {}).get("code") == "backend_unavailable", err_data
    return {"mode": "unavailable_reported", "error_code": err_data["error"]["code"]}


def main() -> None:
    parser = argparse.ArgumentParser(description="OS speech synthesis smoke test (T10.03.os-speech)")
    parser.add_argument("--win-exe", default="", help="Path to Windows soda-desktop-speech.exe (WSL path)")
    parser.add_argument(
        "--linux-speech",
        default=str(REPO_ROOT / "target" / "release" / "soda-desktop-speech"),
    )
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
        else (win_temp_wsl / "soda-win-target" / "release" / "soda-desktop-speech.exe")
    )
    exe_wsl = exe_wsl.resolve(strict=True)
    header = exe_wsl.read_bytes()[:2]
    assert header == b"MZ", f"expected PE MZ header for {exe_wsl}, got {header!r}"
    exe_sha = sha256_file(exe_wsl)

    linux_speech = Path(args.linux_speech).resolve(strict=True)
    linux_assistant = Path(args.linux_assistant).resolve(strict=True)

    win_scratch_wsl = win_temp_wsl / f"soda-os-speech-smoke-{uuid.uuid4().hex[:10]}"
    win_scratch_wsl.mkdir(parents=True, exist_ok=True)
    stop_proc = None
    try:
        # 1. Windows CLI boundaries
        h = run_win_speech(exe_wsl, ["--help"])
        assert h.returncode == 0, h.stderr

        for bad_args in (
            [],
            ["bogus"],
            ["speak"],
            ["speak", "--text", "   "],
            ["speak", "--text", "ok", "--rate", "99"],
            ["speak", "--text", "ok", "--volume", "101"],
            ["speak", "--text", "ok", "--timeout-ms", "100"],
        ):
            r = run_win_speech(exe_wsl, bad_args)
            assert r.returncode == 2, f"expected exit 2 for {bad_args}, got {r.returncode}: {r.stderr!r}"

        bad_voice = run_win_speech(
            exe_wsl,
            ["speak", "--text", "テスト", "--voice", "NonExistentVoiceXYZ_999"],
        )
        assert bad_voice.returncode == 1, f"expected exit 1 for unknown voice, got {bad_voice.returncode}"

        # 2. Windows real SAPI voices enumeration
        v_res = run_win_speech(exe_wsl, ["voices"])
        assert v_res.returncode == 0, f"voices failed: {v_res.stderr!r}"
        v_json = assert_single_line_json(v_res.stdout, "win voices")
        assert v_json.get("backend") == "windows-sapi", v_json
        voices = v_json.get("voices", [])
        assert len(voices) >= 1, v_json
        voice_names = [v["name"] for v in voices]
        jp_voice = next((v["name"] for v in voices if v.get("culture", "").lower().startswith("ja")), voice_names[0])

        # 3. Real Windows 11 audio device speech completion
        dev_res = run_win_speech(
            exe_wsl,
            ["speak", "--text", "テスト", "--voice", jp_voice, "--volume", "10", "--rate", "4"],
        )
        assert dev_res.returncode == 0, f"device speak failed: {dev_res.stderr!r}"
        dev_json = assert_single_line_json(dev_res.stdout, "device speak")
        assert dev_json.get("status") == "completed", dev_json
        assert dev_json.get("backend") == "windows-sapi", dev_json

        # 4. Mid-speech stop via stdin "stop\n" + residual Win32_Process check
        unique_tag = uuid.uuid4().hex[:8]
        long_text = (
            f"識別子 {unique_tag}。操舵室のネイティブ音声読み上げ停止テストです。"
            "これは十分に長い日本語の文章であり、途中の停止要求によって即座に中断されることを確認します。"
            "繰り返します。操舵室のネイティブ音声読み上げ停止テストです。"
        )
        text_b64_marker = base64.b64encode(long_text.encode("utf-8")).decode("ascii")[:32]
        stop_proc = subprocess.Popen(
            [
                str(exe_wsl),
                "speak",
                "--text",
                long_text,
                "--voice",
                jp_voice,
                "--volume",
                "10",
                "--rate",
                "-2",
                "--timeout-ms",
                "30000",
            ],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        time.sleep(0.8)
        assert stop_proc.poll() is None, "long speech exited before stop signal was sent"
        t_stop = time.monotonic()
        stop_proc.stdin.write("stop\n")
        stop_proc.stdin.flush()
        out_stop, err_stop = stop_proc.communicate(timeout=10.0)
        stop_elapsed = time.monotonic() - t_stop
        assert stop_proc.returncode == 0, f"stop speak failed: rc={stop_proc.returncode} err={err_stop!r}"
        assert stop_elapsed < 5.0, f"stop took too long: {stop_elapsed:.2f}s"
        stop_json = assert_single_line_json(out_stop, "stop speak")
        assert stop_json.get("status") == "stopped", stop_json
        stop_proc = None

        residual = count_win_powershell_matching(text_b64_marker)
        assert residual == 0, f"found {residual} residual powershell.exe processes after stop"

        # 5. Real WAV synthesis + non-silent PCM check + non-overwrite protection
        wav_wsl = win_scratch_wsl / "speech_out.wav"
        wav_win = wslpath(str(wav_wsl), to_windows=True)
        wav_res = run_win_speech(
            exe_wsl,
            ["speak", "--text", "操舵室音声合成テスト", "--voice", jp_voice, "--out-wav", wav_win],
        )
        assert wav_res.returncode == 0, f"wav speak failed: {wav_res.stderr!r}"
        wav_json = assert_single_line_json(wav_res.stdout, "wav speak")
        assert wav_json.get("status") == "completed", wav_json
        wav_info = verify_non_silent_wav(wav_wsl)
        wav_sha = sha256_file(wav_wsl)

        # Re-running against existing WAV must fail with exit 1 and keep original SHA-256 intact
        dup_res = run_win_speech(
            exe_wsl,
            ["speak", "--text", "上書き禁止テスト", "--voice", jp_voice, "--out-wav", wav_win],
        )
        assert dup_res.returncode == 1, f"expected exit 1 on existing WAV, got {dup_res.returncode}"
        assert sha256_file(wav_wsl) == wav_sha, "existing WAV was modified on overwrite attempt"

        # 6. Linux boundaries (`soda-desktop-speech` & `soda-desktop-assistant os-speech`)
        linux_speech_res = check_linux_binary([str(linux_speech)], "linux soda-desktop-speech")
        linux_assistant_res = check_linux_binary(
            [str(linux_assistant), "os-speech"],
            "linux soda-desktop-assistant os-speech",
        )

        print(
            json.dumps(
                {
                    "ok": True,
                    "win_exe": str(exe_wsl),
                    "win_exe_sha256": exe_sha,
                    "win_voices": voice_names,
                    "selected_voice": jp_voice,
                    "device_speak_elapsed_ms": dev_json["elapsed_ms"],
                    "stop_elapsed_s": round(stop_elapsed, 3),
                    "residual_powershell_count": residual,
                    "wav": wav_info,
                    "wav_overwrite_refused": True,
                    "linux_speech": linux_speech_res,
                    "linux_assistant_os_speech": linux_assistant_res,
                },
                ensure_ascii=False,
            )
        )
    finally:
        if stop_proc is not None and stop_proc.poll() is None:
            stop_proc.kill()
            stop_proc.wait(timeout=5)
        shutil.rmtree(win_scratch_wsl, ignore_errors=True)


if __name__ == "__main__":
    main()
