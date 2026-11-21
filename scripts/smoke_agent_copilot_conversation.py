"""Verify Copilot's current record in isolated native servers and real OpenSSH."""
from contextlib import ExitStack
import json
from pathlib import Path
import shlex
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Event
import uuid

from machine_question_fixture import workspace
from smoke_agent_conversation import closed_without_reply, login, open_scope
from smoke_agent_extra_detection import restart, terminal_view, with_socket
from smoke_agent_history import observe_retired_scope
import smoke_machine_ssh as ssh
from smoke_schedule_runtime import SCHEDULES, clock, http as schedule_http, select


METHOD = "agent_conversation"
SESSION = "f273b50f-f048-4947-81e0-68c86d4f239d"
FRESH = "f273b50f-f048-4947-81e0-68c86d4f239e"
KEYS = ("SODA_PANE_SOCKET", "SODA_PANE_ID", "SODA_PANE_RUN_ID", "SODA_PANE_CAPABILITY")
TARGET = ("workspace_id", "pane_id", "run_id")
TIMESTAMP = "2026-11-21T05:00:00.000Z"


def line(event):
    return json.dumps(event, ensure_ascii=False, separators=(",", ":")) + "\n"


def records(root, session, text, count=1):
    directory = root / "session-state" / session
    directory.mkdir(mode=0o700, parents=True)
    data = line({"type": "session.start", "data": {"sessionId": session}})
    data += line({"type": "user.message", "parentToolCallId": "child", "data": {"content": "private child"}})
    data += line({"type": "assistant.message", "data": {"parentToolCallId": "another", "content": "private data"}})
    data += line({"type": "session.usage_record", "data": {"content": "private usage"}})
    data += line({"type": "tool.execution_start", "data": {"content": "private tool"}})
    ends = []
    for index in range(1, count + 1):
        content = {"content": f"{text}-{index}"}
        role = "user" if index % 2 else "assistant"
        data += line({"type": f"{role}.message", "timestamp": TIMESTAMP, "data": content})
        ends.append(len(data.encode()))
    data += line({"type": "user.message", "data": {"content": "private unfinished"}}).rstrip("\n")
    (directory / "events.jsonl").write_text(data, encoding="utf-8")
    return ends


def report(socket, cwd, cli, target, event, capture=False):
    suffix = uuid.uuid4().hex
    runner = cwd / f"hook-{suffix}.sh"
    event_file = cwd / f"event-{suffix}"
    done = cwd / f"done-{suffix}"
    scope = cwd / f"scope-{suffix}"
    q = lambda path: shlex.quote(str(path))
    event_file.write_text(json.dumps(event), encoding="utf-8")
    command = shlex.join([str(cli), "agent", "report-hook", "--engine", "copilot"])
    secret = " ".join(f'"${key}"' for key in KEYS)
    capture_scope = f"printf '%s\\n' {secret} > {q(scope)}\n" if capture else ""
    runner.write_text(
        "#!/bin/sh\n"
        "umask 077\n"
        f"{capture_scope}"
        f"/bin/cat {q(event_file)} | {command} > {q(done)}.out 2>&1\n"
        f"printf '%s\\n' $? > {q(done)}\n",
        encoding="utf-8",
    )
    runner.chmod(0o700)
    data = (f"./{runner.name}\n").encode()
    assert socket.input(target["pane_id"], target["run_id"], data)["accepted_bytes"] == len(data)
    ssh.until(lambda: done.exists() and done.stat().st_size > 0, 4)
    assert done.read_text() == "0\n" and Path(str(done) + ".out").read_bytes() == b""
    if capture:
        return dict(zip(KEYS, scope.read_text().splitlines(), strict=True))


def reported(url, cookie, target, status=200):
    code, _, reply = ssh.http(url, "POST", "/api/v1/agents/reported",
                              {key: target[key] for key in TARGET}, cookie)
    assert code == status, (code, reply)
    return reply


def check_report(url, cookie, target, expected):
    assert reported(url, cookie, target)["agent"] == {
        "engine": "copilot", "session_id": expected, "source": "startup",
    }


def page(reply, session, text, start, count, end, more):
    assert "result" in reply, reply
    result = reply["result"]
    assert result["kind"] == "copilot" and result["session_id"] == session, result
    assert len(result["messages"]) == count, result
    for index, message in enumerate(result["messages"], start):
        assert set(message) == {"id", "role", "text", "at"}, message
        assert message["text"] == f"{text}-{index}"
        assert message["role"] == ("user" if index % 2 else "assistant")
        assert message["at"] == TIMESTAMP
    assert result["end"]["offset"] == end
    assert len(result["end"]["revision"]) == 64
    assert result["next"] == (result["end"] if more else None)
    return result


def reject(socket, number, method, target, expected):
    value = socket.request(number, method, target)
    assert value.get("error") == {"code": expected} and "result" not in value, value


def deny_scheduled_input(url, cookie, target):
    marker = "PRIVATE_COPILOT_PROMPT_SHOULD_NOT_BE_SENT"
    scheduled, _ = schedule_http(url, "POST", SCHEDULES, {
        "label": "isolated Copilot",
        "enabled": False,
        "trigger": {"kind": "once", "at_ms": clock()},
        "action": {"kind": "agent", "pane_id": target["pane_id"], "text": marker},
        "timeout_seconds": 5,
    }, cookie, 201)
    job = scheduled["id"]
    started, _ = schedule_http(url, "POST", f"{SCHEDULES}/{job}/run", cookie=cookie, expected=202)
    stop = None

    def finished():
        nonlocal stop
        current, _ = schedule_http(url, "GET", SCHEDULES, cookie=cookie)
        stop = select(current, run=started["id"], job=job, finished=True)
        return stop is not None

    ssh.until(finished, 4)
    assert stop["state"]["kind"] == "failed", stop
    assert "現在のエージェントが見つかりません" in json.dumps(stop, ensure_ascii=False), stop
    assert marker not in json.dumps(terminal_view(url, cookie, target)), "scheduled input reached the PTY"


def target(report_workspace, pane, run, session=SESSION):
    return {"workspace_id": report_workspace, "pane_id": pane, "run_id": run,
            "kind": "copilot", "session_id": session}


def main(soda, cli):
    ssh.binary = str(soda)
    with TemporaryDirectory(prefix="soda-native-copilot-") as isolated, ExitStack() as stack:
        root = Path(isolated)
        home_a, home_b, work_a, work_b, copilot_a = [
            root / name for name in ("home-A", "home-B", "work-A", "work-B", "copilot-A")
        ]
        for directory in (home_a, home_b, work_a, work_b, copilot_a):
            directory.mkdir(mode=0o700)
        ea = records(copilot_a, SESSION, "isolated A", 101)
        ef = records(copilot_a, FRESH, "isolated fresh")
        eb = records(home_b / ".copilot", SESSION, "isolated B")
        records(home_a / ".copilot", SESSION, "wrong fallback")
        common = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "TMPDIR": str(root)}
        bstate = root / "B"
        b, burl, btoken = stack.enter_context(ssh.server(bstate, dict(common, HOME=str(home_b)), work_b))
        bsock, bpane, brun, bw = workspace(stack, burl, btoken, work_b)
        bt = target(bw, bpane, brun)
        report(bsock, work_b, cli, bt, {"sessionId": SESSION})
        bcookie = login(burl, btoken)
        check_report(burl, bcookie, bt, SESSION)
        instance = json.loads((bstate / "bridge.json").read_text())["server_instance_id"]
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        astate = root / "A"
        ssh.catalog(astate, bstate)
        aenv = ssh.ssh_environment(root, dict(common, HOME=str(home_a), COPILOT_HOME=str(copilot_a)), peer)
        a, url, token = stack.enter_context(ssh.server(astate, aenv, work_a))
        _, apane, arun, aw = workspace(stack, url, token, work_a)
        at = target(aw, apane, arun)
        cookie = login(url, token)
        asock = with_socket(url, cookie)
        stack.callback(asock.socket.close)
        for event, expected in (
            ({"session_id": SESSION}, SESSION),
            ({"sessionId": FRESH}, FRESH),
            ({"sessionId": SESSION, "session_id": SESSION}, SESSION),
        ):
            old_credential = report(asock, work_a, cli, at, event, capture=expected == SESSION)
            check_report(url, cookie, at, expected)
        for event in ({}, {"sessionId": ""}, {"session_id": "invalid"},
                      {"sessionId": FRESH, "session_id": SESSION}):
            report(asock, work_a, cli, at, event)
            check_report(url, cookie, at, SESSION)
        first = page(asock.request(30, METHOD, at), SESSION, "isolated A", 1, 100, ea[99], True)
        final = page(asock.request(31, METHOD, dict(at, cursor=first["next"])),
                     SESSION, "isolated A", 101, 1, ea[100], False)
        assert final["partial"] is True
        reject(asock, 32, "work_export_start", at, "invalid_request")
        deny_scheduled_input(url, cookie, at)
        print("ok Copilot local: both official keys, exact 101-message checkpoints, export and PTY input refused")

        renewed = restart(url, cookie, asock, at)
        assert reported(url, cookie, renewed)["status"] == "unreported"
        retired_hook = subprocess.run(
            [str(cli), "agent", "report-hook", "--engine", "copilot"],
            input=json.dumps({"sessionId": SESSION}).encode(), cwd=work_a,
            env=dict(common, HOME=str(home_a), **old_credential),
            capture_output=True, timeout=2, check=True,
        )
        assert retired_hook.stdout == b"" and retired_hook.stderr == b""
        assert reported(url, cookie, renewed)["status"] == "unreported"
        fresh = dict(renewed, session_id=FRESH)
        report(asock, work_a, cli, fresh, {"sessionId": FRESH})
        check_report(url, cookie, fresh, FRESH)
        reject(asock, 33, METHOD, at, "agent_changed")
        reject(asock, 34, METHOD, renewed, "agent_changed")
        page(asock.request(35, METHOD, fresh), FRESH, "isolated fresh", 1, 1, ef[0], False)
        print("ok Copilot run change: old credential and old session denied, fresh record returned")

        scope_sock, scope = open_scope(url, cookie, instance)
        stack.callback(scope_sock.socket.close)
        page(scope_sock.request(40, METHOD, bt), SESSION, "isolated B", 1, 1, eb[0], False)
        reject(asock, 41, METHOD, bt, "agent_not_found")
        reject(scope_sock, 42, METHOD, fresh, "agent_not_found")
        prepared, release = Event(), Event()

        def hold_result(direction, kind, _channel, payload):
            if direction == "b" and kind == 11 and b"isolated B-1" in payload and not prepared.is_set():
                prepared.set()
                assert release.wait(8), "the isolated response was left paused"

        pending = 43
        peer.frame_hook = hold_result
        try:
            scope_sock.send(1, json.dumps({"id": pending, "method": METHOD, "params": bt}).encode())
            assert prepared.wait(8), "B did not prepare the current Copilot response"
            peer.transports[-1].close()
        finally:
            release.set()
            peer.frame_hook = None
        closed_without_reply(scope_sock, pending)
        active, updated = open_scope(url, cookie, instance, scope["connection_id"])
        stack.callback(active.socket.close)
        observe_retired_scope(url, cookie, scope)
        assert updated["connection_id"] != scope["connection_id"]
        page(active.request(44, METHOD, bt), SESSION, "isolated B", 1, 1, eb[0], False)
        assert peer.executions >= 2 and not peer.errors, peer.errors
        ssh.stop_a(a)
        ssh.until(lambda: peer.done == peer.executions or peer.errors)
        assert not peer.errors, peer.errors
        ssh.stop_a(b)
        print("ok Copilot OpenSSH: same UUID in A and B, pending body stopped, retired scope refused")


if __name__ == "__main__":
    main(*(Path(path).resolve(strict=True) for path in sys.argv[1:]))
