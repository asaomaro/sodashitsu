#!/usr/bin/env python3
"""Regression: an explicit runtime with another basename must actually run."""
from pathlib import Path
import os
import shlex
import shutil
import subprocess
import sys
import tempfile

node = os.environ.get('SODA_TEST_NODE') or shutil.which('node')
if not node:
    raise SystemExit('launch override check requires Node')
node = str(Path(node).resolve())
with tempfile.TemporaryDirectory(prefix='soda-custom-node-regression-') as temp:
    root = Path(temp)
    wrapper = root / 'custom-runtime'
    marker = root / 'used'
    wrapper.write_text('#!/bin/sh\nprintf used > ' + shlex.quote(str(marker)) +
                       '\nexec ' + shlex.quote(node) + ' "$@"\n')
    wrapper.chmod(0o755)
    env = dict(os.environ, SODA_TEST_NODE=str(wrapper))
    command = [sys.executable, str(Path(__file__).with_name('smoke_launch.py')), *sys.argv[1:]]
    result = subprocess.run(command, env=env, text=True, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, timeout=25, check=False)
    print(result.stdout, end='')
    print('explicit custom runtime executed:', marker.exists())
    if result.returncode or not marker.exists():
        raise SystemExit(1)
