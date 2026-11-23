#!/usr/bin/env python3
"""Exercise shipped agent key input with an actual Linux PTY and controlled receipts."""
import base64
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import time

from native_ws import buffered_frames
from smoke_agent_graph_links import wait_for
from smoke_cli_graph_reads import MAGIC, SESSION, send_packet
from smoke_operator_requests import call, login, server, setup_screen

WORKSPACE = "11111111-1111-4111-8111-111111111111"
PANE = "22221111-1111-4111-8111-111111111111"
OTHER = "22222222-1111-4111-8111-111111111111"
RUN = "33331111-1111-4111-8111-111111111111"
AGENT = "44441111-1111-4111-8111-111111111111"
TAB = "55551111-1111-4111-8111-111111111111"
CONNECTION = "66661111-1111-4111-8111-111111111111"
TARGET = dict(workspace_id=WORKSPACE, pane_id=PANE, run_id=RUN)


def cli_environment(cookie):
    return {"PATH": os.defpath, "LANG": "C.UTF-8", "SODA_SESSION": cookie.split("=", 1)[1]}


def run_cli(binary, url, cookie, *arguments):
    return subprocess.run([binary, "agent", "send-keys", *arguments, "--url", url],
                          env=cli_environment(cookie), capture_output=True, text=True, timeout=22)


def check(result, code=0, error=None):
    assert result.returncode == code, result
    if code:
        assert not result.stdout and len(result.stderr.splitlines()) == 1, result
        diagnostic = json.loads(result.stderr)["error"]
        assert diagnostic["name"] == error, diagnostic
        return diagnostic
    assert not result.stderr and len(result.stdout.splitlines()) == 1, result
    return json.loads(result.stdout)


def terminal(root, binary, url, cookie):
    interpreter, launch, fixture = (root / name for name in ("codex", "launch", "keys.py"))
    shutil.copyfile("/usr/bin/python3", interpreter)
    interpreter.chmod(0o700)
    fixture.write_text(r"""
from pathlib import Path
import json
import os
import select
import socket
import subprocess
import sys
import time
import tty

root, binary, url, session = sys.argv[1:]
root = Path(root)
tty.setraw(0)
approval = False
working = False
os.write(1, "\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H".encode())
with (root / "bytes").open("wb", buffering=0) as captured:
    while True:
        if not working and (root / "working").exists():
            working = True
            os.write(1, "\x1b[21;1H  ◦ Working (2s • esc to interrupt)\x1b[22;3H".encode())
        if not approval and (root / "approval").exists():
            approval = True
            os.write(1, ("\x1b[?1h\x1b[2J\x1b[20;1HWould you like to run the following command?"
                         "\x1b[21;1H› 1. Yes, proceed (y)\x1b[22;1H  2. No, and tell Codex "
                         "what to do differently (esc)\x1b[23;1HPress enter to confirm or esc to "
                         "cancel\x1b[21;3H").encode())
        if (root / "self").exists() and not (root / "self.json").exists():
            pane = os.environ["SODA_PANE_ID"]
            self_status = subprocess.run([binary, "pane", "status", "--current"],
                                         capture_output=True, text=True, timeout=8)
            result = subprocess.run([binary, "agent", "send-keys", pane, "enter", "--url", url],
                                    env=dict(os.environ, SODA_SESSION=session),
                                    capture_output=True, text=True, timeout=15)
            with socket.socket(socket.AF_UNIX) as peer:
                peer.settimeout(5)
                peer.connect("\0" + os.environ["SODA_PANE_SOCKET"])
                peer.sendall(json.dumps(dict(version=1, operation="agent_send_keys", pane_id=pane,
                                             run_id=os.environ["SODA_PANE_RUN_ID"],
                                             capability=os.environ["SODA_PANE_CAPABILITY"])).encode() + b"\n")
                peer.shutdown(socket.SHUT_WR)
                rejected = json.loads(peer.makefile("rb").readline())
            result_file = root / "self.tmp"
            result_file.write_text(json.dumps(dict(code=result.returncode, out=result.stdout,
                                                   err=result.stderr, status=self_status.returncode,
                                                   socket=rejected)))
            result_file.replace(root / "self.json")
        if (root / "hold").exists():
            if not (root / "held").exists():
                (root / "held").touch()
            time.sleep(0.02)
            continue
        if select.select([0], [], [], 0.02)[0]:
            data = os.read(0, 4096)
            if not data:
                break
            captured.write(data)
""")
    session = cookie.split("=", 1)[1]
    launch.write_text("#!/bin/sh\nexec " + shlex.join(
        [str(interpreter), str(fixture), str(root), str(binary), url, session]) + "\n")
    launch.chmod(0o700)
    return launch


def real(binary, root):
    with server(root) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        ws = setup_screen(stack, url, cookie)
        launcher = terminal(root, binary, url, cookie)
        created = call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": str(launcher)},
                       cookie=cookie, expected=201)[1]
        pane = created["pane_id"]
        status = call(url, f"/api/v1/panes/{pane}/status", cookie=cookie)[1]
        run = status["run_id"]
        assert run
        target = dict(workspace_id=created["workspace_id"], pane_id=pane, run_id=run)
        captured = root / "bytes"
        expected = b""
        wait_for(captured.exists)
        layout = ws.state()

        def observe(evidence):
            status, observation, _ = call(url, "/api/v1/agents/observe", target,
                                          cookie=cookie, expected=None)
            return status == 200 and (observation.get("agent") or {}).get("evidence") == evidence

        def invoke(*arguments, code=0, error=None):
            return check(run_cli(binary, url, cookie, *arguments), code, error)

        wait_for(lambda: observe("screen_idle"))
        invoke(pane, "enter", "hyper+up", code=2, error="InputError")
        assert captured.read_bytes() == expected
        (root / "self").touch()
        wait_for((root / "self.json").exists)
        local = json.loads((root / "self.json").read_text())
        assert local["status"] == 0 and local["code"] == 1 and not local["out"], local
        assert json.loads(local["err"])["error"]["name"] == "AgentSelfTarget", local
        assert local["socket"] == {"version": 1, "error": {"code": "invalid_request"}}, local
        assert captured.read_bytes() == expected

        assert invoke(pane, "escape", "up", "C-c") == {"ok": True, "pane_id": pane}
        expected += b"\x1b\x1b[A\x03"
        wait_for(lambda: captured.read_bytes() == expected)
        (root / "working").touch()
        wait_for(lambda: observe("screen_working"))
        assert invoke(pane, "space") == {"ok": True, "pane_id": pane}
        expected += b" "
        wait_for(lambda: captured.read_bytes() == expected)
        (root / "approval").touch()
        wait_for(lambda: observe("screen_blocked"))
        assert invoke(pane[:8], "up", "y", "enter") == {"ok": True, "pane_id": pane}
        expected += b"\x1bOAy\r"
        wait_for(lambda: captured.read_bytes() == expected)
        assert ws.input(pane, run, b"direct")["accepted_bytes"] == 6
        expected += b"direct"
        wait_for(lambda: captured.read_bytes() == expected)
        assert ws.state() == layout
        (root / "hold").touch()
        wait_for((root / "held").exists)
        # Leave enough room for a prefix of the largest key sequence in the raw Linux PTY.
        for size in (8192, 4608):
            assert ws.input(pane, run, b"z" * size)["accepted_bytes"] == size
            time.sleep(0.04)
        keys = ["shift+alt+ctrl+f12"] * 256
        packet = b"\x1b[24;8~" * len(keys)
        partial = invoke(pane, *keys, code=1, error="PartialInput")
        confirmed = re.fullmatch(r"the terminal accepted only (\d+) bytes of the key sequence",
                                 partial["message"])
        assert confirmed, partial
        count = int(confirmed[1])
        assert 0 < count < len(packet), count
        expected += b"z" * (8192 + 4608) + packet[:count]
        (root / "hold").unlink()
        wait_for(lambda: captured.read_bytes() == expected)

        call(url, f"/api/v1/panes/{pane}/stop", cookie=cookie, connection=ws.connection,
             run=run, method="POST")
        invoke(pane, "enter", code=1, error="AgentTargetUnavailable")
        call(url, "/api/v1/logout", cookie=cookie, method="POST")
        invoke(pane, "enter", code=3, error="AuthenticationError")
        assert captured.read_bytes() == expected
    print("ok shipped CLI: exact PTY bytes, cursor modes, working and approval, direct input, "
          "layout, own pane, local invocation permission, invalid list, stopped run and revoked login")
    print(f"ok physical partial: CLI reported {count} of {len(packet)} bytes, "
          "matching the PTY capture without replay")


def http_request(incoming):
    route = incoming.readline().split()
    assert len(route) == 3, route
    headers = {}
    while (line := incoming.readline()) != b"\r\n":
        assert b":" in line and len(headers) < 25, line
        key, value = line.split(b":", 1)
        headers[key.lower()] = value.strip()
    assert headers[b"cookie"] == ("soda_rust_session=" + SESSION).encode()
    return route[:2], headers


def rpc(incoming, expected):
    buffer = bytearray()
    while not (frames := list(buffered_frames(buffer, maximum=2048))):
        chunk = incoming.read1(2048)
        assert chunk, expected
        buffer.extend(chunk)
    assert len(frames) == 1 and not buffer, frames
    opcode, payload = frames[0]
    assert opcode == 1 and json.loads(payload) == expected, frames


def projection(ambiguous=False):
    def pane(identifier, run):
        return dict(pane_id=identifier, label=None, kind="terminal", run_id=run,
                    agent=None, subagents=None)

    panes = [pane(PANE, RUN)] + ([pane(OTHER, None)] if ambiguous else [])
    return {"workspaces": [dict(workspace_id=WORKSPACE, label="fixture", group_id=None,
                               tabs=[dict(tab_id=TAB, label="current", panes=panes)])]}


def observe_on(listener, before_reply, response):
    connection, _ = listener.accept()
    with connection, connection.makefile("rb") as observation:
        connection.settimeout(6)
        route, headers = http_request(observation)
        assert route == [b"POST", b"/api/v1/agents/observe"], route
        assert json.loads(observation.read(int(headers[b"content-length"]))) == TARGET
        before_reply()
        status, record = response
        body = json.dumps(record).encode()
        connection.sendall(b"HTTP/1.1 " + status + b"\r\nContent-Type: application/json\r\n"
                          b"Connection: close\r\nContent-Length: " +
                          str(len(body)).encode() + b"\r\n\r\n" + body)


def fixture(listener, scenario):
    websocket, _ = listener.accept()
    with websocket, websocket.makefile("rb") as incoming:
        websocket.settimeout(6)
        route, headers = http_request(incoming)
        assert route == [b"GET", b"/api/v1/ws"], route
        assert headers[b"sec-websocket-protocol"] == b"soda.v1"
        accept = base64.b64encode(hashlib.sha1(headers[b"sec-websocket-key"] + MAGIC).digest())
        websocket.sendall(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n"
                          b"Connection: Upgrade\r\nSec-WebSocket-Protocol: soda.v1\r\n"
                          b"Sec-WebSocket-Accept: " + accept + b"\r\n\r\n")
        send_packet(websocket, {"event": "welcome", "connection_id": CONNECTION})
        rpc(incoming, dict(id=1, method="graph_read", params=None))
        send_packet(websocket, dict(id=1, result=projection(scenario == "ambiguous")))
        if scenario == "ambiguous":
            assert incoming.read(1) == b"", "ambiguous selector attempted input"
            return

        def close_before_reply():
            if scenario == "before":
                websocket.sendall(b"\x88\x02\x03\xe8")
                websocket.shutdown(socket.SHUT_WR)

        if scenario == "busy_then_written":
            observe_on(listener, close_before_reply,
                       (b"429 Too Many Requests", {"error": {"code": "agent_busy"}}))
        agent = dict(id=AGENT, kind="codex", state="blocked", evidence="screen_blocked")
        observation = dict(TARGET, version=1, observed_at=10, expires_at=5010,
                           status="observed", agent=agent)
        observe_on(listener, close_before_reply, (b"200 OK", observation))
        if scenario == "before":
            assert incoming.read(1) == b"", "CLI attempted input after observing a closed socket"
            return
        selected = dict(TARGET, agent_id=AGENT)
        rpc(incoming, dict(id=2, method="agent_send_keys",
                           params=dict(selected, keys=["up", "enter"])))
        if scenario == "after":
            websocket.shutdown(socket.SHUT_WR)
        else:
            if scenario == "busy_then_written":
                scenario = "written"
            outcome = dict(outcome=scenario)
            if scenario in ("written", "partial"):
                outcome["bytes"] = 4 if scenario == "written" else 2
            send_packet(websocket, dict(id=2, result=dict(target=selected, write=outcome)))
        assert incoming.read(1) == b"", "CLI replayed an input request"


def controlled(binary):
    for scenario, error in [
        ("written", None),
        ("busy_then_written", None),
        ("partial", "PartialInput"),
        ("unwritten", "InputUnwritten"),
        ("unknown", "OutcomeUnknown"),
        ("before", "InputNotSent"),
        ("after", "OutcomeUnknown"),
        ("ambiguous", "AgentTargetAmbiguous"),
    ]:
        with socket.socket() as listener, ThreadPoolExecutor(max_workers=1) as pool:
            listener.bind(("127.0.0.1", 0))
            listener.listen()
            listener.settimeout(6)
            url = f"http://127.0.0.1:{listener.getsockname()[1]}"
            future = pool.submit(fixture, listener, scenario)
            selector = "2222" if scenario == "ambiguous" else PANE
            result = run_cli(binary, url, "soda_rust_session=" + SESSION, selector, "up", "enter")
            future.result(timeout=7)
            value = check(result, int(error is not None), error)
            if error is None:
                assert value == {"ok": True, "pane_id": PANE}
            listener.setblocking(False)
            try:
                extra, _ = listener.accept()
            except BlockingIOError:
                continue
            with extra:
                raise AssertionError("unexpected second connection")
    print("ok controlled CLI: same socket, busy reads, ambiguous stopped peer, exact receipt, partial, "
          "unwritten, unknown, closure before/after send and no retries")


if __name__ == "__main__":
    assert len(sys.argv) == 3, "pass absolute paths to soda and sodactl"
    cli = Path(sys.argv[2]).resolve(strict=True)
    controlled(cli)
    with tempfile.TemporaryDirectory(prefix="soda-cli-keys-") as temporary:
        real(cli, Path(temporary))
