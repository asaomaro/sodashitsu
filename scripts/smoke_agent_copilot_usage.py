"""Read distinct native Copilot totals through local HTTP and isolated real OpenSSH."""
from contextlib import ExitStack
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
from threading import Event

from machine_question_fixture import workspace
from smoke_agent_conversation import closed_without_reply, login, open_scope
from smoke_agent_copilot_conversation import deny_scheduled_input, line, report
from smoke_agent_extra_detection import with_socket
from smoke_agent_history import observe_retired_scope
import smoke_machine_ssh as ssh


METHOD = "agent_usage"
SESSION = "f273b50f-f048-4947-81e0-68c86d4f239d"
TIMESTAMP = "2026-11-21T05:00:00.000Z"


def usage_record(input_tokens, output, cache_read=0, cache_write=0, reasoning=0, nano=0):
    data = {
        "inputTokens": input_tokens, "outputTokens": output, "cacheReadTokens": cache_read,
        "cacheWriteTokens": cache_write, "reasoningTokens": reasoning, "maxPromptTokens": 100,
        "model": "copilot-fixture", "copilotUsage": {"totalNanoAiu": nano},
    }
    return line({"type": "session.usage_record", "timestamp": TIMESTAMP, "data": {"usage": data}})


def record_file(home, text, data):
    directory = home / "session-state" / SESSION
    directory.mkdir(mode=0o700, parents=True)
    header = line({"type": "session.start", "data": {"sessionId": SESSION}})
    conversation = line({"type": "assistant.message", "timestamp": TIMESTAMP,
                         "data": {"content": text}})
    events = directory / "events.jsonl"
    events.write_text(header + conversation + data, encoding="utf-8")
    return events


def current_target(pane, run, workspace_id):
    return {"workspace_id": workspace_id, "pane_id": pane, "run_id": run}


def ws_reply(socket, number, target):
    message = socket.request(number, METHOD, target)
    assert "result" in message, message
    return message["result"]


def http_reply(url, cookie, target):
    code, headers, message = ssh.http(url, "POST", "/api/v1/agents/usage", target, cookie)
    assert code == 200 and headers["cache-control"] == "no-store", (code, message)
    return message


def verify(reply, target, total, tokens, window):
    assert {key: reply[key] for key in target} == target, reply
    assert reply["status"] == "recorded" and not reply["partial"], reply
    assert not reply["scanning"] and not reply["updates_stopped"], reply
    usage = reply["usage"]
    assert (usage["engine"], usage["basis"], usage["model"]) == ("copilot", "transcript", "copilot-fixture")
    assert usage["tokens"]["total"] == total and usage["context"] == {"tokens": tokens, "window": window}
    assert "cost" not in usage and "account" not in usage, usage
    return usage


def verify_conversation(socket, request, content):
    reply = socket.request(35, "agent_conversation", dict(request, kind="copilot", session_id=SESSION))
    assert [message["text"] for message in reply["result"]["messages"]] == [content], reply
    rejected = socket.request(36, "work_export_start", dict(request, kind="copilot", session_id=SESSION))
    assert rejected.get("error") == {"code": "invalid_request"} and "result" not in rejected, rejected


def main(soda, cli):
    ssh.binary = str(soda)
    with TemporaryDirectory(prefix="soda-native-copilot-usage-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        home_a, home_b, work_a, work_b, override_a = (
            root / name for name in ("home-A", "home-B", "work-A", "work-B", "copilot-A")
        )
        for directory in (home_a, home_b, work_a, work_b, override_a):
            directory.mkdir(mode=0o700)
        checkpoint = line({"type": "session.usage_checkpoint", "data": {"totalPremiumRequests": 7}})
        aevents = record_file(override_a, "private conversation A",
                              usage_record(100, 21, 30, 10, 5, 100_000_000)
                              + usage_record(50, 9, 5, 5, 2, 50_000_000)
                              + checkpoint + usage_record(60, 3).rstrip("\n"))
        record_file(home_a / ".copilot", "wrong file", usage_record(333, 0))
        record_file(home_b / ".copilot", "private conversation B", usage_record(90, 7))
        env = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "TMPDIR": str(root)}

        bstate = root / "B"
        b, burl, btoken = stack.enter_context(ssh.server(bstate, dict(env, HOME=str(home_b)), work_b))
        bsock, bpane, brun, bw = workspace(stack, burl, btoken, work_b)
        bt = current_target(bpane, brun, bw)
        report(bsock, work_b, cli, bt, {"sessionId": SESSION})
        instance = json.loads((bstate / "bridge.json").read_text())["server_instance_id"]
        peer = ssh.Peer(root, bstate, instance)
        stack.callback(peer.close)
        astate = root / "A"
        ssh.catalog(astate, bstate)
        aenv = ssh.ssh_environment(root, dict(env, HOME=str(home_a), COPILOT_HOME=str(override_a)), peer)
        a, url, token = stack.enter_context(ssh.server(astate, aenv, work_a))
        _, apane, arun, aw = workspace(stack, url, token, work_a)
        at = current_target(apane, arun, aw)
        cookie = login(url, token)
        local = with_socket(url, cookie)
        stack.callback(local.socket.close)
        report(local, work_a, cli, at, {"session_id": SESSION})
        value = http_reply(url, cookie, at)
        assert ws_reply(local, 31, at) == value
        local_usage = verify(value, at, 180, 50, 100)
        assert local_usage["tokens"] == {
            "input": 100, "output": 30, "cache_read": 35, "cache_write": 15,
            "reasoning": 7, "total": 180,
        }
        assert local_usage["credits"] == {"unit": "aic", "amount": 0.15}
        assert local_usage["premium_requests"] == 7
        assert local_usage["updated_at"] == 1_795_237_200_000
        verify_conversation(local, at, "private conversation A")
        deny_scheduled_input(url, cookie, at)
        with aevents.open("a", encoding="utf-8") as appended:
            appended.write("\n")
        verify(http_reply(url, cookie, at), at, 243, 60, 100)
        verify(ws_reply(local, 37, at), at, 243, 60, 100)
        print("ok Copilot usage HTTP and local WS: AIC and checkpoint, one-time completed append", flush=True)

        remote, scope = open_scope(url, cookie, instance)
        stack.callback(remote.socket.close)
        bvalue = verify(ws_reply(remote, 40, bt), bt, 97, 90, 100)
        assert "credits" not in bvalue and "premium_requests" not in bvalue
        verify_conversation(remote, bt, "private conversation B")
        prepared, release = Event(), Event()
        pending = 43

        def hold_result(direction, kind, _channel, payload):
            if direction == "b" and kind == 11 and b'"id":43' in payload and b'"total":97' in payload:
                prepared.set()
                assert release.wait(8), "the isolated B response was left paused"

        peer.frame_hook = hold_result
        try:
            remote.send(1, json.dumps({"id": pending, "method": METHOD, "params": bt}).encode())
            assert prepared.wait(8), "B did not prepare the scoped Copilot usage result"
            peer.transports[-1].close()
        finally:
            release.set()
            peer.frame_hook = None
        closed_without_reply(remote, pending)
        fresh, renewed = open_scope(url, cookie, instance, scope["connection_id"])
        stack.callback(fresh.socket.close)
        observe_retired_scope(url, cookie, scope)
        assert renewed["connection_id"] != scope["connection_id"]
        assert verify(ws_reply(fresh, 44, bt), bt, 97, 90, 100) == bvalue
        verify(http_reply(url, cookie, at), at, 243, 60, 100)
        assert peer.executions >= 2 and not peer.errors, peer.errors
        ssh.stop_a(a)
        ssh.until(lambda: peer.done == peer.executions or peer.errors)
        assert not peer.errors, peer.errors
        ssh.stop_a(b)
        print("ok Copilot usage OpenSSH: same UUID is distinct A/B data, old scope did not receive B's number", flush=True)


if __name__ == "__main__":
    main(*(Path(path).resolve(strict=True) for path in sys.argv[1:]))
