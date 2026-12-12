#!/usr/bin/env python3
"""Build a versioned Linux archive from a fixed Git revision."""
import argparse
import gzip
from hashlib import sha256
from io import BytesIO
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile


ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-unknown-linux-gnu"
PROGRAMS = ("soda", "sodactl")
FULL_PROGRAMS = ("soda", "sodactl", "soda-desktop-assistant", "soda-desktop-webview")
CURSOR_ADAPTER = "libexec/sodashitsu/cursor-summary/"
CURSOR_FILES = ("worker.mjs", "runtime.mjs", "package.json", "package-lock.json")
VOICE_CORE_SRC = "crates/server/assets/voice-core"
VOICE_CORE_DST = "share/sodashitsu/voice-core/"


def cursor_adapter(source):
    """Ship our adapter only; the SDK is an explicit optional user install."""
    return {CURSOR_ADAPTER + name: (source / CURSOR_ADAPTER / name).read_bytes()
            for name in CURSOR_FILES}


def voice_core_assets(source):
    """Collect pinned Python voice-core assets for --full archives."""
    base = source / VOICE_CORE_SRC
    out = {}
    for path in sorted(base.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(base)
        if "__pycache__" in rel.parts or path.suffix == ".pyc":
            continue
        out[VOICE_CORE_DST + rel.as_posix()] = path.read_bytes()
    if not out:
        raise ValueError(f"voice-core assets missing under {base}")
    return out


def revision_commit(revision):
    return subprocess.check_output(
        ["git", "rev-parse", "--verify", "--end-of-options", revision + "^{commit}"],
        cwd=ROOT, text=True,
    ).strip()


def fixed_source(commit, directory):
    with subprocess.Popen(["git", "archive", commit], cwd=ROOT, stdout=subprocess.PIPE) as git:
        with tarfile.open(fileobj=git.stdout, mode="r|") as archive:
            archive.extractall(directory, filter="data")
        if git.wait() != 0:
            raise ValueError("git archive failed")


def run_cargo_build(source, build_dir, extra_args, expected):
    command = [
        "cargo", "build", "--release", "--locked", "--target", TARGET,
        "--target-dir", str(build_dir), *extra_args,
        "--message-format=json-render-diagnostics",
    ]
    artifacts = {}
    with subprocess.Popen(command, cwd=source, stdout=subprocess.PIPE, text=True) as cargo:
        for line in cargo.stdout:
            event = json.loads(line)
            if event["reason"] == "compiler-message":
                sys.stderr.write(event["message"].get("rendered") or "")
            if event["reason"] != "compiler-artifact" or not event.get("executable"):
                continue
            target = event["target"]
            if target["name"] in expected and target["kind"] == ["bin"]:
                artifacts[target["name"]] = Path(event["executable"])
        if cargo.wait() != 0:
            raise ValueError("release build failed")
    if set(artifacts) != set(expected):
        raise ValueError(f"Cargo did not produce expected executables: {sorted(expected)}")
    return {name: artifacts[name].read_bytes() for name in expected}


def build(source, build_dir, full=False):
    version = subprocess.check_output(["rustc", "-vV"], cwd=source, text=True)
    if f"host: {TARGET}" not in version.splitlines():
        raise ValueError(f"building this archive requires a {TARGET} Rust toolchain")
    binaries = run_cargo_build(source, build_dir, ["-p", "sodashitsu-server", "-p", "sodactl", "--bins"], PROGRAMS)
    if full:
        binaries.update(run_cargo_build(
            source, build_dir,
            ["-p", "sodashitsu-desktop-assistant", "--features", "native-ui", "--bin", "soda-desktop-assistant"],
            ("soda-desktop-assistant",),
        ))
        binaries.update(run_cargo_build(
            source, build_dir,
            ["-p", "sodashitsu-desktop-assistant", "--features", "native-webview", "--bin", "soda-desktop-webview"],
            ("soda-desktop-webview",),
        ))
    return binaries, version.splitlines()[0]


def load_prebuilt(prebuilt_dir, programs):
    rustc_bin = "rustc"
    if not os.path.exists("/usr/bin/rustc") and (Path.home() / ".cargo/bin/rustc").is_file():
        rustc_bin = str(Path.home() / ".cargo/bin/rustc")
    version = subprocess.check_output([rustc_bin, "-vV"], cwd=ROOT, text=True)
    binaries = {}
    for name in programs:
        path = prebuilt_dir / name
        if not path.is_file():
            raise FileNotFoundError(f"prebuilt release binary missing: {path}")
        binaries[name] = path.read_bytes()
    return binaries, version.splitlines()[0]


def add_file(archive, name, data, mode):
    member = tarfile.TarInfo(name)
    member.mode = mode
    member.size = len(data)
    archive.addfile(member, BytesIO(data))


def write_archive(directory, name, binaries, instructions, metadata, adapter):
    output = directory / (name + ".tar.gz")
    if output.exists():
        raise FileExistsError(f"archive already exists: {output}")
    with tempfile.TemporaryDirectory(prefix=".soda-package-", dir=directory) as temporary:
        stage = Path(temporary) / output.name
        with (stage.open("xb") as raw,
              gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as compressed,
              tarfile.open(fileobj=compressed, mode="w", format=tarfile.PAX_FORMAT) as archive):
            for program, data in binaries.items():
                add_file(archive, f"{name}/bin/{program}", data, 0o755)
            for path, data in adapter.items():
                add_file(archive, f"{name}/{path}", data, 0o644)
            manifest = json.dumps(metadata, ensure_ascii=False, indent=2).encode() + b"\n"
            add_file(archive, f"{name}/manifest.json", manifest, 0o644)
            add_file(archive, f"{name}/INSTALL.md", instructions, 0o644)
        os.link(stage, output)
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output_directory", type=Path)
    parser.add_argument("--revision", default="HEAD", help="Git revision to package, default HEAD")
    parser.add_argument("--full", action="store_true", help="Include desktop binaries and voice-core assets")
    parser.add_argument("--prebuilt-dir", type=Path, default=None, help="Reuse fixed release binaries from this directory")
    args = parser.parse_args()
    if sys.platform != "linux":
        parser.error("this packager is for GNU Linux")
    directory = args.output_directory.resolve()
    directory.mkdir(parents=True, exist_ok=True)
    commit = revision_commit(args.revision)
    instructions_commit = revision_commit("HEAD")
    instructions = subprocess.check_output(
        ["git", "show", f"{instructions_commit}:docs/linux-release.md"], cwd=ROOT,
    )
    programs = FULL_PROGRAMS if args.full else PROGRAMS
    with tempfile.TemporaryDirectory(prefix="soda-linux-src-") as temporary:
        source = Path(temporary)
        suffix = f"full-{commit[:12]}" if args.full else commit[:12]
        name = f"sodashitsu-linux-x86_64-{suffix}"
        if (directory / (name + ".tar.gz")).exists():
            raise FileExistsError(f"archive already exists in {directory} for {commit}")
        fixed_source(commit, source)
        # Git archives carry commit timestamps. A shared Cargo target could
        # consider an older exported source up to date against another revision.
        extra_files = cursor_adapter(source)
        if args.full:
            extra_files.update(voice_core_assets(source))
        if args.prebuilt_dir is not None:
            binaries, rustc = load_prebuilt(args.prebuilt_dir.resolve(), programs)
        else:
            binaries, rustc = build(source, source / "target", full=args.full)
        files = {"INSTALL.md": instructions, **{f"bin/{prog}": data for prog, data in binaries.items()},
                 **extra_files}
        metadata = {
            "sourceCommit": commit, "target": TARGET, "profile": "release", "rustc": rustc,
            "instructionsCommit": instructions_commit,
            "files": {path: {"bytes": len(data), "sha256": sha256(data).hexdigest()}
                      for path, data in files.items()},
        }
        if args.full:
            metadata["bundle"] = "full"
        print(write_archive(directory, name, binaries, instructions, metadata, extra_files))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError, tarfile.TarError) as error:
        raise SystemExit(str(error)) from None
