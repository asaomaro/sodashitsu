#!/usr/bin/env python3
"""Exercise the shipped graph CLI with real PTYs and bounded management fixtures."""
import base64
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import shlex
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time

from native_ws import buffered_frames
from smoke_agent_graph_links import add, read, update, wait_for
from smoke_operator_requests import call, login, server, setup_screen


SOURCE = "21111111-1111-4111-8111-111111111111"
TARGET = "31111111-1111-4111-8111-111111111111"
MISSING = "41111111-1111-4111-8111-111111111111"
FIRST = "51111111-1111-4111-8111-111111111111"
SECOND = "51111112-1111-4111-8111-111111111111"
CONNECTION = "61111111-1111-4111-8111-111111111111"
SESSION = base64.urlsafe_b64encode(bytes(32)).decode().rstrip("=")
MAGIC = b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11"


def cli(binary, url, cookie, arguments, *, code=0, error=None):
    env = {"PATH": os.defpath, "LANG": "C.UTF-8", "SODA_SESSION": cookie.split("=", 1)[1]}
    command = [str(binary), "graph", *arguments, "--url", url]
    result = subprocess.run(command, env=env, capture_output=True, text=True, timeout=22)
    assert result.returncode == code, (arguments, result.returncode, result.stderr)
    if code:
        assert not result.stdout and len(result.stderr.splitlines()) == 1, result
        diagnostic = json.loads(result.stderr)["error"]
        assert diagnostic["name"] == error, diagnostic
        return diagnostic
    assert not result.stderr, result.stderr
    if "--json" in arguments:
        assert result.stdout.count("\n") == 1, result.stdout
        return json.loads(result.stdout)
    return result.stdout


def terminals(root):
    program, screen = root / "codex", root / "screen.py"
    source, target = root / "source", root / "target"
    phase, capture = root / "phase", root / "capture"
    shutil.copyfile("/usr/bin/python3", program)
    program.chmod(0o700)
    phase.write_text("idle")
    # Same Codex screen and raw target used by the browser graph acceptance.
    screen.write_text(r"""
import os
from pathlib import Path
import select
import sys
import tty

tty.setraw(0)
is_source = sys.argv[1] == "source"
path = Path(sys.argv[2])
capture = None if is_source else path.open("wb", buffering=0)
shown = None
os.write(1, b"\x1b[?2004h")
while True:
    mode = path.read_text() if is_source else "idle"
    rows = os.get_terminal_size(0).lines
    if mode in ("idle", "working") and rows > 4 and (mode, rows) != shown:
        shown = (mode, rows)
        prompt = rows - 2
        screen = f"\x1b[2J\x1b[{prompt};1H› \x1b[{prompt+1};1H  ? for shortcuts"
        if mode == "working":
            screen += f"\x1b[{prompt-1};1H  ◦ Working (2s • esc to interrupt)"
        os.write(1, (screen + f"\x1b[{prompt};3H").encode())
    if select.select([0], [], [], 0.02)[0]:
        data = os.read(0, 16384)
        if not data:
            break
        if capture is not None:
            capture.write(data)
""")
    for launcher, role, path in ((source, "source", phase), (target, "target", capture)):
        launcher.write_text("#!/bin/sh\nexec " + shlex.join(
            [str(program), str(screen), role, str(path)]) + "\n")
        launcher.chmod(0o700)
    return source, target, phase, capture


def change_screen(phase, name):
    next_phase = phase.with_suffix(".next")
    next_phase.write_text(name)
    next_phase.replace(phase)


def real(cli_binary, root):
    source, target, phase, capture = terminals(root)
    with server(root) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        ws = setup_screen(stack, url, cookie)
        limit_socket = setup_screen(stack, url, cookie)
        limit_id = limit_socket.request(1, "graph_limit_watch")["result"]["subscription_id"]

        def workspace(launcher):
            return call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": str(launcher)},
                        cookie=cookie, expected=201)[1]

        def status(pane):
            return call(url, f"/api/v1/panes/{pane}/status", cookie=cookie)[1]

        def invoke(*args, **expected):
            return cli(cli_binary, url, cookie, args, **expected)

        origin, recipient = workspace(source), workspace(target)
        from_id, to_id = origin["pane_id"], recipient["pane_id"]
        wait_for(capture.exists)
        assert status(from_id)["run_id"] and status(to_id)["run_id"]
        assert invoke("history", "--json") == {"runs": []}
        assert invoke("history") == "(no runs)\n"
        prompt = "private CLI graph 日本語"
        rule = {"kind": "trigger", "on": "done", "prompt": prompt,
                "output_lines": None, "when_busy": "wait"}
        settings = update(ws, 21, 0, [{**add(from_id, to_id, rule), "limit": 1}])["result"]
        link, = settings["links"]
        link_id = link["id"]
        projection = ws.request(22, "graph_read")["result"]
        assert invoke("show", "--json") == {**settings, **projection}
        table = invoke("show")
        assert f"line {link_id} trigger {from_id} -> {to_id} active limit=1" in table

        # Keep both source screens stable across the actual sampler and its debounce.
        time.sleep(3.2)
        change_screen(phase, "working")
        time.sleep(1.2)
        change_screen(phase, "idle")
        expected_input = b"\x1b[200~" + prompt.encode() + b"\x1b[201~\r"
        wait_for(lambda: capture.read_bytes() == expected_input)

        for _ in range(16):
            cap = limit_socket.event()
            assert cap.get("event") != "graph_limit_gap", cap
            if cap.get("event") == "graph_limit_reached":
                break
        else:
            raise AssertionError("current graph limit notification did not arrive")
        assert cap == {"event": "graph_limit_reached", "subscription_id": limit_id,
                       "link_id": link_id, "limit": 1}
        assert invoke("show", "--json")["links"][0]["paused"]

        current = []

        def history_arrived():
            current[:] = ws.request(23, "graph_history", {"link_id": link_id})["result"]["runs"]
            return bool(current)

        wait_for(history_arrived)
        delivered, = current
        assert delivered["result"] == "sent" and delivered["text"] == prompt
        assert invoke("history", link_id, "--json") == {"runs": current}
        assert invoke("history", link_id[:8], "--limit", "1", "--json") == {"runs": current}
        assert invoke("history", "--limit", "6400", "--json") == {"runs": current}
        assert f"{link_id}  sent  \"{prompt}\"" in invoke("history", link_id)

        run_id = status(to_id)["run_id"]
        call(url, f"/api/v1/panes/{to_id}/stop", cookie=cookie,
             connection=ws.connection, run=run_id, method="POST")
        wait_for(lambda: status(to_id)["pid"] is None)
        current_show = invoke("show", "--json")
        panes = {pane["pane_id"]: pane for work in current_show["workspaces"]
                 for tab in work["tabs"] for pane in tab["panes"]}
        assert panes[to_id]["kind"] == "terminal" and panes[to_id]["run_id"] is None
        assert [row["id"] for row in current_show["links"]] == [link_id]
        assert f"{to_id} stopped" in invoke("show")
        revision = read(ws, 24)["revision"]
        assert update(ws, 25, revision, [{"op": "remove", "id": link_id}])["result"]["links"] == []
        assert invoke("show", "--json")["links"] == []
        assert invoke("history", link_id, "--json") == {"runs": []}
        invoke("history", link_id[:8], "--json", code=1, error="GraphLinkNotFound")
        call(url, "/api/v1/logout", cookie=cookie, method="POST")
        invoke("show", "--json", code=3, error="AuthenticationError")
    print("ok actual graph CLI: two real PTYs, exact delivery and Enter, limit event, table and JSON, stopped terminal, removal and logout")


def send_packet(connection, value):
    payload = json.dumps(value, separators=(",", ":")).encode()
    if len(payload) < 126:
        head = bytes((0x81, len(payload)))
    else:
        assert len(payload) < 65536
        head = struct.pack("!BBH", 0x81, 126, len(payload))
    connection.sendall(head + payload)


def fixture(listener, steps):
    connection, _ = listener.accept()
    with connection, connection.makefile("rb") as incoming:
        connection.settimeout(6)
        assert incoming.readline() == b"GET /api/v1/ws HTTP/1.1\r\n"
        headers = {}
        while True:
            raw = incoming.readline(1024)
            if raw == b"\r\n":
                break
            assert b":" in raw and len(headers) < 25
            key, value = raw.split(b":", 1)
            headers[key.lower()] = value.strip()
        assert headers[b"cookie"] == ("soda_rust_session=" + SESSION).encode()
        assert headers[b"origin"] == f"http://127.0.0.1:{listener.getsockname()[1]}".encode()
        assert headers[b"sec-websocket-protocol"] == b"soda.v1"
        proved = base64.b64encode(hashlib.sha1(headers[b"sec-websocket-key"] + MAGIC).digest())
        connection.sendall(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n"
                           b"Connection: Upgrade\r\nSec-WebSocket-Protocol: soda.v1\r\n"
                           b"Sec-WebSocket-Accept: " + proved + b"\r\n\r\n")
        send_packet(connection, {"event": "welcome", "connection_id": CONNECTION})

        buffer = bytearray()
        for index, (method, params, response) in enumerate(steps, 1):
            while not (frames := list(buffered_frames(buffer, maximum=2048))):
                chunk = incoming.read1(2048)
                assert chunk, f"CLI ended before {method}"
                buffer.extend(chunk)
            assert len(frames) == 1
            opcode, payload = frames[0]
            assert opcode == 1 and json.loads(payload) == {
                "id": index, "method": method, "params": params,
            }
            if response is None:
                return
            send_packet(connection, {"id": index, **response})
        assert not buffer and incoming.read(1) == b"", "unexpected extra request on this connection"


def controlled(binary, steps, arguments, **expected):
    with socket.socket() as listener, ThreadPoolExecutor(max_workers=1) as pool:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        listener.settimeout(6)
        url = f"http://127.0.0.1:{listener.getsockname()[1]}"
        peer = pool.submit(fixture, listener, steps)
        actual = cli(binary, url, "soda_rust_session=" + SESSION, arguments, **expected)
        peer.result(timeout=7)
        listener.setblocking(False)
        try:
            extra, _ = listener.accept()
        except BlockingIOError:
            pass
        else:
            extra.close()
            raise AssertionError("unexpected second management connection")

        return actual


def isolated(binary):
    settings = {"revision": 11, "paused": True, "links": [
        {"id": FIRST, "from": SOURCE, "to": TARGET, "rule": {"kind": "supervise"},
         "limit": 1, "paused": True, "used": 0, "user_paused": True, "limit_reached": False},
        {"id": SECOND, "from": TARGET, "to": MISSING, "rule": {"kind": "supervise"},
         "limit": 1, "paused": False, "used": 0, "user_paused": False, "limit_reached": False},
    ]}
    reading = ("graph_links_get", None, {"result": settings})
    projection = {"workspaces": [{"workspace_id": CONNECTION, "label": "isolated", "group_id": None,
                   "tabs": [{"tab_id": "71111111-1111-4111-8111-111111111111", "label": "current",
                             "panes": [{"pane_id": pane, "label": None, "kind": "terminal",
                                        "run_id": None, "agent": None, "subagents": None}
                                       for pane in (SOURCE, TARGET)]}]}]}
    show = ("show", "--json")
    history = ("history", "--json")
    actual = controlled(binary, [reading, ("graph_read", None, {"result": projection})], show)
    assert actual == {**settings, **projection, "links": settings["links"][:1]}
    controlled(binary, [reading, ("graph_read", None, None)], show, code=1, error="NetworkError")
    controlled(binary, [reading, ("graph_read", None, {"error": {"code": "authentication_required"}})],
               show, code=3, error="AuthenticationError")
    diagnostic = controlled(binary, [reading, ("graph_read", None, {
        "result": {**projection, "unexpected": True}
    })], show, code=1, error="NetworkError")
    assert "invalid graph" in diagnostic["message"]
    controlled(binary, [reading], (*history, "5111"), code=1, error="GraphLinkAmbiguous")
    controlled(binary, [reading], (*history, "4111"), code=1, error="GraphLinkNotFound")
    empty = {"runs": []}
    assert controlled(binary, [
        reading, ("graph_history", {"link_id": FIRST}, {"result": empty})
    ], (*history, FIRST[:8])) == empty
    assert controlled(binary, [
        ("graph_history", {"link_id": FIRST}, {"result": empty})
    ], (*history, FIRST)) == empty
    wrong = {"runs": [{"link_id": SECOND, "result": "waiting", "at_ms": 1}]}
    controlled(binary, [("graph_history", {"link_id": FIRST}, {"result": wrong})],
               (*history, FIRST), code=1, error="NetworkError")
    for limit in (1, 6400):
        assert controlled(binary, [("graph_history", {"limit": limit}, {"result": empty})],
                          (*history, "--limit", str(limit))) == empty
    for limit in (0, 6401):
        cli(binary, "http://127.0.0.1:1", "soda_rust_session=" + SESSION,
            (*history, "--limit", str(limit)), code=2, error="InputError")
    print("ok fixed replies: same-socket ordering, missing endpoint, disconnect, rejected auth, malformed data, prefix and limit bounds")


if __name__ == "__main__":
    assert len(sys.argv) == 3, "pass absolute paths to soda and sodactl"
    binary = Path(sys.argv[2]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="soda-cli-graph-") as temporary:
        real(binary, Path(temporary))
    isolated(binary)
