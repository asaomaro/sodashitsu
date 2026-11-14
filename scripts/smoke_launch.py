#!/usr/bin/env python3
"""Check preparation adapters against real native/Node/shell children."""
from pathlib import Path
import os
import shutil
import subprocess
import sys
import tempfile

if sys.platform != 'linux':
    raise SystemExit('launch smoke: Linux backend not available')
example, fixture, script = [str(Path(p).resolve()) for p in sys.argv[1:]]
node = os.environ.get('SODA_TEST_NODE') or shutil.which('node')
if not node:
    raise SystemExit('launch smoke requires Node; set SODA_TEST_NODE')
node = str(Path(node).resolve())
with tempfile.TemporaryDirectory(prefix='soda-launch-smoke-') as cwd:
    # Preserve an explicitly selected executable even when its basename is not node.
    alias_dir = Path(cwd) / 'bin'
    alias_dir.mkdir()
    alias = alias_dir / 'node'
    alias.symlink_to(node)
    result = subprocess.run([example, fixture, cwd, str(alias), script], capture_output=True,
                            text=True, timeout=20, check=False)
    if result.returncode or 'launch smoke: native, Node' not in result.stdout:
        print(result.stdout, end='')
        print(result.stderr, file=sys.stderr, end='')
        raise SystemExit('launch smoke failed')
    print(result.stdout, end='')
