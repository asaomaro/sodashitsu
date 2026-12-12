#!/usr/bin/env python3
"""Build a versioned Windows x86_64 MSVC CLI (.zip) archive for sodactl.exe."""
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
            stdin=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            text=True,
            timeout=10,
        ).strip()
        win_profile_wsl = Path(
            subprocess.check_output(["wslpath", "-u", win_profile], text=True, timeout=10).strip()
        )
        win_rustc = win_profile_wsl / ".cargo/bin/rustc.exe"
        if not win_rustc.is_file():
            raise ValueError(f"pass --rustc or install Windows rustc.exe (not found at {win_rustc})")
        cmd = [str(win_rustc), "-vV"]
    out = subprocess.check_output(cmd, stdin=subprocess.DEVNULL, text=True, timeout=15)
    return out.splitlines()[0].strip()


def write_zip(output: Path, pkg_name: str, exe_bytes: bytes, instructions: bytes, metadata: dict) -> Path:
    if output.exists():
        raise FileExistsError(f"archive already exists: {output}")
    manifest_bytes = json.dumps(metadata, ensure_ascii=False, indent=2).encode("utf-8") + b"\n"
    with tempfile.TemporaryDirectory(prefix=".soda-win-pkg-", dir=output.parent) as tmp:
        stage = Path(tmp) / output.name
        with zipfile.ZipFile(stage, "w", compression=zipfile.ZIP_DEFLATED) as zf:
            for rel, data in (
                (f"{pkg_name}/bin/sodactl.exe", exe_bytes),
                (f"{pkg_name}/INSTALL.md", instructions),
                (f"{pkg_name}/manifest.json", manifest_bytes),
            ):
                info = zipfile.ZipInfo(rel, date_time=(2026, 1, 1, 0, 0, 0))
                info.compress_type = zipfile.ZIP_DEFLATED
                zf.writestr(info, data)
        os.link(stage, output)
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output_directory", type=Path)
    parser.add_argument("--revision", default="HEAD", help="Git revision to package, default HEAD")
    parser.add_argument("--prebuilt-exe", type=Path, default=None, help="Path to built Windows sodactl.exe")
    parser.add_argument("--rustc", default=None, help="Windows rustc version line")
    args = parser.parse_args()

    out_dir = args.output_directory.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    commit = revision_commit(args.revision)
    instructions_commit = revision_commit("HEAD")
    instructions = subprocess.check_output(
        ["git", "show", f"{instructions_commit}:docs/sodactl.md"],
        cwd=ROOT,
    )

    if args.prebuilt_exe is not None:
        exe_path = args.prebuilt_exe.resolve(strict=True)
    elif sys.platform == "win32":
        subprocess.run(
            ["cargo", "build", "--release", "--locked", "-p", "sodactl", "--bin", "sodactl"],
            cwd=ROOT,
            check=True,
        )
        exe_path = ROOT / "target/release/sodactl.exe"
    else:
        parser.error("--prebuilt-exe is required when running outside native Windows")

    exe_bytes = exe_path.read_bytes()
    if len(exe_bytes) < 2 or exe_bytes[:2] != b"MZ":
        raise ValueError(f"not a valid Windows PE executable (missing MZ header): {exe_path}")

    rustc = detect_windows_rustc(args.rustc)
    pkg_name = f"sodashitsu-windows-x86_64-cli-{commit[:12]}"
    files = {
        "bin/sodactl.exe": exe_bytes,
        "INSTALL.md": instructions,
    }
    metadata = {
        "sourceCommit": commit,
        "target": TARGET,
        "profile": "release",
        "rustc": rustc,
        "instructionsCommit": instructions_commit,
        "files": {
            rel: {"bytes": len(data), "sha256": sha256(data).hexdigest()}
            for rel, data in files.items()
        },
    }
    archive = write_zip(out_dir / f"{pkg_name}.zip", pkg_name, exe_bytes, instructions, metadata)
    print(archive)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError, zipfile.BadZipFile) as err:
        raise SystemExit(str(err)) from None
