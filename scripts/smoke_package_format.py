#!/usr/bin/env python3
"""Inert portable packages: actual Rust SDK binary and complete local Node SDK."""
import hashlib
import json
from pathlib import Path
import platform
import shutil
import struct
import subprocess
import sys
import tempfile

binary = Path(sys.argv[1]).resolve(strict=True)
native = Path(sys.argv[2]).resolve(strict=True)
sdk = Path(sys.argv[3]).resolve(strict=True)
arch = {"x86_64": "x86_64", "aarch64": "aarch64"}[platform.machine()]
with tempfile.TemporaryDirectory(prefix="soda-package-format-") as directory:
    root = Path(directory)
    home = root / "home"
    home.mkdir(mode=0o700)
    env = {"HOME": str(home), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}

    def invoke(args, code=0):
        result = subprocess.run([str(binary), "plugin", *args], cwd=root,
                                env=env, stdin=subprocess.DEVNULL,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                timeout=20)
        assert result.returncode == code, result.stderr.decode(errors="replace")
        if code == 0:
            assert not result.stderr
            return json.loads(result.stdout)
        assert not result.stdout
        return json.loads(result.stderr)

    for kind in ("native", "javascript"):
        source = root / kind
        source.mkdir(mode=0o700)
        if kind == "native":
            files = ["observer"]
            shutil.copyfile(native, source / "observer")
            execution = {"kind": "native", "entry": "observer", "args": [],
                         "target": {"os": "linux", "arch": arch}}
        else:
            files = ["package.json", "index.d.ts", "examples/observer.mjs"]
            files += ["src/" + name for name in
                      ("index.mjs", "error.mjs", "json.mjs", "wire.mjs",
                       "session.mjs", "stdio.mjs")]
            for name in files:
                target = source / name
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(sdk / name, target)
            execution = {"kind": "javascript", "entry": "examples/observer.mjs", "args": []}
        manifest = {"schema_version": 1, "id": kind + "-observer", "version": "1.0.0",
                    "name": "Observer", "description": "inert package verification",
                    "execution": execution, "files": [
                        {"path": name, "executable": kind == "native"} for name in files]}
        (source / "soda-plugin.json").write_text(json.dumps(manifest), encoding="utf-8")
        (source / "UNLISTED").write_text("must not be included", encoding="utf-8")
        output = root / (kind + ".sodaplugin")
        packed = invoke(["pack", str(source), "--out", str(output)])
        verified = invoke(["inspect", str(output)])
        assert packed["status"] == "packed" and packed["effect"] == "replaced"
        assert verified["status"] == "verified" and verified["effect"] == "none"
        encoded = output.read_bytes()
        assert packed["digest"] == verified["digest"] == hashlib.sha256(encoded).hexdigest()
        assert len(encoded) == packed["bytes"] == verified["bytes"] <= 32 * 1024 * 1024
        assert packed["files"] == len(files) == len(verified["files"])
        assert encoded[:8] == b"SODAPKG\x01"
        size, = struct.unpack("<I", encoded[8:12])
        assert size <= 128 * 1024
        header = json.loads(encoded[12:12 + size])
        cursor = 12 + size
        assert header["manifest"] == verified["manifest"]
        for record, name in zip(header["files"], files, strict=True):
            data = encoded[cursor:cursor + record["bytes"]]
            assert record["path"] == name and data == (source / name).read_bytes()
            assert record["sha256"] == hashlib.sha256(data).hexdigest()
            cursor += record["bytes"]
        assert cursor == len(encoded)
        conflict = invoke(["pack", str(source), "--out", str(output)], 2)
        assert conflict["effect"] == "none" and output.read_bytes() == encoded
        altered = bytearray(encoded)
        altered[-1] ^= 1
        output.write_bytes(altered)
        assert invoke(["inspect", str(output)], 2)["error"]["kind"] == "Integrity"
        assert not (root / "extensions.json").exists()
        assert not (root / "EXECUTED").exists()
        print(kind + ": actual SDK files, portable current container, independent hashes, no overwrite/execute/register passed")
