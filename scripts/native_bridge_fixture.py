"""Bounded test driver for an isolated native bridge process."""

import json
import os
import selectors
import struct
import time
import uuid


def exact(stream, count, timeout=8):
    deadline = time.monotonic() + timeout
    data = bytearray()
    with selectors.DefaultSelector() as poll:
        poll.register(stream, selectors.EVENT_READ)
        while len(data) < count:
            assert poll.select(max(0, deadline - time.monotonic())), 'owned process read deadline'
            chunk = os.read(stream.fileno(), count - len(data))
            assert chunk, 'unexpected process EOF'
            data.extend(chunk)
    return bytes(data)


def enc(kind, channel, sequence, payload):
    return (
        b'SDB1' + bytes([kind, 0, 0, 0]) + struct.pack('>I', len(payload))
        + uuid.UUID(str(channel)).bytes + struct.pack('>Q', sequence) + payload
    )


class Bridge:
    def __init__(self, process, state):
        self.process = process
        self.nonce = uuid.uuid4()
        self.sent = self.received = 0
        self.control(1, self.nonce, {'version': 1, 'state_dir': str(state)})
        kind, channel, payload = self.read()
        assert kind == 3 and channel == self.nonce
        self.hello = json.loads(payload)
        assert self.hello['version'] == 1 and self.hello['api_version'] == 1
        assert self.hello['capabilities'] == [
            'workspace-v1', 'terminal-v1', 'files-read-v1', 'work-read-v1',
            'agent-observe-v1', 'operator-requests-v1', 'pane-questions-v1',
        ]

    def send(self, kind, channel, payload):
        self.sent += 1
        data = enc(kind, channel, self.sent, payload)
        while data:
            written = os.write(self.process.stdin.fileno(), data)
            assert written > 0, 'unexpected process write failure'
            data = data[written:]

    def control(self, kind, channel, value):
        payload = json.dumps(value, separators=(',', ':'), ensure_ascii=False).encode()
        self.send(kind, channel, payload)

    def read(self):
        stream = self.process.stdout
        header = exact(stream, 36)
        assert header[:4] == b'SDB1' and header[5:8] == bytes(3)
        kind = header[4]
        length = struct.unpack('>I', header[8:12])[0]
        assert length <= 16384
        self.received += 1
        assert struct.unpack('>Q', header[28:])[0] == self.received
        channel = uuid.UUID(bytes=header[12:28])
        return kind, channel, exact(stream, length) if length else b''

    def response(self, expected, request):
        for _ in range(128):
            kind, channel, payload = self.read()
            if kind == expected:
                value = json.loads(payload)
                assert value['request_id'] == str(request)
                return value
            self.handle_control(kind, channel, payload)
        raise AssertionError('control count limit')

    def handle_control(self, kind, channel, payload):
        if kind == 14:
            self.send(15, channel, b'')
        elif kind == 12:
            assert len(payload) == 8
        elif kind == 16:
            self.control(17, channel, json.loads(payload))
        else:
            raise AssertionError('unexpected bridge frame')

    def realm(self):
        request = uuid.uuid4()
        self.control(4, self.nonce, {'request_id': str(request), 'role': 'terminal-client'})
        return self.response(5, request)

    def begin_http(self, realm, path, method='GET', body=None, *, kind='http'):
        channel, request = uuid.uuid4(), uuid.uuid4()
        self.control(9, channel, {'request_id': str(request), 'realm_id': realm, 'kind': kind})
        credit = self.response(10, request)['credit']
        assert credit == 65536
        headers = f'{method} {path} HTTP/1.1\r\nHost: machine.invalid\r\nConnection: close\r\n'
        payload = json.dumps(body).encode() if body is not None else b''
        if body is not None:
            headers += f'Content-Type: application/json\r\nContent-Length: {len(payload)}\r\n'
        self.send_http_data(channel, (headers + '\r\n').encode() + payload, credit)
        self.send(13, channel, b'')
        return channel

    def send_http_data(self, channel, payload, credit):
        sent = acknowledged = 0
        while sent < len(payload):
            end = min(sent + 16384, len(payload), credit + acknowledged)
            if end > sent:
                self.send(11, channel, payload[sent:end])
                sent = end
                continue
            frame, target, data = self.read()
            if frame == 12 and target == channel:
                progress, = struct.unpack('>Q', data)
                assert acknowledged <= progress <= sent
                acknowledged = progress
            else:
                self.handle_control(frame, target, data)

    def http(self, realm, path, method='GET', body=None, *,
             kind='http', max_reply=4 * 1024 * 1024 + 8192):
        channel = self.begin_http(realm, path, method, body, kind=kind)
        return self.finish_http(channel, max_reply=max_reply)

    def finish_http(self, channel, *, max_reply):
        result = bytearray()
        for _ in range(1024):
            frame, target, data = self.read()
            if frame == 11:
                assert target == channel
                result.extend(data)
                assert len(result) <= max_reply
                self.send(12, channel, struct.pack('>Q', len(result)))
            elif frame == 13:
                assert target == channel
                return bytes(result)
            else:
                self.handle_control(frame, target, data)
        raise AssertionError('HTTP frame limit')
