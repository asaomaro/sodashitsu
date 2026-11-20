"""Use the shipped file and Git commands for B's project from real A PTYs."""
from contextlib import contextmanager
import hashlib
import inspect
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import tempfile
import uuid

from native_ws import WebSocket
import smoke_machine_ssh as ssh
from smoke_machine_operator import LAUNCH, extension_query, login, seed
from smoke_machine_operator_project_git_status import git


PANE_VARIABLES = ("SODA_PANE_ID", "SODA_PANE_RUN_ID", "SODA_PANE_CAPABILITY", "SODA_PANE_SOCKET")
PATH = "原稿.md"
BODY = "接続先の内容\n" + "\x1b" * (65536 - len("接続先の内容\n".encode()))
EDIT_PATH = "編集.md"
EDIT_LIMIT = 512 * 1024
EDIT_START = "編集前の内容\r\n"
EDIT_END = ""


def edit_text(head):
    return head + "\x1b" * (EDIT_LIMIT - len(head.encode()))


def project_mcp(sodactl, queries, cwd=None, env=None, operation="git"):
    frames = [
        {"jsonrpc": "2.0", "id": "init", "method": "initialize", "params": {
            "protocolVersion": "2025-11-25", "capabilities": {},
            "clientInfo": {"name": "project-fixture", "version": "1"},
        }},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
    ]
    for label, query in queries.items():
        frames.append({"jsonrpc": "2.0", "id": label, "method": "tools/call", "params": {
            "name": "remote_work", "arguments": {"operation": operation, **query},
        }})
    process = subprocess.run(
        [sodactl, "work", "mcp"], cwd=cwd, env=env, encoding="utf-8", capture_output=True, timeout=25,
        input="".join(json.dumps(frame) + "\n" for frame in frames),
    )
    assert process.returncode == 0 and not process.stderr, process.stderr
    messages = [json.loads(line) for line in process.stdout.splitlines()]
    assert [message["id"] for message in messages] == ["init", *queries]
    assert messages[0]["result"]["serverInfo"]["name"] == "sodashitsu-remote-work"
    observed = {}
    for message in messages[1:]:
        response = message["result"]
        content, = response["content"]
        assert content["type"] == "text"
        observed[message["id"]] = [response["isError"], json.loads(content["text"])]
    return observed


def git_mcp_queries(commit_id):
    return {
        "status": {"action": "status"},
        "history": {"action": "history"},
        "staged": {"action": "diff", "staged": True},
        "unstaged": {"action": "diff", "path": PATH},
        "unstaged_all": {"action": "diff"},
        "show": {"action": "show", "commit_id": commit_id},
    }


def assert_git_mcp_denied(observed):
    expected = {"status": "ProjectGitStatusError", "history": "ProjectGitHistoryError",
                "staged": "ProjectGitDiffError", "unstaged": "ProjectGitDiffError",
                "unstaged_all": "ProjectGitDiffError",
                "show": "ProjectGitCommitDiffError"}
    assert set(observed) == set(expected)
    for label, name in expected.items():
        assert observed[label] == [True, {"error": {"name": name, "message": "stale_pane"}}]


def install_engine(root, sodactl, selected_oid, outside_oid):
    engine = root / "bin" / "codex"
    engine.write_text(f"""#!/usr/bin/python3
import hashlib, json, os, pathlib, subprocess, sys, time, traceback
{inspect.getsource(project_mcp)}
assert os.isatty(0) and os.isatty(1)
assert not ('SODA_SESSION' in os.environ or 'SODA_TOKEN' in os.environ)
env = {{name: os.environ[name] for name in {PANE_VARIABLES!r}}}
marker = pathlib.Path('scope-' + env['SODA_PANE_ID'] + '.json')
fd = os.open(marker, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
with os.fdopen(fd, 'w') as stream:
    json.dump(env, stream)
pane = env['SODA_PANE_ID']
result = pathlib.Path('read-result-' + pane)

def record_error(kind, value, frames):
    pending_error = result.with_suffix('.error.tmp')
    pending_error.write_text(''.join(traceback.format_exception(kind, value, frames)))
    pending_error.replace(result.with_suffix('.error'))
    sys.__excepthook__(kind, value, frames)

sys.excepthook = record_error
pathlib.Path({PATH!r}).write_text('operation-side contents')
pathlib.Path({EDIT_PATH!r}).write_text('operation-side edit contents')
pathlib.Path('only-in-a.txt').touch()
pathlib.Path('docs').mkdir(exist_ok=True)
pathlib.Path('docs/only-in-a.txt').write_text('Needle [literal] on A')
pathlib.Path('docs/only-in-b.txt').write_text('Needle [literal] on A at the same path')

def work_call(*arguments, source=None, cwd=None):
    command = subprocess.run([{sodactl!r}, 'work', *arguments],
                             input=source, cwd=cwd, capture_output=True, encoding='utf-8', timeout=14)
    return {{'code': command.returncode, 'stdout': command.stdout, 'stderr': command.stderr}}

def call(*arguments, source=None):
    return work_call('file', *arguments, source=source)

subprocess.run(['/usr/bin/git', 'init', '-q', '-b', 'main'], check=True, capture_output=True)
a_git = subprocess.check_output(['/usr/bin/git', 'status', '--porcelain', '--', 'only-in-a.txt'],
                                text=True).strip()
local_diff = pathlib.Path('local-diff.md')
if not local_diff.exists():
    local_diff.write_text('local baseline')
    subprocess.run(['/usr/bin/git', 'add', '--', str(local_diff)], check=True, capture_output=True)
    subprocess.run(['/usr/bin/git', '-c', 'user.name=Fixture', '-c', 'user.email=fixture@invalid.example',
                    'commit', '-qm', 'Local fixture'], check=True, capture_output=True)
local_diff.write_text('local-only Git change')
a_patch = subprocess.check_output(['/usr/bin/git', 'diff', '--', str(local_diff)], text=True)
local_commit = subprocess.check_output(['/usr/bin/git', 'rev-parse', 'HEAD'], text=True).strip()
nested = pathlib.Path('docs')
subprocess.run(['/usr/bin/git', 'init', '-q', '-b', 'nested'], cwd=nested, check=True)
nested_file = nested / {PATH!r}
(nested / {EDIT_PATH!r}).write_text('child cwd edit contents')
if not nested_file.exists():
    nested_file.write_text('A nested baseline')
    subprocess.run(['/usr/bin/git', 'add', '--', {PATH!r}], cwd=nested, check=True, capture_output=True)
    subprocess.run(['/usr/bin/git', '-c', 'user.name=Fixture', '-c', 'user.email=fixture@invalid.example',
                    'commit', '-qm', 'A nested fixture'], cwd=nested, check=True, capture_output=True)
nested_file.write_text('A nested working-tree change')
nested_commit = subprocess.check_output(['/usr/bin/git', 'rev-parse', 'HEAD'], cwd=nested, text=True).strip()
queries = {git_mcp_queries(selected_oid)!r}
queries.update({{'outside':{{'action':'show','commit_id':{outside_oid!r}}},
                'unknown':{{'action':'show','commit_id':'a' * 40}},
                'local':{{'action':'show','commit_id':local_commit}},
                'nested':{{'action':'show','commit_id':nested_commit}},
                'traversal':{{'action':'diff','path':'../outside.txt'}}}})
evidence = {{'git': work_call('git', 'status'), 'a_git': a_git, 'a_patch': a_patch,
             'a_commit': local_commit,
             'nested_commit': nested_commit, 'engine_pid': os.getpid(),
             'git_mcp': project_mcp({sodactl!r}, queries, cwd=nested),
             'git_history': work_call('git', 'history'),
             'git_history_nested': work_call('git', 'history', cwd='docs'),
             'git_show': work_call('git', 'show', {selected_oid!r}),
             'git_show_nested': work_call('git', 'show', {selected_oid!r}, cwd='docs'),
             'git_show_path': work_call('git', 'show', {selected_oid!r}, '--path', {PATH!r}),
             'git_show_empty': work_call('git', 'show', {selected_oid!r}, '--path=--staged'),
             'git_show_outside': work_call('git', 'show', {outside_oid!r}),
             'git_show_local': work_call('git', 'show', local_commit),
             'git_show_unknown': work_call('git', 'show', 'a' * 40),
             'git_staged': work_call('git', 'diff', '--staged'),
             'git_staged_nested': work_call('git', 'diff', '--staged', cwd='docs'),
             'git_unstaged': work_call('git', 'diff', '--path', {PATH!r}),
             'git_unstaged_all': work_call('git', 'diff'),
             'git_untracked': work_call('git', 'diff', '--path', 'only-in-b.txt'),
             'git_literal_path': work_call('git', 'diff', '--path=--staged'),
             'read': call('read', '--path', {PATH!r}),
             'root': call('list'),
             'docs': call('list', '--path', 'docs'),
             'names': call('search', '--query', 'ONLY-IN-B', '--mode', 'name', '--path', 'docs'),
             'text': call('search', '--path', 'docs', '--query', 'needle [literal]'),
             'limited': call('search', '--path', 'docs', '--query', 'partial marker')}}

read_edit = call('read', '--edit', '--path', {EDIT_PATH!r})
assert read_edit['code'] == 0 and not read_edit['stderr'], read_edit['stderr']
observation = json.loads(read_edit['stdout'])
original = observation.pop('text').encode()
assert len(original) == {EDIT_LIMIT}
observation['observed_version'] = hashlib.sha256(original).hexdigest()
evidence['edit_read'] = observation
identity = ['--path', {EDIT_PATH!r}, '--document-id', observation['document_id']]
evidence['edit_conflict'] = call('write', *identity, '--version', '0' * 64, source='stale')
base = {{'path': {EDIT_PATH!r}, 'document_id': observation['document_id']}}
save = {{'action': 'save', **base, 'version': observation['version']}}
read = {{'action': 'read', 'path': {EDIT_PATH!r}}}
replacement = '\\x1b' * {EDIT_LIMIT}
identity_at_cwd = nested.resolve()
evidence['edit_mcp_before'] = project_mcp({sodactl!r}, {{
    'too_large': {{**save, 'text': replacement + 'a'}},
    'conflict': {{**save, 'version': '0' * 64, 'text': 'wrong version'}},
    'read': read,
    'save': {{**save, 'text': replacement}}
}}, cwd=identity_at_cwd, operation='edit')
rejected, snapshot = evidence['edit_mcp_before']['read']
assert not rejected and hashlib.sha256(snapshot.pop('text').encode()).hexdigest() == observation['version']
for _ in range(100):
    evidence['edit_status'] = call('status', *identity)
    if evidence['edit_status']['code'] != 0:
        break
    if json.loads(evidence['edit_status']['stdout'])['state'] in ('saved', 'failed', 'cancelled', 'unknown'):
        break
    time.sleep(0.03)
observed = project_mcp({sodactl!r}, {{
    'status': {{'action': 'status', **base}}, 'read': read,
}}, cwd=identity_at_cwd, operation='edit')
error, response = observed['read']
assert not error and response.pop('text') == replacement
evidence['edit_mcp_after'] = observed
staged = result.with_suffix('.tmp')
staged.write_text(json.dumps(evidence))
staged.replace(result)
after = pathlib.Path('git-mcp-after-' + pane)
while not after.with_suffix('.request').is_file():
    time.sleep(.03)
checked = {{
    'git': project_mcp({sodactl!r}, {git_mcp_queries(selected_oid)!r}, cwd=nested),
    'edit': project_mcp({sodactl!r}, {{
        'read': read, 'status': {{'action': 'status', **base}},
        'save': {{**save, 'text': 'stale pane must not write'}},
    }}, cwd=nested, operation='edit'),
}}
pending = after.with_suffix('.tmp')
pending.write_text(json.dumps(checked))
pending.replace(after.with_suffix('.json'))
os.execv('/bin/cat', ['/bin/cat'])
""")
    engine.chmod(0o700)


def cli(sodactl, env, path):
    return subprocess.run([sodactl, "work", "file", "read", "--path", path],
                          env=env, capture_output=True, text=True, timeout=14)


def cli_list(sodactl, env, path=None):
    args = [] if path is None else ["--path", path]
    return subprocess.run([sodactl, "work", "file", "list", *args],
                          env=env, capture_output=True, text=True, timeout=14)


def cli_search(sodactl, env, *args):
    return subprocess.run([sodactl, "work", "file", "search", *args],
                          env=env, capture_output=True, text=True, timeout=14)


def cli_git_status(sodactl, env, *args):
    return subprocess.run([sodactl, "work", "git", "status", *args],
                          env=env, capture_output=True, encoding="utf-8", timeout=14)


def cli_git_show(sodactl, env, *args):
    return subprocess.run([sodactl, "work", "git", "show", *args],
                          env=env, capture_output=True, encoding="utf-8", timeout=14)


def cli_git_history(sodactl, env, *args):
    return subprocess.run([sodactl, "work", "git", "history", *args],
                          env=env, capture_output=True, encoding="utf-8", timeout=14)


def cli_git_diff(sodactl, env, *args):
    return subprocess.run([sodactl, "work", "git", "diff", *args],
                          env=env, capture_output=True, encoding="utf-8", timeout=14)


def edit_cli(sodactl, env, *args, source=None):
    return subprocess.run([sodactl, "work", "file", *args], env=env, input=source,
                          capture_output=True, encoding="utf-8", timeout=14)


def output(call):
    assert call["code"] == 0 and not call["stderr"], (call["code"], call["stderr"])
    assert len(call["stdout"].splitlines()) == 1
    return json.loads(call["stdout"])


def denied(result, code):
    assert result.returncode == code and not result.stdout
    assert set(json.loads(result.stderr)) == {"error"}


@contextmanager
def raw_handshake(env, operation):
    with socket.socket(socket.AF_UNIX) as sock:
        sock.settimeout(4)
        sock.connect("\0" + env["SODA_PANE_SOCKET"])
        header = {"version": 1, "operation": operation,
                  "pane_id": env["SODA_PANE_ID"], "run_id": env["SODA_PANE_RUN_ID"],
                  "capability": env["SODA_PANE_CAPABILITY"]}
        sock.sendall(json.dumps(header).encode() + b"\n")
        with sock.makefile("rb") as reader:
            ack = json.loads(reader.readline(1025))
            assert ack["result"]["status"] == "running"
            yield sock, reader


def raw_request(env, body, code, operation="operator_project_read"):
    with raw_handshake(env, operation) as (sock, reader):
        if body is not None:
            sock.sendall(body)
        try:
            reply = reader.read(1025)
        except ConnectionResetError:
            reply = b""
        if code is None:
            assert not reply
        else:
            assert json.loads(reply) == {"version": 1, "error": {"code": code}}


def check_normal_pane(aurl, owner, root, sodactl):
    local = root / "local-pipe"
    local.mkdir(mode=0o700)
    result = local / "git-status.json"
    shell = local / "normal-shell"
    shell.write_text(f"""#!/usr/bin/python3
import json, os, pathlib, subprocess
{inspect.getsource(project_mcp)}
assert os.isatty(0) and os.isatty(1)
results = {{}}
for action, args in [('status', []), ('diff', []), ('history', []), ('show', ['a' * 40])]:
    result = subprocess.run([{sodactl!r}, 'work', 'git', action, *args], capture_output=True, text=True)
    results[action] = {{'code': result.returncode, 'stdout': result.stdout, 'stderr': result.stderr}}
results['mcp'] = project_mcp({sodactl!r}, {git_mcp_queries('a' * 40)!r})
results['edit_mcp'] = project_mcp({sodactl!r}, {{
    'read': {{'action': 'read', 'path': {EDIT_PATH!r}}},
    'save': {{'action': 'save', 'path': {EDIT_PATH!r}, 'document_id': '10000000-0000-4000-8000-000000000001',
              'version': 'a' * 64, 'text': 'ordinary pane must not write'}},
}}, operation='edit')
record = pathlib.Path({str(result)!r})
pending = record.with_suffix('.tmp')
pending.write_text(json.dumps(results))
pending.replace(record)
os.execv('/bin/cat', ['/bin/cat'])
""")
    shell.chmod(0o700)
    status, _, _ = ssh.http(aurl, "POST", "/api/v1/workspaces",
                            {"cwd": str(local), "shell": str(shell)}, owner)
    assert status == 201
    ssh.until(result.is_file)
    evidence = json.loads(result.read_text())
    assert_git_mcp_denied(evidence.pop("mcp"))
    assert evidence.pop("edit_mcp") == {
        action: [True, {"error": {"name": "ProjectEditError", "message": "stale_pane"}}]
        for action in ("read", "save")
    }
    assert set(evidence) == {"status", "diff", "history", "show"}
    for attempt in evidence.values():
        assert attempt["code"] == 1 and not attempt["stdout"]
        assert json.loads(attempt["stderr"])["error"]["message"] == "stale_pane"


def exercise(aurl, atoken, astate, burl, btoken, peer, workspace, rows, project, root, sodactl, outside_oid):
    boot = json.loads((astate / "bridge.json").read_text())["server_instance_id"]
    owner, _, scope, _, connection = ssh.check_management(aurl, atoken, boot, peer.instance)
    check_normal_pane(aurl, owner, root, sodactl)
    bowner = login(burl, btoken)
    screen = WebSocket(aurl, owner.split("=", 1)[1])
    remote_screen = WebSocket(burl, bowner.split("=", 1)[1])
    work = astate / "machine-work" / peer.instance / workspace
    runs = []
    try:
        headers = {"Soda-Connection-Id": screen.connection}
        remote_headers = {"Soda-Connection-Id": remote_screen.connection}

        status, _, ordinary_history = ssh.http(
            burl, "POST", "/api/v1/files/git-history", {"workspace_id": workspace}, bowner,
        )
        assert status == 200
        expected_history = {key: ordinary_history[key] for key in ("status", "truncated", "commits")}
        assert expected_history["status"] == "history" and not expected_history["truncated"]
        latest, initial = expected_history["commits"]
        assert [latest["subject"], initial["subject"]] == ["Scoped update", "Initial fixture"]
        assert latest["parents"] == [initial["id"]] and initial["parents"] == []
        assert "refs/tags/scope-v1" in latest["decorations"]
        selected_oid = latest["id"]
        normal_patches = {}
        for path in (None, PATH, "--staged"):
            status, _, ordinary = ssh.http(
                burl, "POST", "/api/v1/files/git-commit-diff",
                {"workspace_id": workspace, "commit_id": selected_oid, "path": path}, bowner,
            )
            assert status == 200
            normal_patches[path] = {
                "commit_id": selected_oid, "path": path,
                "status": ordinary["status"], "patch": ordinary["patch"],
            }
        assert normal_patches[None]["status"] == "diff"
        assert "+second scoped baseline" in normal_patches[None]["patch"]
        assert "+second scoped task baseline" in normal_patches[None]["patch"]
        assert "+second scoped baseline" in normal_patches[PATH]["patch"]
        assert "task.md" not in normal_patches[PATH]["patch"]
        assert "second scoped task baseline" not in normal_patches[PATH]["patch"]
        assert normal_patches["--staged"]["status"] == "diff" and normal_patches["--staged"]["patch"] == ""

        status_code, _, ordinary_status = ssh.http(
            burl, "POST", "/api/v1/files/git-status", {"workspace_id": workspace}, bowner,
        )
        assert status_code == 200
        expected_status = {key: ordinary_status[key] for key in ("status", "files")}
        normal_worktree = {}
        for label, mode, path in (
            ("staged", "staged", None), ("unstaged", "unstaged", PATH),
            ("unstaged_all", "unstaged", None),
        ):
            status_code, _, ordinary = ssh.http(
                burl, "POST", "/api/v1/files/git-worktree-diff",
                {"workspace_id": workspace, "mode": mode, "path": path}, bowner,
            )
            assert status_code == 200
            normal_worktree[label] = {"mode": mode, "path": path,
                                      "status": ordinary["status"], "patch": ordinary["patch"]}


        def post(payload, expected):
            status, _, result = ssh.http(aurl, "POST", LAUNCH, payload, owner, headers)
            assert status == expected, (status, result)
            return result

        for kind in ("rust", "node", "rust", "node"):
            (project / EDIT_PATH).write_text(edit_text(EDIT_START))
            row = rows[kind].pop(0)
            operation = str(uuid.uuid4())
            post(dict(action="launch", operation_id=operation, request_id=row["request_id"],
                      scope_id=scope, connection_id=connection, workspace_id=workspace), 202)
            receipt = {}

            def launched():
                receipt.update(post(dict(action="status", operation_id=operation), 200))
                assert receipt["state"] not in ("failed", "unknown"), receipt
                return receipt["state"] == "launched"

            ssh.until(launched)
            location = receipt["location"]
            marker = work / ("scope-" + location["pane_id"] + ".json")
            recorded = {}

            def registered():
                if not marker.is_file():
                    return False
                try:
                    recorded.update(json.loads(marker.read_text()))
                except json.JSONDecodeError:
                    return False
                return True

            ssh.until(registered)
            assert recorded["SODA_PANE_RUN_ID"] == location["run_id"]
            assert marker.stat().st_mode & 0o777 == 0o600
            result = work / ("read-result-" + location["pane_id"])
            failure = result.with_suffix(".error")
            ssh.until(lambda: result.is_file() or failure.is_file(), 35)
            assert not failure.is_file(), failure.read_text()
            assert (work / PATH).read_text() == "operation-side contents"
            calls = json.loads(result.read_text())
            assert calls["a_git"] == "?? only-in-a.txt"
            remote_history = output(calls["git_history"])
            assert remote_history == expected_history
            assert output(calls["git_history_nested"]) == remote_history
            assert all(commit["id"] != calls["a_commit"] for commit in remote_history["commits"])
            assert output(calls["git_show"]) == normal_patches[None]
            assert output(calls["git_show_nested"]) == normal_patches[None]
            assert output(calls["git_show_path"]) == normal_patches[PATH]
            assert output(calls["git_show_empty"]) == normal_patches["--staged"]
            for case, oid in (
                ("git_show_outside", outside_oid), ("git_show_local", calls["a_commit"]),
                ("git_show_unknown", "a" * 40),
            ):
                assert output(calls[case]) == {
                    "commit_id": oid, "path": None, "status": "commit_not_found", "patch": "",
                }
            for path in (None, PATH):
                patch = normal_patches[path]["patch"]
                assert "outside.txt" not in patch and "adjacent mixed commit" not in patch
                assert "local-only Git change" not in patch


            status = output(calls["git"])
            assert status["status"] == "changes"
            assert status == expected_status
            assert len(status["files"]) == 4, status
            assert {item["path"]: item["status"] for item in status["files"]} == {
                PATH: " M", "task.md": "M ", "only-in-b.txt": "??", "--staged": "??",
            }, status
            assert "+local-only Git change" in calls["a_patch"]
            staged = output(calls["git_staged"])
            assert staged == normal_worktree["staged"]
            assert output(calls["git_staged_nested"]) == staged
            assert staged["mode"] == "staged" and staged["path"] is None
            assert staged["status"] == "diff" and "+fixture request with a staged change" in staged["patch"]
            unstaged = output(calls["git_unstaged"])
            assert unstaged == normal_worktree["unstaged"]
            assert unstaged["mode"] == "unstaged" and unstaged["path"] == PATH
            assert unstaged["status"] == "diff" and "接続先の内容" in unstaged["patch"]
            all_unstaged = output(calls["git_unstaged_all"])
            assert all_unstaged == normal_worktree["unstaged_all"]
            assert all_unstaged["mode"] == "unstaged" and all_unstaged["path"] is None
            assert all_unstaged["status"] == "diff" and "接続先の内容" in all_unstaged["patch"]
            assert "changed outside the project" not in all_unstaged["patch"]
            untracked = output(calls["git_untracked"])
            assert untracked == {
                "mode": "unstaged", "path": "only-in-b.txt", "status": "untracked",
                "patch": "fixture B untracked text",
            }
            assert output(calls["git_literal_path"]) == {
                "mode": "unstaged", "path": "--staged", "status": "untracked",
                "patch": "fixture B with an option-like filename",
            }
            for patch in (staged["patch"], unstaged["patch"], all_unstaged["patch"]):
                assert "local-only Git change" not in patch and "outside.txt" not in patch
            observed = calls["git_mcp"]
            for label, value in {
                "status": status, "history": expected_history, "staged": staged,
                "unstaged": unstaged, "unstaged_all": all_unstaged, "show": normal_patches[None],
            }.items():
                assert observed[label] == [False, value], label
            assert calls["nested_commit"] != calls["a_commit"]
            for label, oid in {
                "outside": outside_oid, "unknown": "a" * 40,
                "local": calls["a_commit"], "nested": calls["nested_commit"],
            }.items():
                assert observed[label] == [False, {
                    "commit_id": oid, "path": None, "status": "commit_not_found", "patch": "",
                }], label
            assert observed["traversal"] == [True, {"error": "invalid_arguments"}]
            assert (work / "docs" / PATH).read_text() == "A nested working-tree change"
            assert output(calls["read"]) == {"path": PATH, "text": BODY}
            root_listing = output(calls["root"])
            assert root_listing["path"] == "" and not root_listing["limited"]
            assert {item["name"] for item in root_listing["entries"]} == {
                "docs", "only-in-b.txt", "task.md", "--staged", PATH, EDIT_PATH,
            }
            nested = output(calls["docs"])
            assert nested == {"path": "docs", "entries": [{"name": "only-in-b.txt", "kind": "file"}],
                              "limited": False, "skipped": 1}
            names = output(calls["names"])
            assert not names["limited"] and names["matches"] == [
                {"path": "docs/only-in-b.txt", "line": None, "snippet": None},
            ]
            text = output(calls["text"])
            assert not text["limited"] and text["matches"] == [
                {"path": "docs/only-in-b.txt", "line": 2, "snippet": "Needle [literal] on B"},
            ]
            assert (work / "docs/only-in-b.txt").read_text() == "Needle [literal] on A at the same path"
            partial = output(calls["limited"])
            assert partial["limited"] and partial["matches"] == [
                {"path": "docs/only-in-b.txt", "line": line, "snippet": "partial marker"}
                for line in range(3, 103)
            ]
            edited = calls["edit_read"]
            original_version = hashlib.sha256(edit_text(EDIT_START).encode()).hexdigest()
            new_version = hashlib.sha256(edit_text(EDIT_END).encode()).hexdigest()
            assert edited["path"] == EDIT_PATH and edited["observed_version"] == edited["version"] == original_version
            assert str(uuid.UUID(edited["document_id"])) == edited["document_id"]
            conflict = calls["edit_conflict"]
            assert conflict["code"] == 1 and not conflict["stdout"]
            assert json.loads(conflict["stderr"])["error"]["message"] == "conflict"
            mcp_initial = calls["edit_mcp_before"]
            assert mcp_initial["too_large"] == [True, {"error": "invalid_arguments"}]
            assert mcp_initial["conflict"] == [True, {"error": {"name": "ProjectEditError", "message": "conflict"}}]
            read_failed, read_result = mcp_initial["read"]
            assert not read_failed and read_result["version"] == original_version
            failed, queued = mcp_initial["save"]
            assert not failed
            assert queued["state"] == "queued" and queued["document_id"] == edited["document_id"]
            receipt = output(calls["edit_status"])
            assert receipt["state"] == "saved" and receipt["effect"] == "replaced"
            assert receipt["version"] == new_version and receipt["document_id"] == edited["document_id"]
            mcp_final = calls["edit_mcp_after"]
            assert mcp_final["status"] == [False, receipt]
            assert mcp_final["read"][0] is False and mcp_final["read"][1]["version"] == new_version
            assert (project / EDIT_PATH).read_bytes() == edit_text(EDIT_END).encode()
            assert (work / "docs" / EDIT_PATH).read_text() == "child cwd edit contents"
            assert (work / EDIT_PATH).read_text() == "operation-side edit contents"
            ssh.until(lambda: extension_query(root, kind, row["request_id"])[0]["state"] == "launched")
            runs.append((row, location, recorded))

        row, location, env = runs[0]
        child_cwd = work / "docs"
        observed = project_mcp(sodactl, {"ticket": {"action": "read", "path": EDIT_PATH}},
                               cwd=child_cwd, env=env, operation="edit")
        failed, ticket = observed["ticket"]
        assert not failed and ticket["text"] == edit_text(EDIT_END)
        identity = {"path": EDIT_PATH, "document_id": ticket["document_id"]}
        status_query = {"action": "status", **identity}
        save_query = {"action": "save", **identity, "version": ticket["version"],
                      "text": "another participant must not save"}
        rejected = project_mcp(sodactl, {"status": status_query, "save": save_query},
                               cwd=child_cwd, env=runs[1][2], operation="edit")
        assert rejected == {
            action: [True, {"error": {"name": "ProjectEditError", "message": "not_found"}}]
            for action in ("status", "save")
        }
        current = project_mcp(sodactl, {"status": status_query},
                              cwd=child_cwd, env=env, operation="edit")
        assert current["status"][0] is False and current["status"][1]["state"] == "idle"
        assert (project / EDIT_PATH).read_bytes() == edit_text(EDIT_END).encode()
        with raw_handshake(env, "operator_project_read"), raw_handshake(env, "operator_project_list"):
            result = cli_git_diff(sodactl, env)
            denied(result, 1)
            assert json.loads(result.stderr)["error"]["message"] == "busy"
            result = cli_git_show(sodactl, env, selected_oid)
            denied(result, 1)
            assert json.loads(result.stderr)["error"]["message"] == "busy"
            result = cli_git_history(sodactl, env)
            denied(result, 1)
            assert json.loads(result.stderr)["error"]["message"] == "busy"
            result = cli_git_status(sodactl, env)
            denied(result, 1)
            assert json.loads(result.stderr)["error"]["message"] == "busy"
            result = cli_list(sodactl, env)
            denied(result, 1)
            assert json.loads(result.stderr)["error"]["message"] == "busy"
            result = cli_search(sodactl, env, "--query", "needle")
            denied(result, 1)
            assert json.loads(result.stderr)["error"]["message"] == "busy"
            result = edit_cli(sodactl, env, "read", "--edit", "--path", EDIT_PATH)
            denied(result, 1)
            assert json.loads(result.stderr)["error"]["message"] == "busy"
        denied(cli_git_diff(sodactl, {}), 1)
        denied(cli_git_diff(sodactl, env, "--no-index"), 2)
        for option in ("--staged", "--path", "--no-index"):
            denied(cli_git_diff(sodactl, env, "--path", option), 2)
        denied(cli_git_diff(sodactl, env, "--path", "../outside.txt"), 2)
        denied(cli_git_diff(sodactl, env, "--staged", "--staged"), 2)
        denied(cli_git_show(sodactl, {}, selected_oid), 1)
        denied(cli_git_show(sodactl, env, "HEAD"), 2)
        denied(cli_git_show(sodactl, env, selected_oid, "--staged"), 2)
        denied(cli_git_show(sodactl, env, selected_oid, "--path", "../outside.txt"), 2)
        raw_request(env, b'{"version":1,"commit_id":"HEAD","path":null}\n', "invalid_request",
                    "operator_project_git_commit_diff")
        denied(cli_git_history(sodactl, {}), 1)
        denied(cli_git_history(sodactl, env, "HEAD"), 2)
        denied(cli_git_history(sodactl, env, "--path", "docs"), 2)
        raw_request(env, b'{"version":1,"revision":"HEAD"}\n', "invalid_request",
                    "operator_project_git_history")
        denied(cli_git_status(sodactl, {}), 1)
        denied(cli_git_status(sodactl, env, "--path", "docs"), 2)
        denied(cli_git_status(sodactl, dict(env, SODA_PANE_RUN_ID=str(uuid.uuid4()))), 1)
        raw_request(env, b'{"version":1,"path":"."}\n', "invalid_request",
                    "operator_project_git_status")
        denied(cli_search(sodactl, {}, "--query", "needle"), 1)
        denied(cli_search(sodactl, env, "--path", "docs"), 2)
        denied(cli_search(sodactl, env, "--query", "needle", "--query", "other"), 2)
        denied(cli_search(sodactl, env, "--query", "needle", "--path", "../docs"), 2)
        sensitive = cli_search(sodactl, env, "--query", "needle", "--path", "docs", "--case-sensitive")
        assert sensitive.returncode == 0 and not sensitive.stderr
        assert not json.loads(sensitive.stdout)["matches"]
        denied(cli_list(sodactl, {}, "docs"), 1)
        denied(cli_list(sodactl, env, "../docs"), 2)
        denied(cli_list(sodactl, env, "missing-directory"), 1)
        raw_request(env, b'{"version":1,"path":"","claim":"extra"}\n', "invalid_request",
                    "operator_project_list")
        denied(cli(sodactl, {}, PATH), 1)
        denied(cli(sodactl, dict(env, SODA_PANE_CAPABILITY="a" * 64), PATH), 1)
        denied(cli(sodactl, dict(env, SODA_PANE_RUN_ID=str(uuid.uuid4())), PATH), 1)
        denied(cli(sodactl, env, "../" + PATH), 2)
        denied(cli(sodactl, env, "does-not-exist"), 1)
        (project / "over.txt").write_bytes(b"x" * 65537)
        denied(cli(sodactl, env, "over.txt"), 1)
        raw_request(env, b'{"version":1,"path":"a","path":"b"}\n', "invalid_request")
        raw_request(env, b' ' * 4096, "invalid_request")
        raw_request(env, b'{"version":1,"path":"task.md"}\n{}\n', None)
        raw_request(env, None, "invalid_request")

        status, _, _ = ssh.http(aurl, "POST", f'/api/v1/panes/{location["pane_id"]}/stop',
                                cookie=owner, extra_headers={**headers, "Soda-Run-Id": location["run_id"]})
        assert status == 200
        denied(cli_git_show(sodactl, env, selected_oid), 1)
        denied(cli_git_history(sodactl, env), 1)
        denied(cli_git_status(sodactl, env), 1)
        denied(cli_git_diff(sodactl, env), 1)
        denied(cli(sodactl, env, PATH), 1)
        denied(cli_list(sodactl, env, "docs"), 1)
        denied(cli_search(sodactl, env, "--query", "needle"), 1)
        denied(edit_cli(sodactl, env, "read", "--edit", "--path", EDIT_PATH), 1)

        row, _, env = runs[1]
        status, _, catalogue = ssh.http(burl, "POST", "/api/v1/apps/catalog",
                                        {"workspace_id": workspace}, bowner, remote_headers)
        assert status == 200
        change = str(uuid.uuid4())
        status, _, _ = ssh.http(burl, "POST", "/api/v1/apps/change",
                                {"operation_id": change, "expected_revision": catalogue["source_revision"],
                                 "change": {"kind": "close_pane", "pane_id": row["pane_id"]}},
                                bowner, remote_headers)
        assert status == 202

        def closed():
            status, _, result = ssh.http(burl, "POST", "/api/v1/apps/operation",
                                         {"operation_id": change}, bowner, remote_headers)
            assert status == 200 and result["status"] not in ("rejected", "uncertain"), result
            return result["status"] == "succeeded" and result["effect"] == "applied"

        ssh.until(closed)
        denied(cli_git_show(sodactl, env, selected_oid), 1)
        denied(cli_git_history(sodactl, env), 1)
        denied(cli_git_status(sodactl, env), 1)
        denied(cli_git_diff(sodactl, env), 1)
        denied(cli(sodactl, env, PATH), 1)
        denied(cli_list(sodactl, env, "docs"), 1)
        denied(cli_search(sodactl, env, "--query", "needle"), 1)
        denied(edit_cli(sodactl, env, "read", "--edit", "--path", EDIT_PATH), 1)

        _, _, env = runs[2]
        moved = project.with_name("previous-project")
        project.rename(moved)
        try:
            project.mkdir(mode=0o700)
            (project / PATH).write_text("replacement contents")
            denied(cli_git_show(sodactl, env, selected_oid), 1)
            denied(cli_git_history(sodactl, env), 1)
            denied(cli_git_status(sodactl, env), 1)
            denied(cli_git_diff(sodactl, env), 1)
            denied(cli_search(sodactl, env, "--query", "needle"), 1)
            denied(cli_list(sodactl, env), 1)
            denied(cli(sodactl, env, PATH), 1)
        finally:
            if project.exists():
                (project / PATH).unlink(missing_ok=True)
                project.rmdir()
            moved.rename(project)
        denied(cli(sodactl, env, PATH), 1)

        _, live_location, env = runs[3]
        live_id = live_location["pane_id"]
        pid = json.loads((work / f"read-result-{live_id}").read_text())["engine_pid"]
        started = ssh.process_start(pid)
        assert started is not None
        good = cli(sodactl, env, PATH)
        assert good.returncode == 0 and json.loads(good.stdout) == {"path": PATH, "text": BODY}
        ticket = edit_cli(sodactl, env, "read", "--edit", "--path", EDIT_PATH)
        assert ticket.returncode == 0 and not ticket.stderr
        ticket = json.loads(ticket.stdout)
        args = ["--path", EDIT_PATH, "--document-id", ticket["document_id"]]
        (project / EDIT_PATH).write_text("external change")
        stale = edit_cli(sodactl, env, "write", *args, "--version", ticket["version"], source="another draft")
        assert stale.returncode == 0 and json.loads(stale.stdout)["state"] == "queued"

        def known_conflict():
            result = edit_cli(sodactl, env, "status", *args)
            assert result.returncode == 0 and not result.stderr
            data = json.loads(result.stdout)
            if data["state"] in ("queued", "writing", "committed"):
                return False
            assert data["state"] == "failed" and data["effect"] == "none" and data["error"] == "file_changed", data
            return True

        ssh.until(known_conflict)
        assert (project / EDIT_PATH).read_text() == "external change"
        catalogue = ssh.cli_command(aurl, owner, ["machine", "list"])
        machine = catalogue["machines"][0]["id"]
        operation = str(uuid.uuid4())
        reference = ["--runtime-id", catalogue["runtime_id"], "--operation-id", operation]
        accepted = ssh.cli_command(aurl, owner, [
            "machine", "disable", machine, *reference, "--expected-revision", catalogue["revision"]
        ])
        assert accepted["status"] == "accepted"

        def disconnected():
            receipt = ssh.cli_command(aurl, owner, ["machine", "status", *reference])
            assert receipt["status"] not in ("failed", "cancelled", "unknown"), receipt
            return receipt["status"] == "succeeded"

        ssh.until(disconnected, 18)
        ssh.until(lambda: peer.done == peer.executions or peer.errors)
        assert not peer.errors
        after = work / f"git-mcp-after-{live_id}"
        after.with_suffix(".request").touch()
        response = after.with_suffix(".json")
        ssh.until(response.is_file)
        old = json.loads(response.read_text())
        assert_git_mcp_denied(old["git"])
        assert old["edit"] == {
            action: [True, {"error": {"name": "ProjectEditError", "message": "stale_pane"}}]
            for action in ("read", "status", "save")
        }
        assert (project / EDIT_PATH).read_text() == "external change"
        assert ssh.process_start(pid) == started
        denied(cli_git_show(sodactl, env, selected_oid), 1)
        denied(cli_git_history(sodactl, env), 1)
        denied(cli_git_status(sodactl, env), 1)
        denied(cli_git_diff(sodactl, env), 1)
        denied(cli(sodactl, env, PATH), 1)
        denied(cli_list(sodactl, env, "docs"), 1)
        denied(cli_search(sodactl, env, "--query", "needle"), 1)
        denied(edit_cli(sodactl, env, "status", *args), 1)
    finally:
        remote_screen.close()
        screen.close()


def main():
    ssh.binary, rust, node, sodactl = (str(Path(item).resolve(strict=True)) for item in sys.argv[1:])
    ssh.cli_binary = sodactl
    with tempfile.TemporaryDirectory(prefix="soda-ssh-project-read-") as temporary:
        root = Path(temporary)
        env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
        repository = root / "repository"
        project = repository / "project"
        project.mkdir(mode=0o700, parents=True)
        (project / "task.md").write_text("initial fixture request\n")
        (project / PATH).write_text("Git baseline for the working tree\n")
        (project / EDIT_PATH).write_text(edit_text(EDIT_START))
        (project / "only-in-b.txt").write_text("fixture B untracked text")
        (project / "--staged").write_text("fixture B with an option-like filename")
        (project / "docs").mkdir()
        (project / "docs/only-in-b.txt").write_text(
            "first line\nNeedle [literal] on B\n" + "partial marker\n" * 101
        )
        (project / "docs/skip-link").symlink_to("only-in-b.txt")
        outside = repository / "outside.txt"
        outside.write_text("unchanged baseline")
        git(repository, env, "init", "-q", "-b", "main")
        git(repository, env, "add", "--", "project/task.md", "project/" + PATH,
            "project/" + EDIT_PATH, "project/docs", outside.name)
        git(repository, env, "commit", "-qm", "Initial fixture")
        (project / PATH).write_text("second scoped baseline\n")
        (project / "task.md").write_text("second scoped task baseline\n")
        outside.write_text("adjacent mixed commit")
        git(repository, env, "add", "--", "project/" + PATH, "project/task.md", outside.name)
        git(repository, env, "commit", "-qm", "Scoped update")
        git(repository, env, "tag", "scope-v1")
        selected_oid = git(repository, env, "rev-parse", "HEAD").strip().decode("ascii")
        outside.write_text("committed outside the project")
        git(repository, env, "add", "--", outside.name)
        git(repository, env, "commit", "-qm", "Outside only")
        outside_oid = git(repository, env, "rev-parse", "HEAD").strip().decode("ascii")
        assert git(repository, env, "log", "-1", "--format=%s").strip() == b"Outside only"

        (project / "task.md").write_text("fixture request with a staged change\n")
        git(repository, env, "add", "--", "project/task.md")
        (project / PATH).write_text(BODY)
        outside.write_text("staged outside the project")
        git(repository, env, "add", "--", outside.name)
        outside.write_text("changed outside the project")
        (repository / "outside-untracked.txt").write_text("untracked outside the project")
        bstate = root / "B"
        workspace, receipts, btoken = seed(bstate, env, root, project, rust, node, observe=True)
        with ssh.server(bstate, env, root) as (b, burl, restart_token):
            assert restart_token is None
            ssh.until(lambda: all(path.is_file() for path in receipts.values()))
            rows = {kind: json.loads(path.read_text()) for kind, path in receipts.items()}
            instance = json.loads((bstate / "bridge.json").read_text())["server_instance_id"]
            peer = ssh.Peer(root, bstate, instance)
            try:
                aenv = ssh.ssh_environment(root, env, peer)
                aenv["PATH"] = str(root / "bin")
                install_engine(root, sodactl, selected_oid, outside_oid)
                astate = root / "A"
                ssh.catalog(astate, bstate)
                with ssh.server(astate, aenv, root) as (a, aurl, atoken):
                    ssh.until(lambda: peer.traces and peer.traces[0].roundtrip or peer.errors, 22)
                    assert not peer.errors
                    exercise(aurl, atoken, astate, burl, btoken, peer, workspace,
                             rows, project, root, sodactl, outside_oid)
                    ssh.stop_a(a)
                ssh.until(lambda: peer.done == peer.executions or peer.errors)
                assert not peer.errors
            finally:
                peer.close()
            b.send_signal(signal.SIGTERM)
            assert b.wait(timeout=15) == 0 and b.stderr.read() == b""
    print(json.dumps({"actual_open_ssh_project_read": True, "actual_open_ssh_project_edit_a": True,
                      "sdk_runs": ["rust", "node", "rust", "node"],
                      "actual_open_ssh_project_git_status_a": True, "git_status_runs": 4,
                      "git_status_differs_from_local": True, "git_status_excludes_adjacent_changes": True,
                      "git_status_shares_capacity": True, "git_status_refuses_closed_scopes": True,
                      "git_status_refuses_normal_pane": True,
                      "actual_open_ssh_project_git_worktree_diff_a": True, "git_worktree_diff_cli_cases": 24,
                      "git_worktree_diff_cli_option_path": True,
                      "actual_open_ssh_project_git_history_a": True, "git_history_cli_cases": 8,
                      "git_history_distinct_from_a": True, "git_history_excludes_adjacent_commits": True,
                      "git_history_cwd_independent": True, "git_history_refuses_closed_and_normal": True,
                      "actual_open_ssh_project_git_commit_diff_a": True, "git_commit_diff_cli_cases": 16,
                      "git_commit_diff_unknown_outside_and_a_equal": True,
                      "git_commit_diff_cwd_independent": True, "git_commit_diff_refuses_closed_and_normal": True,
                      "actual_open_ssh_project_git_mcp": True, "git_mcp_pty_cases": 4,
                      "git_mcp_normal_and_revoked_same_process_denied": True,


                      "git_worktree_diff_refuses_closed_and_normal": True,
                      "git_worktree_diff_distinct_from_a": True, "git_worktree_diff_cwd_independent": True,
                      "utf8_bytes": len(BODY.encode()), "directory_listings": 8, "searches": 8,
                      "actual_open_ssh_project_edit_mcp": True, "edit_mcp_pty_cases": 4,
                      "edit_mcp_other_owner_denied": True, "edit_mcp_normal_and_revoked_same_process_denied": True,
                      "edit_mcp_fully_escaped_bytes": EDIT_LIMIT, "edit_mcp_one_byte_over_rejected": True,
                      "edited_runs": 4, "edit_bytes": EDIT_LIMIT, "stale_effect_none": True,
                      "same_edit_path_remains_local": True, "edit_shares_capacity": True,
                      "partial_searches": 4, "same_path_remains_local": True,
                      "searches_share_capacity": True,
                      "read_and_list_share_capacity": True, "stopped_pane_denied": True,
                      "closed_app_denied": True, "closed_app_edit_denied": True,
                      "physical_replacement_denied": True, "disconnected_denied": True}))


if __name__ == "__main__":
    main()
