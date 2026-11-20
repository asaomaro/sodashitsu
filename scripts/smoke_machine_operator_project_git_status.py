"""Inspect B's fixed Git project over the operator channel and system OpenSSH."""

import json
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import uuid

from smoke_machine_operator import login, raw_link, seed
from smoke_machine_operator_project_edit import launch
import smoke_machine_ssh as ssh


PATH = "/api/v1/internal/work/operator-project-git-status"
NORMAL = "/api/v1/files/git-status"
GIT_REPLY_BYTES = 3 * 1024 * 1024
REQUEST_BYTES = 4 * 1024


def git(root, env, *args):
    completed = subprocess.run(
        ["/usr/bin/git", "-C", str(root), "-c", "user.name=Fixture",
         "-c", "user.email=fixture@invalid.example", *args],
        env=env, capture_output=True, check=True, timeout=8,
    )
    return completed.stdout


def query(bridge, realm, request, expected=200, *, kind="operator-requests", method="POST"):
    reply = bridge.http(realm, PATH, method, request, kind=kind,
                        max_reply=GIT_REPLY_BYTES + 8192)
    headers, divider, body = reply.partition(b"\r\n\r\n")
    assert divider and headers.split(b" ", 2)[1] == str(expected).encode(), headers
    assert b"set-cookie" not in headers.lower()
    value = json.loads(body)
    if expected != 200:
        assert set(value) == {"error"}
        return None
    assert b"cache-control: no-store" in headers.lower()
    assert set(value) == {"workspace_id", "request_id", "run_id", "read_id", "result"}
    for key in ("workspace_id", "request_id", "run_id", "read_id"):
        assert value[key] == request[key]
    return value["result"]


def seed_repository(root, env):
    repository = root / "repository"
    project = repository / "project"
    project.mkdir(parents=True, mode=0o700)
    git(repository, env, "init", "-b", "main")
    (project / "task.md").write_text("isolated git-status fixture")
    (project / "tracked.md").write_text("old data")
    (repository / "outside.md").write_text("old adjacent data")
    git(repository, env, "add", "--", "project/task.md", "project/tracked.md", "outside.md")
    git(repository, env, "commit", "-m", "initial state")
    (project / "tracked.md").write_text("working tree")
    (project / "staged.md").write_text("staged contents")
    git(repository, env, "add", "--", "project/staged.md")
    (project / "untracked.txt").write_text("untracked contents")
    (repository / "outside.md").write_text("adjacent change")
    return repository, project


def check_changes(result):
    assert result["status"] == "changes"
    paths = {(row["path"], row["status"]) for row in result["files"]}
    assert len(result["files"]) == len(paths) == 3
    assert paths == {("staged.md", "A "), ("tracked.md", " M"), ("untracked.txt", "??")}


def main():
    soda, rust, node = (str(Path(item).resolve(strict=True)) for item in sys.argv[1:])
    ssh.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-ssh-git-status-") as temporary:
        root = Path(temporary)
        env = {
            "HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8",
            "GIT_CONFIG_NOSYSTEM": "1",
        }
        repository, project = seed_repository(root, env)
        original_index = (repository / ".git/index").read_bytes()
        original_head = git(repository, env, "rev-parse", "HEAD")
        state = root / "B"
        workspace, rows, token = seed(state, env, root, project, rust, node, observe=True)
        with ssh.server(state, env, root) as (server, url, restart_token):
            assert restart_token is None
            ssh.until(lambda: all(path.is_file() for path in rows.values()))
            instance = json.loads((state / "bridge.json").read_text())["server_instance_id"]
            peer = ssh.Peer(root, state, instance)
            try:
                cookie = login(url, token)
                assert ssh.http(url, "POST", PATH, {}, cookie)[0] == 404
                status, _, ordinary = ssh.http(url, "POST", NORMAL, {"workspace_id": workspace}, cookie)
                assert status == 200
                check_changes(ordinary)
                with raw_link(peer, env, root) as bridge:
                    realm = bridge.realm()["realm_id"]
                    foreign = bridge.realm()["realm_id"]
                    scopes = []
                    for kind in ("rust", "node"):
                        row = json.loads(rows[kind].read_text())[0]
                        scope = launch(bridge, realm, workspace, row)
                        request = dict(scope, read_id=str(uuid.uuid4()))
                        result = query(bridge, realm, request)
                        check_changes(result)
                        assert result["files"] == ordinary["files"]
                        query(bridge, foreign, request, 404)
                        query(bridge, realm, request, 404, kind="http")
                        query(bridge, realm, request, 404, method="GET")
                        query(bridge, realm, dict(request, args=["status"]), 400)
                        query(bridge, realm, dict(request, run_id=str(uuid.uuid4())), 404)
                        query(bridge, realm, dict(request, claim="0" * 63 + "1"), 404)
                        scopes.append(request)
                    query(bridge, realm, dict(scopes[0], path="x" * REQUEST_BYTES), 413)
                    moved = project.with_name("previous-project")
                    project.rename(moved)
                    try:
                        project.mkdir(mode=0o700)
                        query(bridge, realm, scopes[0], 409)
                    finally:
                        project.rmdir()
                        moved.rename(project)
                    query(bridge, realm, scopes[0], 404)
                ssh.until(lambda: peer.done == peer.executions or peer.errors)
                assert not peer.errors and peer.executions == 1
            finally:
                peer.close()
            server.send_signal(signal.SIGTERM)
            assert server.wait(timeout=15) == 0 and server.stderr.read() == b""
        assert (repository / ".git/index").read_bytes() == original_index
        assert git(repository, env, "rev-parse", "HEAD") == original_head
        assert not (repository / ".git/index.lock").exists()
    print(json.dumps({
        "actual_open_ssh_project_git_status_b": True, "sdk_runs": ["rust", "node"],
        "relative_changes": 3, "adjacent_changes_excluded": True, "ordinary_git_equal": True,
        "public_generic_and_foreign_denied": True, "method_and_arguments_denied": True,
        "oversized_input_denied": True, "replacement_and_restored_request_denied": True,
        "index_and_head_preserved": True,
    }))


if __name__ == "__main__":
    main()
