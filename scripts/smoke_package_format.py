#!/usr/bin/env python3
"""Inert portable packages: actual Rust SDK binary and complete local Node SDK."""
import hashlib
import json
from pathlib import Path
import platform
import shutil
import stat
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
                       "session.mjs", "stdio.mjs", "app.mjs", "artifact.mjs")]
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
        # Exercise the new local commands with actual SDK contents. These are
        # private scopes; list must not initialize and install must not execute.
        for flag, suffix in (("--state-dir", "user"), ("--project-dir", "project")):
            scope_root = root / (kind + "-" + suffix)
            scope_root.mkdir(mode=0o700)
            assert invoke(["list", flag, str(scope_root)])["packages"] == []
            assert list(scope_root.iterdir()) == []
            installed = invoke(["install", str(output), flag, str(scope_root)])
            assert installed["status"] == "installed" and installed["effect"] == "replaced"
            assert installed["enabled"] is False and installed["updated"] is False
            assert installed["artifact"] == {"install_id": installed["install_id"], "state": "complete"}
            base = scope_root if suffix == "user" else scope_root / ".soda"
            registration = json.loads((base / "extensions.json").read_bytes())
            entry = registration["extensions"][0]
            assert entry["enabled"] is False
            assert entry["package"]["digest"] == hashlib.sha256(encoded).hexdigest()
            folder = base / "packages" / installed["install_id"]
            assert (folder / "package.header").read_bytes() == encoded[:12 + size]
            for name in files:
                target = folder / "payload" / name
                assert target.read_bytes() == (source / name).read_bytes()
                assert stat.S_IMODE(target.stat().st_mode) == (0o700 if kind == "native" else 0o600)
            assert not (folder / "payload/UNLISTED").exists()
            listed = invoke(["list", flag, str(scope_root)])
            assert listed["effect"] == "none" and len(listed["packages"]) == 1
            assert listed["packages"][0]["status"] == "unverified"
            updated = invoke(["install", str(output), flag, str(scope_root)])
            assert updated["updated"] is True and updated["enabled"] is False
            assert updated["install_id"] != installed["install_id"] and folder.is_dir()
            enabled = invoke(["enable", manifest["id"], flag, str(scope_root)])
            assert enabled["status"] == "enabled" and enabled["enabled"] is True
            assert enabled["effect"] == "replaced"
            enabled_again = invoke(["enable", manifest["id"], flag, str(scope_root)])
            assert enabled_again["changed"] is False and enabled_again["effect"] == "none"
            new_folder = base / "packages" / updated["install_id"]
            (new_folder / "package.header").unlink()
            (new_folder / "payload/USER-DATA").write_bytes(b"keep user data")
            assert invoke(["enable", manifest["id"], flag, str(scope_root)], 1)["effect"] == "none"
            disabled = invoke(["disable", manifest["id"], flag, str(scope_root)])
            assert disabled["status"] == "disabled" and disabled["enabled"] is False
            removed = invoke(["remove", manifest["id"], flag, str(scope_root)])
            assert removed["status"] == "removed" and removed["enabled"] is None
            assert invoke(["list", flag, str(scope_root)])["packages"] == []
            assert (new_folder / "payload/USER-DATA").read_bytes() == b"keep user data"
            assert folder.is_dir() and new_folder.is_dir()
        altered = bytearray(encoded)
        altered[-1] ^= 1
        output.write_bytes(altered)
        assert invoke(["inspect", str(output)], 2)["error"]["kind"] == "Integrity"
        assert not (root / "extensions.json").exists()
        assert not (root / "EXECUTED").exists()
        print(kind + ": actual SDK files, independent hashes, disabled install/update, explicit enable/disable/remove with retained data in both scopes passed")
