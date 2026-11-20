"""Read and write fixed B memos from four live SDK operator PTYs."""
import fcntl
import hashlib
import json
import os
from contextlib import contextmanager
from pathlib import Path
from threading import Event
import uuid

import smoke_machine_ssh as ssh
from smoke_machine_operator import private, raw_link, status_paths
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
    return result(message, record_attempt(pane.submit({"rpc": message})), error=error, pid=pid)


def result(message, attempt, *, error=None, pid=None):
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


@contextmanager
def probe_b_io(peer, workspace, row, project):
    # The two writes occupy A's two forwarding slots. A separate OpenSSH test
    # client lets the third request observe B's physical pool directly.
    env = {"HOME": str(peer.root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
    text = "B physical I/O probe"
    note = place_memo(project, row["pane_id"], text)
    with raw_link(peer, env, peer.root) as link:
        realm = link.realm()["realm_id"]
        scope = {"workspace_id": workspace, "request_id": row["request_id"]}
        claim = private(link, realm, dict(scope, action="claim"), 200)["claim"]
        location = {key: str(uuid.uuid4()) for key in ("workspace_id", "tab_id", "pane_id", "run_id")}
        finish = dict(scope, action="finish", claim=claim,
                      result={"state": "launched", "location": location})
        assert private(link, realm, finish, 200) == dict(scope, action="finish")
        scope["run_id"] = location["run_id"]

        def read():
            request = dict(scope, action="read", name=note.name, operation_id=str(uuid.uuid4()))
            response = link.http(realm, "/api/v1/internal/work/operator-project-memory/observe",
                                 "POST", dict(request, claim=claim), kind="operator-requests")
            headers, separator, body = response.partition(b"\r\n\r\n")
            assert separator
            code = int(headers.split(b" ", 2)[1])
            assert code in (200, 503), code
            if code == 200:
                assert json.loads(body) == dict(request, result={"ok": {
                    "name": note.name, "text": text, "content_version": version(text),
                }})
            return code

        yield read


def competing_writes(peer, first, second, path, probe, *, current=None):
    name = path.name
    fields = {"version": version(current)} if current is not None else {}
    action = "create" if current is None else "update"
    contenders = [
        (pane, wire(rpc_id, "write", name=name, content=content, **fields), content)
        for pane, rpc_id, content in (
            (first, f"compete-{action}-first", f"first {action} candidate"),
            (second, f"compete-{action}-second", f"second {action} candidate"),
        )
    ]
    write_channels = set()

    def observe(direction, kind, channel, payload):
        if direction == "a" and kind == 11 and payload.startswith(
            b"POST /api/v1/internal/work/operator-project-memory/write "
        ):
            write_channels.add(channel)

    directory = path.parent
    baseline = pinned_count(peer.server_pid, directory)
    submitted = []
    with hold_origin_write(directory), inspect_frames(peer, observe):
        for pane, message, content in contenders:
            submitted.append((message, pane.submit({"rpc": message}), content))
            if len(submitted) == 1:
                ssh.until(lambda: len(write_channels) == 1
                          and pinned_count(peer.server_pid, directory) > baseline, 3)
                assert probe() == 200
        ssh.until(lambda: len(write_channels) == 2, 3)
        # The probe takes the same B I/O pool, without the write-body permit.
        ssh.until(lambda: probe() == 503, 2)
        assert all(not pending.with_suffix(".result").exists()
                   for _, pending, _ in submitted)
    won = []
    for message, pending, content in submitted:
        attempt = record_attempt(pending)
        if attempt["rpc"]["result"]["isError"]:
            result(message, attempt, error="conflict")
        else:
            assert result(message, attempt) == {"name": name, "content_version": version(content)}
            won.append(content)
    survivor, = won
    assert path.read_text() == survivor
    read_note(second, "compete-readback", name, survivor)
    assert probe() == 200
    return survivor


def pinned_count(server, directory):
    total = 0
    for fd in (Path("/proc") / str(server) / "fd").iterdir():
        try:
            if fd.readlink() == directory:
                total += 1
        except FileNotFoundError:
            continue
    return total


@contextmanager
def hold_origin_write(directory):
    lease = directory.parent / ".pending" / (directory.name + ".lock")
    with os.fdopen(os.open(lease, os.O_RDWR | os.O_CREAT | os.O_EXCL, 0o600), "wb") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        try:
            yield
        finally:
            lease.unlink()


def replace_pinned_area(pane, active, server_pid):
    directory = active.parent
    old = active.read_text()
    old_inode = active.stat().st_ino
    moved = directory.with_name(directory.name + "-displaced")
    with hold_origin_write(directory):
        request = wire("replace-area", "write", name=active.name, content="must not be placed",
                       version=version(old))
        pending = pane.submit({"rpc": request})
        ssh.until(lambda: pinned_count(server_pid, directory) > 0, 3)
        directory.rename(moved)
        directory.mkdir(mode=0o700)
        active.write_text(old)
        active.chmod(0o600)
        replacement_inode = active.stat().st_ino
        assert replacement_inode != old_inode
    result(request, record_attempt(pending), error="conflict")
    for path, inode in ((active, replacement_inode), (moved / active.name, old_inode)):
        assert path.read_text() == old and path.stat().st_ino == inode
    read_note(pane, "new-area-after-rejection", active.name, old)


@contextmanager
def inspect_frames(peer, observe):
    assert peer.frame_hook is None
    peer.frame_hook = observe
    try:
        yield
    finally:
        peer.frame_hook = None


def lose_write_reply(peer, pane, path):
    old = path.read_text()
    old_inode = path.stat().st_ino
    new = f"committed without receipt for {pane.sdk}"
    written = Event()
    release = Event()
    request_channel = None
    requests = 0

    def observe(direction, kind, channel, payload):
        nonlocal request_channel, requests
        if direction == "a" and kind == 11 and payload.startswith(
            b"POST /api/v1/internal/work/operator-project-memory/write "
        ):
            requests += 1
            request_channel = channel
        if direction == "b" and kind == 11 and channel == request_channel and not written.is_set():
            written.set()
            assert release.wait(15), "release of delayed OpenSSH reply"

    request = wire("known-lost-result", "write", name=path.name, content=new, version=version(old))
    with inspect_frames(peer, observe):
        pending = pane.submit({"rpc": request})
        try:
            assert written.wait(5), "actual reply reached the system OpenSSH relay"
            inode = path.stat().st_ino
            assert path.read_text() == new and inode != old_inode
            result(request, record_attempt(pending), error="outcome_unknown")
        finally:
            release.set()
        read_note(pane, "after-correlated-reply-loss", path.name, new)
        assert requests == 1, "saving must not be replayed after unconfirmed publication"
        assert path.stat().st_ino == inode
    return new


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

    contested_origins = {row["pane_id"] for row in originals.values()}
    probe_row = next(row for row in rows["rust"] if row["pane_id"] not in contested_origins)
    with probe_b_io(peer, workspace, probe_row, project) as probe:
        for sdk, initial, another in zip(sdks, first, second):
            competing = b_notes[sdk].with_name("competing.md")
            current = competing_writes(peer, initial, another, competing, probe)
            competing_writes(peer, initial, another, competing, probe, current=current)
            replace_pinned_area(initial, b_notes[sdk], peer.server_pid)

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
                         version=version(maximum)), error="resource_limit")
    read_note(first[0], "after-rejection", "large.md", maximum)
    assert all(b_notes[sdk].read_text() == f"B {sdk} updated" for sdk in sdks)
    for sdk, pane in zip(sdks, first):
        lose_write_reply(peer, pane, b_notes[sdk])
    assert not b_notes["node"].with_name("large.md").exists()
    assert b_notes["rust"].with_name("large.md").read_bytes() == maximum.encode()
    assert all(path.read_text() == expected for path, expected in a_notes)

    disconnect(aurl, owner, peer)
    for pane, marker, starts in live:
        pid = marker["mcp_pid"]
        call(pane, rpc("same-memo-stdio", "ping", {}), pid=pid)
        call(pane, wire("revoked-memo", "read", name="shared.md"), error="stale_pane", pid=pid)
        assert all(ssh.process_start(marker[key]) == expected for key, expected in starts.items())


def exercise_logout(aurl, atoken, astate, peer, workspace, rows, cwd):
    boot = json.loads((astate / "bridge.json").read_text())["server_instance_id"]
    owner, _, scope, _, connection = ssh.check_management(aurl, atoken, boot, peer.instance)
    root = cwd.parent.parent
    work = astate / "machine-work" / peer.instance / workspace
    rust_origin = rows["rust"][0]["pane_id"]
    node_origin = rows["node"][0]["pane_id"]
    large = "\x1b" * MEMO_BYTES
    rust = place_memo(cwd.parent, rust_origin, large)
    node = place_memo(cwd.parent, node_origin, "unchanged after unsent request")
    inode = node.stat().st_ino
    reader, writer = launch_panes(aurl, owner, scope, connection, workspace, rows, work,
                                  sdks=("rust", "node"))

    marker = root / "read-partially-published"
    reading = wire("partial-after-logout", "read", name=rust.name)
    pending_read = reader.submit({"rpc": reading, "pause_pane_publication": str(marker)})
    ssh.until(marker.is_file, 10)
    queued_bytes = json.loads(marker.read_text())["queued"]

    opening = set()
    sent = set()
    arrived = Event()
    release = Event()

    def observe(direction, kind, channel, payload):
        if direction == "a" and kind == 9 and json.loads(payload)["kind"] == "operator-requests":
            opening.add(channel)
        if direction == "a" and kind == 11 and channel in opening:
            sent.add(channel)
        if direction == "b" and kind == 10 and channel in opening and not arrived.is_set():
            arrived.set()
            assert release.wait(12), "release of withheld OpenSSH channel acknowledgement"

    writing = wire("not-sent-before-logout", "write", name=node.name, content="never placed",
                   version=version(node.read_text()))
    with inspect_frames(peer, observe):
        pending_write = writer.submit({"rpc": writing})
        try:
            assert arrived.wait(5), "actual remote channel acknowledgement was withheld"
            code, _, logged_out = ssh.http(aurl, "POST", "/api/v1/logout", cookie=owner)
            assert code == 200 and logged_out["authenticated"] is False
            Path(str(marker) + "-release").touch()
            result(writing, record_attempt(pending_write), error="unauthorized")
            attempt = record_attempt(pending_read)
            result(reading, attempt, error="project memory reply is invalid")
            assert attempt["published"] == attempt["queued"] == queued_bytes
            assert node.read_text() == "unchanged after unsent request"
            assert node.stat().st_ino == inode and not sent
        finally:
            release.set()
            Path(str(marker) + "-release").touch()



if __name__ == "__main__":
    run_fixture(exercise, install=install_engine)
    run_fixture(exercise_logout, install=install_engine)
    print(json.dumps({
        "actual_open_ssh_project_memory_mcp": True,
        "sdk_ptys": ["rust", "node", "rust", "node"],
        "shared_origins": 2,
        "escaped_bytes": MEMO_BYTES,
        "revoked_same_live_ptys": 4,
        "symbolic_link_reads_and_writes_denied": 2,
        "competing_create_or_update": 4,
        "both_competitors_physically_pending": 4,
        "b_io_probe_statuses": [200, 503, 200],
        "physical_area_substitutions": 2,
        "lost_ssh_replies_read_back_once": 2,
        "known_unsent_ssh_request": 1,
        "logout_during_local_publication_after_ssh": 1,
    }))
