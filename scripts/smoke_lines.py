#!/usr/bin/env python3
"""Exercise native line diagnostics without captured Node results."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
binary = str(Path(sys.argv[1]).resolve())
cases = [
    (b'{}\r\n \t\n', [{'kind': 'line', 'text': '{}', 'bytes': 2}]),
    (b'\xef\xbb\xbf{}\n', [{'kind': 'line', 'text': '\ufeff{}', 'bytes': 5}]),
    (b'\xff\nunfinished', [{'kind': 'bad_utf8', 'bytes': 1}]),
    (b'x' * (4 * 1024 * 1024 + 1) + b'\n{}\n',
     [{'kind': 'too_long', 'bytes': 4 * 1024 * 1024 + 1},
      {'kind': 'line', 'text': '{}', 'bytes': 2}]),
]
count = 0
with tempfile.TemporaryDirectory(prefix='soda-native-line-smoke-') as tmp:
    path = Path(tmp) / 'lines.bin'
    for data, expected in cases:
        path.write_bytes(data)
        inputs = [['--file', str(path)]]
        if len(data) < 65536:
            inputs.append(['--hex', data.hex()])
        for args in inputs:
            result = subprocess.run([binary, 'debug', 'line-inspect', *args],
                                    capture_output=True, timeout=10, check=False)
            assert result.returncode == 0 and not result.stderr
            assert [json.loads(line) for line in result.stdout.splitlines()] == expected
            count += 1
print(f'native line smoke: pass (CRLF/BOM/invalid/partial/overflow/recovery; {count} invocations)')
