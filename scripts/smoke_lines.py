#!/usr/bin/env python3
"""Exercise the release line diagnostic against captured Node reader results."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

binary = str(Path(sys.argv[1]).resolve())
cases = {c['name']: c for c in json.loads(Path(sys.argv[2]).read_text())['cases']}
names = ['basic', 'bom-and-invalid', 'partial-eof', 'default-limit-exact-blank',
         'default-limit-over-line', 'default-limit-over-tail']
count = 0
with tempfile.TemporaryDirectory(prefix='soda-line-smoke-') as tmp:
    for name in names:
        case = cases[name]
        data = b''.join(bytes.fromhex(s['hex']) * s['repeat'] + bytes.fromhex(s.get('suffix', ''))
                        for s in case['steps'] if s['op'] == 'push')
        expected = [item for s in case['steps'] for item in s['items']]
        file = Path(tmp) / 'lines.bin'
        file.write_bytes(data)
        inputs = [['--file', str(file)]]
        if len(data) < 65536:
            inputs.append(['--hex', data.hex()])
        for args in inputs:
            count += 1
            result = subprocess.run([binary, 'compat', 'line-inspect', *args],
                                    capture_output=True, timeout=10, check=False)
            actual = [json.loads(line) for line in result.stdout.splitlines()]
            if result.returncode or result.stderr or actual != expected:
                raise SystemExit(f'line smoke failed: {name}')
print(f'smoke: release line CLI, UTF-8/BOM, partial EOF and 4 MiB bounds passed ({count} invocations)')
