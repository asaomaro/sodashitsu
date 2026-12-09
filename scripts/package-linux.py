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
CURSOR_ADAPTER = "libexec/sodashitsu/cursor-summary/"
CURSOR_FILES = ("worker.mjs", "runtime.mjs", "package.json", "package-lock.json")


def cursor_adapter(source):
    """Ship our adapter only; the SDK is an explicit optional user install."""
    return {CURSOR_ADAPTER + name: (source / CURSOR_ADAPTER / name).read_bytes()
            for name in CURSOR_FILES}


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


def build(source, build_dir):
    version = subprocess.check_output(["rustc", "-vV"], cwd=source, text=True)
    if f"host: {TARGET}" not in version.splitlines():
        raise ValueError(f"building this archive requires a {TARGET} Rust toolchain")
    command = [
        "cargo", "build", "--release", "--locked", "--target", TARGET,
        "--target-dir", str(build_dir), "-p", "sodashitsu-server", "-p", "sodactl", "--bins",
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
            if target["name"] in PROGRAMS and target["kind"] == ["bin"]:
                artifacts[target["name"]] = Path(event["executable"])
        if cargo.wait() != 0:
            raise ValueError("release build failed")
    if set(artifacts) != set(PROGRAMS):
        raise ValueError("Cargo did not produce both release executables")
    return {name: artifacts[name].read_bytes() for name in PROGRAMS}, version.splitlines()[0]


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
    with tempfile.TemporaryDirectory(prefix="soda-linux-src-") as temporary:
        source = Path(temporary)
        name = f"sodashitsu-linux-x86_64-{commit[:12]}"
        if (directory / (name + ".tar.gz")).exists():
            raise FileExistsError(f"archive already exists in {directory} for {commit}")
        fixed_source(commit, source)
        # Git archives carry commit timestamps. A shared Cargo target could
        # consider an older exported source up to date against another revision.
        adapter = cursor_adapter(source)
        binaries, rustc = build(source, source / "target")
        files = {"INSTALL.md": instructions, **{f"bin/{name}": data for name, data in binaries.items()},
                 **adapter}
        metadata = {
            "sourceCommit": commit, "target": TARGET, "profile": "release", "rustc": rustc,
            "instructionsCommit": instructions_commit,
            "files": {name: {"bytes": len(data), "sha256": sha256(data).hexdigest()}
                      for name, data in files.items()},
        }
        print(write_archive(directory, name, binaries, instructions, metadata, adapter))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError, tarfile.TarError) as error:
        raise SystemExit(str(error)) from None
