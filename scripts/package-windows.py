#!/usr/bin/env python3
"""Build a versioned Windows x86_64 MSVC full client release (.zip) archive."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-msvc"
REQUIRED_BINARIES = (
    "sodactl.exe",
    "soda-desktop-webview.exe",
    "soda-desktop-screenshot.exe",
)


def revision_commit(revision: str) -> str:
    return subprocess.check_output(
        ["git", "rev-parse", "--verify", "--end-of-options", revision + "^{commit}"],
        cwd=ROOT,
        text=True,
    ).strip()


def detect_windows_rustc(explicit: str | None) -> str:
    if explicit:
        return explicit.strip()
    if sys.platform == "win32":
        cmd = ["rustc", "-vV"]
    else:
        win_profile = subprocess.check_output(
            ["cmd.exe", "/c", "echo %USERPROFILE%"],
            cwd="/mnt/c",
            stdin=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            text=True,
            timeout=10,
        ).strip().splitlines()[-1].strip()
        win_profile_wsl = Path(
            subprocess.check_output(["wslpath", "-u", win_profile], text=True, timeout=10).strip()
        )
        win_rustc = win_profile_wsl / ".cargo/bin/rustc.exe"
        if not win_rustc.is_file():
            raise ValueError(f"pass --rustc or install Windows rustc.exe (not found at {win_rustc})")
        cmd = [str(win_rustc), "-vV"]
    out = subprocess.check_output(cmd, stdin=subprocess.DEVNULL, text=True, timeout=15)
    return out.splitlines()[0].strip()


def write_zip(output: Path, pkg_name: str, files: dict[str, bytes], metadata: dict) -> Path:
    if output.exists():
        raise FileExistsError(f"archive already exists: {output}")
    manifest_bytes = json.dumps(metadata, ensure_ascii=False, indent=2).encode("utf-8") + b"\n"
    with tempfile.TemporaryDirectory(prefix=".soda-win-rel-pkg-", dir=output.parent) as tmp:
        stage = Path(tmp) / output.name
        with zipfile.ZipFile(stage, "w", compression=zipfile.ZIP_DEFLATED) as zf:
            for rel, data in sorted(files.items()):
                info = zipfile.ZipInfo(f"{pkg_name}/{rel}", date_time=(2026, 1, 1, 0, 0, 0))
                info.compress_type = zipfile.ZIP_DEFLATED
                zf.writestr(info, data)
            m_info = zipfile.ZipInfo(f"{pkg_name}/manifest.json", date_time=(2026, 1, 1, 0, 0, 0))
            m_info.compress_type = zipfile.ZIP_DEFLATED
            zf.writestr(m_info, manifest_bytes)
        os.link(stage, output)
    return output


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output_directory", type=Path)
    parser.add_argument("--revision", default="HEAD", help="Git revision to package, default HEAD")
    parser.add_argument(
        "--prebuilt-dir",
        type=Path,
        required=True,
        help="Directory containing built Windows release binaries (sodactl.exe, soda-desktop-webview.exe, soda-desktop-screenshot.exe)",
    )
    parser.add_argument("--rustc", default=None, help="Windows rustc version line")
    parser.add_argument(
        "--instructions",
        type=Path,
        default=ROOT / "docs" / "windows-release.md",
        help="Path to INSTALL.md source (default: docs/windows-release.md)",
    )
    args = parser.parse_args()

    out_dir = args.output_directory.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    commit = revision_commit(args.revision)
    instructions_path = args.instructions.resolve(strict=True)
    instructions = instructions_path.read_bytes()

    prebuilt_dir = args.prebuilt_dir.resolve(strict=True)
    files: dict[str, bytes] = {"INSTALL.md": instructions}
    for name in REQUIRED_BINARIES:
        exe_path = (prebuilt_dir / name).resolve(strict=True)
        exe_bytes = exe_path.read_bytes()
        if len(exe_bytes) < 2 or exe_bytes[:2] != b"MZ":
            raise ValueError(f"not a valid Windows PE executable (missing MZ header): {exe_path}")
        files[f"bin/{name}"] = exe_bytes

    rustc = detect_windows_rustc(args.rustc)
    pkg_name = f"sodashitsu-windows-x86_64-{commit[:12]}"
    metadata = {
        "sourceCommit": commit,
        "target": TARGET,
        "profile": "release",
        "bundle": "windows",
        "rustc": rustc,
        "files": {
            rel: {"bytes": len(data), "sha256": sha256(data).hexdigest()}
            for rel, data in sorted(files.items())
        },
    }
    archive = write_zip(out_dir / f"{pkg_name}.zip", pkg_name, files, metadata)
    print(archive)
    return 0


if __name__ == "__main__":
    sys.exit(main())
