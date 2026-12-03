"""Private, bounded physical TUI bridge trace for graph smoke diagnosis."""
import hashlib
import json
import os
from pathlib import Path
import re
import select
import tempfile
import threading
import time

from native_ws import buffered_frames
from smoke_terminal_agent_fork import LocalTap, LocalTapHandler


MAX_RECORDS = 20000
MAX_BUFFER = 4 * 1024 * 1024 + 8192
SAFE_NAME = re.compile(r'^[a-zA-Z0-9_.-]{1,100}$')


def safe_name(value):
    return value if isinstance(value, str) and SAFE_NAME.fullmatch(value) else None


class GraphTraceTap(LocalTap):
    def __init__(self, origin, state, proxy_state):
        super().__init__(origin, state, proxy_state)
        self.RequestHandlerClass = GraphTraceHandler
        self.trace_lock = threading.Lock()
        self.trace = []
        self.trace_dropped = 0

    def record(self, peer, direction, kind, **fields):
        row = {'time': time.monotonic(), 'peer': peer, 'direction': direction, 'kind': kind, **fields}
        with self.trace_lock:
            if len(self.trace) < MAX_RECORDS:
                self.trace.append(row)
            else:
                self.trace_dropped += 1

    def save_trace(self, directory, scenario):
        with self.trace_lock:
            payload = json.dumps({'records': self.trace, 'dropped': self.trace_dropped},
                                 ensure_ascii=True, separators=(',', ':')).encode()
        fd, name = tempfile.mkstemp(prefix=f'graph-{scenario}-trace-', suffix='.json', dir=Path(directory))
        with os.fdopen(fd, 'wb') as output:
            output.write(payload)
        return name, hashlib.sha256(payload).hexdigest()


class GraphTraceHandler(LocalTapHandler):
    def observe(self, buffer, direction, chunk):
        buffer.extend(chunk)
        if len(buffer) > MAX_BUFFER:
            self.server.record(self.client_address, direction, 'trace_buffer_limit')
            buffer.clear()
            return False
        try:
            for opcode, data in buffered_frames(buffer, maximum=MAX_BUFFER):
                fields = {'opcode': opcode}
                if opcode == 1:
                    try:
                        packet = json.loads(data)
                    except (ValueError, UnicodeDecodeError):
                        packet = None
                    if isinstance(packet, dict):
                        packet_id = packet.get('id')
                        if isinstance(packet_id, int) and not isinstance(packet_id, bool):
                            fields['id'] = packet_id
                        method = safe_name(packet.get('method'))
                        if method:
                            fields['method'] = method
                        result = packet.get('result')
                        if isinstance(result, dict) and isinstance(result.get('revision'), int):
                            fields['revision'] = result['revision']
                        error = packet.get('error')
                        if isinstance(error, dict):
                            code = error.get('code')
                            if isinstance(code, int) or safe_name(code):
                                fields['error'] = code
                elif opcode == 8:
                    fields['close_code'] = int.from_bytes(data[:2], 'big') if len(data) >= 2 else None
                    # Reasons may contain user data. Retain only known generic reasons.
                    reason = data[2:130].decode('utf-8', 'replace')
                    fields['close_reason'] = reason if reason in ('', 'closed', 'resubscribe required', 'rate limit', 'rate_limit', 'too many requests') else '<redacted>'
                    fields['close_reason_bytes'] = max(0, len(data) - 2)
                self.server.record(self.client_address, direction, 'frame', **fields)
        except (AssertionError, ValueError) as error:
            self.server.record(self.client_address, direction, 'trace_parse_error', error=type(error).__name__)
            return False
        return True

    def relay(self, local, upstream, websocket, requests, status_gate):
        # This diagnostic does not install gates. Forward bytes before parsing
        # private copies, preserving both frame boundaries and timing on wire.
        assert status_gate is None and self.server.gate is None and self.server.confirm_gate is None
        request_frames = bytearray()
        response_frames = bytearray()
        response_header = bytearray()
        header_done = not websocket
        observe_request = websocket
        observe_response = websocket
        if requests and websocket:
            observe_request = self.observe(request_frames, 'client_to_server', requests)
        started = time.monotonic()
        try:
            while True:
                if (observe_request or observe_response) and time.monotonic() - started > 120:
                    self.server.record(self.client_address, 'relay', 'time_limit')
                    observe_request = observe_response = False
                ready, _, _ = select.select([local, upstream], [], [], self.server.idle_timeout)
                if not ready:
                    self.server.record(self.client_address, 'relay', 'idle_timeout')
                    return
                for source in ready:
                    direction = 'client_to_server' if source is local else 'server_to_client'
                    chunk = source.recv(65536)
                    if not chunk:
                        self.server.record(self.client_address, direction, 'eof')
                        return
                    (upstream if source is local else local).sendall(chunk)
                    if not websocket:
                        continue
                    if source is local and observe_request:
                        observe_request = self.observe(request_frames, direction, chunk)
                    elif source is upstream and observe_response:
                        if not header_done:
                            response_header.extend(chunk)
                            boundary = response_header.find(b'\r\n\r\n')
                            if boundary < 0:
                                if len(response_header) > 16384:
                                    self.server.record(self.client_address, direction, 'header_limit')
                                    observe_response = False
                                continue
                            chunk = bytes(response_header[boundary + 4:])
                            response_header.clear()
                            header_done = True
                        observe_response = self.observe(response_frames, direction, chunk)
        except (OSError, ValueError) as error:
            self.server.record(self.client_address, 'relay', 'error', error=type(error).__name__)
            raise
