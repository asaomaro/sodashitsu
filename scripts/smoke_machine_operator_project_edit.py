"""Exercise B's editing routes over system OpenSSH in isolated state."""

import hashlib
import json
from pathlib import Path
import signal
import sys
import tempfile
import uuid

from smoke_machine_operator import login, private, raw_link, seed
import smoke_machine_ssh as ssh

BASE = "/api/v1/internal/work/operator-project-file-edit/"
TEXT_BYTES = 512 * 1024


def call(bridge, realm, kind, payload, expected=200, *, channel_kind="operator-requests"):
    budget = TEXT_BYTES * 6 + 16 * 1024 + 8192 if kind == "read" else 24 * 1024
    reply = bridge.http(realm, BASE + kind, "POST", payload, kind=channel_kind, max_reply=budget)
    headers, divider, body = reply.partition(b"\r\n\r\n")
    assert divider and headers.split(b" ", 2)[1] == str(expected).encode(), headers
    assert b"cache-control: no-store" in headers.lower() and b"set-cookie" not in headers.lower()
    value = json.loads(body)
    if expected == 200:
        assert all(value[name] == payload[name] for name in ("workspace_id", "request_id", "run_id"))
        assert "claim" not in value
    return value


def launch(bridge, realm, workspace_id, row):
    origin = {"workspace_id": workspace_id, "request_id": row["request_id"]}
    claimed = private(bridge, realm, dict(origin, action="claim"), 200)
    location = {key: str(uuid.uuid4()) for key in ("workspace_id", "tab_id", "pane_id", "run_id")}
    finish = dict(origin, action="finish", claim=claimed["claim"],
                  result={"state": "launched", "location": location})
    assert private(bridge, realm, finish, 200) == dict(origin, action="finish")
    return dict(origin, claim=claimed["claim"], run_id=location["run_id"])


def issue(bridge, realm_id, scope, project, current, body):
    request = dict(scope, path=current, read_id=str(uuid.uuid4()))
    reply = call(bridge, realm_id, "read", request)
    expected_version = hashlib.sha256(body.encode()).hexdigest()
    assert reply["path"] == current and reply["read_id"] == request["read_id"]
    assert reply["text"] == body and reply["version"] == expected_version
    assert project.joinpath(current).read_bytes() == body.encode()
    return dict(scope, path=current, document_id=reply["document_id"]), expected_version


def terminal(bridge, realm_id, document):
    settled = None

    def finished():
        nonlocal settled
        settled = call(bridge, realm_id, "status", document)["status"]
        return settled["state"] in ("saved", "failed", "cancelled", "unknown")

    ssh.until(finished, timeout=8)
    return settled


def exercise(bridge, realm_id, other, scope, project, kind):
    name = f"edit-{kind}.txt"
    original, edited = (("\x01" * TEXT_BYTES, "\x02" * TEXT_BYTES) if kind == "rust"
                        else ("original\n", "日本語の編集\r\n"))
    target = project / name
    target.write_bytes(original.encode())
    document, version = issue(bridge, realm_id, scope, project, name, original)
    assert uuid.UUID(document["document_id"]).int
    proposal = dict(document, version=version, text=edited)
    call(bridge, realm_id, "status", document, 404, channel_kind="http")
    call(bridge, other, "status", document, 404)
    call(bridge, realm_id, "status", dict(document, path="unrelated.txt"), 404)
    call(bridge, realm_id, "status", dict(document, run_id=str(uuid.uuid4())), 404)
    call(bridge, realm_id, "save", dict(proposal, version="0" * 64), 409)
    if kind == "rust":
        call(bridge, realm_id, "save", dict(proposal, text=edited + "\x02"), 413)
    assert call(bridge, realm_id, "status", document)["status"]["state"] == "idle"
    assert target.read_bytes() == original.encode()
    channel = bridge.begin_http(realm_id, BASE + "save", "POST", proposal, kind="operator-requests")
    ssh.until(lambda: target.read_bytes() == edited.encode())
    unobserved = bridge.finish_http(channel, max_reply=24 * 1024)
    assert unobserved.startswith(b"HTTP/1.1 200")
    saved = terminal(bridge, realm_id, document)
    assert saved == {
        "document_id": document["document_id"], "path": name, "state": "saved", "effect": "replaced",
        "cleanup_incomplete": False, "error": None, "version": hashlib.sha256(edited.encode()).hexdigest(),
    }
    assert target.read_bytes() == edited.encode()
    target.write_bytes(b"external after saving")
    assert call(bridge, realm_id, "save", proposal)["status"] == saved
    call(bridge, realm_id, "save", dict(proposal, text="different after saving"), 409)
    assert target.read_bytes() == b"external after saving"

    latest, fresh_version = issue(bridge, realm_id, scope, project, name, "external after saving")
    assert latest["document_id"] != document["document_id"]
    replacement = target.with_suffix(".replacement")
    replacement.write_bytes(target.read_bytes())
    replacement.replace(target)
    assert call(bridge, realm_id, "save", dict(latest, version=fresh_version, text="stale draft"))[
        "status"
    ]["state"] == "queued"
    conflict = terminal(bridge, realm_id, latest)
    assert (conflict["state"], conflict["effect"], conflict["error"]) == (
        "failed", "none", "file_changed",
    )
    assert target.read_bytes() == b"external after saving"
    assert not any(item.name.startswith(".soda-tmp-") for item in project.iterdir())
    return len(edited.encode())


def main():
    soda, rust, node = (str(Path(item).resolve(strict=True)) for item in sys.argv[1:])
    ssh.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-ssh-project-edit-") as temporary:
        root = Path(temporary)
        env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
        project = root / "project"
        project.mkdir(mode=0o700)
        (project / "task.md").write_text("isolated edit fixture")
        state = root / "B"
        workspace, rows, token = seed(state, env, root, project, rust, node, observe=True)
        with ssh.server(state, env, root) as (server, url, restart_token):
            assert restart_token is None
            ssh.until(lambda: all(path.is_file() for path in rows.values()))
            instance = json.loads((state / "bridge.json").read_text())["server_instance_id"]
            peer = ssh.Peer(root, state, instance)
            try:
                cookie = login(url, token)
                assert ssh.http(url, "POST", BASE + "read", {}, cookie)[0] == 404
                with raw_link(peer, env, root) as bridge:
                    realm_id = bridge.realm()["realm_id"]
                    other = bridge.realm()["realm_id"]
                    sizes = {}
                    for kind in ("rust", "node"):
                        row = json.loads(rows[kind].read_text())[0]
                        scope = launch(bridge, realm_id, workspace, row)
                        sizes[kind] = exercise(bridge, realm_id, other, scope, project, kind)
                ssh.until(lambda: peer.done == peer.executions or peer.errors)
                assert not peer.errors and peer.executions == 1
            finally:
                peer.close()
            server.send_signal(signal.SIGTERM)
            assert server.wait(timeout=15) == 0 and server.stderr.read() == b""
    print(json.dumps({
        "actual_open_ssh_project_edit_b": True,
        "saved_bytes": sizes,
        "foreign_and_public_routes_denied": True,
        "same_content_replacement_rejected": True,
        "exact_duplicate_observes_existing_result": True,
        "oversized_input_denied": True,
        "saved_before_reading_acceptance": True,
    }))


if __name__ == "__main__":
    main()
