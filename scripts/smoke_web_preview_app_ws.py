"""Observe real app WebSocket messages across isolated A and OpenSSH B."""
import base64
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from hashlib import sha1
import json
from pathlib import Path
import select
import struct
import sys
from tempfile import TemporaryDirectory
from threading import Event
from time import monotonic, sleep
from urllib.parse import urlsplit

from native_ws import WebSocket
from smoke_agent_conversation import closed_without_reply, login, open_scope
from smoke_agent_history import instrumented_backend, observe_retired_scope
from smoke_web_preview_http import call, observe_pty, offer, prepare_cut, sockets
from smoke_web_preview_registration import cli_in_pane, loopback, pane
import smoke_machine_ssh as ssh


MESSAGE_MAX = 256 * 1024
WIRE_MAX = 360 * 1024
PATH = "/hmr?fixture=1"
TEXT = "preview 日本語".encode()
BINARY = b"\x00\xff\x01"
MAX_BINARY = b"m" * MESSAGE_MAX
MAGIC = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11"


def frame(incoming):
    head = incoming.read(2)
    if head == b"":
        return None
    assert len(head) == 2 and head[0] & 0xf0 == 0x80 and head[1] & 0x80
    length = head[1] & 127
    if length == 126:
        length = struct.unpack("!H", incoming.read(2))[0]
    if length == 127:
        length = struct.unpack("!Q", incoming.read(8))[0]
    assert length <= MESSAGE_MAX
    mask = incoming.read(4)
    data = incoming.read(length)
    assert len(mask) == 4 and len(data) == length
    return head[0] & 15, bytes(byte ^ mask[index % 4] for index, byte in enumerate(data))


def write_frame(connection, opcode, value):
    length = len(value)
    if length < 126:
        head = bytes((0x80 | opcode, length))
    elif length <= 65535:
        head = bytes((0x80 | opcode, 126)) + struct.pack("!H", length)
    else:
        head = bytes((0x80 | opcode, 127)) + struct.pack("!Q", length)
    connection.sendall(head + value)


def app(listener, expected, *, unsolicited=None, selection="selected", first=None):
    listener.settimeout(8)
    connection, _ = listener.accept()
    with connection, connection.makefile("rb") as incoming:
        connection.settimeout(12)
        assert incoming.readline() == f"GET {PATH} HTTP/1.1\r\n".encode()
        headers = {}
        for line in iter(incoming.readline, b"\r\n"):
            assert b":" in line
            name, value = line.split(b":", 1)
            headers[name.lower()] = value.strip()
        assert headers[b"host"] == f"127.0.0.1:{listener.getsockname()[1]}".encode()
        assert headers[b"x-preview-test"] == b"fixture"
        assert headers[b"sec-websocket-protocol"] == b"first, selected"
        assert b"sec-websocket-extensions" not in headers
        proved = base64.b64encode(sha1(headers[b"sec-websocket-key"] + MAGIC).digest())
        connection.sendall(
            b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            + b"Sec-WebSocket-Accept: " + proved + b"\r\n"
            + f"Sec-WebSocket-Protocol: {selection}\r\n\r\n".encode()
        )
        if first is not None:
            write_frame(connection, *first)
        for opcode, value in expected:
            assert frame(incoming) == (opcode, value)
            write_frame(connection, opcode, value)
        if unsolicited is not None:
            assert unsolicited.wait(8), "physical read gate was never armed"
            write_frame(connection, 1, b"private B application data")
        try:
            residual = frame(incoming)
        except ConnectionResetError:
            residual = None
        assert residual is None, "old upstream accepted a frame after cancelling"
        return len(expected)


def begin_params(lease, view):
    return dict(lease, request_id=view["request_id"], path=PATH,
                headers={"x-preview-test": "fixture", "sec-websocket-extensions": "untrusted"},
                protocols=["first", "selected"])


def open_app(helper, params):
    response = call(helper, "preview_ws_begin", params)
    assert response["protocol"] == "selected", response
    return response["stream_id"]


def echo(helper, stream, opcode, value):
    encoded = base64.b64encode(value).decode()
    written = helper.request(next(call.numbers), "preview_ws_write", {
        "stream_id": stream, "binary": opcode == 2, "data": encoded,
    }, maximum=WIRE_MAX)
    assert written.get("result") == {"written": True}, written
    deadline = monotonic() + 3
    while monotonic() < deadline:
        reply = call(helper, "preview_ws_read", {"stream_id": stream})
        if reply.get("kind") == "data":
            assert reply == {"kind": "data", "data": encoded, "binary": opcode == 2}
            return
        assert reply == {"kind": "wait"}, reply
        sleep(0.02)
    raise AssertionError("app WebSocket echo did not arrive")


def machine_members(stack, url, cookie, instance, previous=None):
    requester, scope = open_scope(url, cookie, instance, previous)
    path = f"/api/v1/machine-channels/{scope['scope_id']}/ws/{scope['connection_id']}"
    session = cookie.split("=", 1)[1]
    viewer, helper = (WebSocket(url, session, path=path) for _ in range(2))
    for connection in (requester, viewer, helper):
        stack.callback(connection.socket.close)
    return requester, viewer, helper, scope


def main(soda, cli, backend):
    ssh.binary = str(soda)
    with TemporaryDirectory(prefix="soda-native-preview-app-ws-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        work_a, work_b, a_state, b_state = (root / name for name in ("work-A", "work-B", "A", "B"))
        for work in (work_a, work_b):
            work.mkdir(mode=0o700)
        env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
        (root / "app-socket-fixture").touch()
        a_listener, a_port = loopback(stack)
        b_listener, b_port = loopback(stack)
        watcher, watcher_port = loopback(stack)
        executor = stack.enter_context(ThreadPoolExecutor(max_workers=2))
        _, b_url, b_token = stack.enter_context(instrumented_backend(backend, root, env, work_b, "preview"))
        b_term, b_target = pane(stack, b_url, b_token, work_b)
        b_cli = cli_in_pane(cli, b_term, b_target, work_b)
        assert "invalid_request" in b_cli("register", "--name", "Control",
                                          "--port", str(urlsplit(b_url).port), status=1)
        b_app = b_cli("register", "--name", "WS B", "--port", str(b_port))["app"]
        instance = json.loads((b_state / "bridge.json").read_text())["server_instance_id"]
        peer = ssh.Peer(root, b_state, instance)
        stack.callback(peer.close)
        ssh.catalog(a_state, b_state)
        _, url, token = stack.enter_context(ssh.server(a_state, ssh.ssh_environment(root, env, peer), work_a))
        a_term, a_target = pane(stack, url, token, work_a)
        a_app = cli_in_pane(cli, a_term, a_target, work_a)("register", "--name", "WS A",
                                                         "--port", str(a_port))["app"]
        cookie = login(url, token)
        a_requester, a_viewer, a_helper = sockets(stack, lambda: WebSocket(url, cookie.split("=", 1)[1]))
        a_lease, a_view = offer(a_requester, a_viewer, a_helper, a_target, a_app)
        a_params = begin_params(a_lease, a_view)
        call(a_helper, "preview_ws_begin", dict(a_params, host=f"127.0.0.1:{watcher_port}"),
             error="invalid_request")
        call(a_helper, "preview_ws_begin", dict(a_params, path="//untracked"), error="invalid_request")
        assert not select.select([a_listener, watcher], [], [], 0.05)[0]
        outside = executor.submit(app, a_listener, [], selection="outside")
        call(a_helper, "preview_ws_begin", a_params, error="unavailable")
        assert outside.result(timeout=4) == 0
        over_limit = executor.submit(app, a_listener, [], first=(2, MAX_BINARY + b"!"))
        too_large_stream = open_app(a_helper, a_params)
        limit_deadline = monotonic() + 3
        while monotonic() < limit_deadline:
            response = a_helper.request(next(call.numbers), "preview_ws_read", {"stream_id": too_large_stream})
            if response.get("error") == {"code": "capacity"}:
                break
            assert response.get("result") == {"kind": "wait"}, response
            sleep(0.02)
        else:
            raise AssertionError("oversized app message did not retire its stream")
        assert over_limit.result(timeout=4) == 0

        accepted_text, after = b"A after requester close", b"A after physical cut"
        a_running = executor.submit(app, a_listener, [(1, TEXT), (2, BINARY), (1, accepted_text), (1, after)])
        a_stream = open_app(a_helper, a_params)
        echo(a_helper, a_stream, 1, TEXT)
        echo(a_helper, a_stream, 2, BINARY)
        assert call(a_viewer, "preview_view_accept", a_view) == {
            "request_id": a_view["request_id"], "status": "view_opened",
        }
        a_requester.close()
        echo(a_helper, a_stream, 1, accepted_text)
        a_term.subscribe(a_target["pane_id"], a_target["run_id"])
        observe_pty(a_term, a_target, "A_WS_BEFORE_CUT")

        requester, viewer, old_helper, scope = machine_members(stack, url, cookie, instance)
        physical_b = peer.transports[-1]
        b_lease, b_view = offer(requester, viewer, old_helper, b_target, b_app)
        b_params = begin_params(b_lease, b_view)
        emitted = Event()
        b_running = executor.submit(app, b_listener, [(2, MAX_BINARY)], unsolicited=emitted)
        b_stream = open_app(old_helper, b_params)
        oversize = old_helper.request(next(call.numbers), "preview_ws_write", {
            "stream_id": b_stream, "binary": True, "data": base64.b64encode(MAX_BINARY + b"!").decode(),
        }, maximum=WIRE_MAX)
        assert oversize.get("error") == {"code": "invalid_request"}, oversize
        echo(old_helper, b_stream, 2, MAX_BINARY)
        missing, started = prepare_cut(root, old_helper, b_stream, stage="app-socket",
                                       method="preview_ws_read", emitted=emitted)
        physical_b.close()
        closed_without_reply(old_helper, missing)
        ssh.until(lambda: (root / "ended-app-socket-wire").exists(), 3)
        assert monotonic() - started < 4, "physical link must end before RPC expiry"
        assert b_running.result(timeout=4) == 1

        echo(a_helper, a_stream, 1, after)
        observe_pty(a_term, a_target, "A_WS_AFTER_CUT")
        assert call(a_helper, "preview_ws_cancel", {"stream_id": a_stream}) == {"removed": True}
        assert a_running.result(timeout=4) == 4

        requester, viewer, helper, fresh_scope = machine_members(
            stack, url, cookie, instance, scope["connection_id"],
        )
        assert fresh_scope["connection_id"] != scope["connection_id"]
        observe_retired_scope(url, cookie, scope)
        call(helper, "preview_ws_begin", b_params, error="preview_not_found")
        call(helper, "preview_ws_read", {"stream_id": b_stream}, error="preview_not_found")
        lease, view = offer(requester, viewer, helper, b_target, b_app)
        assert view["request_id"] != b_view["request_id"]
        fresh = executor.submit(app, b_listener, [(1, TEXT), (2, BINARY)])
        stream = open_app(helper, begin_params(lease, view))
        assert stream != b_stream
        echo(helper, stream, 1, TEXT)
        echo(helper, stream, 2, BINARY)
        assert call(helper, "preview_ws_cancel", {"stream_id": stream}) == {"removed": True}
        assert fresh.result(timeout=4) == 2
        assert peer.executions >= 2 and not peer.errors, peer.errors
        print("ok app WebSocket OpenSSH: negotiated subprotocol, 256KiB echo, no old data, A stream and PTY survive", flush=True)


if __name__ == "__main__":
    main(*(Path(argument).resolve(strict=True) for argument in sys.argv[1:]))
