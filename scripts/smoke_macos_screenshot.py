#!/usr/bin/env python3
"""Real macOS native screen capture smoke (`soda-desktop-screenshot`, T10.03.macos-capture)."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import struct
import subprocess
import tempfile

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


def main() -> None:
    parser = argparse.ArgumentParser(description="macOS screenshot smoke (T10.03.macos-capture)")
    parser.add_argument("--bin", required=True)
    args = parser.parse_args()

    exe = Path(args.bin).resolve()
    assert exe.is_file() and exe.read_bytes()[:4] in MACHO_MAGICS

    # 1. --help -> exit 0
    r_help = subprocess.run([str(exe), "--help"], capture_output=True, text=True, timeout=15)
    assert r_help.returncode == 0 and "--save-path" in r_help.stdout

    # 2. Unknown arg -> exit 2
    r_bad = subprocess.run([str(exe), "--bogus"], capture_output=True, text=True, timeout=15)
    assert r_bad.returncode == 2

    with tempfile.TemporaryDirectory(prefix="soda-macos-cap-") as tmp:
        out_png = Path(tmp) / "capture.png"
        # 3. Capture real macOS screen via screencapture
        r_cap = subprocess.run([str(exe), "--save-path", str(out_png)], capture_output=True, text=True, timeout=30)
        assert r_cap.returncode == 0, f"capture failed: {r_cap.stderr}"
        data = out_png.read_bytes()
        assert data[:8] == b"\x89PNG\r\n\x1a\n" and data[12:16] == b"IHDR"
        width, height = struct.unpack(">II", data[16:24])
        assert 1 <= width <= 8192 and 1 <= height <= 8192
        first_sha = sha256_file(out_png)

        # 4. Non-overwrite protection: second capture to same path must fail without modifying file
        r_dup = subprocess.run([str(exe), "--save-path", str(out_png)], capture_output=True, text=True, timeout=15)
        assert r_dup.returncode != 0, "expected non-overwrite refusal"
        assert sha256_file(out_png) == first_sha, "existing PNG was modified"

        print(json.dumps({
            "ok": True,
            "bin_sha256": sha256_file(exe),
            "width": width,
            "height": height,
            "png_bytes": len(data),
            "png_sha256": first_sha,
            "overwrite_refused": True,
        }, ensure_ascii=False))


if __name__ == "__main__":
    main()
