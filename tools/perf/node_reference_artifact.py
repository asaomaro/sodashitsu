#!/usr/bin/env python3
"""Identify the fixed Node reference inputs and the actual server/TUI build."""
import argparse
from hashlib import file_digest, sha256
import json
from pathlib import Path
import subprocess

REFERENCE = "176b20258b2082fa92b70abebc07e08e3023caef"
BUILT_TREES = (
    "packages/server/dist",
    "packages/protocol/dist",
    "packages/client-core/dist",
    "packages/tui/dist",
    "packages/desktop-assistant/dist",
    "packages/server/assets/assistant-host",
)


def digest(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def tree_digest(directory):
    files = {path.relative_to(directory).as_posix(): digest(path)
             for path in directory.rglob("*") if path.is_file()}
    if not files:
        raise FileNotFoundError(directory)
    return {"files": len(files),
            "sha256": sha256(json.dumps(files, sort_keys=True, separators=(",", ":")).encode()).hexdigest()}


def string_field(document, key):
    value = document.get(key) if isinstance(document, dict) else None
    if not isinstance(value, str) or not value:
        raise ValueError(f"invalid Node artifact metadata field: {key}")
    return value


def identify(archive, source, node, expected_commit=REFERENCE):
    with archive.open("rb") as stream:
        commit = subprocess.check_output(["git", "get-tar-commit-id"], stdin=stream, text=True, timeout=5).strip()
    if commit != expected_commit:
        raise ValueError(f"unexpected Node reference commit: {commit} != {expected_commit}")
    with (source / "package.json").open() as package:
        manager = string_field(json.load(package), "packageManager")
    with (source / "node_modules/typescript/package.json").open() as package:
        typescript = string_field(json.load(package), "version")
    package = source / "packages/server/node_modules/node-pty"
    with (package / "package.json").open() as metadata:
        node_pty = string_field(json.load(metadata), "version")
    # On this Linux x86-64 reference build the npm package uses this native library.
    addon = package / "prebuilds/linux-x64/pty.node"
    runtime = json.loads(subprocess.check_output(
        [node, "-p", "JSON.stringify({version: process.versions.node, abi: process.versions.modules})"],
        text=True, timeout=5, env={"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}))
    return {
        "sourceCommit": commit,
        "sourceArchiveSha256": digest(archive),
        "lockfileSha256": digest(source / "pnpm-lock.yaml"),
        "node": {"version": string_field(runtime, "version"), "abi": string_field(runtime, "abi"),
                 "sha256": digest(node)},
        "packageManager": manager,
        "typescript": typescript,
        "nodePty": {"version": node_pty, "linuxX64Sha256": digest(addon)},
        "compiled": {entry: tree_digest(source / entry) for entry in BUILT_TREES},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--node", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--reference-commit", default=REFERENCE)
    args = parser.parse_args()
    record = identify(args.archive, args.source, args.node.resolve(strict=True), args.reference_commit)
    with args.out.open("x") as destination:
        json.dump(record, destination, indent=2)
        destination.write("\n")


if __name__ == "__main__":
    main()
