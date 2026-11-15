#!/usr/bin/env python3
"""Exercise current native frame diagnostics; no old-source fixture or running server."""
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import uuid

binary = str(Path(sys.argv[1]).resolve())
pane = uuid.UUID('11111111-1111-4111-8111-111111111111')
header = lambda kind: b'SD' + bytes([1, kind]) + pane.bytes
text = '\ufeff日本語😀'
cases = [
    (header(1) + bytes([0, 255, 128, 10]),
     {'version': 1, 'type': 1, 'paneId': str(pane), 'chunk': [0, 255, 128, 10]}),
    (header(3), {'version': 1, 'type': 3, 'paneId': str(pane), 'bytes': []}),
    (header(2) + struct.pack('<HH', 80, 24) + text.encode(),
     {'version': 1, 'type': 2, 'paneId': str(pane), 'cols': 80, 'rows': 24, 'text': text}),
    (b'SD', None),
    (b'SD' + bytes([2, 1]) + pane.bytes, None),
    (b'SD' + bytes([1, 1]) + bytes(16), None),
    (header(2) + struct.pack('<HH', 1, 1) + b'\xff', None),
]
count = 0
with tempfile.TemporaryDirectory(prefix='soda-native-frame-smoke-') as tmp:
    path = Path(tmp) / 'frame.bin'
    for frame, expected in cases:
        path.write_bytes(frame)
        for args in [['--file', str(path)], ['--hex', frame.hex()]]:
            result = subprocess.run([binary, 'debug', 'frame-inspect', *args],
                                    capture_output=True, timeout=10, check=False)
            count += 1
            if expected is None:
                assert result.returncode == 2 and not result.stdout
                assert json.loads(result.stderr)['error']['name'] == 'FrameError'
            else:
                assert result.returncode == 0 and not result.stderr
                assert json.loads(result.stdout) == expected
    result = subprocess.run([binary, 'debug', 'frame-inspect', '--hex', 'gg'],
                            capture_output=True, timeout=10, check=False)
    count += 1
    assert result.returncode == 2 and not result.stdout
    assert json.loads(result.stderr)['error']['name'] == 'InputError'
print(f'native frame smoke: pass (file/hex, raw bytes, UUID/Unicode/BOM/errors; {count} invocations)')
