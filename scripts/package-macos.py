#!/usr/bin/env python3
"""Package native macOS Sodashitsu client release binaries into a verified .tar.gz archive."""

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile

REPO_ROOT = Path(__file__).resolve().parents[1]
MACHO_MAGICS = (
    b"\xcf\xfa\xed\xfe",
    b"\xfe\xed\xfa\xcf",
    b"\xca\xfe\xba\xbe",
    b"\xbe\xba\xfe\xca",
)
DEFAULT_BINS = [
    "sodactl",
    "soda-tui",
    "soda-desktop-voice",
    "soda-desktop-speech",
    "soda-desktop-screenshot",
]


def sha256_bytes(data: bytes) -> str:
    return sha256(data).hexdigest()


def git_commit_full() -> str:
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=REPO_ROOT, text=True).strip()


def rustc_version() -> str:
    return subprocess.check_output(["rustc", "--version"], text=True).strip()


def main() -> None:
    parser = argparse.ArgumentParser(description="Package macOS Sodashitsu release archive")
    parser.add_argument("out_dir", help="Output directory for .tar.gz")
    parser.add_argument("--prebuilt-dir", required=True, help="Directory containing compiled macOS release binaries")
    parser.add_argument("--arch", default="x86_64", choices=["x86_64", "arm64"])
    parser.add_argument("--bins", nargs="*", default=DEFAULT_BINS)
    parser.add_argument("--version-tag", default="", help="Optional suffix (e.g. v1, v2) for upgrade tests")
    args = parser.parse_args()

    prebuilt = Path(args.prebuilt_dir).resolve()
    out_dir = Path(args.out_dir).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    commit = git_commit_full()
    short = commit[:12]
    suffix = f"-{args.version_tag}" if args.version_tag else ""
    stem = f"sodashitsu-macos-{args.arch}-{short}{suffix}"
    archive_path = out_dir / f"{stem}.tar.gz"
    if archive_path.exists():
        print(f"error: refusing to overwrite existing archive: {archive_path}", file=sys.stderr)
        sys.exit(1)

    install_doc = REPO_ROOT / "docs" / "macos-release.md"
    install_bytes = (
        install_doc.read_bytes()
        if install_doc.is_file()
        else b"# Sodashitsu macOS Release\n\nSee docs/macos-release.md.\n"
    )

    entries: list[tuple[str, bytes, int]] = []
    files_manifest: dict[str, dict] = {}
    for name in args.bins:
        src = prebuilt / name
        if not src.is_file():
            print(f"error: missing prebuilt binary: {src}", file=sys.stderr)
            sys.exit(1)
        data = src.read_bytes()
        if len(data) < 4 or data[:4] not in MACHO_MAGICS:
            print(f"error: {src} is not a valid Mach-O binary", file=sys.stderr)
            sys.exit(1)
        rel = f"bin/{name}"
        entries.append((rel, data, 0o755))
        files_manifest[rel] = {"bytes": len(data), "sha256": sha256_bytes(data)}

    entries.append(("INSTALL.md", install_bytes, 0o644))
    files_manifest["INSTALL.md"] = {"bytes": len(install_bytes), "sha256": sha256_bytes(install_bytes)}

    target_triple = "x86_64-apple-darwin" if args.arch == "x86_64" else "aarch64-apple-darwin"
    manifest = {
        "schemaVersion": 1,
        "commit": commit,
        "target": target_triple,
        "rustc": rustc_version(),
        "versionTag": args.version_tag or "release",
        "files": files_manifest,
    }
    manifest_bytes = (json.dumps(manifest, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    entries.append(("manifest.json", manifest_bytes, 0o644))

    tmp_path = out_dir / f".{archive_path.name}.tmp.{os.getpid()}"
    try:
        with tarfile.open(tmp_path, "w:gz") as tf:
            for rel, data, mode in entries:
                info = tarfile.TarInfo(name=f"{stem}/{rel}")
                info.size = len(data)
                info.mode = mode
                info.mtime = 0
                import io
                tf.addfile(info, io.BytesIO(data))
        os.replace(tmp_path, archive_path)
    finally:
        if tmp_path.exists():
            tmp_path.unlink()

    print(json.dumps({
        "archive": str(archive_path),
        "bytes": archive_path.stat().st_size,
        "sha256": sha256_bytes(archive_path.read_bytes()),
        "files": list(files_manifest.keys()),
    }, ensure_ascii=False))


if __name__ == "__main__":
    main()
