#!/usr/bin/env python3
"""Private actual codec processes. No SSH/server/auth acceptance is claimed."""
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import uuid

binary = str(Path(sys.argv[1]).resolve(strict=True))
channel = uuid.UUID("a0000000-0000-4000-8000-000000000001").bytes

def frame(kind, payload, seq=1):
    return b"SDB1" + bytes([kind, 0, 0, 0]) + struct.pack(">I", len(payload)) + channel + struct.pack(">Q", seq) + payload

with tempfile.TemporaryDirectory(prefix="soda-machine-codec-") as temporary:
    private = Path(temporary)
    os.chmod(private, 0o700)
    environment = {"HOME": str(private), "TMPDIR": str(private), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
    # Check full binary data plus non-ASCII state directory as inert control data.
    payload = bytes(range(256)) * 64
    positive = frame(1, json.dumps({"version": 1, "state_dir": "/srv/制作 作業"}, ensure_ascii=False).encode()) + frame(11, payload, 2)
    result = subprocess.run([binary], input=positive, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=environment, cwd=private, timeout=10)
    assert result.returncode == 0 and result.stdout == positive and not result.stderr, "codec roundtrip failed"
    invalid = {
        "magic": b"BAD!" + positive[4:],
        "truncated": frame(11, b"hello")[:-1],
        "oversize-header": b"SDB1" + bytes([11, 0, 0, 0]) + struct.pack(">I", 16385) + channel + struct.pack(">Q", 1),
        "unknown-version": frame(1, b'{"version":2,"state_dir":"/s"}'),
        "old-role": frame(4, b'{"request_id":"a0000000-0000-4000-8000-000000000002","role":"terminal"}'),
    }
    for name, data in invalid.items():
        result = subprocess.run([binary], input=data, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=environment, cwd=private, timeout=10)
        assert result.returncode != 0 and result.stderr == b"machine codec rejected\n", f"codec rejection failed: {name}"
    print(json.dumps({"scope": "codec process only; SSH/auth/runtime pending", "positive_processes": 1, "rejection_processes": len(invalid), "private_home_cwd_path": True, "binary_roundtrip_sha256": hashlib.sha256(positive).hexdigest()}))
