"""Check the actual kernel UID gate from another user in an isolated container."""
import json
import os
from pathlib import Path
import select
import socket
import struct
import subprocess
import sys
import tempfile
import time
import uuid


def session_count(state):
    return len(json.loads((state / "auth.json").read_bytes())["sessions"])


def request(state):
    record = json.loads((state / "bridge.json").read_bytes())
    instance = uuid.UUID(record["server_instance_id"])
    identity = state.stat()
    return "\0soda-tui-" + str(instance), b"SDT1\x01" + instance.bytes + struct.pack(">QQ", identity.st_dev, identity.st_ino)


def denied_other_uid(address, preamble):
    child = r"""
import socket
import sys
with socket.socket(socket.AF_UNIX) as peer:
    peer.settimeout(3)
    peer.connect(bytes.fromhex(sys.argv[1]))
    try:
        peer.sendall(bytes.fromhex(sys.argv[2]))
        incoming = peer.recv(1)
    except (BrokenPipeError, ConnectionResetError):
        incoming = b""
    assert incoming == b"", "a non-owner received a private response"
"""
    subprocess.run([sys.executable, "-c", child, address.encode().hex(), preamble.hex()],
                   user=65534, group=65534, extra_groups=[], cwd="/", check=True, timeout=5)


def main(binary):
    assert os.geteuid() == 0, "run this fixture as root inside the private container"
    with tempfile.TemporaryDirectory(prefix="soda-local-tui-peer-") as directory:
        root = Path(directory)
        state = root / "state"
        environment = {"PATH": "/usr/bin:/bin", "HOME": directory, "TMPDIR": directory, "LANG": "C.UTF-8"}
        with subprocess.Popen([binary, "serve", "--state-dir", str(state)], cwd=root, env=environment,
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as process:
            try:
                assert select.select([process.stdout], [], [], 8)[0], "server did not publish readiness"
                ready = process.stdout.readline()
                assert ready and json.loads(ready)["event"] == "ready"
                address, preamble = request(state)
                previous = session_count(state)
                denied_other_uid(address, preamble)
                assert session_count(state) == previous

                with socket.socket(socket.AF_UNIX) as owner:
                    owner.settimeout(3)
                    owner.connect(address)
                    owner.sendall(preamble)
                    assert owner.recv(1) == b"\x01"
                deadline = time.monotonic() + 4
                while session_count(state) != previous:
                    assert time.monotonic() < deadline, "an unreceived grant was retained"
                    time.sleep(0.02)
            finally:
                process.terminate()
                assert process.wait(timeout=12) == 0
    print("ok the real listener denied a different kernel UID and granted its owner only", flush=True)


if __name__ == "__main__":
    main(str(Path(sys.argv[1]).resolve(strict=True)))
