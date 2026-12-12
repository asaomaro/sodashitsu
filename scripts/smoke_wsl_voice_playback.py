#!/usr/bin/env python3
"""Real WSL2 + WSLg voice synthesis, playback, and cancellation verification (T10.04.linux-wsl):
1. Verify real WSL2 (WSL_INTEROP/WSL_DISTRO_NAME) and WSLg PulseServer UNIX socket (PULSE_SERVER).
2. Verify `aplay -L` enumerates WSL2 ALSA devices (`default`, `pipewire`, `null`) without ALSA_CONFIG_PATH override.
3. Reuse `smoke_voice_alsa_playback.stop_playback`: SIGINT(130)/SIGTERM(143) cancellation, process-group reclamation,
   same-device recovery, invalid WAV refusal, and missing `aplay` refusal.
4. Reuse `smoke_voice_alsa_playback.real_playback`: real VOICEVOX CORE 0.17.1 WAV synthesis validation,
   exact PCM byte match on isolated ALSA file/null (explicit `--device capture` & default), and invalid device refusal.
5. Verify live WSLg playback paths without emitting sound to physical speakers:
   - `soda voice speak --device null` with real VOICEVOX CORE 0.17.1 + resolved `aplay` on PATH (exit 0, empty stdout)
   - Verified 0.1s silent WAV (24kHz, 16-bit, mono, 2400 zero frames) streamed to `aplay -q -D default` and `aplay -q -D pipewire`
     under live `PULSE_SERVER` (exit 0, empty stderr).
"""
from array import array
import io
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import wave

SCRIPTS_DIR = Path(__file__).resolve().parent
ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

from smoke_voice_alsa_playback import real_playback, speak, stop_playback
from smoke_voice_python_worker import ASSETS


def require_wslg_audio_env():
    if not (os.environ.get("WSL_INTEROP") or os.environ.get("WSL_DISTRO_NAME")):
        raise AssertionError("WSL_INTEROP or WSL_DISTRO_NAME must be set (real WSL2 environment required)")
    pulse = os.environ.get("PULSE_SERVER", "")
    assert pulse, "PULSE_SERVER must be set (real WSLg environment required)"
    sock_path = Path(pulse[len("unix:"):] if pulse.startswith("unix:") else pulse)
    assert sock_path.is_socket(), f"WSLg PulseServer socket not found: {pulse!r} -> {sock_path}"
    return pulse, sock_path


def resolve_aplay() -> Path:
    requested = os.environ.get("SODA_TEST_APLAY")
    if requested:
        found = shutil.which(requested) or (requested if Path(requested).is_file() else None)
        assert found, f"SODA_TEST_APLAY not found: {requested}"
        return Path(found).resolve(strict=True)
    system = shutil.which("aplay")
    if system:
        return Path(system).resolve(strict=True)
    fixture_aplay = ROOT / ".git/aidev-notification-fixtures/reminders-primary/alsa/usr/bin/aplay"
    assert fixture_aplay.is_file(), "install aplay or set SODA_TEST_APLAY"
    return fixture_aplay.resolve(strict=True)


def make_silent_wav() -> bytes:
    buf = io.BytesIO()
    with wave.open(buf, "wb") as wav:
        wav.setnchannels(1)
        wav.setsampwidth(2)
        wav.setframerate(24000)
        wav.writeframes(b"\x00\x00" * 2400)
    raw = buf.getvalue()
    # Explicitly verify header and all-zero samples
    with wave.open(io.BytesIO(raw), "rb") as check:
        assert check.getnchannels() == 1
        assert check.getsampwidth() == 2
        assert check.getframerate() == 24000
        assert check.getnframes() == 2400
        samples = array("h", check.readframes(2400))
        assert len(samples) == 2400 and all(s == 0 for s in samples)
    return raw


def clean_wslg_env(aplay_dir: Path) -> dict:
    env = {k: v for k, v in os.environ.items() if k != "ALSA_CONFIG_PATH"}
    env["PATH"] = f"{aplay_dir}:{env.get('PATH', '/usr/bin:/bin')}"
    return env


def verify_wslg_devices_and_paths(soda: str, aplay: Path, root: Path):
    aplay_dir = root / "wslg-aplay-bin"
    aplay_dir.mkdir(mode=0o700)
    (aplay_dir / "aplay").symlink_to(aplay)
    env = clean_wslg_env(aplay_dir)

    # 1. Enumerate ALSA devices on real WSL2/WSLg
    listed = subprocess.run([str(aplay), "-L"], env=env, capture_output=True, text=True, timeout=10)
    assert listed.returncode == 0, listed.stderr
    device_names = {line.strip() for line in listed.stdout.splitlines() if line and not line[0].isspace()}
    for required in ("default", "pipewire", "null"):
        assert required in device_names, f"missing ALSA device {required!r} in {sorted(device_names)}"
    print(f"ok WSL2/WSLg aplay -L devices: {sorted(device_names)}", flush=True)

    # 2. Real VOICEVOX CORE 0.17.1 `soda voice speak --device null` under live WSLg env
    installed = Path(os.environ.get("SODA_TEST_VOICE_HOME", Path.home() / ".local/share/sodashitsu/voice-core"))
    data_dir = root / "wslg-null-state"
    data_dir.mkdir(mode=0o700)
    cmd = speak(soda, ASSETS, installed / "runtime", data_dir, "null", installed / "python")
    spoken = subprocess.run(cmd, env=env, capture_output=True, timeout=35)
    assert spoken.returncode == 0 and not spoken.stdout, spoken.stderr
    print("ok WSL2/WSLg real VOICEVOX CORE `soda voice speak --device null`", flush=True)

    # 3. Silent WAV stream through live WSLg `default` and `pipewire` ALSA paths
    silent_wav = make_silent_wav()
    for dev in ("default", "pipewire"):
        res = subprocess.run(
            [str(aplay), "-q", "-D", dev],
            input=silent_wav,
            env=env,
            capture_output=True,
            timeout=10,
        )
        assert res.returncode == 0 and not res.stderr, (dev, res.returncode, res.stderr)
    print("ok WSL2/WSLg silent WAV playback via live ALSA `default` and `pipewire`", flush=True)


def main():
    os.umask(0o077)
    pulse, sock_path = require_wslg_audio_env()
    soda = str((ROOT / "target/release/soda").resolve(strict=True))
    aplay = resolve_aplay()
    print(f"WSL2/WSLg audio env: PULSE_SERVER={pulse} ({sock_path}), aplay={aplay}", flush=True)

    with tempfile.TemporaryDirectory(prefix="soda-wsl-voice-") as tmp:
        root = Path(tmp)
        os.chmod(root, 0o700)
        for sig in (signal.SIGINT, signal.SIGTERM):
            (root / sig.name).mkdir(mode=0o700)

        verify_wslg_devices_and_paths(soda, aplay, root)
        stop_playback(soda, root)
        real_playback(soda, root, str(aplay))

    print("PASS: WSL2 + WSLg voice synthesis, playback, and cancellation E2E", flush=True)


if __name__ == "__main__":
    main()
