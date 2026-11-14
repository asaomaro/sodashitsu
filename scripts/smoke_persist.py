#!/usr/bin/env python3
"""Exercise release persistence APIs and two independent cooperative writers."""
import os
import pathlib
import subprocess
import sys
import tempfile

if len(sys.argv) != 3 or not sys.platform.startswith("linux"):
    raise SystemExit("smoke_persist: Linux and example/fixture paths required")
example, fixture = map(os.path.abspath, sys.argv[1:])
with tempfile.TemporaryDirectory(prefix="soda-persist-smoke-") as temporary:
    root = pathlib.Path(temporary)
    subprocess.run([example, str(root)], check=True, timeout=20)
with tempfile.TemporaryDirectory(prefix="soda-persist-peers-") as temporary:
    root = pathlib.Path(temporary)
    (root / "state").write_bytes(b"0")
    peers = []
    try:
        for _ in range(2):
            peers.append(subprocess.Popen([fixture, "counter", str(root), "12"], stdin=subprocess.PIPE,
                                          stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True))
        for peer in peers:
            peer.stdin.write("g")
            peer.stdin.flush()
        for peer in peers:
            output, error = peer.communicate(timeout=20)
            if peer.returncode or output != "ready\ndone\n" or error:
                raise RuntimeError("release persistence peer failed")
        if (root / "state").read_bytes() != b"24" or sorted(p.name for p in root.iterdir()) != ["state"]:
            raise RuntimeError("persistence peer lost update or cleanup")
    finally:
        for peer in peers:
            if peer.poll() is None:
                peer.kill()
            peer.wait()
print("persistence_smoke: release two-process read/modify/write passed")
