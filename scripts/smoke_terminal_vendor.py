#!/usr/bin/env python3
"""Run the vendor library tests against this checkout with fixed dependencies."""

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parent.parent
SUMMARY = re.compile(
    r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; "
    r"(\d+) measured; (\d+) filtered out; finished in .+"
)
CONFIGURATIONS = (
    ("VTE std/ANSI", ["-p", "vte", "--no-default-features", "--features", "std,ansi"]),
    ("VTE no_std core", ["-p", "vte", "--no-default-features"]),
    ("VTE no_std/ANSI", ["-p", "vte", "--no-default-features", "--features", "ansi"]),
    ("kernel default", ["-p", "alacritty_terminal"]),
)


def identities(path):
    with path.open("rb") as file:
        packages = tomllib.load(file)["package"]
    if not isinstance(packages, list) or not packages:
        raise ValueError(f"{path}: missing packages")
    result = []
    for package in packages:
        name, version = package["name"], package["version"]
        source, checksum = package.get("source"), package.get("checksum")
        if not isinstance(name, str) or not isinstance(version, str):
            raise ValueError(f"{path}: invalid package identity")
        if any(value is not None and not isinstance(value, str) for value in (source, checksum)):
            raise ValueError(f"{path}: invalid package identity")
        result.append((name, version, source, checksum))
    return set(result)


def make_manifest(crate, destination):
    source = ROOT / "third_party" / crate / "Cargo.toml"
    text = source.read_text(encoding="utf-8")
    parsed = tomllib.loads(text)
    if parsed["lib"]["path"] != "src/lib.rs":
        raise ValueError(f"{source}: unexpected lib path")
    # Remove only explicit example and integration-test tables, preserving all
    # feature and dependency definitions from the checked-in manifests.
    text = re.sub(r"(?ms)^\[\[(?:example|test)\]\]\s*\n.*?(?=^\[|\Z)", "", text)
    text, count = re.subn(r'(?m)^path = "src/lib\.rs"$',
                          lambda _: "path = " + json.dumps(str(ROOT / "third_party" / crate / "src/lib.rs")),
                          text)
    if count != 1:
        raise ValueError(f"{source}: cannot replace lib path")
    tomllib.loads(text)
    destination.mkdir()
    (destination / "Cargo.toml").write_text(text, encoding="utf-8")


def main():
    if len(sys.argv) != 3:
        print("usage: smoke_terminal_vendor.py CARGO TARGET_DIR", file=sys.stderr)
        return 2
    cargo, target = sys.argv[1:]
    try:
        fixture = ROOT / "fixtures/terminal-vendor/Cargo.lock"
        missing = identities(fixture) - identities(ROOT / "Cargo.lock")
        if missing:
            raise ValueError(f"fixture lock identities absent from root lock: {sorted(missing, key=str)}")
        with tempfile.TemporaryDirectory(prefix="soda-terminal-vendor-") as directory:
            workspace = Path(directory)
            (workspace / "Cargo.toml").write_text(
                '[workspace]\nresolver = "3"\nmembers = ["vte", "alacritty_terminal"]\n', encoding="utf-8")
            make_manifest("vte", workspace / "vte")
            make_manifest("alacritty_terminal", workspace / "alacritty_terminal")
            shutil.copyfile(fixture, workspace / "Cargo.lock")
            env = os.environ.copy()
            env["CARGO_TARGET_DIR"] = target
            for name, args in CONFIGURATIONS:
                print(f"\n=== {name} ===", flush=True)
                command = [cargo, "test", "--manifest-path", str(workspace / "Cargo.toml"),
                           "--release", "--locked", "--lib", *args, "--", "--include-ignored"]
                lines = []
                with subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                      text=True, errors="replace", env=env) as process:
                    for line in process.stdout:
                        print(line, end="", flush=True)
                        if line.strip().startswith("test result:"):
                            lines.append(line.strip())
                    code = process.wait()
                print(f"{name}: exit {code}", flush=True)
                if code:
                    return code if code > 0 else 128 - code
                match = SUMMARY.fullmatch(lines[0]) if len(lines) == 1 else None
                if not match or int(match[1]) == 0 or any(int(n) for n in match.groups()[1:]):
                    print(f"{name}: invalid or missing test summary: {lines!r}", file=sys.stderr)
                    return 1
    except (OSError, ValueError, KeyError, TypeError, tomllib.TOMLDecodeError) as error:
        print(f"terminal-vendor: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
