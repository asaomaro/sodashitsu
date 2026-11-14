#!/usr/bin/env python3
"""Start the release CLI on external oracle bytes; never starts a server or Node."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

binary, fixture = Path(sys.argv[1]).resolve(), Path(sys.argv[2])
cases = {c['name']: c for c in json.loads(fixture.read_text())['cases']}


def run(args):
    return subprocess.run([str(binary), 'compat', 'frame-inspect', *args],
                          capture_output=True, timeout=10, check=False)


with tempfile.TemporaryDirectory(prefix='soda-frame-smoke-') as tmp:
    for name in ['raw-output', 'japanese-snapshot', 'snapshot-double-bom', 'unknown']:
        case = cases[name]
        path = Path(tmp) / 'frame.bin'
        path.write_bytes(bytes.fromhex(case['hex']))
        for args in [['--file', str(path)], ['--hex', case['hex']]]:
            result = run(args)
            if 'error' in case:
                if result.returncode != 2 or result.stdout or json.loads(result.stderr)['error'] != case['error']:
                    raise SystemExit(f'smoke failed: {name} error contract')
            elif result.returncode or result.stderr or json.loads(result.stdout) != case['expected']:
                raise SystemExit(f'smoke failed: {name} output contract')
    result = run(['--hex', 'gg'])
    if result.returncode != 2 or result.stdout or json.loads(result.stderr)['error']['name'] != 'InputError':
        raise SystemExit('smoke failed: invalid hex')
print('smoke: release CLI file/hex, raw bytes, UTF-8/BOM and error contracts passed (9 invocations)')
