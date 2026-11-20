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
DIFF = "/api/v1/internal/work/operator-project-git-worktree-diff"
NORMAL_DIFF = "/api/v1/files/git-worktree-diff"
HISTORY = "/api/v1/internal/work/operator-project-git-history"
NORMAL_HISTORY = "/api/v1/files/git-history"
COMMIT_DIFF = "/api/v1/internal/work/operator-project-git-commit-diff"
NORMAL_COMMIT_DIFF = "/api/v1/files/git-commit-diff"
DIFF_REQUEST_BYTES = 16 * 1024
GIT_REPLY_BYTES = 3 * 1024 * 1024
REQUEST_BYTES = 4 * 1024


def git(root, env, *args):
    completed = subprocess.run(
        ["/usr/bin/git", "-C", str(root), "-c", "user.name=Fixture",
         "-c", "user.email=fixture@invalid.example", *args],
        env=env, capture_output=True, check=True, timeout=8,
    )
    return completed.stdout


def query(bridge, realm, request, expected=200, *, kind="operator-requests", method="POST", route=PATH):
    reply = bridge.http(realm, route, method, request, kind=kind,
                        max_reply=GIT_REPLY_BYTES + 8192)
    headers, divider, body = reply.partition(b"\r\n\r\n")
    assert divider and headers.split(b" ", 2)[1] == str(expected).encode(), headers
    assert b"set-cookie" not in headers.lower()
    value = json.loads(body)
    if expected != 200:
        assert set(value) == {"error"}
        return None
    assert b"cache-control: no-store" in headers.lower()
    correlation = {"workspace_id", "request_id", "run_id", "read_id"}
    if route == DIFF:
        correlation.update({"mode", "path"})
    if route == COMMIT_DIFF:
        correlation.update({"commit_id", "path"})
    assert set(value) == correlation | {"result"}
    for key in correlation:
        assert value[key] == request[key]
    return value["result"]


def check_diff(bridge, realm, foreign, scope, url, cookie):
    for mode, selected, expected_status, expected_text in (
        ("staged", None, "diff", "+staged contents"),
        ("unstaged", None, "diff", "+working tree"),
        ("unstaged", "tracked.md", "diff", "+working tree"),
        ("unstaged", "untracked.txt", "untracked", "untracked contents"),
        ("staged", "untracked.txt", "diff", ""),
    ):
        selection = dict(mode=mode, path=selected)
        request = dict(scope, **selection, read_id=str(uuid.uuid4()))
        result = query(bridge, realm, request, route=DIFF)
        status, _, normal = ssh.http(url, "POST", NORMAL_DIFF,
                                    dict(workspace_id=scope["workspace_id"], **selection), cookie)
        assert status == 200
        assert result == {"status": normal["status"], "patch": normal["patch"]}
        assert result["status"] == expected_status and expected_text in result["patch"]
        assert "adjacent change" not in result["patch"] and "outside.md" not in result["patch"]
        if not expected_text:
            assert result["patch"] == ""
        if expected_status == "untracked":
            assert result["patch"] == expected_text

    request = dict(scope, mode="unstaged", path="tracked.md", read_id=str(uuid.uuid4()))
    query(bridge, foreign, request, 404, route=DIFF)
    query(bridge, realm, request, 404, kind="http", route=DIFF)
    query(bridge, realm, request, 404, method="GET", route=DIFF)
    query(bridge, realm, dict(request, run_id=str(uuid.uuid4())), 404, route=DIFF)
    query(bridge, realm, dict(request, args=["--no-index"]), 400, route=DIFF)
    query(bridge, realm, dict(request, path="../outside.md"), 400, route=DIFF)
    query(bridge, realm, dict(request, path="x" * DIFF_REQUEST_BYTES), 413, route=DIFF)


def check_commit_diff(bridge, realm, foreign, scope, url, cookie, scoped_commit, outside_commit):
    for path, marker in ((None, "+old data"), ("tracked.md", "+old data"), ("staged.md", "")):
        selection = dict(commit_id=scoped_commit, path=path)
        request = dict(scope, **selection, read_id=str(uuid.uuid4()))
        scoped = query(bridge, realm, request, route=COMMIT_DIFF)
        status, _, ordinary = ssh.http(url, "POST", NORMAL_COMMIT_DIFF,
                                       dict(workspace_id=scope["workspace_id"], **selection), cookie)
        assert status == 200
        assert scoped == {"status": ordinary["status"], "patch": ordinary["patch"]}
        assert scoped["status"] == "diff" and marker in scoped["patch"]
        if marker:
            assert "outside.md" not in scoped["patch"] and "adjacent data" not in scoped["patch"]
        else:
            assert scoped["patch"] == ""
    request = dict(scope, commit_id=scoped_commit, path=None, read_id=str(uuid.uuid4()))
    missing = {"status": "commit_not_found", "patch": ""}
    assert query(bridge, realm, dict(request, commit_id=outside_commit), route=COMMIT_DIFF) == missing
    assert query(bridge, realm, dict(request, commit_id="a" * len(scoped_commit)), route=COMMIT_DIFF) == missing
    assert ssh.http(url, "POST", COMMIT_DIFF, request, cookie)[0] == 404
    query(bridge, foreign, request, 404, route=COMMIT_DIFF)
    query(bridge, realm, request, 404, kind="http", route=COMMIT_DIFF)
    query(bridge, realm, request, 404, method="GET", route=COMMIT_DIFF)
    query(bridge, realm, dict(request, run_id=str(uuid.uuid4())), 404, route=COMMIT_DIFF)
    query(bridge, realm, dict(request, commit_id="HEAD"), 400, route=COMMIT_DIFF)
    query(bridge, realm, dict(request, path="../outside.md"), 400, route=COMMIT_DIFF)
    query(bridge, realm, dict(request, path="x" * DIFF_REQUEST_BYTES), 413, route=COMMIT_DIFF)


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
    (repository / "outside.md").write_text("outside-only committed change")
    git(repository, env, "add", "--", "outside.md")
    git(repository, env, "commit", "-m", "outside only")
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
        targets = [*project.iterdir(), repository / "outside.md"]
        original_files = {path: path.read_bytes() for path in targets}
        original_index = (repository / ".git/index").read_bytes()
        original_head = git(repository, env, "rev-parse", "HEAD")
        scoped_commit = git(repository, env, "rev-list", "--max-parents=0", "HEAD").strip().decode("ascii")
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
                assert ssh.http(url, "POST", DIFF, {}, cookie)[0] == 404
                assert ssh.http(url, "POST", HISTORY, {}, cookie)[0] == 404
                assert ssh.http(url, "POST", COMMIT_DIFF, {}, cookie)[0] == 404
                status, _, normal_history = ssh.http(url, "POST", NORMAL_HISTORY,
                                                      {"workspace_id": workspace}, cookie)
                assert status == 200
                expected_history = {key: normal_history[key] for key in ("status", "commits", "truncated")}
                assert expected_history["status"] == "history"
                assert [item["id"] for item in expected_history["commits"]] == [scoped_commit]
                assert scoped_commit.encode() != original_head.strip()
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
                        check_diff(bridge, realm, foreign, scope, url, cookie)
                        history = query(bridge, realm, request, route=HISTORY)
                        assert history == expected_history
                        query(bridge, foreign, request, 404, route=HISTORY)
                        query(bridge, realm, request, 404, kind="http", route=HISTORY)
                        query(bridge, realm, request, 404, method="GET", route=HISTORY)
                        query(bridge, realm, dict(request, run_id=str(uuid.uuid4())), 404, route=HISTORY)
                        query(bridge, realm, dict(request, revision="HEAD"), 400, route=HISTORY)
                        query(bridge, realm, dict(request, path=".."), 400, route=HISTORY)
                        query(bridge, realm, dict(request, path="x" * REQUEST_BYTES), 413, route=HISTORY)

                        check_commit_diff(bridge, realm, foreign, scope, url, cookie,
                                          scoped_commit, original_head.strip().decode("ascii"))
                        scopes.append(request)
                    query(bridge, realm, dict(scopes[0], path="x" * REQUEST_BYTES), 413)
                    moved = project.with_name("previous-project")
                    project.rename(moved)
                    diff = dict(scopes[0], mode="unstaged", path="tracked.md")
                    try:
                        project.mkdir(mode=0o700)
                        query(bridge, realm, diff, 409, route=DIFF)
                    finally:
                        project.rmdir()
                        moved.rename(project)
                    query(bridge, realm, scopes[0], 404)
                    query(bridge, realm, diff, 404, route=DIFF)
                    project.rename(moved)
                    try:
                        project.mkdir(mode=0o700)
                        query(bridge, realm, scopes[1], 409, route=HISTORY)
                    finally:
                        project.rmdir()
                        moved.rename(project)
                    query(bridge, realm, scopes[1], 404, route=HISTORY)
                    commit_scope = launch(bridge, realm, workspace, json.loads(rows["rust"].read_text())[1])
                    selected = dict(commit_scope, commit_id=scoped_commit, path=None, read_id=str(uuid.uuid4()))
                    assert query(bridge, realm, selected, route=COMMIT_DIFF)["status"] == "diff"
                    project.rename(moved)
                    try:
                        project.mkdir(mode=0o700)
                        query(bridge, realm, selected, 409, route=COMMIT_DIFF)
                    finally:
                        project.rmdir()
                        moved.rename(project)
                    query(bridge, realm, selected, 404, route=COMMIT_DIFF)
                ssh.until(lambda: peer.done == peer.executions or peer.errors)
                assert not peer.errors and peer.executions == 1
            finally:
                peer.close()
            server.send_signal(signal.SIGTERM)
            assert server.wait(timeout=15) == 0 and server.stderr.read() == b""
        assert {path: path.read_bytes() for path in targets} == original_files
        assert (repository / ".git/index").read_bytes() == original_index
        assert git(repository, env, "rev-parse", "HEAD") == original_head
        assert not (repository / ".git/index.lock").exists()
    print(json.dumps({
        "actual_open_ssh_project_git_status_b": True, "sdk_runs": ["rust", "node"],
        "relative_changes": 3, "adjacent_changes_excluded": True, "ordinary_git_equal": True,
        "public_generic_and_foreign_denied": True, "method_and_arguments_denied": True,
        "oversized_input_denied": True, "replacement_and_restored_request_denied": True,
        "index_and_head_preserved": True,
        "actual_open_ssh_project_git_worktree_diff_b": True, "git_worktree_diff_cases": 10,
        "git_worktree_diff_preserves_files": True, "git_worktree_diff_replacement_denied": True,
        "actual_open_ssh_project_git_history_b": True, "git_history_cases": 2,
        "git_history_equal_to_normal": True, "git_history_excludes_outside_commit": True,
        "git_history_replacement_denied": True,
        "actual_open_ssh_project_git_commit_diff_b": True, "git_commit_diff_cases": 6,
        "git_commit_diff_excludes_adjacent": True, "git_commit_diff_replacement_denied": True,
        "git_commit_diff_outside_and_unknown_same": True,
    }))


if __name__ == "__main__":
    main()
