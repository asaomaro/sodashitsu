#!/usr/bin/env python3
"""Run release native/Node fixture children through the real Rust transport."""
from pathlib import Path
import os
import shutil
import subprocess
import sys
import tempfile

if sys.platform != 'linux':
    raise SystemExit('process smoke: Linux backend not available on this platform')
example, fixture, script = [str(Path(p).resolve()) for p in sys.argv[1:]]
node = os.environ.get('SODA_TEST_NODE') or shutil.which('node')
if not node:
    raise SystemExit('process smoke requires Node for conformance; set SODA_TEST_NODE')
node = str(Path(node).resolve())
with tempfile.TemporaryDirectory(prefix='soda-process-smoke-') as cwd:
    result = subprocess.run([example, fixture, cwd, node, script], capture_output=True,
                            text=True, timeout=15, check=False)
    if result.returncode or '2 explicit runtimes' not in result.stdout:
        print(result.stdout, end='')
        print(result.stderr, file=sys.stderr, end='')
        raise SystemExit('process smoke failed')
    print(result.stdout, end='')
