"""Read and write fixed B memos from four live SDK operator PTYs."""
import hashlib
import json
from pathlib import Path
import uuid

import smoke_machine_ssh as ssh
from smoke_machine_operator import status_paths
from smoke_machine_operator_project_exec_a import (
    Pane, disconnect, launch_panes, record_attempt, run_fixture,
)
from smoke_machine_operator_project_exec_mcp import rpc, tool_value
from smoke_machine_operator_project_skill import install_engine

MEMO_BYTES = 256 * 1024


def wire(identifier, action, **fields):
    return rpc(identifier, "tools/call", {
        "name": "remote_work",
        "arguments": {"operation": "memory", "action": action, **fields},
    })


def call(pane, message, *, error=None, pid=None):
    attempt = record_attempt(pane.submit({"rpc": message}))
    reply = attempt["rpc"]
    assert reply["id"] == message["id"] and reply["jsonrpc"] == "2.0"
    if pid is not None:
        assert attempt["mcp_pid"] == pid
    if message["method"] == "ping":
        assert reply["result"] == {}
        return
    value = tool_value(reply, error=error is not None)
    if error == "invalid_arguments":
        assert value == {"error": error}, value
    elif error is not None:
        assert value == {"error": {"name": "ProjectMemoryError", "message": error}}, value
    return value


def version(text):
    return hashlib.sha256(text.encode()).hexdigest()


def read_note(pane, rpc_id, name, text):
    assert call(pane, wire(rpc_id, "read", name=name)) == {
        "name": name, "text": text, "content_version": version(text),
    }


def write_note(pane, rpc_id, name, text, **fields):
    assert call(pane, wire(rpc_id, "write", name=name, content=text, **fields)) == {
        "name": name, "content_version": version(text),
    }


def place_memo(project, origin, text):
    parent = project
    for part in (".soda", "agent-memory", origin):
        parent /= part
        parent.mkdir(mode=0o700, exist_ok=True)
    path = parent / "shared.md"
    path.write_text(text)
    path.chmod(0o600)
    return path


def sdk_query(root, sdk, query):
    trigger, output = status_paths(root)[sdk]
    output.unlink(missing_ok=True)
    temporary = trigger.with_suffix(".new")
    temporary.write_text(query)
    temporary.replace(trigger)
    ssh.until(output.is_file)
    value, = json.loads(output.read_text())
    return value


def followup(root, project, sdk, row):
    def launched():
        state = sdk_query(root, sdk, row["request_id"])
        assert state["state"] not in ("failed", "unknown"), state
        return state["state"] == "launched"

    ssh.until(launched)
    follow_name = f"memo-followup-{sdk}.md"
    (project / follow_name).write_text("Start another live operator in this project\n")
    next_row = sdk_query(root, sdk, json.dumps({
        "action": "request", "pane_id": row["pane_id"], "instance_id": row["instance_id"],
        "kind": "codex", "task_file": follow_name,
    }))
    assert next_row["state"] == "pending" and next_row["pane_id"] == row["pane_id"], next_row
    return next_row


def ordinary_pane(aurl, owner, root):
    directory = root / "ordinary-memo"
    directory.mkdir(mode=0o700)
    status, _, _ = ssh.http(aurl, "POST", "/api/v1/workspaces", {
        "cwd": str(directory), "shell": str(root / "bin" / "codex"),
    }, owner)
    assert status == 201
    ssh.until(lambda: list(directory.glob("exec-fixture-*-ready")))
    marker, = directory.glob("exec-fixture-*-ready")
    pane = str(uuid.UUID(marker.name.removeprefix("exec-fixture-").removesuffix("-ready")))
    call(Pane("ordinary", directory, {"pane_id": pane}), wire("ordinary", "read", name="shared.md"),
         error="stale_pane")


def exercise(aurl, atoken, astate, peer, workspace, rows, cwd):
    boot = json.loads((astate / "bridge.json").read_text())["server_instance_id"]
    owner, _, scope, _, connection = ssh.check_management(aurl, atoken, boot, peer.instance)
    root = cwd.parent.parent
    project = cwd.parent
    work = astate / "machine-work" / peer.instance / workspace
    sdks = ("rust", "node")
    originals = {sdk: rows[sdk][0] for sdk in sdks}
    assert originals["rust"]["pane_id"] != originals["node"]["pane_id"]
    b_notes = {sdk: place_memo(project, row["pane_id"], f"B {sdk} initial")
               for sdk, row in originals.items()}
    ordinary_pane(aurl, owner, root)
    first = launch_panes(aurl, owner, scope, connection, workspace, rows, work, sdks=sdks)
    for sdk, row in originals.items():
        rows[sdk].insert(0, followup(root, project, sdk, row))
    second = launch_panes(aurl, owner, scope, connection, workspace, rows, work, sdks=sdks)

    live = []
    a_notes = []
    for group in (first, second):
        for pane in group:
            marker = json.loads(Path(str(pane.prefix) + "-ready").read_text())
            starts = {key: ssh.process_start(pid) for key, pid in marker.items()}
            assert all(value is not None for value in starts.values())
            live.append((pane, marker, starts))
    for project_root in (work, work / "paired"):
        for sdk, row in originals.items():
            path = place_memo(project_root, row["pane_id"], f"A {project_root.name} {sdk}")
            a_notes.append((path, path.read_text()))

    for sdk, initial, another in zip(sdks, first, second):
        assert call(initial, wire(f"{sdk}-list", "list")) == {"entries": ["shared.md"]}
        read_note(initial, f"{sdk}-initial", "shared.md", f"B {sdk} initial")
        write_note(initial, f"{sdk}-update", "shared.md", f"B {sdk} updated",
                   version=version(f"B {sdk} initial"))
        read_note(another, f"{sdk}-shared", "shared.md", f"B {sdk} updated")
        write_note(another, f"{sdk}-empty", "empty.md", "")
        read_note(initial, f"{sdk}-read-empty", "empty.md", "")
        call(another, wire(f"{sdk}-stale", "write", name="shared.md", content="stale",
                           version=version(f"B {sdk} initial")), error="conflict")
        call(another, wire(f"{sdk}-override", "read", name="shared.md",
                           pane_id=originals["rust"]["pane_id"]), error="invalid_arguments")
        assert call(another, wire(f"{sdk}-list-again", "list")) == {"entries": ["empty.md", "shared.md"]}

    outside = root / "outside-memo.md"
    outside_text = "separate B file"
    outside.write_text(outside_text)
    outside_version = version(outside_text)
    outside_inode = outside.stat().st_ino
    link = b_notes["rust"].with_name("link.md")
    link.symlink_to(outside)
    call(first[0], wire("symlink-read", "read", name=link.name), error="invalid_request")
    call(second[0], wire("symlink-write", "write", name=link.name, content="replace",
                         version=outside_version), error="invalid_request")
    assert link.is_symlink() and link.readlink() == outside
    assert outside.stat().st_ino == outside_inode
    assert hashlib.sha256(outside.read_bytes()).hexdigest() == outside_version
    link.unlink()

    maximum = "\x1b" * MEMO_BYTES
    write_note(first[0], "maximum", "large.md", maximum)
    read_note(second[0], "maximum-shared", "large.md", maximum)
    call(second[0], wire("limit", "write", name="large.md", content=maximum + "x",
                         version=version(maximum)), error="invalid_arguments")
    read_note(first[0], "after-rejection", "large.md", maximum)
    assert all(b_notes[sdk].read_text() == f"B {sdk} updated" for sdk in sdks)
    assert not b_notes["node"].with_name("large.md").exists()
    assert b_notes["rust"].with_name("large.md").read_bytes() == maximum.encode()
    assert all(path.read_text() == expected for path, expected in a_notes)

    disconnect(aurl, owner, peer)
    for pane, marker, starts in live:
        pid = marker["mcp_pid"]
        call(pane, rpc("same-memo-stdio", "ping", {}), pid=pid)
        call(pane, wire("revoked-memo", "read", name="shared.md"), error="stale_pane", pid=pid)
        assert all(ssh.process_start(marker[key]) == expected for key, expected in starts.items())


if __name__ == "__main__":
    run_fixture(exercise, install=install_engine)
    print(json.dumps({
        "actual_open_ssh_project_memory_mcp": True,
        "sdk_ptys": ["rust", "node", "rust", "node"],
        "shared_origins": 2,
        "escaped_bytes": MEMO_BYTES,
        "revoked_same_live_ptys": 4,
        "symbolic_link_reads_and_writes_denied": 2,
    }))
