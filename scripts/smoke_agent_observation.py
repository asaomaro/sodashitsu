#!/usr/bin/env python3
"""Run the actual core fixture binary with an empty, private HOME/cwd/PATH."""
from pathlib import Path
import subprocess
import sys
import tempfile

binary=Path(sys.argv[1]).resolve(strict=True)
with tempfile.TemporaryDirectory(prefix='soda-agent-observation-smoke-') as home:
    env={'HOME':home,'TMPDIR':home,'PATH':'/usr/bin:/bin','LANG':'C.UTF-8'}
    result=subprocess.run([str(binary),home],cwd=home,env=env,timeout=15)
    raise SystemExit(result.returncode)
