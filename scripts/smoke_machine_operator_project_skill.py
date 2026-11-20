"""Compare fixed project CLI and MCP in actual OpenSSH operator PTYs."""

import hashlib
import json
from pathlib import Path
import uuid

import smoke_machine_ssh as ssh
from smoke_machine_operator_project_exec_a import (
    Pane, disconnect, launch_panes, record_attempt, run_fixture,
)
from smoke_machine_operator_project_exec_mcp import rpc, tool_value

CONTROLLER = r'''
import fcntl
import json
import os
from pathlib import Path
import socket
import struct
import subprocess
import termios
import time
import uuid

assert os.isatty(0) and os.isatty(1)
assert not ({"SODA_SESSION", "SODA_TOKEN"} & os.environ.keys())
cwd = Path("paired")
cwd.mkdir(mode=0o700, exist_ok=True)
prefix = Path("exec-fixture-" + os.environ["SODA_PANE_ID"])

def save(path, value):
    temp = path.with_suffix(".tmp")
    temp.write_text(json.dumps(value))
    temp.replace(path)

def pause_pane_publication(frame, marker):
    # Keep the true pane socket's receive queue full once it starts publishing.
    name = "sodashitsu-pane-" + str(uuid.uuid4())
    config = dict(os.environ, SODA_PANE_SOCKET=name)
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as listener:
        listener.bind("\0" + name)
        listener.listen(1)
        listener.settimeout(8)
        with subprocess.Popen([SODACTL, "work", "mcp"], cwd=cwd, env=config,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, text=True, encoding="utf-8") as child:
            for request in (
                {"jsonrpc":"2.0","id":"init-pause","method":"initialize",
                 "params":{"protocolVersion":"2025-11-25","capabilities":{},
                           "clientInfo":{"name":"publication-fixture","version":"1"}}},
                {"jsonrpc":"2.0","method":"notifications/initialized"}, frame,
            ):
                child.stdin.write(json.dumps(request) + "\n")
            child.stdin.flush()
            local, _ = listener.accept()
            with local, socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as upstream:
                local.settimeout(8)
                upstream.settimeout(8)
                upstream.connect("\0" + os.environ["SODA_PANE_SOCKET"])
                def line(sock, limit):
                    value = bytearray()
                    while len(value) < limit:
                        received = sock.recv(1)
                        assert received, "unexpected pane EOF before handshake"
                        value.extend(received)
                        if received == b"\n":
                            return bytes(value)
                    raise AssertionError("pane handshake line limit")
                upstream.sendall(line(local, 1024))
                local.sendall(line(upstream, 1024))
                upstream.sendall(line(local, 16 * 1024))
                assert upstream.recv(1, socket.MSG_PEEK) == b"{"
                def unread():
                    return struct.unpack("=i", fcntl.ioctl(
                        upstream, termios.FIONREAD, struct.pack("=i", 0)
                    ))[0]
                previous = unread()
                steady = 0
                for _ in range(50):
                    time.sleep(.02)
                    count = unread()
                    steady = steady + 1 if count == previous else 0
                    previous = count
                    if steady == 4:
                        break
                assert steady == 4 and 4096 < previous < 1024 * 1024
                save(marker, {"queued": previous})
                allow = Path(str(marker) + "-release")
                deadline = time.monotonic() + 7
                while not allow.is_file():
                    assert time.monotonic() < deadline
                    time.sleep(.025)
                forwarded = 0
                while data := upstream.recv(65536):
                    local.sendall(data)
                    forwarded += len(data)
                local.shutdown(socket.SHUT_WR)
            init = json.loads(child.stdout.readline())
            assert init["id"] == "init-pause"
            response = json.loads(child.stdout.readline())
            child.stdin.close()
            assert child.wait(timeout=5) == 0 and not child.stderr.read()
            return {"rpc":response, "mcp_pid":child.pid, "published":forwarded, "queued":previous}


with subprocess.Popen([SODACTL, "work", "mcp"],
                      stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                      stderr=subprocess.PIPE, text=True, encoding="utf-8", cwd=cwd) as mcp:
    def send(frame):
        mcp.stdin.write(json.dumps(frame) + "\n")
        mcp.stdin.flush()

    send({"jsonrpc":"2.0","id":"init","method":"initialize",
          "params":{"protocolVersion":"2025-11-25","capabilities":{},
                    "clientInfo":{"name":"skill-fixture","version":"1"}}})
    init = json.loads(mcp.stdout.readline())
    assert init["id"] == "init"
    assert init["result"]["serverInfo"]["name"] == "sodashitsu-remote-work"
    send({"jsonrpc":"2.0","method":"notifications/initialized"})
    save(Path(str(prefix) + "-ready"), {"engine_pid":os.getpid(),"mcp_pid":mcp.pid})
    for index in range(30):
        base = Path(f"{prefix}-{index}")
        task = base.with_suffix(".command")
        while not task.is_file():
            time.sleep(.02)
        query = json.loads(task.read_text())
        if "pause_pane_publication" in query:
            result = pause_pane_publication(query["rpc"], Path(query["pause_pane_publication"]))
        elif "rpc" in query:
            send(query["rpc"])
            result = {"rpc": json.loads(mcp.stdout.readline()), "mcp_pid":mcp.pid}
        else:
            process = subprocess.run([SODACTL, "work", "skill", *query["cli"]], cwd=cwd,
                                     capture_output=True, encoding="utf-8", timeout=12)
            result = {"code":process.returncode, "stdout":process.stdout,"stderr":process.stderr}
        save(base.with_suffix(".result"), result)
    mcp.stdin.close()
    assert mcp.wait(timeout=15) == 0 and not mcp.stderr.read()
'''


def install_engine(root, sodactl):
    executable = root / "bin" / "codex"
    executable.write_text(f"#!/usr/bin/python3\nSODACTL = {sodactl!r}\n" + CONTROLLER)
    executable.chmod(0o700)


def skill(root, kind, scope, *, directory="shared"):
    engine_dir = ".agents" if kind == "codex" else ".claude"
    base = root / engine_dir / "skills" / directory
    path = base / "SKILL.md"
    text = f"---\nname: shared\ndescription: {scope}\n---\n{scope} skill\n"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    ref = base / "references/steps.md"
    ref.parent.mkdir(exist_ok=True)
    ref.write_text(f"{scope} resource\n")
    return text


def request(identifier, action, **values):
    return rpc(identifier, "tools/call", {
        "name": "remote_work",
        "arguments": {"operation": "skill", "action": action, **values},
    })


def call(pane, message, *, expected_error=None, pid=None):
    attempt = record_attempt(pane.submit({"rpc": message}))
    reply = attempt["rpc"]
    assert reply["id"] == message["id"] and reply["jsonrpc"] == "2.0"
    if pid is not None:
        assert attempt["mcp_pid"] == pid
    if message["method"] == "ping":
        assert reply["result"] == {}
        return reply["result"]
    value = tool_value(reply, error=expected_error is not None)
    if expected_error is not None:
        if expected_error == "arguments":
            assert value == {"error": "invalid_arguments"}, value
        else:
            assert value == {"error": {"name": "ProjectSkillError", "message": expected_error}}, value
    return value


def cli(pane, *arguments):
    result = record_attempt(pane.submit({"cli": arguments}))
    assert result["code"] == 0 and not result["stderr"], result
    return json.loads(result["stdout"])


def selected(catalogue, item, *, path=None):
    arguments = {"catalogue_id": catalogue["catalogue_id"], "item_id": item["id"]}
    if path is not None:
        arguments["path"] = path
    return arguments


def content(catalogue, item, text, path=None):
    return {**selected(catalogue, item), "path": path, "text": text,
            "version": hashlib.sha256(text.encode("utf-8")).hexdigest()}


def metadata(catalogue):
    return {
        **{key: catalogue[key] for key in
           ("workspace_id", "kind", "partial", "diagnostics", "duplicates")},
        **{key: [{field: value for field, value in row.items() if field != "id"}
                 for row in catalogue[key]] for key in ("skills", "rules")},
    }


def verify(pane, workspace, kind, text, rule, check_bound):
    listed = cli(pane, "list", "--kind", kind)
    assert listed["workspace_id"] == workspace and listed["kind"] == kind
    assert not listed["partial"] and not listed["diagnostics"] and not listed["duplicates"]
    candidate, = listed["skills"]
    rule_entry, = listed["rules"]
    assert candidate["name"] == "shared" and candidate["description"] == "B fixed"
    assert candidate["path"] == "shared/SKILL.md"
    assert rule_entry["path"] == ("AGENTS.md" if kind == "codex" else "CLAUDE.md")
    assert candidate["source"] == rule_entry["source"] == {"role": "project", "ancestor": 0}
    path = "references/steps.md"
    for label, item, body, relative in (
        ("skill", candidate, text, None),
        ("rule", rule_entry, rule, None),
        ("asset", candidate, "B fixed resource\n", path),
    ):
        selection = selected(listed, item, path=relative)
        arguments = ["read", "--catalogue-id", selection["catalogue_id"],
                     "--item-id", selection["item_id"]]
        if relative is not None:
            arguments.extend(["--path", relative])
        local = cli(pane, *arguments)
        assert local == content(listed, item, body, relative)
        assert call(pane, request(label, "read", **selection)) == local
    if check_bound:
        path = "references/maximum.txt"
        arguments = selected(listed, candidate, path=path)
        full = call(pane, request("maximum-asset", "read", **arguments))
        assert full["path"] == path and full["catalogue_id"] == listed["catalogue_id"]
        expected = b"\x1b" * (512 * 1024)
        assert full["text"].encode() == expected
        assert full["version"] == hashlib.sha256(expected).hexdigest()
    call(pane, request("rule-asset", "read", **selected(listed, rule_entry, path=path)),
         expected_error="invalid_request")
    call(pane, request("outside-asset", "read", **selected(listed, candidate, path="../unlisted.md")),
         expected_error="arguments")
    call(pane, request("owner-substitution", "list", kind=kind, workspace_id=str(uuid.uuid4())),
         expected_error="arguments")
    new = call(pane, request("new-list", "list", kind=kind))
    assert new["catalogue_id"] != listed["catalogue_id"] and metadata(new) == metadata(listed)
    call(pane, request("old-list", "read", **selected(listed, candidate)),
         expected_error="not_found")
    return selected(new, new["skills"][0])


def normal_pane(aurl, owner, root):
    directory = root / "ordinary-skill"
    directory.mkdir(mode=0o700)
    status, _, _ = ssh.http(aurl, "POST", "/api/v1/workspaces", {
        "cwd": str(directory), "shell": str(root / "bin" / "codex"),
    }, owner)
    assert status == 201
    ssh.until(lambda: list(directory.glob("exec-fixture-*-ready")))
    marker, = directory.glob("exec-fixture-*-ready")
    pane_id = str(uuid.UUID(marker.name.removeprefix("exec-fixture-").removesuffix("-ready")))
    pane = Pane("ordinary", directory, {"pane_id": pane_id})
    call(pane, request("ordinary", "list", kind="codex"), expected_error="stale_pane")


def exercise(aurl, atoken, astate, peer, workspace, rows, cwd):
    boot = json.loads((astate / "bridge.json").read_text())["server_instance_id"]
    owner, _, scope, _, connection = ssh.check_management(aurl, atoken, boot, peer.instance)
    root = cwd.parent.parent
    project = cwd.parent
    home = root / "home"
    (root / ".git").mkdir()
    (root / "adjacent").mkdir()
    skills = {}
    rules = {}
    for kind in ("codex", "claude"):
        skills[kind] = skill(project, kind, "B fixed")
        skill(root, kind, "B parent")
        skill(root / "adjacent", kind, "B adjacent")
        rules[kind] = f"B fixed {kind} rules\n"
        name = "AGENTS.md" if kind == "codex" else "CLAUDE.md"
        (project / name).write_text(rules[kind])
        (root / name).write_text(f"B parent {kind} rules\n")
        (root / "adjacent" / name).write_text(f"B adjacent {kind} rules\n")
        skill(home, kind, "B HOME user")
        config = home / (".codex" if kind == "codex" else ".claude")
        config.mkdir(exist_ok=True)
        (config / name).write_text(f"B HOME {kind} rules\n")
    maximum = project / ".agents/skills/shared/references/maximum.txt"
    maximum.write_bytes(b"\x1b" * (512 * 1024))
    home_skill = home / ".codex/skills/shared/SKILL.md"
    home_skill.parent.mkdir(parents=True)
    home_skill.write_text("---\nname: shared\ndescription: B HOME engine\n---\nB HOME engine\n")

    normal_pane(aurl, owner, root)
    work = astate / "machine-work" / peer.instance / workspace
    panes = launch_panes(aurl, owner, scope, connection, workspace, rows, work)
    for label, path in (("A root", work), ("A actual cwd", work / "paired")):
        for kind in ("codex", "claude"):
            skill(path, kind, label)
            name = "AGENTS.md" if kind == "codex" else "CLAUDE.md"
            (path / name).write_text(label + " rule")
    live = []
    for index, pane in enumerate(panes):
        kind = "codex" if index < 2 else "claude"
        selection = verify(pane, workspace, kind, skills[kind], rules[kind], index == 0)
        markers = json.loads(Path(str(pane.prefix) + "-ready").read_text())
        starts = {key: ssh.process_start(value) for key, value in markers.items()}
        assert all(value is not None for value in starts.values())
        live.append((pane, selection, markers, starts))

    for index, (pane, _, _, _) in enumerate(live):
        _, other_selection, _, _ = live[(index + 1) % len(live)]
        call(pane, request("foreign-scope", "read", **other_selection), expected_error="not_found")

    disconnect(aurl, owner, peer)
    for pane, selection, markers, starts in live:
        pid = markers["mcp_pid"]
        assert call(pane, rpc("same-stdio", "ping", {}), pid=pid) == {}
        call(pane, request("revoked-read", "read", **selection), expected_error="stale_pane", pid=pid)
        for key, pid in markers.items():
            assert ssh.process_start(pid) == starts[key]


if __name__ == "__main__":
    run_fixture(exercise, install=install_engine, separate_home=True)
    print(json.dumps({"actual_open_ssh_project_skill_mcp": True,
                      "sdk_ptys": ["rust", "node", "rust", "node"],
                      "catalogue_rule_skill_and_asset_match_cli": 4,
                      "escaped_asset_bytes": 512 * 1024,
                      "normal_and_foreign_pane_denied": True,
                      "revoked_same_live_pty_and_mcp_process": 4}))
