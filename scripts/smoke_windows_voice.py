#!/usr/bin/env python3
"""Real Windows 11 Python synthesis + Win32 waveOut playback/stop smoke (T10.04.windows).

Verifies on Windows 11 `soda-desktop-voice.exe` (PE MZ + SHA-256) with real Windows Python
(`C:\\Python314\\python.exe`) implementing the exact `crates/server/assets/voice-core/worker.py`
managed HTTP contract:
1. `--help` exit 0; invalid args / relative path / empty text / non-numeric `--device abc` exit 2.
2. `devices` enumerates >= 1 real Win32 `waveOut` hardware playback device.
3. `speakers` queries `/speakers` over loopback HTTP and leaves 0 residual `python.exe` workers.
4. `synthesize --output` writes a valid `RIFF`/`WAVE` WAV and refuses a second write to the same
   path (exit 1, SHA-256 unchanged).
5. `speak --device 0` plays a short 0.3s silent PCM WAV to real Windows 11 `waveOut` (`completed`).
6. `speak --device 0` plays a 6.0s silent PCM WAV, receives stdin `"stop\\n"` after 0.5s ->
   stops immediately (< 5s, `status == "stopped"`, exit 0, 0 residual `python.exe`), and
   immediately re-running `speak --device 0` on the same device succeeds (`completed`).
7. Corrupt WAV returned by worker and nonexistent `--device 999` are rejected with exit 1.
"""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time
import uuid

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

from smoke_windows_cli import assert_single_line_json
from smoke_windows_desktop_webview import run_cmd_echo, sha256_file, wslpath


WORKER_SCRIPT = r'''"""Isolated Windows Python voice worker implementing worker.py HTTP contract."""
import argparse
import http.server
import json
import os
import struct
import sys
import threading
import urllib.parse


def make_silent_wav(duration_ms: int, sample_rate: int = 16000) -> bytes:
    frames = int(sample_rate * duration_ms / 1000)
    data = b"\x00\x00" * frames
    riff_len = 36 + len(data)
    header = struct.pack(
        "<4sI4s4sIHHIIHH4sI",
        b"RIFF",
        riff_len,
        b"WAVE",
        b"fmt ",
        16,
        1,
        1,
        sample_rate,
        sample_rate * 2,
        2,
        16,
        b"data",
        len(data),
    )
    return header + data


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass

    def _send(self, code: int, ctype: str, body: bytes):
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        parsed = urllib.parse.urlsplit(self.path)
        if parsed.path == "/speakers":
            payload = json.dumps(
                [{"name": "WinSmokeSpeaker", "styles": [{"id": 8, "name": "Normal"}]}]
            ).encode("utf-8")
            self._send(200, "application/json", payload)
            return
        self._send(404, "text/plain", b"not found")

    def do_POST(self):
        parsed = urllib.parse.urlsplit(self.path)
        length = int(self.headers.get("Content-Length", "0"))
        body = self.rfile.read(length) if length > 0 else b""
        if parsed.path == "/audio_query":
            qs = urllib.parse.parse_qs(parsed.query)
            text = qs.get("text", [""])[0]
            payload = json.dumps({"text": text}).encode("utf-8")
            self._send(200, "application/json", payload)
            return
        if parsed.path == "/synthesis":
            req = json.loads(body.decode("utf-8"))
            text = req.get("text", "")
            if "CORRUPT_WAV" in text:
                self._send(200, "audio/wav", b"NOT_A_VALID_WAV_PAYLOAD")
                return
            if "LONG_SPEAK" in text:
                wav = make_silent_wav(6000)
            else:
                wav = make_silent_wav(300)
            self._send(200, "audio/wav", wav)
            return
        self._send(404, "text/plain", b"not found")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--runtime-dir", required=True)
    parser.add_argument("--data-dir")
    parser.add_argument("--managed", action="store_true")
    parser.add_argument("--port", type=int, default=0)
    parser.add_argument("--expected-version")
    args = parser.parse_args()
    if args.managed:
        def parent_watch():
            sys.stdin.buffer.read()
            os._exit(0)
        threading.Thread(target=parent_watch, daemon=True).start()
    server = http.server.HTTPServer(("127.0.0.1", args.port), Handler)
    print(
        json.dumps(
            {
                "ready": True,
                "port": server.server_port,
                "version": args.expected_version or "0.17.1",
                "gpu": False,
            }
        ),
        flush=True,
    )
    server.serve_forever()


if __name__ == "__main__":
    main()
'''


def run_win_voice(exe_wsl: Path, args: list[str], timeout: float = 30.0):
    return subprocess.run(
        [str(exe_wsl), *args],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=timeout,
    )


def count_win_python_matching(marker: str) -> int:
    ps = (
        f"$m = '{marker}'; "
        "$n = @(Get-CimInstance Win32_Process -Filter \"Name='python.exe'\" "
        "| Where-Object { $_.CommandLine -and $_.CommandLine.Contains($m) }).Count; "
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


def main() -> None:
    parser = argparse.ArgumentParser(description="Real Windows 11 Python + waveOut voice smoke (T10.04.windows)")
    parser.add_argument("--win-exe", default="", help="Path to Windows soda-desktop-voice.exe (WSL path)")
    parser.add_argument("--win-python", default=r"C:\Python314\python.exe")
    args = parser.parse_args()

    os.umask(0o077)
    win_temp_win = run_cmd_echo("TEMP")
    win_temp_wsl = Path(wslpath(win_temp_win, to_windows=False))
    exe_wsl = (
        Path(args.win_exe)
        if args.win_exe
        else (win_temp_wsl / "soda-win-target" / "release" / "soda-desktop-voice.exe")
    )
    exe_wsl = exe_wsl.resolve(strict=True)
    header = exe_wsl.read_bytes()[:2]
    assert header == b"MZ", f"expected PE MZ header for {exe_wsl}, got {header!r}"
    exe_sha = sha256_file(exe_wsl)

    run_tag = f"soda-win-voice-{uuid.uuid4().hex[:10]}"
    scratch_wsl = win_temp_wsl / run_tag
    assets_wsl = scratch_wsl / "assets"
    runtime_wsl = scratch_wsl / "runtime"
    data_wsl = scratch_wsl / "data"
    for d in (assets_wsl, runtime_wsl, data_wsl):
        d.mkdir(parents=True, exist_ok=True)
    (assets_wsl / "worker.py").write_text(WORKER_SCRIPT, encoding="utf-8")

    assets_win = wslpath(str(assets_wsl), to_windows=True)
    runtime_win = wslpath(str(runtime_wsl), to_windows=True)
    data_win = wslpath(str(data_wsl), to_windows=True)
    common_profile = [
        "--python",
        args.win_python,
        "--assets-dir",
        assets_win,
        "--runtime-dir",
        runtime_win,
        "--data-dir",
        data_win,
        "--core-version",
        "0.17.1",
    ]

    stop_proc = None
    try:
        # 1. CLI boundaries (exit 0 / exit 2)
        h = run_win_voice(exe_wsl, ["--help"])
        assert h.returncode == 0, h.stderr

        for bad in (
            [],
            ["bogus"],
            ["devices", "extra"],
            ["speak", "--python", "relative\\python.exe", "--assets-dir", assets_win, "--runtime-dir", runtime_win, "--data-dir", data_win, "--core-version", "0.17.1", "--speaker", "8", "--text", "hi"],
            ["speak", *common_profile, "--speaker", "8", "--text", "   "],
            ["speak", *common_profile, "--speaker", "8", "--text", "hi", "--device", "abc"],
        ):
            r = run_win_voice(exe_wsl, bad)
            assert r.returncode == 2, f"expected exit 2 for {bad}, got {r.returncode}: {r.stderr!r}"

        # 2. Real Windows waveOut devices
        d_res = run_win_voice(exe_wsl, ["devices"])
        assert d_res.returncode == 0, f"devices failed: {d_res.stderr!r}"
        d_json = assert_single_line_json(d_res.stdout, "win devices")
        assert d_json.get("backend") == "windows-waveout", d_json
        devices = d_json.get("devices", [])
        assert len(devices) >= 1, d_json

        # 3. speakers via real Windows Python worker + 0 residual python.exe
        sp_res = run_win_voice(exe_wsl, ["speakers", *common_profile])
        assert sp_res.returncode == 0, f"speakers failed: {sp_res.stderr!r}"
        sp_json = assert_single_line_json(sp_res.stdout, "win speakers")
        assert sp_json["speakers"][0]["name"] == "WinSmokeSpeaker", sp_json
        assert count_win_python_matching(run_tag) == 0, "residual python.exe after speakers"

        # 4. synthesize + exclusive non-overwrite protection
        wav_wsl = scratch_wsl / "synth.wav"
        wav_win = wslpath(str(wav_wsl), to_windows=True)
        syn_res = run_win_voice(
            exe_wsl,
            ["synthesize", *common_profile, "--speaker", "8", "--text", "日本語合成テスト", "--output", wav_win],
        )
        assert syn_res.returncode == 0, f"synthesize failed: {syn_res.stderr!r}"
        syn_json = assert_single_line_json(syn_res.stdout, "win synthesize")
        assert syn_json.get("status") == "completed" and syn_json.get("bytes", 0) > 44, syn_json
        raw = wav_wsl.read_bytes()
        assert raw[:4] == b"RIFF" and raw[8:12] == b"WAVE", raw[:12]
        wav_sha = sha256_file(wav_wsl)

        dup_res = run_win_voice(
            exe_wsl,
            ["synthesize", *common_profile, "--speaker", "8", "--text", "上書き禁止", "--output", wav_win],
        )
        assert dup_res.returncode == 1, f"expected exit 1 on existing output, got {dup_res.returncode}"
        assert sha256_file(wav_wsl) == wav_sha, "existing WAV modified on overwrite attempt"

        # 5. speak (short 0.3s silent WAV) -> real Windows waveOut completion
        short_res = run_win_voice(
            exe_wsl,
            ["speak", *common_profile, "--speaker", "8", "--text", "SHORT_SPEAK", "--device", "0"],
        )
        assert short_res.returncode == 0, f"short speak failed: {short_res.stderr!r}"
        short_json = assert_single_line_json(short_res.stdout, "win short speak")
        assert short_json.get("status") == "completed" and short_json.get("device") == 0, short_json

        # 6. speak (long 6.0s silent WAV) + mid-playback "stop\n" + residual=0 + immediate replay
        stop_proc = subprocess.Popen(
            [str(exe_wsl), "speak", *common_profile, "--speaker", "8", "--text", "LONG_SPEAK", "--device", "0"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        time.sleep(0.8)
        assert stop_proc.poll() is None, "long speak exited before stop signal"
        t_stop = time.monotonic()
        stop_proc.stdin.write("stop\n")
        stop_proc.stdin.flush()
        out_stop, err_stop = stop_proc.communicate(timeout=10.0)
        stop_elapsed = time.monotonic() - t_stop
        assert stop_proc.returncode == 0, f"stop speak failed: rc={stop_proc.returncode} err={err_stop!r}"
        assert stop_elapsed < 5.0, f"stop took too long: {stop_elapsed:.2f}s"
        stop_json = assert_single_line_json(out_stop, "win stop speak")
        assert stop_json.get("status") == "stopped", stop_json
        stop_proc = None

        residual = count_win_python_matching(run_tag)
        assert residual == 0, f"found {residual} residual python.exe after stop"

        replay_res = run_win_voice(
            exe_wsl,
            ["speak", *common_profile, "--speaker", "8", "--text", "REPLAY_OK", "--device", "0"],
        )
        assert replay_res.returncode == 0, f"replay after stop failed: {replay_res.stderr!r}"
        replay_json = assert_single_line_json(replay_res.stdout, "win replay")
        assert replay_json.get("status") == "completed", replay_json

        # 7. Corrupt WAV & nonexistent device index -> exit 1
        bad_wav = run_win_voice(
            exe_wsl,
            ["speak", *common_profile, "--speaker", "8", "--text", "CORRUPT_WAV", "--device", "0"],
        )
        assert bad_wav.returncode == 1, f"expected exit 1 on corrupt WAV, got {bad_wav.returncode}"

        bad_dev = run_win_voice(
            exe_wsl,
            ["speak", *common_profile, "--speaker", "8", "--text", "SHORT_SPEAK", "--device", "999"],
        )
        assert bad_dev.returncode == 1, f"expected exit 1 on nonexistent device 999, got {bad_dev.returncode}"

        assert count_win_python_matching(run_tag) == 0, "residual python.exe at end of smoke"

        print(
            json.dumps(
                {
                    "ok": True,
                    "win_exe": str(exe_wsl),
                    "win_exe_sha256": exe_sha,
                    "win_python": args.win_python,
                    "win_devices": [d["name"] for d in devices],
                    "synth_wav_bytes": syn_json["bytes"],
                    "overwrite_refused": True,
                    "short_speak_elapsed_ms": short_json["elapsed_ms"],
                    "stop_elapsed_s": round(stop_elapsed, 3),
                    "replay_after_stop": replay_json["status"],
                    "corrupt_wav_exit1": True,
                    "bad_device_exit1": True,
                    "residual_python_count": 0,
                },
                ensure_ascii=False,
            )
        )
    finally:
        if stop_proc is not None and stop_proc.poll() is None:
            stop_proc.kill()
            stop_proc.wait(timeout=5)
        shutil.rmtree(scratch_wsl, ignore_errors=True)


if __name__ == "__main__":
    main()
