#!/usr/bin/env python3
"""Real macOS Python synthesis + afplay playback/stop + macOS say smoke (T10.04.macos).

Verifies on macOS (`macos-15-intel` / Apple Silicon) using compiled Mach-O binaries:
1. `soda-desktop-voice`:
   - `--help` exit 0; invalid args / relative path / empty text / `--device abc` exit 2.
   - `devices` enumerates >= 1 macOS playback device (`backend == "macos-afplay"`).
   - `speakers` queries `/speakers` over loopback HTTP via real macOS Python worker and leaves 0 residual workers.
   - `synthesize --output` writes a valid `RIFF`/`WAVE` WAV and refuses a second write (exit 1, SHA-256 unchanged).
   - `speak --device 0` plays a 0.3s silent PCM WAV via `/usr/bin/afplay` (`completed`).
   - `speak --device 0` plays a 6.0s silent PCM WAV, receives stdin `"stop\\n"` after 0.5s ->
     stops immediately (< 5s, `status == "stopped"`, exit 0, 0 residual python/afplay), and
     immediately re-running `speak --device 0` succeeds (`completed`).
   - Corrupt WAV returned by worker and nonexistent `--device 999` are rejected with exit 1.
2. `soda-desktop-speech`:
   - `--help` exit 0.
   - `voices` lists real macOS `/usr/bin/say -v ?` voices (`backend == "macos-say"`, >= 1 voice).
   - `speak --out-wav` writes a valid `RIFF`/`WAVE` WAV and refuses overwrite (exit 1).
"""

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import time

MACHO_MAGICS = (
    b"\xcf\xfa\xed\xfe",  # MH_MAGIC_64 (little-endian)
    b"\xfe\xed\xfa\xcf",  # MH_CIGAM_64
    b"\xca\xfe\xba\xbe",  # FAT_MAGIC
    b"\xbe\xba\xfe\xca",  # FAT_CIGAM
)

WORKER_SCRIPT = r'''"""Isolated macOS Python voice worker implementing worker.py HTTP contract."""
import argparse
import http.server
import json
import os
import socketserver
import struct
import sys
import threading
import urllib.parse


class FastHTTPServer(http.server.HTTPServer):
    def server_bind(self):
        socketserver.TCPServer.server_bind(self)
        host, port = self.server_address[:2]
        self.server_name = host
        self.server_port = port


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
        if self.path == "/health":
            self._send(200, "application/json", b'{"ok":true}')
            return
        if self.path == "/speakers":
            payload = json.dumps([
                {
                    "name": "ZundamonTest",
                    "speaker_uuid": "00000000-0000-0000-0000-000000000001",
                    "styles": [{"name": "Normal", "id": 3}],
                }
            ]).encode("utf-8")
            self._send(200, "application/json", payload)
            return
        self._send(404, "application/json", b'{"error":"not_found"}')

    def do_POST(self):
        parsed = urllib.parse.urlsplit(self.path)
        qs = urllib.parse.parse_qs(parsed.query)
        length = int(self.headers.get("Content-Length", "0"))
        body = self.rfile.read(length) if length > 0 else b""
        if parsed.path == "/audio_query":
            text = (qs.get("text") or [""])[0]
            speaker = int((qs.get("speaker") or ["0"])[0])
            payload = json.dumps({"text": text, "speaker": speaker}).encode("utf-8")
            self._send(200, "application/json", payload)
            return
        if parsed.path == "/synthesis":
            try:
                q = json.loads(body.decode("utf-8"))
            except Exception:
                q = {}
            text = str(q.get("text", ""))
            if "CORRUPT_WAV" in text:
                self._send(200, "audio/wav", b"NOT_A_WAV_HEADER_1234567890")
                return
            duration_ms = 6000 if "LONG_PLAYBACK" in text else 300
            self._send(200, "audio/wav", make_silent_wav(duration_ms))
            return
        self._send(404, "application/json", b'{"error":"not_found"}')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--runtime-dir", required=True)
    parser.add_argument("--data-dir", required=True)
    parser.add_argument("--managed", action="store_true")
    parser.add_argument("--port", type=int, default=0)
    parser.add_argument("--expected-version", default="")
    args, _ = parser.parse_known_args()

    if args.managed:
        def watch_stdin():
            try:
                sys.stdin.buffer.read()
            except Exception:
                pass
            os._exit(0)
        threading.Thread(target=watch_stdin, daemon=True).start()

    server = FastHTTPServer(("127.0.0.1", args.port), Handler)
    ready = json.dumps({
        "ready": True,
        "port": server.server_port,
        "version": args.expected_version or "0.16.0",
        "gpu": False,
        "pid": os.getpid(),
    })
    print(ready, flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
'''


def sha256_file(path: Path) -> str:
    h = sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def assert_macho(path: Path) -> None:
    magic = path.read_bytes()[:4]
    assert magic in MACHO_MAGICS, f"{path}: expected Mach-O magic, got {magic.hex()}"


def assert_single_line_json(text: str, label: str) -> dict:
    lines = [ln for ln in text.splitlines() if ln.strip()]
    assert len(lines) == 1, f"{label}: expected 1 JSON line, got {len(lines)}: {text!r}"
    obj = json.loads(lines[0])
    assert isinstance(obj, dict), f"{label}: expected JSON object, got {type(obj)}"
    return obj


def run_bin(binary: Path, args: list[str], stdin_text: str | None = None, timeout: float = 45.0):
    return subprocess.run(
        [str(binary), *args],
        input=stdin_text,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=timeout,
    )


def count_matching_procs(needle: str) -> int:
    r = subprocess.run(["ps", "-axo", "pid,command"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    if r.returncode != 0:
        return 0
    me = os.getpid()
    count = 0
    for line in r.stdout.splitlines()[1:]:
        parts = line.strip().split(None, 1)
        if len(parts) == 2:
            try:
                pid = int(parts[0])
            except ValueError:
                continue
            if pid != me and needle in parts[1]:
                count += 1
    return count


def main() -> None:
    parser = argparse.ArgumentParser(description="Real macOS voice & OS speech smoke (T10.04.macos)")
    parser.add_argument("--voice-bin", required=True)
    parser.add_argument("--speech-bin", default="")
    parser.add_argument("--python", default=sys.executable)
    args = parser.parse_args()

    voice_bin = Path(args.voice_bin).resolve()
    assert voice_bin.is_file(), f"missing voice bin: {voice_bin}"
    assert_macho(voice_bin)
    voice_sha = sha256_file(voice_bin)

    with tempfile.TemporaryDirectory(prefix="soda-macos-voice-") as tmp:
        root = Path(tmp)
        assets_dir = root / "assets"
        runtime_dir = root / "runtime"
        data_dir = root / "data"
        assets_dir.mkdir(mode=0o700)
        runtime_dir.mkdir(mode=0o700)
        data_dir.mkdir(mode=0o700)
        worker_path = assets_dir / "worker.py"
        worker_path.write_text(WORKER_SCRIPT, encoding="utf-8")

        profile_args = [
            "--python", str(Path(args.python).resolve()),
            "--assets-dir", str(assets_dir),
            "--runtime-dir", str(runtime_dir),
            "--data-dir", str(data_dir),
            "--core-version", "0.16.0",
        ]

        # 1. --help & invalid args
        r_help = run_bin(voice_bin, ["--help"])
        assert r_help.returncode == 0 and "soda-desktop-voice" in r_help.stdout

        for label, bad_args in [
            ("unknown-cmd", ["bogus"]),
            ("rel-python", ["speakers", "--python", "rel/python", "--assets-dir", str(assets_dir), "--runtime-dir", str(runtime_dir), "--data-dir", str(data_dir), "--core-version", "0.16.0"]),
            ("empty-text", ["speak", *profile_args, "--speaker", "3", "--text", "   "]),
            ("bad-device", ["speak", *profile_args, "--speaker", "3", "--text", "ok", "--device", "abc"]),
        ]:
            r_bad = run_bin(voice_bin, bad_args)
            assert r_bad.returncode == 2, f"{label}: expected exit 2, got {r_bad.returncode}: {r_bad.stderr}"
            assert r_bad.stdout == "", f"{label}: expected empty stdout"
            assert_single_line_json(r_bad.stderr, label)

        # 2. devices
        r_dev = run_bin(voice_bin, ["devices"])
        assert r_dev.returncode == 0, f"devices failed: {r_dev.stderr}"
        dev_obj = assert_single_line_json(r_dev.stdout, "devices")
        assert dev_obj["backend"] == "macos-afplay"
        assert len(dev_obj["devices"]) >= 1 and dev_obj["devices"][0]["index"] == 0

        # 3. speakers
        r_spk = run_bin(voice_bin, ["speakers", *profile_args])
        assert r_spk.returncode == 0, f"speakers failed: {r_spk.stderr}"
        spk_obj = assert_single_line_json(r_spk.stdout, "speakers")
        assert spk_obj["speakers"][0]["name"] == "ZundamonTest"
        time.sleep(0.2)
        assert count_matching_procs(str(worker_path)) == 0, "residual worker after speakers"

        # 4. synthesize + exclusive write protection
        out_wav = root / "synth.wav"
        r_syn = run_bin(voice_bin, ["synthesize", *profile_args, "--speaker", "3", "--text", "こんにちは", "--output", str(out_wav)])
        assert r_syn.returncode == 0, f"synthesize failed: {r_syn.stderr}"
        syn_obj = assert_single_line_json(r_syn.stdout, "synthesize")
        assert syn_obj["status"] == "completed"
        assert out_wav.is_file()
        raw_wav = out_wav.read_bytes()
        assert raw_wav[:4] == b"RIFF" and raw_wav[8:12] == b"WAVE"
        wav_sha = sha256_file(out_wav)

        r_syn2 = run_bin(voice_bin, ["synthesize", *profile_args, "--speaker", "3", "--text", "上書き禁止", "--output", str(out_wav)])
        assert r_syn2.returncode == 1, f"expected overwrite refusal exit 1, got {r_syn2.returncode}"
        assert sha256_file(out_wav) == wav_sha, "existing WAV was modified"

        # 5. speak short (0.3s)
        r_short = run_bin(voice_bin, ["speak", *profile_args, "--speaker", "3", "--text", "短い再生テスト", "--device", "0"])
        assert r_short.returncode == 0, f"short speak failed: {r_short.stderr}"
        short_obj = assert_single_line_json(r_short.stdout, "short speak")
        assert short_obj["status"] == "completed" and short_obj["backend"] == "macos-afplay"

        # 6. speak long (6.0s) + immediate stdin "stop"
        t0 = time.monotonic()
        proc = subprocess.Popen(
            [str(voice_bin), "speak", *profile_args, "--speaker", "3", "--text", "LONG_PLAYBACK", "--device", "0"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        time.sleep(1.2)
        assert proc.stdin is not None
        proc.stdin.write("stop\n")
        proc.stdin.flush()
        proc.stdin.close()
        out_s, err_s = proc.communicate(timeout=15.0)
        elapsed_stop = time.monotonic() - t0
        assert proc.returncode == 0, f"stop speak failed ({proc.returncode}): {err_s}"
        stop_obj = assert_single_line_json(out_s, "stop speak")
        assert stop_obj["status"] == "stopped", f"expected stopped, got {stop_obj}"
        assert elapsed_stop < 5.0, f"stop took too long: {elapsed_stop:.2f}s"
        time.sleep(0.2)
        assert count_matching_procs(str(worker_path)) == 0, "residual worker after stop"
        assert count_matching_procs("soda-voice-macos-") == 0, "residual afplay after stop"

        # Re-run speak immediately on device 0
        r_again = run_bin(voice_bin, ["speak", *profile_args, "--speaker", "3", "--text", "再再生テスト", "--device", "0"])
        assert r_again.returncode == 0, f"re-speak failed: {r_again.stderr}"
        assert assert_single_line_json(r_again.stdout, "re-speak")["status"] == "completed"

        # 7. Corrupt WAV & invalid device 999
        r_corrupt = run_bin(voice_bin, ["speak", *profile_args, "--speaker", "3", "--text", "CORRUPT_WAV", "--device", "0"])
        assert r_corrupt.returncode == 1
        assert_single_line_json(r_corrupt.stderr, "corrupt wav")

        r_bad_dev = run_bin(voice_bin, ["speak", *profile_args, "--speaker", "3", "--text", "ok", "--device", "999"])
        assert r_bad_dev.returncode == 1
        assert_single_line_json(r_bad_dev.stderr, "bad device 999")

        speech_summary = None
        if args.speech_bin:
            speech_bin = Path(args.speech_bin).resolve()
            assert speech_bin.is_file()
            assert_macho(speech_bin)
            speech_sha = sha256_file(speech_bin)

            r_sh = run_bin(speech_bin, ["--help"])
            assert r_sh.returncode == 0

            r_sv = run_bin(speech_bin, ["voices"])
            assert r_sv.returncode == 0, f"speech voices failed: {r_sv.stderr}"
            sv_obj = assert_single_line_json(r_sv.stdout, "speech voices")
            assert sv_obj["backend"] == "macos-say" and len(sv_obj["voices"]) >= 1

            say_wav = root / "say.wav"
            r_sw = run_bin(speech_bin, ["speak", "--text", "Sodashitsu macOS speech test", "--out-wav", str(say_wav)])
            assert r_sw.returncode == 0, f"speech out-wav failed: {r_sw.stderr}"
            sw_obj = assert_single_line_json(r_sw.stdout, "speech out-wav")
            assert sw_obj["status"] == "completed"
            assert say_wav.read_bytes()[:4] == b"RIFF"

            r_sw2 = run_bin(speech_bin, ["speak", "--text", "overwrite", "--out-wav", str(say_wav)])
            assert r_sw2.returncode == 1
            speech_summary = {
                "sha256": speech_sha,
                "voice_count": len(sv_obj["voices"]),
                "sample_voice": sv_obj["voices"][0]["name"],
                "wav_bytes": say_wav.stat().st_size,
            }

        print(json.dumps({
            "ok": True,
            "voice_bin_sha256": voice_sha,
            "devices": dev_obj["devices"],
            "short_elapsed_ms": short_obj["elapsed_ms"],
            "stop_elapsed_s": round(elapsed_stop, 3),
            "synth_wav_bytes": len(raw_wav),
            "speech": speech_summary,
        }, ensure_ascii=False))


if __name__ == "__main__":
    main()
