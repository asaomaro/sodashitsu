#!/usr/bin/env python3
"""Run the release configuration workflow only in a fresh owned directory."""
import os
import subprocess
import sys
import tempfile

if len(sys.argv) != 2 or not sys.platform.startswith("linux"):
    raise SystemExit("smoke_config: Linux and release example path required")
with tempfile.TemporaryDirectory(prefix="soda-config-smoke-") as root:
    subprocess.run([os.path.abspath(sys.argv[1]), root], check=True, timeout=20)
