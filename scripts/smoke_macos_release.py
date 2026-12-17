#!/usr/bin/env python3
"""Real macOS release install, v1->v2 upgrade, corrupt-archive rejection & rollback smoke (T11.01.macos / T11.03.macos)."""

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
MACHO_MAGICS = (
    b"\xcf\xfa\xed\xfe",
    b"\xfe\xed\xfa\xcf",
    b"\xca\xfe\xba\xbe",
    b"\xbe\xba\xfe\xca",
)


def sha256_file(path: Path) -> str:
    h = sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def snapshot_tree(root: Path) -> dict[str, str]:
    return {
        str(p.relative_to(root)): sha256_file(p)
        for p in sorted(root.rglob("*"))
        if p.is_file()
    }


def verify_and_extract(tar_path: Path, dest_dir: Path) -> dict:
    with tarfile.open(tar_path, "r:gz") as tf:
        members = tf.getmembers()
        manifest_members = [m for m in members if m.name.endswith("/manifest.json")]
        if len(manifest_members) != 1:
            raise ValueError(f"expected 1 manifest.json, got {len(manifest_members)}")
        prefix = manifest_members[0].name[: -len("manifest.json")]
        manifest_f = tf.extractfile(manifest_members[0])
        assert manifest_f is not None
        manifest = json.loads(manifest_f.read().decode("utf-8"))
        files_spec = manifest.get("files")
        if not isinstance(files_spec, dict) or not files_spec:
            raise ValueError("manifest.json missing files table")

        by_name = {m.name: m for m in members}
        staged: list[tuple[str, bytes, int]] = []
        for rel, spec in files_spec.items():
            member = by_name.get(prefix + rel)
            if member is None or not member.isfile():
                raise ValueError(f"missing member: {rel}")
            f = tf.extractfile(member)
            assert f is not None
            data = f.read()
            if len(data) != spec["bytes"]:
                raise ValueError(f"byte length mismatch for {rel}")
            if sha256(data).hexdigest() != spec["sha256"]:
                raise ValueError(f"SHA-256 mismatch for {rel}")
            if rel.startswith("bin/") and (len(data) < 4 or data[:4] not in MACHO_MAGICS):
                raise ValueError(f"invalid Mach-O magic for {rel}")
            staged.append((rel, data, member.mode or (0o755 if rel.startswith("bin/") else 0o644)))

    if dest_dir.exists():
        shutil.rmtree(dest_dir)
    dest_dir.mkdir(parents=True, exist_ok=True)
    for rel, data, mode in staged:
        out = dest_dir / rel
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(data)
        os.chmod(out, mode)
    (dest_dir / "manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    return manifest


def run_bin(path: Path, args: list[str]) -> subprocess.CompletedProcess:
    return subprocess.run(
        [str(path), *args],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=30.0,
    )


def main() -> None:
    parser = argparse.ArgumentParser(description="macOS release install/upgrade/recovery smoke")
    parser.add_argument("--prebuilt-dir", required=True)
    parser.add_argument("--arch", default="x86_64")
    args = parser.parse_args()

    prebuilt = Path(args.prebuilt_dir).resolve()
    with tempfile.TemporaryDirectory(prefix="soda-macos-rel-") as tmp:
        root = Path(tmp)
        dist_dir = root / "dist"
        install_root = root / "install"
        current_dir = install_root / "current"
        stage_v2 = install_root / "stage-v2"
        backup_prev = install_root / "backup-prev"
        state_dir = root / "state"
        state_dir.mkdir(mode=0o700)
        sentinel = state_dir / "session.json"
        sentinel.write_text('{"schema_version":1,"sentinel":"preserved"}\n', encoding="utf-8")
        os.chmod(sentinel, 0o600)
        sentinel_sha = sha256_file(sentinel)

        # 1. Package v1 and v2
        p1 = subprocess.run(
            [sys.executable, str(SCRIPTS_DIR / "package-macos.py"), str(dist_dir), "--prebuilt-dir", str(prebuilt), "--arch", args.arch, "--version-tag", "v1"],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, check=True,
        )
        v1_info = json.loads(p1.stdout)
        v1_tar = Path(v1_info["archive"])

        # Non-overwrite protection on package-macos.py
        p1_dup = subprocess.run(
            [sys.executable, str(SCRIPTS_DIR / "package-macos.py"), str(dist_dir), "--prebuilt-dir", str(prebuilt), "--arch", args.arch, "--version-tag", "v1"],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
        )
        assert p1_dup.returncode != 0, "package-macos.py should refuse overwriting existing archive"

        p2 = subprocess.run(
            [sys.executable, str(SCRIPTS_DIR / "package-macos.py"), str(dist_dir), "--prebuilt-dir", str(prebuilt), "--arch", args.arch, "--version-tag", "v2"],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, check=True,
        )
        v2_info = json.loads(p2.stdout)
        v2_tar = Path(v2_info["archive"])

        # 2. Clean install v1
        m1 = verify_and_extract(v1_tar, current_dir)
        assert m1["versionTag"] == "v1"
        for b in ("sodactl", "soda-tui", "soda-desktop-voice", "soda-desktop-speech"):
            r = run_bin(current_dir / "bin" / b, ["--help"])
            assert r.returncode == 0, f"v1 {b} --help failed: {r.stderr}"
        v1_tree = snapshot_tree(current_dir)

        # 3. Corrupt archive rejection (tampered bin/sodactl) -> current & state untouched
        corrupt_tar = dist_dir / "corrupt-v2.tar.gz"
        with tarfile.open(v2_tar, "r:gz") as zin, tarfile.open(corrupt_tar, "w:gz") as zout:
            for member in zin.getmembers():
                f = zin.extractfile(member)
                assert f is not None
                data = f.read()
                if member.name.endswith("/bin/sodactl"):
                    data = data[:-1] + bytes([data[-1] ^ 0xFF])
                info = tarfile.TarInfo(name=member.name)
                info.size = len(data)
                info.mode = member.mode
                import io
                zout.addfile(info, io.BytesIO(data))

        corrupt_rejected = False
        try:
            verify_and_extract(corrupt_tar, install_root / "stage-corrupt")
        except ValueError as e:
            corrupt_rejected = "SHA-256 mismatch" in str(e)
        assert corrupt_rejected, "corrupt archive was not rejected by SHA-256 verification"
        assert not (install_root / "stage-corrupt").exists()
        assert snapshot_tree(current_dir) == v1_tree, "current dir modified after corrupt rejection"
        assert sha256_file(sentinel) == sentinel_sha, "state modified after corrupt rejection"

        # 4. Normal v1 -> v2 staged upgrade
        m2 = verify_and_extract(v2_tar, stage_v2)
        assert m2["versionTag"] == "v2"
        os.rename(current_dir, backup_prev)
        os.rename(stage_v2, current_dir)
        for b in ("sodactl", "soda-tui", "soda-desktop-voice", "soda-desktop-speech"):
            r = run_bin(current_dir / "bin" / b, ["--help"])
            assert r.returncode == 0, f"v2 {b} --help failed: {r.stderr}"
        assert sha256_file(sentinel) == sentinel_sha

        # 5. Rollback v2 -> backup-prev (v1) and verify
        failed_v2 = install_root / "failed-v2"
        os.rename(current_dir, failed_v2)
        os.rename(backup_prev, current_dir)
        assert snapshot_tree(current_dir) == v1_tree
        assert run_bin(current_dir / "bin" / "sodactl", ["--help"]).returncode == 0
        assert sha256_file(sentinel) == sentinel_sha

        # 6. Re-promote v2 and clean uninstall check
        shutil.rmtree(current_dir)
        os.rename(failed_v2, current_dir)
        assert json.loads((current_dir / "manifest.json").read_text())["versionTag"] == "v2"
        assert sha256_file(sentinel) == sentinel_sha

        print(json.dumps({
            "ok": True,
            "v1_archive_sha256": v1_info["sha256"],
            "v2_archive_sha256": v2_info["sha256"],
            "corrupt_rejected": corrupt_rejected,
            "rollback_verified": True,
            "state_preserved": True,
            "bins": sorted(m2["files"].keys()),
        }, ensure_ascii=False))


if __name__ == "__main__":
    main()
