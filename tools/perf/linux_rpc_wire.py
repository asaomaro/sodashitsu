"""Direct authenticated WebSocket observations of the two real management endpoints."""
from contextlib import contextmanager
from dataclasses import dataclass
from http.client import HTTPConnection
import base64
import hashlib
import json
import os
from pathlib import Path
import secrets
import socket
from urllib.parse import urlsplit

from linux_direct_viewer import verify_connections
from native_ws import WebSocket


def reference_cookie(url, token):
    endpoint = urlsplit(url)
    assert endpoint.scheme == "http" and endpoint.hostname == "127.0.0.1"
    connection = HTTPConnection(endpoint.hostname, endpoint.port, timeout=5)
    try:
        connection.request("POST", "/api/login", body=json.dumps({"token": token}),
                           headers={"Content-Type": "application/json", "Origin": url})
        reply = connection.getresponse()
        assert reply.status == 204
        return reply.getheader("Set-Cookie").split(";", 1)[0]
    finally:
        connection.close()


class RpcWire(WebSocket):
    def __init__(self, url, cookie, reference):
        endpoint = urlsplit(url)
        assert endpoint.scheme == "http" and endpoint.hostname == "127.0.0.1"
        self.socket = socket.create_connection((endpoint.hostname, endpoint.port), timeout=4)
        try:
            self.socket.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            key = base64.b64encode(secrets.token_bytes(16)).decode()
            path = "/ws" if reference else "/api/v1/ws"
            protocol = "" if reference else "Sec-WebSocket-Protocol: soda.v1\r\n"
            request = (
                f"GET {path} HTTP/1.1\r\nHost: {endpoint.netloc}\r\nOrigin: {url}\r\n"
                f"Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\n"
                f"Sec-WebSocket-Key: {key}\r\n{protocol}Cookie: {cookie}\r\n\r\n"
            )
            self.socket.sendall(request.encode())
            response = bytearray()
            while not response.endswith(b"\r\n\r\n"):
                assert len(response) < 16384
                response.extend(self.exact(1))
            status, *fields = bytes(response).split(b"\r\n")
            headers = {}
            for field in fields:
                if field:
                    name, separator, value = field.partition(b":")
                    assert separator and name.lower() not in headers
                    headers[name.lower()] = value.strip()
            accept = hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
            assert status.startswith(b"HTTP/1.1 101 ") and headers[b"sec-websocket-accept"] == base64.b64encode(accept)
            assert b"sec-websocket-extensions" not in headers
            if not reference:
                assert headers[b"sec-websocket-protocol"] == b"soda.v1"
                opcode, welcome = self.frame()
                assert opcode == 1 and json.loads(welcome)["event"] == "welcome"
        except BaseException:
            self.socket.close()
            raise


@dataclass
class LayoutRpc:
    roles: dict[str, int]
    stream: RpcWire
    reference: bool
    projects: tuple[Path, ...]
    runs: dict | None
    connections_before: dict
    connections_after: dict | None = None


@contextmanager
def management_link(url, cookie, roles, owner_pid, projects, *, reference, runs=None):
    link = RpcWire(url, cookie, reference)
    try:
        def verify():
            return verify_connections(url, roles["server"], roles["tui"], owner_pid, extra=link.socket)

        observation = LayoutRpc(roles, link, reference, tuple(projects), runs, verify())
        yield observation
        observation.connections_after = verify()
        link.close()
    finally:
        link.socket.close()
