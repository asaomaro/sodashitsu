#!/usr/bin/python3
"""Root-only existing private-session/catalog feasibility probe."""
from contextlib import ExitStack
import hashlib
import http.client
import json
import os
from pathlib import Path
import socket
import struct
import sys
import tempfile
import uuid

repo = Path('/workspaces/sodashiitsu-rust')
sys.path.insert(0, str(repo / 'scripts'))
sys.path.insert(0, '/home/asaomaro/.local/lib/python3.12/site-packages')
import smoke_machine_ssh as fixture

product = repo / '.git/aidev-notification-fixtures/tui-images-verification/candidate-v5/soda'
fixture.binary = str(product)
def exact(stream, size):
    result = bytearray()
    while len(result) < size:
        chunk = stream.recv(size - len(result))
        assert chunk
        result.extend(chunk)
    return bytes(result)

with tempfile.TemporaryDirectory(prefix='soda-private-machine-catalog-') as directory, ExitStack() as stack:
    root = Path(directory)
    state = root / 'state'
    env = {'PATH': '/usr/bin:/bin', 'HOME': str(root), 'TMPDIR': str(root), 'LANG': 'C.UTF-8'}
    _, _, _ = stack.enter_context(fixture.server(state, env, root))
    record = json.loads((state / 'bridge.json').read_bytes())
    instance = uuid.UUID(record['server_instance_id'])
    identity = state.stat()
    payload = instance.bytes + struct.pack('>QQ', identity.st_dev, identity.st_ino)
    address = '\0soda-tui-' + str(instance)
    def stream(operation):
        peer = stack.enter_context(socket.socket(socket.AF_UNIX))
        peer.settimeout(5)
        peer.connect(address)
        _, uid, _ = struct.unpack('3i', peer.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
        assert uid == os.getuid()
        peer.sendall(b'SDT1' + bytes([operation]) + payload)
        return peer
    lease = stream(1)
    accepted, address_size = exact(lease, 2)
    assert accepted == 1 and 1 <= address_size <= 64
    origin = exact(lease, address_size).decode('ascii')
    credential = exact(lease, 43).decode('ascii')
    lease.sendall(b'\1')
    peer = stream(2)
    assert exact(peer, 1) == b'\1'
    client = http.client.HTTPConnection(origin, timeout=5)
    client.sock = peer
    client.request('GET', '/api/v1/machines', headers={'Cookie': 'soda_rust_session=' + credential})
    response = client.getresponse()
    body = response.read(128 * 1024 + 1)
    assert response.status == 200 and len(body) <= 128 * 1024
    catalog = json.loads(body)
    assert set(catalog) == {'runtime_id', 'revision', 'machines'} and catalog['machines'] == []
    for field in ('runtime_id', 'revision'):
        assert uuid.UUID(catalog[field]).int != 0
    client.close()
    print(json.dumps({'private_unix': True, 'uid_verified': True, 'local_terminal_lease': True,
        'catalog_http_status': response.status, 'catalog_bytes': len(body), 'machines': 0,
        'real_ssh_tested': False, 'product_sha256': hashlib.sha256(product.read_bytes()).hexdigest()}, indent=2))
