"""Exercise the release voice CLI without sending audio to the user's speakers."""
import io
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import wave

from smoke_voice_python_worker import (
    ASSETS, WORKER, arguments, fixture, live, running, stopped, validate_wav, wait_for,
)


def speak(soda, assets, runtime, data, device=None, python_path=None):
    command = arguments(soda, assets, runtime, data, "-", python_path)
    command[2] = "speak"
    index = command.index("--output")
    del command[index:index + 2]
    if device is not None:
        command.extend(["--device", device])
    return command


def alsa_env(root, binary):
    path = root / "aplay-path"
    path.mkdir()
    (path / "aplay").symlink_to(binary)
    config = root / "alsa.conf"
    file_pcm = f'''{{
    type file
    slave.pcm "null"
    file "{root / 'capture.pcm'}"
    format "raw"
}}'''
    config.write_text(f"""
pcm.null {{ type null }}
pcm.capture {file_pcm}
pcm.!default {file_pcm}
""")
    return {**os.environ, "PATH": str(path), "ALSA_CONFIG_PATH": str(config)}


def pcm(audio):
    with wave.open(io.BytesIO(audio), "rb") as wav:
        return wav.readframes(wav.getnframes())


def real_playback(soda, root, binary):
    installed = Path(os.environ.get("SODA_TEST_VOICE_HOME", Path.home() / ".local/share/sodashitsu/voice-core"))
    env = alsa_env(root, binary)
    settings = (soda, ASSETS, installed / "runtime", root / "core-state")
    result = subprocess.run(arguments(*settings, "-", installed / "python"), capture_output=True, timeout=35)
    assert result.returncode == 0, result.stderr
    validate_wav(result.stdout)
    expected = pcm(result.stdout)
    capture = root / "capture.pcm"
    for device in ("capture", "soda-device-that-does-not-exist", None):
        capture.unlink(missing_ok=True)
        result = subprocess.run(speak(*settings, device, installed / "python"), env=env,
            capture_output=True, timeout=35)
        assert not result.stdout
        if device == "soda-device-that-does-not-exist":
            assert result.returncode == 1 and b"Check the output device" in result.stderr, result.stderr
            assert not capture.exists()
        else:
            assert result.returncode == 0, result.stderr
            actual = capture.read_bytes()
            assert actual.startswith(expected), (device, len(actual), len(expected))
            # aplay can pad the final ALSA period with silence for a pipe.
            padding = actual[len(expected):]
            assert len(padding) < 6000 and not any(padding), (device, len(padding))
    print(f"ok real VOICEVOX WAVE matches {len(expected)} bytes of direct ALSA file/null PCM, including default and invalid device")


def stop_playback(soda, root):
    path = root / "blocked-player"
    path.mkdir()
    helper = path / "aplay"
    play_pids = root / "play-pids"
    next_audio = root / "next.wav"
    recover = root / "recover"
    helper.write_text(f"""#!/usr/bin/python3
import os
from pathlib import Path
import subprocess
import sys
assert sys.argv[1:] == ["-q", "-D", "capture"]
if Path({str(recover)!r}).exists():
    Path({str(next_audio)!r}).write_bytes(sys.stdin.buffer.read())
    sys.exit(0)
assert sys.stdin.buffer.raw.read(1) == b"R"
child = subprocess.Popen(["/bin/sleep", "60"])
Path({str(play_pids)!r}).write_text(f"{{os.getpid()}} {{child.pid}}\\n")
child.wait()
""")
    helper.chmod(0o700)
    env = {**os.environ, "PATH": str(path)}
    assets = root / "assets"
    assets.mkdir()
    (assets / "resident.py").write_bytes(WORKER.read_bytes())

    def player_pids():
        if play_pids.exists():
            values = play_pids.read_text().split()
            if len(values) == 2:
                return tuple(map(int, values))
        return None

    with running(["/bin/sleep", "60"]) as unrelated:
        for sig, status in ((signal.SIGINT, 130), (signal.SIGTERM, 143)):
            play_pids.unlink(missing_ok=True)
            participant = fixture(root / sig.name, "blocked-output")
            args = speak(soda, assets, root, participant, "capture")
            with subprocess.Popen(args, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
                try:
                    parent, descendant = wait_for(player_pids)
                    stopped(participant)
                    assert live(descendant) and process.poll() is None
                    process.send_signal(sig)
                    out, err = process.communicate(timeout=5)
                    assert process.returncode == status and not out, err
                    assert not Path(f"/proc/{parent}").exists() and not live(descendant)
                finally:
                    if process.poll() is None:
                        process.send_signal(signal.SIGTERM)
                        process.wait(timeout=5)
        recover.touch()
        result = subprocess.run(args, env=env, capture_output=True, timeout=8)
        assert result.returncode == 0 and not result.stdout, result.stderr
        assert pcm(next_audio.read_bytes()) == b"\xe8\x03" * (256 * 1024)
        stopped(participant)
        assert unrelated.poll() is None

    play_pids.unlink()
    recover.unlink()
    bad = fixture(root, "wrong-id")
    result = subprocess.run(speak(soda, assets, root, bad, "capture"), env=env,
        capture_output=True, timeout=8)
    assert result.returncode == 1 and b"invalid response" in result.stderr, result.stderr
    stopped(bad)
    assert not play_pids.exists()
    empty_path = root / "empty-path"
    empty_path.mkdir()
    missing = fixture(root, "blocked-output")
    result = subprocess.run(speak(soda, assets, root, missing, "capture"),
        env={**env, "PATH": str(empty_path)}, capture_output=True, timeout=8)
    assert result.returncode == 1 and b"could not start ALSA playback" in result.stderr, result.stderr
    stopped(missing)
    print("ok CLI cancels blocked actual players on both signals, reaps them, resumes on the same device, and blocks invalid WAV or absent player")


if __name__ == "__main__":
    soda = str(Path(sys.argv[1]).resolve(strict=True))
    requested = os.environ.get("SODA_TEST_APLAY", "aplay")
    available = shutil.which(requested)
    assert available, "set SODA_TEST_APLAY or install aplay"
    aplay = str(Path(available).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix="soda-voice-alsa-") as directory:
        root = Path(directory)
        for sig in (signal.SIGINT, signal.SIGTERM):
            (root / sig.name).mkdir()
        stop_playback(soda, root)
        real_playback(soda, root, aplay)
