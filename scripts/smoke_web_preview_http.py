"""Exercise preview HTTP over independent local and real OpenSSH WebSockets."""
import base64
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from itertools import count
import json
from pathlib import Path
import select
from tempfile import TemporaryDirectory
from threading import Event
from time import monotonic, sleep, time
from urllib.parse import urlsplit
from uuid import uuid4
import secrets
import sys

from native_ws import WebSocket
from smoke_agent_conversation import closed_without_reply, login, open_scope
from smoke_agent_history import observe_retired_scope, instrumented_backend
from smoke_web_preview_registration import cli_in_pane, loopback, pane, selection
import smoke_machine_ssh as ssh


WRITE_BYTES = 32 * 1024
WIRE_BYTES = 48 * 1024


def call(socket, method, params=None, *, error=None):
    request_id = next(call.numbers)
    response = socket.request(request_id, method, params, maximum=WIRE_BYTES)
    assert response.get("error") == (None if error is None else {"code": error}), response
    if error is not None:
        assert "result" not in response, response
        return None
    return response["result"]


call.numbers = count(100)


def sockets(stack, factory):
    opened = tuple(factory() for _ in range(3))
    for socket in opened:
        stack.callback(socket.socket.close)
    return opened


def offer(requester, viewer, helper, target, app):
    watch = call(viewer, "preview_watch", dict(target, view_id=str(uuid4())))
    viewer_id = watch["viewer_id"]
    attached = call(helper, "preview_helper_attach", {"viewer_id": viewer_id})
    lease = {"viewer_id": viewer_id, "helper_id": attached["helper_id"]}
    prepared = call(requester, "preview_prepare", dict(selection(target, app), viewer_id=viewer_id))
    request_id = prepared["request_id"]
    assert call(helper, "preview_helper_work", lease) == {"job": {"request_id": request_id, "app": app}}
    origin = f"http://p{uuid4().hex}.localhost:54000"
    endpoint = {
        "request_id": request_id,
        "origin": origin,
        "url": f"{origin}/.soda-preview/bootstrap#{secrets.token_urlsafe(32)}",
        "expires_at_ms": int(time() * 1000) + 120_000,
    }
    assert call(helper, "preview_helper_ready", dict(endpoint, **lease)) == {"ready": True}
    view = {"request_id": request_id, "viewer_id": viewer_id}
    assert call(viewer, "preview_offer_get", view) == endpoint
    return lease, view


def begin(helper, lease, view, path, body, *, rejection_monitors=()):
    params = dict(lease, request_id=view["request_id"], method="POST", path=path,
                  headers={"content-length": str(len(body)), "x-preview-test": "fixture"})
    if rejection_monitors:
        monitor_port = rejection_monitors[-1].getsockname()[1]
        call(helper, "preview_http_begin", dict(params, host=f"127.0.0.1:{monitor_port}"),
             error="invalid_request")
        for invalid in ("//untracked", "/<", "/echo?q=>", "/`"):
            call(helper, "preview_http_begin", dict(params, path=invalid), error="invalid_request")
        pending, _, _ = select.select(rejection_monitors, [], [], 0.05)
        assert not pending, "a rejected preview request reached an isolated app"
    stream = call(helper, "preview_http_begin", params)["stream_id"]
    if rejection_monitors:
        call(helper, "preview_http_write", {
            "stream_id": stream, "data": base64.b64encode(body + b"!").decode(), "end": True,
        }, error="invalid_request")
    assert call(helper, "preview_http_write", {
        "stream_id": stream, "data": base64.b64encode(body).decode(), "end": True,
    }) == {"written": True}
    return params, stream


def next_part(helper, stream, kind):
    deadline = monotonic() + 3
    while monotonic() < deadline:
        answer = call(helper, "preview_http_read", {"stream_id": stream})
        if answer["kind"] == kind:
            return answer
        assert answer["kind"] == "wait", answer
        sleep(0.01)
    raise AssertionError(f"stream {stream} never produced {kind}")


def app(listener, port, path, body, first, final=None, send_final=None, wait_close=False):
    listener.settimeout(8)
    connection, _ = listener.accept()
    with connection, connection.makefile("rb") as incoming:
        connection.settimeout(6)
        assert incoming.readline() == f"POST {path} HTTP/1.1\r\n".encode()
        headers = {}
        for field in iter(incoming.readline, b"\r\n"):
            assert b":" in field
            name, value = field.decode("ascii").split(":", 1)
            headers[name.lower()] = value.strip()
        assert headers["host"] == f"127.0.0.1:{port}" and headers["x-preview-test"] == "fixture"
        assert int(headers["content-length"]) == len(body) and incoming.read(len(body)) == body
        payload_size = len(first) + (len(final) if final is not None else 0)
        if wait_close:
            # Keep the connection incomplete so cutting B must retire its live upstream.
            payload_size += 1
        connection.sendall(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n"
            + f"Content-Length: {payload_size}\r\n\r\n".encode() + first
        )
        if send_final is not None:
            assert send_final.wait(18), "A's app was never released"
            connection.sendall(final)
        if wait_close:
            assert incoming.read(1) == b"", "B's old upstream survived the physical cut"
        return path


def prepare_cut(root, socket, stream, *, stage="http", method="preview_http_read", emitted=None):
    (root / f"arm-{stage}").touch()
    ssh.until(lambda: (root / f"armed-{stage}").exists(), 3)
    if emitted is not None:
        emitted.set()
    committed = root / f"committed-{stage}"
    deadline = monotonic() + 3
    while monotonic() < deadline:
        request_id = next(call.numbers)
        request = {"id": request_id, "method": method, "params": {"stream_id": stream}}
        started = monotonic()
        socket.send(1, json.dumps(request).encode())
        while monotonic() < deadline:
            if committed.exists():
                assert json.loads(committed.read_text()) == {"stream_id": stream}
                ssh.until(lambda: (root / f"ready-{stage}-wire").exists(), 3)
                return request_id, started
            if select.select([socket.socket], [], [], 0.01)[0]:
                event = socket.event()
                if event.get("id") == request_id:
                    assert event.get("result", {}).get("kind") == "wait", event
                    break
    raise AssertionError("B's DATA never reached its protected physical write")


def observe_pty(terminal, target, marker):
    command = f"printf '{marker}\\n'\n".encode()
    assert terminal.input(target["pane_id"], target["run_id"], command)["accepted_bytes"] == len(command)
    deadline = monotonic() + 3
    while monotonic() < deadline:
        if any(line.strip() == marker for line in terminal.text().splitlines()):
            return
        if select.select([terminal.socket], [], [], 0.01)[0]:
            terminal.event()
    raise AssertionError(f"missing terminal output {marker}: {terminal.text()}")

def observe_upstream_idle(helper, lease, view, listener):
    call(helper, "preview_helper_renew", lease)
    _, stream = begin(helper, lease, view, "/silent", b"")
    connection, _ = listener.accept()
    with connection, connection.makefile("rb") as incoming:
        connection.settimeout(4)
        assert incoming.readline() == b"POST /silent HTTP/1.1\r\n"
        for field in iter(incoming.readline, b"\r\n"):
            assert b":" in field
        started = monotonic()
        renew_at = started + 8
        wait_count = 0
        while monotonic() - started < 34:
            if monotonic() >= renew_at:
                assert call(helper, "preview_helper_renew", lease) == lease
                renew_at += 8
            response = helper.request(next(call.numbers), "preview_http_read", {"stream_id": stream})
            if response.get("error") == {"code": "unavailable"}:
                assert monotonic() - started >= 29 and wait_count > 600
                assert incoming.read(1) == b"", "idle upstream must already be closed"
                return
            assert response.get("result") == {"kind": "wait"}, response
            wait_count += 1
            sleep(0.025)
        raise AssertionError("active helper polling kept an idle upstream open")


def main(soda, cli, backend):
    ssh.binary = str(soda)
    with TemporaryDirectory(prefix="soda-native-preview-http-") as path, ExitStack() as stack:
        root = Path(path)
        work_a, work_b, astate, bstate = (root / name for name in ("work-A", "work-B", "A", "B"))
        for work in (work_a, work_b):
            work.mkdir(mode=0o700)
        env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
        (root / "http-fixture").touch()
        a_listener, a_port = loopback(stack)
        b_listener, b_port = loopback(stack)
        monitor, _ = loopback(stack)
        executor = stack.enter_context(ThreadPoolExecutor(max_workers=2))
        send_final = Event()
        stack.callback(send_final.set)
        b_process, b_url, b_token = stack.enter_context(instrumented_backend(backend, root, env, work_b, "preview"))
        b_term, b_target = pane(stack, b_url, b_token, work_b)
        b_cli = cli_in_pane(cli, b_term, b_target, work_b)
        assert "invalid_request" in b_cli("register", "--name", "Management",
                                          "--port", str(urlsplit(b_url).port), status=1)
        b_app = b_cli("register", "--name", "HTTP B", "--port", str(b_port))["app"]
        instance = json.loads((bstate / "bridge.json").read_text())["server_instance_id"]
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        ssh.catalog(astate, bstate)
        _, a_url, a_token = stack.enter_context(ssh.server(
            astate, ssh.ssh_environment(root, env, peer), work_a,
        ))
        a_term, a_target = pane(stack, a_url, a_token, work_a)
        a_cli = cli_in_pane(cli, a_term, a_target, work_a)
        a_app = a_cli("register", "--name", "HTTP A", "--port", str(a_port))["app"]
        a_cookie = login(a_url, a_token)
        a_requester, a_viewer, a_helper = sockets(
            stack, lambda: WebSocket(a_url, a_cookie.split("=", 1)[1]),
        )
        a_lease, a_view = offer(a_requester, a_viewer, a_helper, a_target, a_app)
        a_first, a_final = b"data: a-before\n\n", b"data: a-after\n\n"
        a_body = b"native preview"
        running_a = executor.submit(app, a_listener, a_port, "/echo?fixture=1",
                                    a_body, a_first, a_final, send_final)
        _, a_stream = begin(a_helper, a_lease, a_view, "/echo?fixture=1", a_body)
        assert next_part(a_helper, a_stream, "head")["status"] == 200
        assert base64.b64decode(next_part(a_helper, a_stream, "data")["data"]) == a_first
        assert call(a_viewer, "preview_view_accept", a_view) == {
            "request_id": a_view["request_id"], "status": "view_opened",
        }
        a_requester.close()
        a_term.subscribe(a_target["pane_id"], a_target["run_id"])
        observe_pty(a_term, a_target, "A_PREVIEW_BEFORE_CUT")

        b_requester, scope = open_scope(a_url, a_cookie, instance)
        stack.callback(b_requester.socket.close)
        physical_b = peer.transports[-1]
        assert physical_b.is_active()
        remote_path = f"/api/v1/machine-channels/{scope['scope_id']}/ws/{scope['connection_id']}"
        b_viewer = WebSocket(a_url, a_cookie.split("=", 1)[1], path=remote_path)
        b_helper = WebSocket(a_url, a_cookie.split("=", 1)[1], path=remote_path)
        stack.callback(b_viewer.socket.close)
        stack.callback(b_helper.socket.close)
        b_lease, b_view = offer(b_requester, b_viewer, b_helper, b_target, b_app)
        b_body = b"b" * WRITE_BYTES
        b_params, b_stream = begin(
            b_helper, b_lease, b_view, "/old?fixture=1", b_body,
            rejection_monitors=(b_listener, monitor),
        )
        old_app = executor.submit(app, b_listener, b_port, "/old?fixture=1",
                                  b_body, b"data: b-private\n\n", wait_close=True)
        assert next_part(b_helper, b_stream, "head")["status"] == 200
        missing, started = prepare_cut(root, b_helper, b_stream)
        physical_b.close()
        closed_without_reply(b_helper, missing)

        def backend_observed_cut():
            if (root / "ended-http-wire").exists():
                return True
            assert b_process.poll() is None, b_process.stdout.read().decode()
            assert not peer.errors, peer.errors
            return False

        ssh.until(backend_observed_cut, 3)
        assert monotonic() - started < 4, "the link must end before RPC expiry"
        assert old_app.result(timeout=3) == "/old?fixture=1"

        send_final.set()
        assert base64.b64decode(next_part(a_helper, a_stream, "data")["data"]) == a_final
        next_part(a_helper, a_stream, "end")
        assert running_a.result(timeout=3) == "/echo?fixture=1"
        observe_pty(a_term, a_target, "A_PREVIEW_AFTER_CUT")

        fresh_requester, fresh_scope = open_scope(a_url, a_cookie, instance, scope["connection_id"])
        stack.callback(fresh_requester.socket.close)
        observe_retired_scope(a_url, a_cookie, scope)
        fresh_path = f"/api/v1/machine-channels/{fresh_scope['scope_id']}/ws/{fresh_scope['connection_id']}"
        fresh_viewer = WebSocket(a_url, a_cookie.split("=", 1)[1], path=fresh_path)
        fresh_helper = WebSocket(a_url, a_cookie.split("=", 1)[1], path=fresh_path)
        stack.callback(fresh_viewer.socket.close)
        stack.callback(fresh_helper.socket.close)
        call(fresh_helper, "preview_http_begin", b_params, error="preview_not_found")
        call(fresh_helper, "preview_http_read", {"stream_id": b_stream}, error="preview_not_found")
        fresh_lease, fresh_view = offer(fresh_requester, fresh_viewer, fresh_helper, b_target, b_app)
        assert fresh_view["request_id"] != b_view["request_id"]
        fresh_body, fresh_data = b"fresh body", b"data: b-new\n\n"
        fresh_app = executor.submit(app, b_listener, b_port, "/fresh?escape=%3E", fresh_body, fresh_data)
        _, fresh_stream = begin(fresh_helper, fresh_lease, fresh_view, "/fresh?escape=%3E", fresh_body)
        assert fresh_stream != b_stream
        assert next_part(fresh_helper, fresh_stream, "head")["status"] == 200
        assert base64.b64decode(next_part(fresh_helper, fresh_stream, "data")["data"]) == fresh_data
        next_part(fresh_helper, fresh_stream, "end")
        assert fresh_app.result(timeout=3) == "/fresh?escape=%3E"
        observe_upstream_idle(a_helper, a_lease, a_view, a_listener)
        print("ok preview HTTP idle: 25ms helper polling survives but a silent upstream closes", flush=True)
        assert peer.executions >= 2 and not peer.errors, peer.errors
        print("ok preview HTTP OpenSSH: maximum write, old body quarantined, old IDs rejected, A stream and PTY survive", flush=True)


if __name__ == "__main__":
    main(*(Path(argument).resolve(strict=True) for argument in sys.argv[1:]))
