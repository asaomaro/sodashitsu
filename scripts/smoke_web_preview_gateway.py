"""Chromium and OpenSSH through the shipping manual preview helper."""

import base64
from concurrent.futures import Future
from contextlib import ExitStack, contextmanager
from hashlib import sha1
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
from queue import Empty, Queue
import select
from signal import SIGCONT, SIGSTOP
import socket
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Event, Lock, Thread
from time import monotonic, sleep
from urllib.parse import urlsplit
from uuid import uuid4

from native_ws import WebSocket, buffered_text_frames
from smoke_agent_conversation import closed_without_reply, login, open_scope
from smoke_agent_history import instrumented_backend, observe_retired_scope
from smoke_web_preview_app_ws import MAGIC, frame, write_frame
from smoke_web_preview_http import call, observe_pty
from smoke_web_preview_registration import cli_in_pane, pane, selection
import smoke_machine_ssh as ssh


class App(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def setup(self):
        super().setup()
        self.connection.settimeout(45)

    def record(self):
        self.server.requests.put(self.path)
        assert self.headers.get("Host") == f"127.0.0.1:{self.server.server_port}"
        upstream_cookies = self.headers.get("Cookie", "")
        assert "__Host-soda-preview" not in upstream_cookies and "soda_rust_session" not in upstream_cookies

    def response(self, data, mime, csp_suffix=""):
        self.send_response(200)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Connection", "close")
        self.send_header("X-Preview-Response", "fixture")
        cookie = "session=fixture; Domain=localhost; Path=/"
        if self.path == "/":
            cookie += "; Secure; SameSite=None"
        self.send_header("Set-Cookie", cookie)
        self.send_header("Set-Cookie", "__Host-soda-preview=forged; Secure; Path=/")
        self.send_header("Content-Security-Policy", "default-src 'self'; connect-src 'self' ws:" + csp_suffix)
        self.end_headers()
        self.wfile.write(data)
        self.close_connection = True

    def do_POST(self):
        self.record()
        assert self.path == "/echo?fixture=1"
        assert self.headers.get("Cookie") == "session=fixture"
        assert self.headers.get("X-Preview-Test") == "fixture"
        size = int(self.headers["Content-Length"])
        assert self.rfile.read(size) == b"native preview"
        self.response(b"native preview", "text/plain")

    def do_GET(self):
        self.record()
        if self.path == "/":
            try:
                mode = self.server.documents.get_nowait()
            except Empty:
                mode = None
            if mode == "hold":
                started, release, abort = self.server.document_started, self.server.document_release, self.server.document_abort
                self.server.document_peers.put(self.connection)
                started.set()
                assert release.wait(10), "the fixture never released the document"
                if abort.is_set():
                    self.close_connection = True
                    return
                self.response(b"<!doctype html><p data-preview-app>fixture app</p>", "text/html",
                              f"; frame-ancestors {self.server.management_origin}")
                return
            elif mode == "fail":
                self.close_connection = True
                return
            elif mode == "policy":
                self.response(b"", "text/html", "; frame-ancestors 'none'")
                return
            elif mode == "incomplete":
                self.send_response(200)
                self.send_header("Content-Type", "text/html")
                self.send_header("Content-Length", "1000")
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(b"<!doctype html><p data-preview-app>incomplete")
                self.wfile.flush()
                self.server.document_started.set()
                assert self.server.document_release.wait(10), "the incomplete document never disconnected"
                self.close_connection = True
                return
            self.response(self.server.document, "text/html")
        elif self.path == "/events":
            self.events()
        elif self.path == "/hmr?fixture=1" or self.path.startswith("/hmr?fixture=1&pressure="):
            self.websocket()
        else:
            self.send_error(404)

    def events(self):
        first, final = b"data: first\n\n", b"data: final\n\n"
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(first) + len(final)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(first)
        self.server.events_opened.put(self.client_address)
        deadline = monotonic() + 15
        while not self.server.send_final.is_set():
            readable, _, _ = select.select([self.connection], [], [], .1)
            if readable:
                try:
                    unseen = self.connection.recv(1, socket.MSG_PEEK)
                except (ConnectionResetError, BrokenPipeError):
                    unseen = b""
                if not unseen:
                    self.server.events_closed.put(self.client_address)
                    self.close_connection = True
                    return
                raise AssertionError("unexpected bytes on the fixture SSE socket")
            assert monotonic() < deadline, "SSE browser neither completed nor closed"
        self.wfile.write(final)
        self.close_connection = True

    def websocket(self):
        assert self.headers.get("sec-websocket-protocol") == "first, selected"
        seen = self.headers["Sec-WebSocket-Key"].encode()
        verified = base64.b64encode(sha1(seen + MAGIC).digest()).decode()
        self.send_response_only(101)
        self.send_header("Connection", "Upgrade")
        self.send_header("Upgrade", "websocket")
        self.send_header("Sec-WebSocket-Accept", verified)
        self.send_header("Sec-WebSocket-Protocol", "selected")
        self.end_headers()
        self.close_connection = True
        primary = self.path == "/hmr?fixture=1"
        opened = self.server.upgrades if primary else self.server.extra_upgrades
        closed = self.server.closed if primary else self.server.extra_closed
        opened.put(self.client_address)
        try:
            while (message := frame(self.rfile)) is not None:
                kind, data = message
                write_frame(self.connection, kind, data)
                if kind == 8:
                    break
        except ConnectionResetError:
            pass
        closed.put(self.client_address)


@contextmanager
def application():
    with ThreadingHTTPServer(("127.0.0.1", 0), App) as server:
        server.requests, server.upgrades, server.closed = Queue(), Queue(), Queue()
        server.extra_upgrades, server.extra_closed = Queue(), Queue()
        server.send_final = Event()
        server.events_opened, server.events_closed = Queue(), Queue()
        server.documents, server.document_started, server.document_release = Queue(), Event(), Event()
        server.document = b"<!doctype html><p data-preview-app>fixture app</p>"
        server.document_peers, server.document_abort = Queue(), Event()
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server
        finally:
            server.send_final.set()
            server.document_release.set()
            server.shutdown()
            thread.join(3)
            assert not thread.is_alive()


def packet(stream, timeout):
    assert select.select([stream], [], [], timeout)[0], "fixture child did not report"
    message = stream.readline()
    assert message, "fixture child ended before its report"
    return json.loads(message)


@contextmanager
def chromium(root, management=None):
    directory = Path(__file__).resolve().parents[1]
    browser_cache = os.environ.get("PLAYWRIGHT_BROWSERS_PATH", str(Path.home() / ".cache/ms-playwright"))
    env = dict(HOME=str(root), PATH="/usr/bin:/bin", LANG="C.UTF-8", TMPDIR=str(root),
               PLAYWRIGHT_BROWSERS_PATH=browser_cache)
    if management:
        env["SODA_PREVIEW_BROWSER_ORIGIN"] = management
    with subprocess.Popen(
        ["/usr/bin/node", str(directory / "web/tests/preview-gateway-browser.mjs")],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env,
    ) as child:
        def send(operation, **args):
            child.stdin.write(json.dumps(dict(args, operation=operation)).encode() + b"\n")
            child.stdin.flush()
            slow = operation in {"vueDenied", "vueDeniedHelperProof", "vuePolicyBlocked", "vueReconnectedProof"}
            observed = packet(child.stdout, 40 if slow else 30 if operation == "pressure" else 15)
            assert observed.pop("ok"), observed
            return observed
        try:
            yield send
        except BaseException:
            if child.poll() is None:
                child.terminate()
            raise
        finally:
            child.stdin.close()
            try:
                child.wait(timeout=10)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait(timeout=5)
        assert child.returncode == 0, "Chromium fixture ended unexpectedly"


@contextmanager
def helper(cli, url, viewer, session, env, machine=None):
    args = [cli, "preview", "helper", "--url", url, "--viewer", viewer]
    if machine is not None:
        args.extend(["--machine", machine])
    child = subprocess.Popen(
        args, env=dict(env, SODA_SESSION=session.split("=", 1)[1]),
        stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    )
    try:
        ready = packet(child.stdout, 12)
        assert set(ready) == {"status", "helper_id", "viewer_id", "target", "origin"}
        assert ready["status"] == "helper_ready" and ready["viewer_id"] == viewer
        yield child
    finally:
        if child.poll() is None:
            child.terminate()
        output, errors = child.communicate(timeout=8)
        assert not output, "helper emitted unexpected diagnostics"
        assert b"localhost" not in errors and b"#" not in errors and b"Set-Cookie" not in errors


def members(stack, url, cookie, instance=None):
    endpoint = "/api/v1/ws"
    internal = None
    if instance is not None:
        requester, internal = open_scope(url, cookie, instance)
        endpoint = f"/api/v1/machine-channels/{internal['scope_id']}/ws/{internal['connection_id']}"
    else:
        requester = WebSocket(url, cookie.split("=", 1)[1], path=endpoint)
    viewer = WebSocket(url, cookie.split("=", 1)[1], path=endpoint)
    for member in (requester, viewer):
        stack.callback(member.socket.close)
    return requester, viewer, internal


def new_offer(requester, viewer, viewer_id, target, app):
    prepared = call(requester, "preview_prepare", dict(selection(target, app), viewer_id=viewer_id))
    expected = prepared["request_id"]
    view = {"request_id": expected, "viewer_id": viewer_id}
    until = monotonic() + 8
    while monotonic() < until:
        offers = call(viewer, "preview_offer_list", {"viewer_id": viewer_id})["offers"]
        if any(offer["request_id"] == expected and offer["status"] == "ready" for offer in offers):
            endpoint = call(viewer, "preview_offer_get", view)
            assert endpoint["request_id"] == expected
            return view, endpoint
        sleep(.05)
    raise AssertionError("helper did not publish its reachable preview endpoint")


def browser_navigation(through, key, management, endpoint, viewer, view, **session):
    navigation = str(uuid4())
    expect = dict(view, navigation_id=navigation)
    assert call(viewer, "preview_view_readiness", expect) == {"read": False}
    call(viewer, "preview_view_accept", view, error="preview_not_found")
    through("open", key=key, management=management, endpoint=endpoint, navigation=navigation, **session)
    return expect


def browser_open(through, key, management, endpoint, viewer, view, **session):
    expect = browser_navigation(through, key, management, endpoint, viewer, view, **session)
    deadline = monotonic() + 7
    while not call(viewer, "preview_view_readiness", expect)["read"]:
        assert monotonic() < deadline, "helper did not report the browser read"
        sleep(.15)
    assert call(viewer, "preview_view_accept", view)["status"] == "view_opened"


def hold_browser_read(root, viewer, expect):
    (root / "arm-readiness").touch()
    ssh.until(lambda: (root / "armed-readiness").exists(), 3)
    ready = root / "ready-readiness-wire"
    deadline = monotonic() + 3
    while monotonic() < deadline:
        request_id = next(call.numbers)
        viewer.send(1, json.dumps({"id": request_id, "method": "preview_view_readiness", "params": expect}).encode())
        while monotonic() < deadline:
            if ready.exists():
                return request_id
            if select.select([viewer.socket], [], [], .02)[0]:
                reply = viewer.event()
                if reply.get("id") == request_id:
                    assert reply.get("result") == {"read": False}, reply
                    sleep(.15)
                    break
    raise AssertionError("B's completed browser read did not reach the physical write gate")


def preflight(endpoint, app):
    local = urlsplit(endpoint["url"])
    for host, request_path, expected in [
        (f"localhost:{local.port}", "/.soda-preview/bootstrap", 403),
        (local.netloc, "/", 403),
        (local.netloc, "/.soda-preview/unexpected", 403),
    ]:
        probe = HTTPConnection("127.0.0.1", local.port, timeout=2)
        try:
            probe.request("GET", request_path, headers={"Host": host})
            response = probe.getresponse()
            assert response.status == expected
            assert response.getheader("Set-Cookie") is None
            response.read()
        finally:
            probe.close()
    assert app.requests.empty(), "unauthorized local probe reached an app"


def check_consumed(endpoint):
    local = urlsplit(endpoint["url"])
    probe = HTTPConnection("127.0.0.1", local.port, timeout=2)
    try:
        probe.request("POST", "/.soda-preview/authorize", body=local.fragment, headers={
            "Host": local.netloc, "Origin": endpoint["origin"], "Content-Type": "text/plain",
        })
        rejected = probe.getresponse()
        assert rejected.status == 403 and rejected.getheader("Set-Cookie") is None
        rejected.read()
    finally:
        probe.close()


def stopped(endpoint):
    try:
        with socket.create_connection(("127.0.0.1", urlsplit(endpoint["url"]).port), timeout=.1):
            return False
    except (ConnectionRefusedError, ConnectionResetError):
        return True
    except TimeoutError:
        return False


def remove(through, key, app, endpoint, address):
    ssh.until(lambda: stopped(endpoint), 11)
    assert app.closed.get(timeout=8) == address
    through("ws", key=key, action="closed")


@contextmanager
def terminal_observer(terminal, target):
    # Keep draining and acknowledging terminal frames while Chromium does work.
    # The same management WebSocket stays subscribed across both B shutdowns.
    markers = Queue()
    stopping = Event()
    failed = Future()
    terminal.subscribe(target["pane_id"], target["run_id"])

    def drain():
        try:
            while not stopping.is_set():
                try:
                    marker, seen = markers.get_nowait()
                except Empty:
                    if select.select([terminal.socket], [], [], .02)[0]:
                        terminal.event()
                    continue
                observe_pty(terminal, target, marker)
                seen.set_result(None)
        except Exception as error:
            failed.set_exception(error)
            if 'seen' in locals() and not seen.done():
                seen.set_exception(error)

    def observe(marker):
        if failed.done():
            failed.result()
        seen = Future()
        markers.put((marker, seen))
        seen.result(timeout=5)

    thread = Thread(target=drain, daemon=True)
    thread.start()
    try:
        yield observe
    finally:
        stopping.set()
        thread.join(5)
        assert not thread.is_alive(), "terminal observer did not stop"
        if failed.done():
            failed.result()


class PreviewReports:
    """Observe the actual helper request and B's response inside the SSH fixture."""

    def __init__(self):
        self.connections = {}
        self.pending = {}
        self.replies = Queue()
        self.readiness_reports = Queue()
        self.pending_active = set()
        self.active = Queue()
        self.pending_reads = {}
        self.reads = Queue()
        self.lock = Lock()

    def observe(self, direction, kind, channel, payload):
        with self.lock:
            if direction == 'a' and kind == 9 and json.loads(payload)['kind'] == 'ws':
                self.connections[channel] = {
                    'a': [False, bytearray()], 'b': [False, bytearray()],
                }
            if channel not in self.connections:
                return
            if kind == 15:
                self.connections.pop(channel)
            if kind != 11:
                return
            state = self.connections[channel][direction]
            buffer = state[1]
            buffer.extend(payload)
            if not state[0]:
                end = buffer.find(b'\r\n\r\n')
                if end == -1:
                    assert len(buffer) <= 16384
                    return
                assert buffer.startswith(b'GET ' if direction == 'a' else b'HTTP/1.1 101 ')
                del buffer[:end + 4]
                state[0] = True
            for row in buffered_text_frames(buffer):
                key = (channel, row.get('id'))
                if direction == 'a' and row.get('method') == 'preview_helper_readiness':
                    self.pending[key] = row['params']
                elif direction == 'a' and row.get('method') == 'preview_helper_active':
                    self.pending_active.add(key)
                elif direction == 'a' and row.get('method') == 'preview_ws_read':
                    self.pending_reads[key] = row['params']['stream_id']
                elif direction == 'b' and key in self.pending:
                    params = self.pending.pop(key)
                    self.replies.put((params['navigation_id'], row.get('error')))
                    if row.get('result') == {"recorded": True}:
                        self.readiness_reports.put(params)
                elif direction == 'b' and key in self.pending_active:
                    self.pending_active.remove(key)
                    self.active.put((channel, row))
                elif direction == 'b' and key in self.pending_reads:
                    stream_id = self.pending_reads.pop(key)
                    if row.get('result') != {"kind": "wait"}:
                        self.reads.put((channel, stream_id, row))


def vue_gateway(root, stack, cli, env, a_url, a_token, a_target, a_cli, a_app,
                b_target, b_app, machine, peer, spare):
    cookie = login(a_url, a_token)
    through = stack.enter_context(chromium(root, a_url))
    viewer = through("vuePermit", key="a", management=a_url, session=cookie, pane=a_target["pane_id"])["viewer"]
    local = stack.enter_context(helper(cli, a_url, viewer, login(a_url, a_token), env))
    through("vueRegister", key="a", name="Vue app A", port=a_app.server_port)

    local.send_signal(SIGSTOP)
    try:
        through("vueClick", key="a", name="Vue app A")
        through("vueClose", key="a", prepared=True)
        assert a_app.requests.qsize() == 0
    finally:
        local.send_signal(SIGCONT)

    a_app.documents.put("policy")
    through("vueClick", key="a", name="Vue app A")
    through("vuePolicyBlocked", key="a")

    a_app.management_origin = a_url
    a_app.documents.put("hold")
    through("vueClick", key="a", name="Vue app A")
    assert a_app.document_started.wait(8), "the actual browser did not open the real App"
    through("vueHeld", key="a")
    a_app.document_release.set()
    through("vueReady", key="a")
    a_args = dict(key="a", action="echo", binary=False)
    through("ws", key="a", action="start")
    addr_a = a_app.upgrades.get(timeout=3)
    through("vueHide", key="a", visible=False, pane=spare["pane_id"])
    through("ws", **a_args, message="same A socket while hidden")
    through("vueHide", key="a", visible=True, pane=a_target["pane_id"])
    through("ws", **a_args, message="same A socket after restoring")
    assert a_app.upgrades.empty() and a_app.closed.empty()

    reports = PreviewReports()
    peer.frame_hook = reports.observe
    remote = through("vuePermit", key="b", management=a_url, session=cookie, pane=b_target["pane_id"],
                     machine=machine, workspace=b_target["workspace_id"])["viewer"]
    stack.enter_context(helper(cli, a_url, remote, login(a_url, a_token), env, machine))
    through("vueRegister", key="b", name="Vue app B", port=b_app.server_port)
    b_app.documents.put("fail")
    through("vueTrapBootstrap", key="b")
    through("vueClick", key="b", name="Vue app B")
    through("vueForeignSignals", key="b")
    sibling = through("vueBroken", key="b")["navigation"]
    assert reports.replies.get(timeout=5) == (sibling, {"code": "preview_not_found"})
    through("vueStillWaiting", key="b")
    through("vueClose", key="b")
    peer.frame_hook = None
    through("vueOpen", key="b", name="Vue app B")
    through("ws", key="b", action="start")
    addr_b = b_app.upgrades.get(timeout=3)
    through("vuePty", key="a", marker="A_VUE_BEFORE_CUT", target=a_target)
    peer.transports[-1].close()
    assert b_app.closed.get(timeout=8) == addr_b
    through("vueRemoved", key="b")
    through("ws", **a_args, message="A after physical cut")
    through("vuePty", key="a", marker="A_VUE_AFTER_CUT", target=a_target)
    assert a_app.upgrades.empty() and a_app.closed.empty()

    through("vueClose", key="a", ready=True)
    assert a_app.closed.get(timeout=8) == addr_a
    through("vueOpen", key="a", name="Vue app A")
    through("ws", key="a", action="start")
    addr = a_app.upgrades.get(timeout=3)
    through("vueHide", key="a", visible=False, pane=spare["pane_id"])
    selected = next(app for app in a_cli("list")["apps"] if app["name"] == "Vue app A")
    a_cli("stop", selected["id"])
    through("vueRevokeWhileSwitching", key="a", originalPane=a_target["pane_id"], otherPane=spare["pane_id"])
    assert a_app.closed.get(timeout=8) == addr

    denied = through("vuePermit", key="denied", management=a_url, session=cookie,
                     pane=a_target["pane_id"], permission="denied")["viewer"]
    stack.enter_context(helper(cli, a_url, denied, login(a_url, a_token), env))
    through("vueRegister", key="denied", name="Denied preview", port=a_app.server_port)
    before = a_app.requests.qsize()
    through("vueClick", key="denied", name="Denied preview")
    through("vueDenied", key="denied")
    assert a_app.requests.qsize() == before, "permission denial reached the upstream app"
    assert not peer.errors, peer.errors
    print("preview Vue smoke: bound DOM and WS, denied loopback, abort, hidden view keeps its socket until revoked, real B SSH cut leaves browser A and its PTY live")


def automatic_vue_gateway(root, stack, cli, env, management, token, a_target, b_target, a_app, b_app,
                          machine, b_cli, a_registered, b_registered, peer, spare):
    a_app.document = b"<!doctype html><p data-preview-app>current app at A</p>"
    b_app.document = b"<!doctype html><p data-preview-app>current app at B</p>"
    b_second = stack.enter_context(application())
    b_second.document = b"<!doctype html><p data-preview-app>second app at B</p>"
    alternate = b_cli("register", "--name", "Second gateway", "--port", str(b_second.server_port))["app"]
    reports = PreviewReports()
    peer.frame_hook = reports.observe
    cookie = login(management, token)
    through = stack.enter_context(chromium(root, management))
    common = dict(management=management, session=cookie, automatic=True)
    remote = dict(common, machine=machine, pane=b_target["pane_id"], workspace=b_target["workspace_id"])

    through("vuePermit", key="denied-b", helperMode="deny", **remote)
    through("vueDeniedHelperProof", key="denied-b", pending=True)
    denied = through("vueDeniedHelperProof", key="denied-b")
    ssh.until(lambda: stopped({"url": denied["origin"]}), 5)
    through("vueRetryProof", key="denied-b", machine=machine, keyboard=True)
    through("vuePanelClose", key="denied-b")

    through("vuePermit", key="auto-a", pane=a_target["pane_id"], keyboard=True, **common)
    through("vueHelperConnected", key="auto-a")
    through("vueOpen", key="auto-a", name=a_registered["name"], keyboard=True)
    through("vueAppText", key="auto-a", text="current app at A")
    through("ws", key="auto-a", action="start")
    a_address = a_app.upgrades.get(timeout=3)
    through("vuePreviewInput", key="auto-a")
    through("vueHide", key="auto-a", pane=spare["pane_id"], visible=False, text="current app at A")
    through("vuePty", key="auto-a", marker="A_SPARE_INPUT_AFTER_PREVIEW", target=spare)
    through("ws", key="auto-a", action="echo", message="A survives selecting another pane", binary=False)
    through("vueHide", key="auto-a", pane=a_target["pane_id"], visible=True, text="current app at A")

    b_viewer = through("vuePermit", key="proof-b", helperMode="foreign", holdDisplayClose=True, **remote)["viewer"]
    through("vueForeignHelperProof", key="proof-b")
    through("vueHelperConnected", key="proof-b", proof=True, machine=machine)
    first_addr = helper_id = None
    for index, (registration, service, text) in enumerate((
        (b_registered, b_app, "current app at B"), (alternate, b_second, "second app at B"),
    )):
        through("vueTrack", key="proof-b")
        finish, _, _ = b_cli("open", registration["id"], "--viewer", b_viewer, defer=True)
        accepted = through("vueReady", key="proof-b")
        assert finish() == accepted
        reported = reports.readiness_reports.get(timeout=3)
        assert reported["viewer_id"] == b_viewer and reported["request_id"] == accepted["request_id"]
        through("vueAppText", key="proof-b", text=text)
        through("ws", key="proof-b", action="start")
        address = service.upgrades.get(timeout=3)
        through("vueKeepFrame", key="proof-b", saved=f"proof-b-{index}")
        if index == 0:
            first_addr, helper_id = address, reported["helper_id"]
        else:
            assert reported["helper_id"] == helper_id
            through("vueClose", key="proof-b", ready=True, remaining=1, request=accepted["request_id"], keyboard=True, holdReply=True)
            assert service.closed.get(timeout=8) == address
    through("vueChooseDisplay", key="proof-b", saved="proof-b-0", text="current app at B")
    through("ws", key="proof-b-0", action="echo", message="B after closing the second app", binary=False)
    through("vueHelperConnected", key="proof-b", proof=True, machine=machine)
    through("vuePanelClose", key="proof-b")
    assert b_app.closed.get(timeout=8) == first_addr

    through("vuePermit", key="keep-b", helperMode="observe", **remote)
    through("vueHelperConnected", key="keep-b", machine=machine)
    through("vueOperatorDrop", key="keep-b")
    through("vueOpen", key="keep-b", name=b_registered["name"])
    through("vueAppText", key="keep-b", text="current app at B")
    through("vuePanelClose", key="keep-b")

    through("vuePermit", key="timeout-b", helperMode="hold", **remote)
    ended_probe = through("vueTimeoutProof", key="timeout-b")
    ssh.until(lambda: stopped({"url": ended_probe["origin"]}), 5)
    through("vueRetryProof", key="timeout-b", machine=machine)
    through("vuePanelClose", key="timeout-b")

    through("ws", key="auto-a", action="echo", message="A after B confirmation retries", binary=False)
    through("vuePermit", key="old-proof-b", helperMode="reconnect", **remote)
    old_proof = through("vueForeignHelperProof", key="old-proof-b", keepPaused=True)
    previous_transport = peer.transports[-1]
    previous_transport.close()
    through("vueReconnectedProof", key="old-proof-b", pane=b_target["pane_id"], oldOrigin=old_proof["origin"])
    assert peer.transports[-1] is not previous_transport
    through("vuePanelClose", key="old-proof-b")

    retired = through("vuePermit", key="manual-b", helperMode="capacity", **remote)["viewer"]
    fresh = through("vueSwitchHelper", key="manual-b", management=management, machine=machine, keyboard=True)["viewer"]
    session = login(management, token)
    old = subprocess.run(
        [cli, "preview", "helper", "--url", management, "--viewer", retired, "--machine", machine],
        env=dict(env, SODA_SESSION=session.split("=", 1)[1]), capture_output=True, timeout=6,
    )
    assert old.returncode == 1 and b"preview_not_found" in old.stderr and not old.stdout
    with helper(cli, management, fresh, session, env, machine):
        through("vueOpen", key="manual-b", name=b_registered["name"])
        through("vueAppText", key="manual-b", text="current app at B")
        through("vuePanelClose", key="manual-b")

    through("ws", key="auto-a", action="echo", message="A stays connected throughout B operation", binary=False)
    through("vuePanelClose", key="auto-a", keyboard=True)
    assert a_app.closed.get(timeout=8) == a_address

    through("vuePermit", key="lost-b", helperMode="observe", clock=True, **remote)
    through("vueHelperConnected", key="lost-b", machine=machine)
    through("vueLostHelper", key="lost-b")
    through("vuePanelClose", key="lost-b")
    assert not peer.errors, peer.errors
    print("preview auto Vue smoke: Chromium Tab and PTY input, two B apps on one helper, denied and stale proofs, A-only replacement, retry and manual fallback")


def pane_open_gateway(root, stack, cli, env, a_url, a_token, a_target, a_cli, a_app,
                      b_url, b_token, b_target, b_cli, b_app, b_reg, machine, peer, backend, spare):
    outside = subprocess.run([cli, "preview", "open"], env=env, capture_output=True, timeout=5)
    assert outside.returncode == 1 and not outside.stdout and b"pane environment" in outside.stderr
    malformed = subprocess.run([cli, "preview", "open", "!", "--viewer"], env=env, capture_output=True, timeout=5)
    assert malformed.returncode == 2 and not malformed.stdout

    registered = a_cli("list")["apps"][0]
    assert "preview_not_found" in a_cli("open", status=1)
    a_cli("remove", registered["id"])
    assert "preview_not_found" in a_cli("open", status=1)
    registered = a_cli("register", "--name", "Gateway A", "--port", str(a_app.server_port))["app"]
    cookie = login(a_url, a_token)
    through = stack.enter_context(chromium(root, a_url))
    local = through("vuePermit", key="a", management=a_url, session=cookie, pane=a_target["pane_id"])["viewer"]
    assert "preview_gateway_unavailable" in a_cli("open", status=1)
    stack.enter_context(helper(cli, a_url, local, login(a_url, a_token), env))
    a_cli("stop", registered["id"])
    assert a_cli("list")["apps"][0]["state"] == "stopped"
    assert "preview_not_found" in a_cli("open", status=1)
    a_cli("register", "--name", "Gateway A", "--port", str(a_app.server_port), "--replace")
    reports = PreviewReports()
    peer.frame_hook = reports.observe
    remote = through("vuePermit", key="b", management=a_url, session=cookie, pane=b_target["pane_id"],
                     machine=machine, workspace=b_target["workspace_id"])["viewer"]
    stack.enter_context(helper(cli, a_url, remote, login(a_url, a_token), env, machine))
    b_owner, _, _ = members(stack, b_url, login(b_url, b_token))
    assert "preview_not_found" in a_cli("open", "--viewer", remote, status=1)
    assert "preview_not_found" in b_cli("open", str(uuid4()), status=1)

    alternate = a_cli("register", "--name", "Stopped alternative", "--port", str(a_app.server_port))["app"]
    a_cli("stop", alternate["id"])
    assert "preview_app_required" in a_cli("open", status=1)
    a_cli("remove", alternate["id"])
    through("vuePermit", key="alternate", management=a_url, session=cookie, pane=a_target["pane_id"])
    assert "preview_viewer_required" in a_cli("open", status=1)
    through("vueRevoke", key="alternate")
    ssh.until(lambda: a_cli("viewers") == {"viewers": [{"id": local}]}, 5)
    through("vueNoOffer", key="a")
    assert a_app.requests.empty() and b_app.requests.empty()

    def start(key, command, *args):
        through("vueTrack", key=key)
        return command("open", *args, defer=True)

    def accepted(key, command, *args):
        finish, _, _ = start(key, command, *args)
        read = through("vueReady", key=key)
        assert finish() == read
        through("ws", key=key, action="start")
        return read["request_id"]

    @contextmanager
    def held_b(*args):
        b_app.document_started, b_app.document_release, b_app.document_abort = Event(), Event(), Event()
        b_app.management_origin = a_url
        b_app.documents.put("hold")
        before = b_app.requests.qsize()
        try:
            pending = start("b", b_cli, *args)
            assert b_app.document_started.wait(8)
            upstream = b_app.document_peers.get(timeout=3)
            through("vueHeld", key="b")
            assert not pending[2]()
            yield pending, upstream
            assert b_app.requests.qsize() == before + 1, "revoked navigation opened another upstream"
        finally:
            b_app.document_abort.set()
            b_app.document_release.set()

    def upstream_closed(upstream):
        assert select.select([upstream], [], [], 5)[0], "the held B upstream stayed attached"
        try:
            assert upstream.recv(1, socket.MSG_PEEK) == b""
        except ConnectionResetError:
            pass

    a_app.management_origin = a_url
    a_app.documents.put("hold")
    finish, _, exited = start("a", a_cli)
    assert a_app.document_started.wait(8)
    through("vueHeld", key="a")
    through("vueSelect", key="a", pane=spare["pane_id"], visible=False)
    a_app.document_release.set()
    through("vueHiddenRead", key="a")
    assert not exited(), "the hidden pane accepted the open"
    through("vueSelect", key="a", pane=a_target["pane_id"], visible=True)
    receipt = finish()
    assert receipt == through("vueReady", key="a")
    through("ws", key="a", action="start")
    addr_a = a_app.upgrades.get(timeout=3)
    through("vueKeepFrame", key="a", saved="a-first")
    second = accepted("a", a_cli, registered["id"])
    addr_second = a_app.upgrades.get(timeout=3)
    assert receipt["request_id"] != second and addr_a != addr_second
    through("vueKeepFrame", key="a", saved="a-second")
    through("vueChooseDisplay", key="a", saved="a-first", request=receipt["request_id"])
    through("ws", key="a-first", action="echo", message="first after selecting it", binary=False)
    through("ws", key="a-second", action="echo", message="second while hidden", binary=False)

    before = a_app.requests.qsize()
    through("vueTrapBootstrap", key="a")
    finish, cancel, exited = start("a", a_cli)
    through("vueBootstrapPaused", key="a", frames=3)
    assert not exited()
    cancel()
    finish(143)
    through("vueAbortBootstrap", key="a")
    through("vuePendingRemoved", key="a", remaining=2)
    assert a_app.requests.qsize() == before
    through("ws", key="a-first", action="echo", message="first after third CLI cancellation", binary=False)
    through("ws", key="a-second", action="echo", message="second after third CLI cancellation", binary=False)
    assert a_app.upgrades.empty() and a_app.closed.empty()
    through("vueChooseDisplay", key="a", saved="a-second", request=second)
    through("vueClose", key="a", ready=True, remaining=1, request=second)
    assert a_app.closed.get(timeout=8) == addr_second
    through("vueChooseDisplay", key="a", saved="a-first")
    through("ws", key="a-first", action="echo", message="first after closing only the second", binary=False)
    assert a_app.upgrades.empty() and a_app.closed.empty()

    accepted("b", b_cli, b_reg["id"][:8], "--viewer", remote[:8])
    addr_b = b_app.upgrades.get(timeout=3)
    through("vueClose", key="b", ready=True)
    assert b_app.closed.get(timeout=8) == addr_b
    accepted("b", b_cli, b_reg["id"], "--viewer", remote)
    addr_b = b_app.upgrades.get(timeout=3)
    through("vueClose", key="b", ready=True)
    assert b_app.closed.get(timeout=8) == addr_b

    if backend:
        (root / "arm-pane-open").touch()
        ssh.until(lambda: (root / "armed-pane-open").exists(), 3)
        finish, cancel, exited = start("b", b_cli)
        through("vueReady", key="b")
        ssh.until(lambda: (root / "ready-pane-open").exists(), 3)
        assert not exited()
        through("ws", key="b", action="start")
        addr_b = b_app.upgrades.get(timeout=3)
        cancel()
        finish(143)
        ssh.until(lambda: (root / "ended-pane-open").exists(), 3)
        through("ws", key="b", action="echo", message="same accepted B after losing the CLI receipt", binary=False)
        assert b_app.closed.empty() and b_app.upgrades.empty()
        through("vueClose", key="b", ready=True)
        assert b_app.closed.get(timeout=8) == addr_b

        survivor_b = accepted("b", b_cli)
        surviving_upstream = b_app.upgrades.get(timeout=3)
        through("vueKeepFrame", key="b", saved="b-survivor")
        closing_b = accepted("b", b_cli)
        closing_upstream = b_app.upgrades.get(timeout=3)
        assert survivor_b != closing_b and surviving_upstream != closing_upstream
        (root / "arm-active-close").touch()
        active_ready = root / "ready-active-close"
        ssh.until(active_ready.exists, 3)
        held = json.loads(active_ready.read_text())
        assert set(held["active"]) == {survivor_b, closing_b}
        through("vueClose", key="b", ready=True, remaining=1, request=closing_b)
        (root / "release-active-close").touch()
        assert b_app.closed.get(timeout=8) == closing_upstream
        deadline = monotonic() + 5
        while True:
            channel, row = reports.active.get(timeout=max(0, deadline - monotonic()))
            if row["id"] == held["id"]:
                assert row == {"id": held["id"], "error": {"code": "preview_changed"}}
                break
        while True:
            next_channel, row = reports.active.get(timeout=max(0, deadline - monotonic()))
            if row.get("result") == {"active": [survivor_b]}:
                assert next_channel == channel
                break
        through("vueChooseDisplay", key="b", saved="b-survivor")
        through("ws", key="b", action="echo", message="same B app after the held reply is refused", binary=False)
        assert b_app.closed.empty() and b_app.upgrades.empty()
        app_closing = accepted("b", b_cli)
        app_closing_upstream = b_app.upgrades.get(timeout=3)
        (root / "arm-app-close").touch()
        ssh.until((root / "armed-app-close").exists, 3)
        through("ws", key="b", action="send", message="data for the closing B view", binary=False)
        app_ready = root / "ready-app-close"
        ssh.until(app_ready.exists, 3)
        held_app = json.loads(app_ready.read_text())
        through("vueClose", key="b", ready=True, remaining=1, request=app_closing)
        (root / "release-app-close").touch()
        assert b_app.closed.get(timeout=8) == app_closing_upstream
        deadline = monotonic() + 5
        while True:
            read_channel, stream_id, row = reports.reads.get(timeout=max(0, deadline - monotonic()))
            if row['id'] == held_app['id']:
                assert read_channel == channel and stream_id == held_app['stream_id']
                assert row == {"id": held_app["id"], "error": {"code": "preview_changed"}}
                break
        through("vueChooseDisplay", key="b", saved="b-survivor")
        through("ws", key="b", action="echo", message="same B after stale app data was withheld", binary=False)
        assert b_app.closed.empty() and b_app.upgrades.empty()
        through("vueClose", key="b", ready=True, request=survivor_b)
        assert b_app.closed.get(timeout=8) == surviving_upstream

    pending_requests = b_app.requests.qsize()
    through("vueTrapBootstrap", key="b")
    finish, cancel, exited = start("b", b_cli, b_reg["id"])
    through("vueBootstrapPaused", key="b")
    assert not exited()
    cancel()
    finish(143)
    through("vueAbortBootstrap", key="b")
    through("vuePendingRemoved", key="b")
    assert b_app.requests.qsize() == pending_requests

    b_app.documents.put("fail")
    finish, cancel, exited = start("b", b_cli, b_reg["id"], "--viewer", remote)
    sibling = through("vueBroken", key="b")["navigation"]
    deadline = monotonic() + 5
    while True:
        navigation, error = reports.replies.get(timeout=max(0, deadline - monotonic()))
        if navigation == sibling:
            assert error == {"code": "preview_not_found"}
            break
    through("vueStillWaiting", key="b")
    assert not exited(), "a sibling iframe settled the original CLI"
    cancel()
    finish(143)
    through("vuePendingRemoved", key="b")
    peer.frame_hook = None

    with held_b(b_reg["id"]) as ((finish, cancel, _), upstream):
        cancel()
        finish(143)
        upstream_closed(upstream)
        through("vuePendingRemoved", key="b")

    b_app.document_started, b_app.document_release = Event(), Event()
    b_app.documents.put("incomplete")
    finish, _, exited = start("b", b_cli)
    assert b_app.document_started.wait(8)
    through("vueHeld", key="b")
    through("vueIncomplete", key="b", headOnly=True)
    b_app.document_release.set()
    through("vueIncomplete", key="b")
    assert not exited(), "an interrupted body settled the original CLI"
    through("vueClose", key="b")
    assert "preview_" in finish(1, 10)
    through("vuePendingRemoved", key="b")

    with held_b(b_reg["id"]) as ((finish, _, _), upstream):
        changed = call(b_owner, "preview_register", dict(b_target, name=b_reg["name"], port=b_app.server_port, replace=True))["app"]
        assert changed["id"] == b_reg["id"] and changed["generation"] != b_reg["generation"]
        assert "preview_changed" in finish(1, 10)
        upstream_closed(upstream)
        through("vuePendingRemoved", key="b")

    with held_b(changed["id"]) as ((finish, _, _), upstream):
        through("vuePty", key="a", marker="A_PANE_OPEN_BEFORE_CUT", target=a_target)
        peer.transports[-1].close()
        upstream_closed(upstream)
        assert "preview_" in finish(1, 10)
        through("vuePendingRemoved", key="b")
    through("ws", key="a", action="echo", message="same accepted A after CLI exit and B link loss", binary=False)
    through("vuePty", key="a", marker="A_PANE_OPEN_AFTER_CUT", target=a_target)
    assert a_app.closed.empty() and a_app.upgrades.empty()
    through("vueClose", key="a", ready=True)
    assert a_app.closed.get(timeout=8) == addr_a
    assert not peer.errors, peer.errors
    print("preview pane smoke: actual PTYs, exact Chromium receipts, retained displays, sibling and interrupted document, cancellation, generation change, physical B cut with A live")
    if backend:
        print("preview pane smoke: accepted B survives lost CLI receipt and separate B views close during held Active and app-data replies")


def simultaneous_starts(controller, params):
    pending = {next(call.numbers), next(call.numbers)}
    for request_id in pending:
        controller.send(1, json.dumps({
            "id": request_id, "method": "preview_helper_start", "params": params,
        }).encode())
    replies = []
    while pending:
        opcode, raw = controller.frame()
        assert opcode == 1, opcode
        value = json.loads(raw)
        if value.get("id") in pending:
            pending.remove(value["id"])
            replies.append(value)
    return replies


def loopback_proof(locator):
    origin = urlsplit(locator["origin"])
    assert origin.scheme == "http" and origin.hostname.endswith(".localhost"), locator
    client = HTTPConnection("127.0.0.1", origin.port, timeout=4)
    try:
        client.request("GET", "/probe", headers={"Host": origin.netloc})
        response = client.getresponse()
        assert response.status == 200
        raw = response.read().decode().split("parent.postMessage(", 1)[1].split("},", 1)[0] + "}"
        message = json.loads(raw)
        assert message["id"] == locator["id"]
        return {"id": message["id"], "secret": message["secret"]}
    finally:
        client.close()


def verify_retired_preview_binding(owner, display, target, remote):
    retired = dict(remote, view_id=str(uuid4()))
    request = {"remote": retired}
    binding = call(owner, "preview_helper_bind", request)["binding"]
    watching = dict(target, view_id=retired["view_id"])
    former = call(display, "preview_watch", dict(watching, binding=binding))["viewer_id"]
    assert call(display, "preview_unwatch", dict(watching, expected_viewer=former))["removed"]
    call(owner, "preview_helper_start", dict(request, viewer_id=str(uuid4())), error="preview_not_found")
    assert call(owner, "preview_helper_bind", request)["binding"] == binding
    call(owner, "preview_helper_start", dict(request, viewer_id=former), error="preview_changed")
    replacement = call(owner, "preview_helper_bind", request)["binding"]
    assert replacement != binding
    renewed = call(display, "preview_watch", dict(watching, binding=replacement))["viewer_id"]
    assert renewed != former
    assert call(display, "preview_unwatch", dict(watching, expected_viewer=renewed))["removed"]


def children_of(pid):
    tasks = Path(f"/proc/{pid}/task")
    return {
        int(child)
        for task in tasks.iterdir()
        if (children := task / "children").is_file()
        for child in children.read_text().split()
    }


def management_post(url, path, cookie, headers=None):
    parsed = urlsplit(url)
    connection = HTTPConnection(parsed.hostname, parsed.port, timeout=4)
    try:
        connection.request("POST", path, headers={"Cookie": cookie, **(headers or {})})
        reply = connection.getresponse()
        reply.read()
        assert 200 <= reply.status < 300, (path, reply.status)
    finally:
        connection.close()


def managed_live_revocations(through, a_url, a_token, b_url, b_token, instance, machine, target, app, registration):
    for cause in ("owner", "logout", "run"):
        with ExitStack() as stack:
            cookie = login(a_url, a_token)
            owner = WebSocket(a_url, cookie.split("=", 1)[1])
            stack.callback(owner.socket.close)
            requester, viewer, scope = members(stack, a_url, cookie, instance)
            view = str(uuid4())
            remote = {
                "machine_id": machine, "scope_id": scope["scope_id"],
                "connection_id": scope["connection_id"], "view_id": view,
            }
            binding = call(owner, "preview_helper_bind", {"remote": remote})["binding"]
            watched = call(viewer, "preview_watch", dict(target, view_id=view, binding=binding))
            viewer_id = watched["viewer_id"]
            assert call(owner, "preview_helper_start", {"remote": remote, "viewer_id": viewer_id}) == {}
            active, endpoint = new_offer(requester, viewer, viewer_id, target, registration)
            name = f"managed-close-{cause}"
            browser_open(through, name, a_url, endpoint, viewer, active)
            through("ws", key=name, action="start")
            ws_address = app.upgrades.get(timeout=3)
            through("sse", key=name, action="start", expected="data: first\n\n")
            sse_address = app.events_opened.get(timeout=4)
            if cause == "owner":
                owner.socket.close()
            elif cause == "logout":
                management_post(a_url, "/api/v1/logout", cookie)
            else:
                b_cookie = login(b_url, b_token)
                b_controller = WebSocket(b_url, b_cookie.split("=", 1)[1])
                stack.callback(b_controller.socket.close)
                management_post(b_url, f"/api/v1/panes/{target['pane_id']}/stop", b_cookie, {
                    "soda-connection-id": b_controller.connection, "soda-run-id": target["run_id"],
                })
            remove(through, name, app, endpoint, ws_address)
            assert app.events_closed.get(timeout=8) == sse_address, cause
            through("sse", key=name, action="closed")
            assert not app.send_final.is_set()
            through("ws", key="a", action="echo", message=f"A preserved after {cause}", binary=False)
            print(f"managed remote preview smoke: {cause} revokes live B SSE and WebSocket")


def controller_binding(stack, url, initial_token, cookie, machine, instance, peer, b_target):
    def operator(session):
        ws = WebSocket(url, session.split("=", 1)[1])
        stack.callback(ws.socket.close)
        return ws

    owner, same_login = operator(cookie), operator(cookie)
    independent_cookie = login(url, initial_token)
    other_login = operator(independent_cookie)
    remote_actor, scope = open_scope(url, cookie, instance)
    stack.callback(remote_actor.socket.close)
    remote = {
        "machine_id": machine, "scope_id": scope["scope_id"],
        "connection_id": scope["connection_id"], "view_id": str(uuid4()),
    }

    def issued(ws, view):
        result = call(ws, "preview_helper_bind", {"remote": view})
        assert set(result) == {"binding"} and len(result["binding"]) == 43
        return result["binding"]

    first = issued(owner, remote)
    assert issued(owner, remote) == first
    assert issued(same_login, remote) != first
    call(other_login, "preview_helper_bind", {"remote": remote}, error="authentication_required")
    call(remote_actor, "preview_helper_bind", {"remote": remote}, error="authentication_required")
    call(owner, "preview_helper_bind", {"remote": dict(remote, machine_id=str(uuid4()))},
         error="preview_not_found")
    call(owner, "preview_helper_bind", {"remote": dict(remote, connection_id=str(uuid4()))},
         error="preview_changed")
    assert call(remote_actor, "ping") == {"pong": True}
    # A remote request must not fall back to selecting a viewer on A.
    call(owner, "preview_helper_start", {
        "remote": remote, "viewer_id": str(uuid4()),
    }, error="preview_not_found")

    values = {first}
    for index in range(30):
        if index % 8 == 0:
            sleep(.55)
        values.add(issued(owner, dict(remote, view_id=str(uuid4()))))
    assert len(values) == 31
    extra = dict(remote, view_id=str(uuid4()))
    call(other_login, "ping")
    call(owner, "preview_helper_bind", {"remote": extra}, error="capacity")
    assert issued(owner, remote) == first
    same_login.socket.close()
    until = monotonic() + 5
    while monotonic() < until:
        reply = owner.request(next(call.numbers), "preview_helper_bind", {"remote": extra})
        if "result" in reply:
            assert len(reply["result"]["binding"]) == 43
            break
        assert reply.get("error") == {"code": "capacity"}, reply
        sleep(.1)
    else:
        raise AssertionError("closing one controller did not return its binding slot")

    view = call(remote_actor, "preview_watch", dict(b_target, view_id=remote["view_id"]))
    assert not view["helper_connected"]
    peer.transports[-1].close()
    closed_without_reply(remote_actor, -1)
    next_actor, next_scope = open_scope(url, cookie, instance, previous=remote["connection_id"])
    stack.callback(next_actor.socket.close)
    observe_retired_scope(url, cookie, scope)
    old = owner.request(next(call.numbers), "preview_helper_bind", {"remote": remote})
    assert old.get("error", {}).get("code") in ("preview_changed", "preview_not_found"), old
    assert "result" not in old
    current = dict(remote, scope_id=next_scope["scope_id"], connection_id=next_scope["connection_id"])
    assert issued(owner, current) != first
    assert call(owner, "ping") == {"pong": True}
    assert call(next_actor, "ping") == {"pong": True}
    assert not peer.errors, peer.errors
    print("preview binding smoke: exact controller and SSH generation, 32 slots, owner closure, fresh B")


def main(soda, cli, backend=None, *, vue=False, pane_open=False, bind_only=False, managed_remote=False, auto_vue=False):
    ssh.binary = str(soda)
    with TemporaryDirectory(prefix="soda-native-preview-gateway-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        a_state, b_state, work_a, work_b = (root / name for name in ("A", "B", "work-A", "work-B"))
        for working in (work_a, work_b):
            working.mkdir(mode=0o700)
        env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}

        a_app, b_app = (stack.enter_context(application()) for _ in range(2))
        b_state.mkdir(mode=0o700)
        if backend:
            (root / ("pane-open-fixture" if pane_open else "readiness-fixture")).touch()
            b_server = instrumented_backend(backend, root, env, work_b, "preview")
        else:
            b_server = ssh.server(b_state, env, work_b)
        b_process, b_url, b_token = stack.enter_context(b_server)
        b_term, b_target = pane(stack, b_url, b_token, work_b)
        b_cli = cli_in_pane(cli, b_term, b_target, work_b)
        b_reg = b_cli(
            "register", "--name", "Gateway B", "--port", str(b_app.server_port),
        )["app"]
        instance = json.loads((b_state / "bridge.json").read_text())["server_instance_id"]
        peer = ssh.Peer(root, b_state, instance)
        stack.callback(peer.close)
        machine_catalog = json.loads(ssh.catalog(a_state, b_state))
        machine = machine_catalog["machines"][0]["id"]
        _, a_url, a_token = stack.enter_context(ssh.server(
            a_state, ssh.ssh_environment(root, env, peer), work_a,
        ))
        a_term, a_target = pane(stack, a_url, a_token, work_a)
        a_cli = cli_in_pane(cli, a_term, a_target, work_a)
        a_reg = a_cli(
            "register", "--name", "Gateway A", "--port", str(a_app.server_port),
        )["app"]
        a_cookie = login(a_url, a_token)
        if bind_only:
            controller_binding(stack, a_url, a_token, a_cookie, machine, instance, peer, b_target)
            return
        if auto_vue or vue or pane_open:
            spare_work = root / "spare"
            spare_work.mkdir(mode=0o700)
            _, spare = pane(stack, a_url, a_token, spare_work)
        if auto_vue:
            automatic_vue_gateway(root, stack, cli, env, a_url, a_token, a_target, b_target, a_app, b_app,
                                  machine, b_cli, a_reg, b_reg, peer, spare)
            return
        if pane_open:
            pane_open_gateway(root, stack, cli, env, a_url, a_token, a_target, a_cli, a_app,
                              b_url, b_token, b_target, b_cli, b_app, b_reg, machine, peer, backend, spare)
            return
        if vue:
            vue_gateway(root, stack, cli, env, a_url, a_token, a_target, a_cli, a_app,
                        b_target, b_app, machine, peer, spare)
            return
        request_a, viewer_a, _ = members(stack, a_url, a_cookie)
        view_a = call(viewer_a, "preview_watch", dict(a_target, view_id=str(uuid4())))["viewer_id"]
        stack.enter_context(helper(cli, a_url, view_a, login(a_url, a_token), env))
        through = stack.enter_context(chromium(root))
        selection_a, endpoint_a = new_offer(request_a, viewer_a, view_a, a_target, a_reg)
        preflight(endpoint_a, a_app)
        browser_open(through, "a", a_url, endpoint_a, viewer_a, selection_a, session=a_cookie)
        check_consumed(endpoint_a)
        request_a.close()
        through("post", key="a")
        through("sse", key="a", action="start", expected="data: first\n\n")
        assert not a_app.send_final.is_set()
        a_app.send_final.set()
        through("sse", key="a", action="next", expected="data: final\n\n")
        through("sse", key="a", action="next", expected=None)
        through("ws", key="a", action="start")
        addr_a = a_app.upgrades.get(timeout=3)
        through("ws", key="a", action="echo", message="preview 日本語", binary=False)
        through("ws", key="a", action="echo", message=[0, 255, 1], binary=True)

        request_b, viewer_b, scope_b = members(stack, a_url, a_cookie, instance)
        browser_view = str(uuid4())
        watch_b = dict(b_target, view_id=browser_view)
        if managed_remote:
            b_term.subscribe(b_target["pane_id"], b_target["run_id"])
            observe_pty(b_term, b_target, "B_PTY_BEFORE_MANAGED_HELPER")
            b_cookie = login(b_url, b_token)
            b_status = f"/api/v1/panes/{b_target['pane_id']}/status"
            status, _, original_b = ssh.http(b_url, "GET", b_status, cookie=b_cookie)
            assert status == 200 and original_b["run_id"] == b_target["run_id"]
            b_children = children_of(b_process.pid)
            assert original_b["pid"] in b_children, original_b
            owner_b = WebSocket(a_url, a_cookie.split("=", 1)[1])
            stack.callback(owner_b.socket.close)
            remote = {
                "machine_id": machine, "scope_id": scope_b["scope_id"],
                "connection_id": scope_b["connection_id"], "view_id": browser_view,
            }
            verify_retired_preview_binding(owner_b, viewer_b, b_target, remote)
            watch_b["binding"] = call(owner_b, "preview_helper_bind", {"remote": remote})["binding"]
        view_b = call(viewer_b, "preview_watch", watch_b)["viewer_id"]
        if managed_remote:
            operation_b = {"remote": remote, "viewer_id": view_b}
            assert all(reply.get("result") == {} for reply in simultaneous_starts(owner_b, operation_b))
            b_helper = None
        else:
            b_helper = stack.enter_context(helper(cli, a_url, view_b, login(a_url, a_token), env, machine))
        selection_b, endpoint_b = new_offer(request_b, viewer_b, view_b, b_target, b_reg)
        preflight(endpoint_b, b_app)
        browser_open(through, "b", a_url, endpoint_b, viewer_b, selection_b)
        already_received = b_app.requests.qsize()
        through("denyOtherOrigin", key="b", management=a_url)
        assert b_app.requests.qsize() == already_received, "refused origin reached the B app"
        through("ws", key="b", action="start")
        addr_b = b_app.upgrades.get(timeout=3)
        show_a = stack.enter_context(terminal_observer(a_term, a_target))
        show_a("A_GATEWAY_BEFORE_REVOKE")
        through("ws", key="a", action="echo", message="A before revoke", binary=False)
        new_b, second_b = new_offer(request_b, viewer_b, view_b, b_target, b_reg)
        browser_open(through, "b2", a_url, second_b, viewer_b, new_b)
        through("ws", key="b2", action="start")
        addr_b2 = b_app.upgrades.get(timeout=3)
        # 23 live app sockets are retired together. B2 stays on the same helper.
        through("pressure", key="b", count=22, transmit=False)
        additional_b = {b_app.extra_upgrades.get(timeout=3) for _ in range(22)}
        assert len(additional_b) == 22
        assert call(viewer_b, "preview_view_close", selection_b) == {"removed": True}
        remove(through, "b", b_app, endpoint_b, addr_b)
        assert {b_app.extra_closed.get(timeout=5) for _ in range(22)} == additional_b
        if b_helper is None:
            assert call(viewer_b, "preview_watch", watch_b)["helper_connected"]
            observe_pty(b_term, b_target, "B_PTY_AFTER_MANAGED_HELPER")
            status, _, current_b = ssh.http(b_url, "GET", b_status, cookie=b_cookie)
            assert status == 200 and (current_b["run_id"], current_b["pid"]) == (
                original_b["run_id"], original_b["pid"],
            )
            assert children_of(b_process.pid) == b_children
        else:
            assert b_helper.poll() is None
        through("ws", key="b2", action="echo", message="B2 stays open", binary=False)
        through("ws", key="a", action="echo", message="A after revoke", binary=False)
        show_a("A_GATEWAY_AFTER_REVOKE")

        through("sse", key="b2", action="start", expected="data: first\n\n")
        sse_address = b_app.events_opened.get(timeout=4)
        through("pressure", key="b2")
        additional_b2 = {b_app.extra_upgrades.get(timeout=3) for _ in range(5)}
        assert len(additional_b2) == 5
        show_a("A_GATEWAY_BEFORE_PHYSICAL")
        through("ws", key="a", action="echo", message="A before physical cut", binary=False)
        if managed_remote:
            _, old_viewer, old_scope = members(stack, a_url, a_cookie, instance)
            assert old_scope["connection_id"] == scope_b["connection_id"]
            proof_owner = WebSocket(a_url, a_cookie.split("=", 1)[1], forwarded="for=192.0.2.4")
            stack.callback(proof_owner.socket.close)
            old_remote = dict(remote, view_id=str(uuid4()))
            old_binding = call(proof_owner, "preview_helper_bind", {"remote": old_remote})["binding"]
            old_watch = dict(b_target, view_id=old_remote["view_id"], binding=old_binding)
            old_id = call(old_viewer, "preview_watch", old_watch)["viewer_id"]
            old_operation = {"remote": old_remote, "viewer_id": old_id}
            old_proof = loopback_proof(call(proof_owner, "preview_helper_probe", old_operation))
        if backend:
            pending_b, pending_endpoint = new_offer(request_b, viewer_b, view_b, b_target, b_reg)
            expect = browser_navigation(through, "b3", a_url, pending_endpoint, viewer_b, pending_b)
            blocked = hold_browser_read(root, viewer_b, expect)
        peer.transports[-1].close()
        if backend:
            closed_without_reply(viewer_b, blocked)
            ssh.until(lambda: (root / "ended-readiness-wire").exists(), 3)
            print("preview readiness smoke: completed B read held before the physical write and withheld after the SSH cut, A stays live")
        remove(through, "b2", b_app, second_b, addr_b2)
        assert {b_app.extra_closed.get(timeout=5) for _ in range(5)} == additional_b2
        assert b_app.events_closed.get(timeout=8) == sse_address
        through("sse", key="b2", action="closed")
        assert not b_app.send_final.is_set()
        observe_retired_scope(a_url, a_cookie, scope_b)
        if managed_remote:
            stale = owner_b.request(next(call.numbers), "preview_helper_start", operation_b)
            assert stale.get("error", {}).get("code") in ("preview_changed", "preview_not_found"), stale
            assert "result" not in stale
            assert call(owner_b, "ping") == {"pong": True}

            requester, viewer, current = members(stack, a_url, a_cookie, instance)
            assert current["connection_id"] != scope_b["connection_id"], current
            remote = dict(remote, scope_id=current["scope_id"], connection_id=current["connection_id"])
            refused = proof_owner.request(
                next(call.numbers), "preview_helper_start", dict(old_operation, proof=old_proof),
            )
            assert refused.get("error", {}).get("code") in ("preview_changed", "preview_not_found"), refused
            assert "result" not in refused
            refreshed = call(proof_owner, "preview_helper_bind", {"remote": remote})["binding"]
            assert refreshed != watch_b["binding"]
            watching = dict(b_target, view_id=browser_view)
            fresh = call(viewer, "preview_watch", dict(watching, binding=refreshed))["viewer_id"]
            assert fresh != view_b
            fresh_view = {"remote": remote, "viewer_id": fresh}
            call(proof_owner, "preview_helper_start", fresh_view, error="authentication_required")
            call(proof_owner, "preview_helper_start", dict(fresh_view, proof=old_proof), error="authentication_required")
            locator = call(proof_owner, "preview_helper_probe", fresh_view)
            proof = loopback_proof(locator)
            call(owner_b, "preview_helper_start", dict(fresh_view, proof=proof), error="preview_not_found")
            outcomes = simultaneous_starts(proof_owner, dict(fresh_view, proof=proof))
            assert sum(reply.get("result") == {} for reply in outcomes) == 1, outcomes
            assert sum(reply.get("error") == {"code": "authentication_required"} for reply in outcomes) == 1, outcomes
            call(proof_owner, "preview_helper_start", dict(fresh_view, proof=proof), error="authentication_required")
            active, endpoint = new_offer(requester, viewer, fresh, b_target, b_reg)
            browser_open(through, "reconnected-b", a_url, endpoint, viewer, active)
            through("ws", key="reconnected-b", action="start")
            addr = b_app.upgrades.get(timeout=3)
            through("ws", key="reconnected-b", action="echo", message=[1, 0, 2], binary=True)
            through("sse", key="reconnected-b", action="start", expected="data: first\n\n")
            fresh_sse = b_app.events_opened.get(timeout=4)
            unwatch = call(viewer, "preview_unwatch", dict(watching, expected_viewer=fresh))
            assert unwatch == {"removed": True}, unwatch
            remove(through, "reconnected-b", b_app, endpoint, addr)
            assert b_app.events_closed.get(timeout=8) == fresh_sse
            through("sse", key="reconnected-b", action="closed")
            assert call(owner_b, "ping") == {"pong": True}
            managed_live_revocations(
                through, a_url, a_token, b_url, b_token, instance, machine, b_target, b_app, b_reg,
            )
        through("ws", key="a", action="echo", message="A after physical cut", binary=False)
        show_a("A_GATEWAY_AFTER_PHYSICAL")
        assert a_app.closed.empty() and a_app.upgrades.empty()
        assert call(viewer_a, "preview_view_close", selection_a) == {"removed": True}
        remove(through, "a", a_app, endpoint_a, addr_a)
        assert not peer.errors, peer.errors
    kind = "managed remote preview" if managed_remote else "preview gateway"
    print(f"{kind} smoke: Chromium authorization, POST, upstream and browser SSE closure, app WS, 23 B sockets revoked with B2 live, physical OpenSSH cut preserves A")
    if managed_remote:
        print("managed remote preview smoke: concurrent direct starts, one proof consumption, later replay and pre-reconnect proof denied, fresh B generation and unwatch")


if __name__ == "__main__":
    args = sys.argv[1:]
    vue = "--vue" in args
    pane_open = "--pane-open" in args
    bind_only = "--bind-only" in args
    managed_remote = "--managed-remote" in args
    auto_vue = "--auto-vue" in args
    if vue:
        args.remove("--vue")
    if pane_open:
        args.remove("--pane-open")
    if bind_only:
        args.remove("--bind-only")
    if managed_remote:
        args.remove("--managed-remote")
    if auto_vue:
        args.remove("--auto-vue")
    main(*(str(Path(arg).resolve(strict=True)) for arg in args),
         vue=vue, pane_open=pane_open, bind_only=bind_only, managed_remote=managed_remote, auto_vue=auto_vue)
