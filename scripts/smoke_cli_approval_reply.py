#!/usr/bin/env python3
"""Verify real delegated approval bytes and the shipped CLI's local receipt boundary."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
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
import uuid

from smoke_agent_graph_links import add, update, wait_for
from smoke_operator_requests import call, login, server, setup_screen

PANE, RUN, SOCKET, CAP = (
    "SODA_PANE_ID", "SODA_PANE_RUN_ID", "SODA_PANE_SOCKET", "SODA_PANE_CAPABILITY")
ENV = {"PATH": os.defpath, "LANG": "C.UTF-8"}
REQUEST = re.compile(rb"sodactl agent reply-approval ([0-9a-f-]{36}) approve`")


def terminal(root, binary, kind):
    root.mkdir()
    interpreter, launch = root / kind, root / "launch"
    fixture = root / "screen.py"
    shutil.copyfile("/usr/bin/python3", interpreter)
    interpreter.chmod(0o700)
    fixture.write_text(r"""
from pathlib import Path
import json
import os
import select
import subprocess
import sys
import tty

root, cli, kind = sys.argv[1:]
root = Path(root)
tty.setraw(0)
idle = "\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H".encode()
blocked = ("\x1b[2J\x1b[20;1HWould you like to run the following command?"
           "\x1b[21;1H› 1. Yes, proceed (y)\x1b[22;1H  2. No, and tell Codex what to do differently (esc)"
           "\x1b[23;1HPress enter to confirm or esc to cancel\x1b[21;3H").encode()
if kind == "grok":
    idle, blocked = b"\x1b]9;4;0;0\x07", b"\x1b]2;Action Required\x07"
os.write(1, b"\x1b[?2004h" + idle)
shown = None
with (root / "bytes").open("wb", buffering=0) as capture:
    while True:
        mode = (root / "phase").exists()
        if mode != shown:
            shown = mode
            os.write(1, blocked if mode else idle)
        request, outcome = root / "invoke", root / "outcome"
        if request.exists() and not outcome.exists():
            arguments = json.loads(request.read_text())
            result = subprocess.run([cli, "agent", "reply-approval", *arguments],
                                    capture_output=True, text=True, timeout=8)
            temporary = outcome.with_suffix(".tmp")
            temporary.write_text(json.dumps(dict(code=result.returncode, stdout=result.stdout,
                                                 stderr=result.stderr)))
            temporary.replace(outcome)
        if select.select([0], [], [], 0.02)[0]:
            data = os.read(0, 4096)
            if not data:
                break
            capture.write(data)
""")
    launch.write_text("#!/bin/sh\nexec " + shlex.join(
        [str(interpreter), str(fixture), str(root), str(binary), kind]) + "\n")
    launch.chmod(0o700)
    return launch


def scope(info):
    entries = Path(f"/proc/{info['pid']}/environ").read_bytes().split(b"\0")
    values = dict(item.split(b"=", 1) for item in entries if b"=" in item)
    assert b"SODA_SESSION" not in values and b"SODA_TOKEN" not in values
    return {key: values[key.encode()].decode() for key in (PANE, RUN, SOCKET, CAP)}


def invoke(binary, environment, *args):
    result = subprocess.run([binary, "agent", "reply-approval", *args], env={**ENV, **environment},
                            capture_output=True, text=True, timeout=10)
    return dict(code=result.returncode, stdout=result.stdout, stderr=result.stderr)


def rejected(result, code, error):
    assert result["code"] == code and not result["stdout"], result
    returned = json.loads(result["stderr"])["error"]
    assert returned["name"] == error, returned


def sent(result, request, decision):
    assert result["code"] == 0 and not result["stderr"], result
    assert json.loads(result["stdout"]) == {"ok": True, "request_id": request, "decision": decision}


def raw_request(environment, request, decision):
    return json.dumps(dict(version=1, operation="approval_reply", pane_id=environment[PANE],
                           run_id=environment[RUN], capability=environment[CAP],
                           params=dict(request_id=request, decision=decision))).encode() + b"\n"


def run_real(binary, root, scenario):
    root.mkdir()
    source, target = root / "source", root / "recipient"
    origin = terminal(source, binary, "grok" if scenario == "unsupported" else "codex")
    recipient = terminal(target, binary, "codex")
    with server(root, child_test_environment={"SODA_SESSION": "fixture-private", "SODA_TOKEN": "fixture-private"}) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        ws = setup_screen(stack, url, cookie)

        def create(launcher):
            created = call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": str(launcher)},
                           cookie=cookie, expected=201)[1]
            pane = created["pane_id"]
            status = call(url, f"/api/v1/panes/{pane}/status", cookie=cookie)[1]
            return scope(status), dict(workspace_id=created["workspace_id"], pane_id=pane,
                                       run_id=status["run_id"])

        (from_scope, source_run), (to_scope, target_run) = (create(launcher) for launcher in (origin, recipient))
        mode = "notify" if scenario == "notify" else "delegate"
        saved = update(ws, 2, 0, [{**add(from_scope[PANE], to_scope[PANE],
                                        {"kind": "approval", "mode": mode, "output_lines": 5}),
                                  "limit": 1}])["result"]
        link_id = saved["links"][0]["id"]
        incoming, received = source / "bytes", target / "bytes"
        wait_for(lambda: incoming.exists() and received.exists())

        def evidence(run):
            status, observation, _ = call(url, "/api/v1/agents/observe", run, cookie=cookie, expected=None)
            return (observation.get("agent") or {}).get("evidence") if status == 200 else None

        for run in (source_run, target_run):
            deadline = time.monotonic() + 9
            while (observed := evidence(run)) != "screen_idle":
                assert time.monotonic() < deadline, (scenario, "initial idle", observed)
                time.sleep(.30)
        # Let the autonomous graph sampler record the now-observed baseline.
        time.sleep(3.2)
        (source / "phase").touch()
        try:
            wait_for(lambda: received.read_bytes().endswith(b"\x1b[201~\r"))
        except AssertionError as error:
            attempts = ws.request(3, "graph_history", {"link_id": link_id})["result"]["runs"]
            raise AssertionError((scenario, evidence(source_run), evidence(target_run),
                                  len(received.read_bytes()), [row.get("reason") for row in attempts])) from error
        notice = received.read_bytes()
        assert b"\x1b[200~" in notice and "が承認待ちです".encode() in notice, notice
        rows = []

        def recorded():
            rows[:] = ws.request(3, "graph_history", {"link_id": link_id})["result"]["runs"]
            return bool(rows)

        wait_for(recorded)
        assert rows[0]["result"] == "sent", rows
        snapshot = ws.request(4, "graph_links_get")["result"]
        current, = snapshot["links"]
        assert current["paused"] and current["rule"]["mode"] == mode
        if scenario in ("notify", "unsupported"):
            assert "返答は利用者が行います".encode() in notice and b"reply-approval" not in notice
            rejected(invoke(binary, to_scope, str(uuid.uuid4()), "approve"), 1, "ApprovalUnavailable")
            assert incoming.read_bytes() == b""
            return

        match = REQUEST.search(notice)
        assert match, notice
        request = match[1].decode()
        assert request not in rows[0]["text"], rows
        rejected(invoke(binary, from_scope, request, "approve"), 1, "ApprovalUnavailable")
        assert incoming.read_bytes() == b""
        ordinary_keys = [binary, "agent", "send-keys", from_scope[PANE], "enter", "--url", url]
        for session, code, error in [({}, 2, "InputError"),
                                     ({"SODA_SESSION": "A" * 43}, 3, "AuthenticationError")]:
            direct = subprocess.run(ordinary_keys, env={**ENV, **to_scope, **session},
                                    capture_output=True, text=True, timeout=8)
            rejected(dict(code=direct.returncode, stdout=direct.stdout, stderr=direct.stderr), code, error)
        assert incoming.read_bytes() == b""

        if scenario == "paused":
            result = update(ws, 5, snapshot["revision"], [{"op": "pause_all", "paused": True}])
            assert "result" in result, result
            rejected(invoke(binary, to_scope, request, "approve"), 1, "ApprovalUnavailable")
            assert incoming.read_bytes() == b""
            return
        if scenario == "new-run":
            path = f"/api/v1/panes/{to_scope[PANE]}"
            call(url, path + "/stop", cookie=cookie, connection=ws.connection,
                 run=to_scope[RUN], method="POST")

            def recipient_status():
                return call(url, path + "/status", cookie=cookie)[1]

            wait_for(lambda: recipient_status()["pid"] is None)
            call(url, path + "/start", cookie=cookie, method="POST")
            restarted = scope(recipient_status())
            assert restarted[PANE] == to_scope[PANE] and restarted[RUN] != to_scope[RUN]
            rejected(invoke(binary, to_scope, request, "approve"), 1, "ApprovalUnavailable")
            rejected(invoke(binary, {**restarted, CAP: to_scope[CAP]}, request, "approve"),
                     3, "AuthenticationError")
            rejected(invoke(binary, restarted, request, "approve"), 1, "ApprovalUnavailable")
            assert incoming.read_bytes() == b""
            return
        if scenario == "expired":
            deadline = time.monotonic() + 61
            while time.monotonic() < deadline:
                time.sleep(min(1, max(0, deadline - time.monotonic())))
            rejected(invoke(binary, to_scope, request, "approve"), 1, "ApprovalUnavailable")
            assert incoming.read_bytes() == b""
            return
        if scenario == "lost":
            with socket.socket(socket.AF_UNIX) as transport:
                transport.connect("\0" + to_scope[SOCKET])
                transport.sendall(raw_request(to_scope, request, "approve"))
                wait_for(lambda: incoming.read_bytes() == b"\r")
            rejected(invoke(binary, to_scope, request, "approve"), 1, "ApprovalUnavailable")
            assert incoming.read_bytes() == b"\r"
            return

        if scenario == "approve":
            call(url, "/api/v1/logout", cookie=cookie, method="POST")
        decision = scenario
        command = target / "args.tmp"
        command.write_text(json.dumps([request, decision]))
        command.replace(target / "invoke")
        wait_for((target / "outcome").exists)
        sent(json.loads((target / "outcome").read_text()), request, decision)
        expected = b"\r" if decision == "approve" else b"\x1b"
        wait_for(lambda: incoming.read_bytes() == expected)
        rejected(invoke(binary, to_scope, request, decision), 1, "ApprovalUnavailable")
        assert incoming.read_bytes() == expected
        assert received.read_bytes() == notice, "delegation was delivered again"


def controlled(binary):
    request, pane, run = (str(uuid.uuid4()) for _ in range(3))
    name = "sodashitsu-pane-" + str(uuid.uuid4())
    environment = {PANE: pane, RUN: run, SOCKET: name, CAP: "aa" * 32}
    rejected(invoke(binary, {}, request, "approve"), 3, "AuthenticationError")
    rejected(invoke(binary, environment, request[:8], "approve"), 2, "InputError")
    rejected(invoke(binary, environment, request, "approve"), 1, "InputNotSent")
    with socket.socket(socket.AF_UNIX) as listener, ThreadPoolExecutor(max_workers=1) as pool:
        listener.bind("\0" + name)
        listener.listen()
        listener.settimeout(5)

        def respond(outcome):
            transport, _ = listener.accept()
            with transport, transport.makefile("rb") as incoming:
                transport.settimeout(5)
                got = json.loads(incoming.readline(1025))
                assert got == json.loads(raw_request(environment, request, "cancel")), got
                if outcome is not None:
                    transport.sendall(json.dumps(outcome).encode() + b"\n")

        base = dict(request_id=request, decision="cancel")
        for reply, code, error in [
            (dict(version=1, result=dict(base, outcome="written", bytes=1)), 0, None),
            (dict(version=1, result=dict(base, outcome="unwritten")), 1, "InputUnwritten"),
            (dict(version=1, result=dict(base, outcome="written", bytes=2)), 1, "OutcomeUnknown"),
            (dict(version=1, result=dict(base, request_id=pane, outcome="written", bytes=1)), 1, "OutcomeUnknown"),
            (dict(version=1, error={"code": "unauthorized"}), 3, "AuthenticationError"),
            (None, 1, "OutcomeUnknown"),
        ]:
            future = pool.submit(respond, reply)
            result = invoke(binary, environment, request, "cancel")
            future.result(timeout=6)
            if code:
                rejected(result, code, error)
            else:
                sent(result, request, "cancel")
        listener.setblocking(False)
        try:
            transport, _ = listener.accept()
        except BlockingIOError:
            pass
        else:
            with transport:
                raise AssertionError("CLI replayed a request")
    print("ok controlled local CLI: exact one-byte reply, auth, malformed and lost result, no replay")


if __name__ == "__main__":
    assert len(sys.argv) == 3, "pass absolute paths to soda and sodactl"
    cli = Path(sys.argv[2]).resolve(strict=True)
    controlled(cli)
    with tempfile.TemporaryDirectory(prefix="soda-approval-reply-") as temporary:
        root = Path(temporary)
        with ThreadPoolExecutor(max_workers=2) as pool:
            expiry = pool.submit(run_real, cli, root / "expired", "expired")
            for scenario in ("approve", "cancel", "notify", "unsupported", "paused", "new-run", "lost"):
                run_real(cli, root / scenario, scenario)
                print(f"ok shipped approval reply: {scenario}", flush=True)
            expiry.result(timeout=70)
        print("ok shipped approval reply: expiry, one-shot bound to the physical recipient")
