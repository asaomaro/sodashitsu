"""Exercise MCP in four actual operator PTYs over the real OpenSSH route."""

import json
from pathlib import Path
import time
import uuid

import smoke_machine_ssh as ssh
from smoke_machine_operator_project_exec import gone
from smoke_machine_operator_project_exec_a import (
    Pane, check_reaped, disconnect, expected_output, launch_panes,
    record_attempt, run_fixture, shell_script,
)

PROTOCOL = "2025-11-25"
FIXTURE_FILE = "paired/docs/task.md"
FILE_TEXT = "Bの作業メモ\nFixture [Needle] from B\n"
SEARCH_TEXT = "Fixture [Needle]"


def rpc(identifier, method, params):
    return {"jsonrpc": "2.0", "id": identifier, "method": method, "params": params}


def tool(identifier, identity, action, **fields):
    return rpc(identifier, "tools/call", {
        "name": "remote_work",
        "arguments": {"operation": "exec", "action": action, "exec_id": identity, **fields},
    })


def start(identifier, identity, script, timeout=35_000):
    return tool(identifier, identity, "start", command=script, cwd="paired", timeout_ms=timeout)


def file_request(identifier, action, **fields):
    return rpc(identifier, "tools/call", {
        "name": "remote_work",
        "arguments": {"operation": "file", "action": action, **fields},
    })


def mcp(pane, *messages, discard=False):
    initialize = rpc("initialize-fixture", "initialize", {
        "protocolVersion": PROTOCOL, "capabilities": {},
        "clientInfo": {"name": "pty-fixture", "version": "1"},
    })
    initialized = {"jsonrpc": "2.0", "method": "notifications/initialized"}
    attempt = record_attempt(pane.submit({
        "mcp": [initialize, initialized, *messages],
        "discard_mcp_receipt": discard,
    }))
    replies = [json.loads(line) for line in attempt["stdout"].splitlines()]
    assert replies and replies[0]["id"] == initialize["id"], attempt
    assert replies[0]["result"]["protocolVersion"] == PROTOCOL
    assert replies[0]["result"]["capabilities"] == {"tools": {}}
    assert all(reply["jsonrpc"] == "2.0" for reply in replies)
    if discard:
        assert attempt["code"] == 1
        assert json.loads(attempt["stderr"])["error"]["name"] == "IOError"
        assert len(replies) == 1
    else:
        assert attempt["code"] == 0 and not attempt["stderr"], attempt
        assert [reply["id"] for reply in replies[1:]] == [m["id"] for m in messages if "id" in m]
    return replies[1:]


def tool_value(reply, error=False):
    result = reply["result"]
    assert result["isError"] is error and len(result["content"]) == 1, result
    assert result["content"][0]["type"] == "text"
    return json.loads(result["content"][0]["text"])


def execution(reply, identity, error=False):
    value = tool_value(reply, error)
    assert set(value) == {"exec_id", "result"} and value["exec_id"] == identity, value
    return value["result"]


def current(pane, identity):
    (reply,) = mcp(pane, tool(99, identity, "status"))
    return execution(reply, identity)


def terminal(pane, identity, want, expected):
    def observed():
        state = current(pane, identity)
        if state["status"] == "accepted":
            return False
        assert state["status"] == want and state["output"] == expected, state
        if want == "exited":
            assert state["code"] == 0
        return True

    ssh.until(observed)


def normal_pane(aurl, owner, root, cwd, engine="codex"):
    directory = root / "ordinary"
    directory.mkdir(mode=0o700)
    status, _, _ = ssh.http(aurl, "POST", "/api/v1/workspaces", {
        "cwd": str(directory), "shell": str(root / "bin" / engine),
    }, owner)
    assert status == 201
    ssh.until(lambda: list(directory.glob("exec-fixture-*-ready")))
    marker, = directory.glob("exec-fixture-*-ready")
    pane_id = str(uuid.UUID(marker.name.removeprefix("exec-fixture-").removesuffix("-ready")))
    pane = Pane("ordinary", directory, {"pane_id": pane_id})
    identity = str(uuid.uuid4())
    refused, file_refused = mcp(
        pane, start(1, identity, "/usr/bin/touch ordinary.effect"),
        file_request("ordinary-file", "read", path=FIXTURE_FILE),
    )
    assert execution(refused, identity, error=True) == {"status": "not_sent", "error": "stale_pane"}
    assert not (cwd / "ordinary.effect").exists() and not (directory / "paired/ordinary.effect").exists()
    assert tool_value(file_refused, error=True) == {
        "error": {"name": "ProjectReadError", "message": "stale_pane"},
    }


def verify_file_observation(pane, outside):
    def cli(*arguments):
        value = record_attempt(pane.submit({"file": arguments}))
        assert value["code"] == 0 and not value["stderr"], value
        assert len(value["stdout"].splitlines()) == 1
        return json.loads(value["stdout"])

    read, listing, found, traversal, absolute, substituted, redirected = mcp(
        pane,
        file_request("read", "read", path=FIXTURE_FILE),
        file_request("list", "list", path="paired/docs"),
        file_request("search", "search", query=SEARCH_TEXT),
        file_request("parent", "read", path="../adjacent/secret.txt"),
        file_request("absolute", "read", path=str(outside)),
        file_request("foreign", "read", path=FIXTURE_FILE, claim="unsupported"),
        file_request("redirect", "read", path=FIXTURE_FILE, machine_id=str(uuid.uuid4())),
    )
    assert tool_value(read) == cli("read", "--path", FIXTURE_FILE) == {
        "path": FIXTURE_FILE, "text": FILE_TEXT,
    }
    directory = tool_value(listing)
    assert directory == cli("list", "--path", "paired/docs")
    assert directory["path"] == "paired/docs"
    assert [(item["name"], item["kind"]) for item in directory["entries"]] == [
        ("only-in-b.txt", "file"), ("task.md", "file"),
    ]
    assert not directory["limited"]
    search = tool_value(found)
    assert search == cli("search", "--query", SEARCH_TEXT)
    assert not search["limited"] and len(search["matches"]) == 1, search
    match = search["matches"][0]
    assert match["path"] == FIXTURE_FILE and match["line"] == 2, match
    assert "from B" in match["snippet"]
    for rejected in (traversal, absolute, substituted, redirected):
        assert tool_value(rejected, error=True) == {"error": "invalid_arguments"}


def lost_response(pane, foreign, cwd):
    prefix = "lost-mcp-" + pane.sdk
    identity = str(uuid.uuid4())
    script = (f"printf x >> {prefix}.effect; printf '%s' \"$$\" > {prefix}.pid; "
              f"/usr/bin/touch {prefix}.ready; "
              f"while [ ! -f {prefix}.release ]; do /bin/sleep .04; done; "
              "/bin/cat site; printf warning >&2")
    mcp(pane, start(7, identity, script), discard=True)
    ssh.until(lambda: (cwd / f"{prefix}.ready").is_file())
    pid = int((cwd / f"{prefix}.pid").read_text())
    assert not gone(pid)

    wrong_status, wrong_cancel = mcp(
        foreign, tool(8, identity, "status"), tool(9, identity, "cancel"),
    )
    assert execution(wrong_status, identity, error=True) == {"status": "rejected", "error": "not_found"}
    assert execution(wrong_cancel, identity, error=True) == {"status": "outcome_unknown"}
    assert current(pane, identity) == {"status": "accepted"} and not gone(pid)

    (cwd / f"{prefix}.release").touch()
    terminal(pane, identity, "exited", expected_output("B", "warning"))
    assert (cwd / f"{prefix}.effect").read_bytes() == b"x"
    assert gone(pid)


def stop(pane, cwd):
    prefix = "stop-mcp-" + pane.sdk
    identity = str(uuid.uuid4())
    listing, accepted, status = mcp(
        pane,
        rpc("list", "tools/list", {}),
        start(10, identity, shell_script(prefix, hold=80)),
        {"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 10}},
        tool(11, identity, "status"),
    )
    assert [item["name"] for item in listing["result"]["tools"]] == ["remote_work"]
    assert execution(accepted, identity) == execution(status, identity) == {"status": "accepted"}
    ssh.until(lambda: (cwd / f"{prefix}.ready").is_file())
    assert not gone(int((cwd / f"{prefix}.pid").read_text()))
    (reply,) = mcp(pane, tool(12, identity, "cancel"))
    assert execution(reply, identity)["status"] in ("accepted", "cancelled")
    terminal(pane, identity, "cancelled", expected_output("started", "error"))
    check_reaped(cwd, prefix)


def disconnect_running(aurl, owner, peer, panes, cwd):
    live = []
    earliest_expiry = time.monotonic() + 60
    for pane in panes:
        prefix = "disconnected-mcp-" + pane.sdk
        identity = str(uuid.uuid4())
        (reply,) = mcp(pane, start(23, identity, shell_script(prefix, hold=90), 60_000))
        assert execution(reply, identity) == {"status": "accepted"}
        ssh.until(lambda: (cwd / f"{prefix}.ready").is_file())
        live.append((pane, identity, prefix))
    assert all(not gone(int((cwd / f"{prefix}.pid").read_text())) for _, _, prefix in live)
    disconnect(aurl, owner, peer)
    ssh.until(lambda: all(gone(int((cwd / f"{prefix}.pid").read_text()))
                          for _, _, prefix in live), 6)
    assert time.monotonic() < earliest_expiry
    for pane, identity, prefix in live:
        check_reaped(cwd, prefix)
        fresh = str(uuid.uuid4())
        forbidden = f"{prefix}.new"
        old, refused, file_refused = mcp(
            pane, tool(30, identity, "status"),
            start(31, fresh, f"/usr/bin/touch {forbidden}"),
            file_request("old-file", "search", query=SEARCH_TEXT),
        )
        assert execution(old, identity, error=True) == {"status": "rejected", "error": "stale_pane"}
        assert execution(refused, fresh, error=True) == {"status": "not_sent", "error": "stale_pane"}
        assert not (cwd / forbidden).exists()
        assert tool_value(file_refused, error=True) == {
            "error": {"name": "ProjectReadError", "message": "stale_pane"},
        }


def exercise(aurl, atoken, astate, peer, workspace, rows, cwd):
    boot = json.loads((astate / "bridge.json").read_text())["server_instance_id"]
    owner, _, scope, _, connection = ssh.check_management(aurl, atoken, boot, peer.instance)
    (cwd / "docs").mkdir()
    (cwd / "docs/task.md").write_text(FILE_TEXT)
    (cwd / "docs/only-in-b.txt").touch()
    outside = cwd.parent.parent / "adjacent" / "secret.txt"
    outside.parent.mkdir()
    outside.write_text(f"{SEARCH_TEXT} from adjacent B\n")
    normal_pane(aurl, owner, cwd.parent.parent, cwd)
    work = astate / "machine-work" / peer.instance / workspace
    panes = launch_panes(aurl, owner, scope, connection, workspace, rows, work)
    for local_root, label in ((work, "A project"), (work / "paired", "A client cwd")):
        local_file = local_root / FIXTURE_FILE
        local_file.parent.mkdir(parents=True, exist_ok=True)
        local_file.write_text(f"{SEARCH_TEXT} from {label}\n")
        local_file.with_name("only-in-a.txt").touch()
    for pane in panes[:2]:
        verify_file_observation(pane, outside)
    for pane, foreign in ((panes[0], panes[1]), (panes[1], panes[0])):
        lost_response(pane, foreign, cwd)
    for pane in panes[2:]:
        stop(pane, cwd)
    assert (work / "paired/site").read_text() == "A"
    assert not any((work / "paired").glob("lost-mcp-*.effect"))
    disconnect_running(aurl, owner, peer, panes[2:], cwd)


if __name__ == "__main__":
    run_fixture(exercise)
    print(json.dumps({
        "actual_open_ssh_project_exec_mcp": True,
        "sdk_ptys": ["rust", "node", "rust", "node"],
        "ordinary_pane_denied": True,
        "different_operator_cannot_observe_or_stop": 2,
        "lost_stdout_and_eof_keep_one_live_job": 2,
        "cancel_notification_keeps_running_then_explicit_cancel_reaps": 2,
        "disconnect_reaps_before_deadline_and_old_pty_denies": 2,
        "file_observations_match_cli_and_exclude_other_roots": 2,
        "ordinary_and_revoked_panes_refuse_file_output": True,
    }))
