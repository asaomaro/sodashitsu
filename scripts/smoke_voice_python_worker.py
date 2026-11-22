"""Verify the Rust voice CLI with the pinned Python process and isolated state."""
from array import array
from contextlib import contextmanager
import io
import os
from pathlib import Path
import select
import signal
import subprocess
import sys
import tempfile
import time
import wave

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "crates/server/assets/voice-core"
PYTHON = os.environ.get("SODA_TEST_VOICE_PYTHON", "/usr/bin/python3")

WORKER = r"""import base64, io, json, os, pathlib, struct, subprocess, sys, time, wave
config = json.loads(sys.stdin.readline())
directory = pathlib.Path(config['dataDir'])
mode = (directory / 'mode').read_text()
inference = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'],
    stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
(directory / 'pids').write_text(f'{os.getpid()} {inference.pid}')
if mode == 'starting':
    time.sleep(60)
print(json.dumps({'ready':True,'version':config['version'],'gpu':False}), flush=True)
packet = json.loads(sys.stdin.readline())
(directory / 'requested').write_text(packet['id'])
if mode == 'in-flight':
    time.sleep(60)
if mode == 'oversized':
    print('x' * (16 * 1024 * 1024 + 8192), flush=True)
    time.sleep(60)
audio = io.BytesIO()
with wave.open(audio, 'wb') as wav:
    wav.setparams((1, 2, 24000, 0, 'NONE', 'not compressed'))
    wav.writeframes(struct.pack('<h', 1000) * (256 * 1024 if mode == 'blocked-output' else 8))
result = {'kind':'bytes','mime':'audio/wav','base64':base64.b64encode(audio.getvalue()).decode()}
reply = json.dumps({'id': '00000000-0000-4000-8000-000000000001' if mode == 'wrong-id' else packet['id'],
    'ok':True,'result':result})
if mode == 'partial':
    print(reply, end='', flush=True)
    sys.exit(0)
print(reply, flush=True)
line = sys.stdin.readline()
if line:
    assert json.loads(line) == {'shutdown':True}
inference.terminate()
inference.wait()
"""


def wait_for(predicate, seconds=8):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        result = predicate()
        if result:
            return result
        time.sleep(0.01)
    raise AssertionError("voice fixture deadline")


def live(pid):
    try:
        state = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].strip()[0]
        return state not in "ZXx"
    except FileNotFoundError:
        return False


def pids(state):
    file = state / "pids"
    if not file.exists():
        return None
    values = file.read_text().split()
    return [int(value) for value in values] if len(values) == 2 else None


def stopped(state):
    parent, inference = pids(state)
    assert not Path(f"/proc/{parent}").exists(), "Rust did not reap the Python worker"
    assert not live(inference), "Python inference process still running"


def arguments(soda, assets, runtime, data, output, python_path=None):
    command = [soda, "voice", "synthesize", "--python", PYTHON, "--assets-dir", str(assets),
        "--runtime-dir", str(runtime), "--data-dir", str(data), "--core-version", "0.17.1",
        "--speaker", "8", "--text", "こんにちは。", "--output", str(output)]
    if python_path is not None:
        command.extend(["--python-path", str(python_path)])
    return command


@contextmanager
def running(command):
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE) as child:
        try:
            yield child
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=4)


def validate_wav(audio):
    with wave.open(io.BytesIO(audio), "rb") as wav:
        assert wav.getframerate() == 24000 and wav.getsampwidth() == 2
        count = wav.getnframes()
        samples = array("h", wav.readframes(count))
        assert count > 0 and len(samples) == count * wav.getnchannels()
        assert any(abs(sample) > 256 for sample in samples)
        assert wav.readframes(1) == b""


def real_core(soda, root):
    installed = Path(os.environ.get("SODA_TEST_VOICE_HOME", Path.home() / ".local/share/sodashitsu/voice-core"))
    assert (installed / "python").is_dir() and (installed / "runtime").is_dir(), "set SODA_TEST_VOICE_HOME to a CORE 0.17.1 installation"
    output = root / "voice.wav"
    result = subprocess.run(arguments(soda, ASSETS, installed / "runtime", root / "core-state", output,
        installed / "python"), capture_output=True, timeout=30)
    assert result.returncode == 0 and not result.stdout, result.stderr.decode()
    validate_wav(output.read_bytes())
    result = subprocess.run(arguments(soda, ASSETS, installed / "runtime", root / "core-state", "-",
        installed / "python"), capture_output=True, timeout=30)
    assert result.returncode == 0, result.stderr.decode()
    validate_wav(result.stdout)


def fixture(root, mode):
    data = root / mode
    data.mkdir(mode=0o700)
    (data / "mode").write_text(mode)
    return data


def blocked_output(soda, root, assets):
    state = fixture(root, "blocked-output")
    with running(arguments(soda, assets, root, state, "-")) as child:
        wait_for(lambda: pids(state))
        assert select.select([child.stdout], [], [], 8)[0], "WAV did not reach stdout"
        stopped(state)
        assert child.poll() is None, "stdout unexpectedly accepted the whole WAV"
        child.send_signal(signal.SIGTERM)
        try:
            assert child.wait(timeout=3) == 143
        except subprocess.TimeoutExpired as error:
            raise AssertionError("voice CLI ignored SIGTERM while stdout was blocked") from error
        assert child.stdout.read().startswith(b"RIFF")
    print("ok voice CLI exits on SIGTERM with stdout physically blocked")


def lifecycle(soda, root, assets):
    output = root / "untouched.wav"
    original = b"prior result"
    output.write_bytes(original)
    with running(["/bin/sleep", "60"]) as unrelated:
        for mode, notice in [("wrong-id", b"invalid response"), ("partial", b"invalid response"),
                ("oversized", b"exceeded the size limit")]:
            state = fixture(root, mode)
            result = subprocess.run(arguments(soda, assets, root, state, output), capture_output=True, timeout=8)
            assert result.returncode == 1 and not result.stdout and notice in result.stderr, result.stderr.decode()
            assert output.read_bytes() == original
            stopped(state)
        for mode, sig, status in [("starting", signal.SIGINT, 130), ("in-flight", signal.SIGTERM, 143)]:
            state = fixture(root, mode)
            with running(arguments(soda, assets, root, state, "-")) as child:
                wait_for(lambda: pids(state) if mode == "starting" else (state / "requested").exists())
                child.send_signal(sig)
                stdout, stderr = child.communicate(timeout=6)
                assert child.returncode == status and not stdout, stderr.decode()
                stopped(state)
        assert unrelated.poll() is None
    print("ok voice CLI validates framed responses and only ends its owned processes")


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix="soda-native-voice-") as directory:
        root = Path(directory)
        assets = root / "assets"
        assets.mkdir()
        (assets / "resident.py").write_text(WORKER)
        blocked_output(binary, root, assets)
        if sys.argv[2:] != ["--blocked-output"]:
            lifecycle(binary, root, assets)
            real_core(binary, root)
            print("ok voice CLI generates full real CORE WAV files and stdout")
