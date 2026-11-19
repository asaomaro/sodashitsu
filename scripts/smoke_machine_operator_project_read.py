"""Read B's project from real A operator PTYs using the shipped Rust CLI."""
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


PANE_VARIABLES = ("SODA_PANE_ID", "SODA_PANE_RUN_ID", "SODA_PANE_CAPABILITY", "SODA_PANE_SOCKET")
PATH = "原稿.md"
BODY = "接続先の内容\n" + "\x1b" * (65536 - len("接続先の内容\n".encode()))


def install_engine(root, sodactl):
    engine = root / "bin" / "codex"
    engine.write_text(f"""#!/usr/bin/python3
import json, os, pathlib, subprocess, time
assert os.isatty(0) and os.isatty(1)
assert not ('SODA_SESSION' in os.environ or 'SODA_TOKEN' in os.environ)
env = {{name: os.environ[name] for name in {PANE_VARIABLES!r}}}
marker = pathlib.Path('scope-' + env['SODA_PANE_ID'] + '.json')
fd = os.open(marker, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
with os.fdopen(fd, 'w') as stream:
    json.dump(env, stream)
pane = env['SODA_PANE_ID']
trigger = pathlib.Path('read-' + pane)
result = pathlib.Path('read-result-' + pane)
until = time.monotonic() + 60
while time.monotonic() < until:
    if not trigger.is_file():
        time.sleep(.02)
        continue
    trigger.unlink()
    call = subprocess.run([{sodactl!r}, 'work', 'file', 'read', '--path', {PATH!r}],
                          capture_output=True, text=True, timeout=14)
    evidence = {{'code': call.returncode, 'stdout': call.stdout, 'stderr': call.stderr}}
    staged = result.with_suffix('.tmp')
    staged.write_text(json.dumps(evidence))
    staged.replace(result)
""")
    engine.chmod(0o700)


def cli(sodactl, env, path):
    return subprocess.run([sodactl, "work", "file", "read", "--path", path],
                          env=env, capture_output=True, text=True, timeout=14)


def denied(result, code):
    assert result.returncode == code and not result.stdout
    assert set(json.loads(result.stderr)) == {"error"}


def raw_request(env, body, code):
    with socket.socket(socket.AF_UNIX) as sock:
        sock.settimeout(4)
        sock.connect("\0" + env["SODA_PANE_SOCKET"])
        header = {"version": 1, "operation": "operator_project_read",
                  "pane_id": env["SODA_PANE_ID"], "run_id": env["SODA_PANE_RUN_ID"],
                  "capability": env["SODA_PANE_CAPABILITY"]}
        sock.sendall(json.dumps(header).encode() + b"\n")
        with sock.makefile("rb") as reader:
            ack = json.loads(reader.readline(1025))
            assert ack["result"]["status"] == "running"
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


def exercise(aurl, atoken, astate, burl, btoken, peer, workspace, rows, project, root, sodactl):
    boot = json.loads((astate / "bridge.json").read_text())["server_instance_id"]
    owner, _, scope, _, connection = ssh.check_management(aurl, atoken, boot, peer.instance)
    bowner = login(burl, btoken)
    screen = WebSocket(aurl, owner.split("=", 1)[1])
    remote_screen = WebSocket(burl, bowner.split("=", 1)[1])
    work = astate / "machine-work" / peer.instance / workspace
    runs = []
    try:
        headers = {"Soda-Connection-Id": screen.connection}
        remote_headers = {"Soda-Connection-Id": remote_screen.connection}

        def post(payload, expected):
            status, _, result = ssh.http(aurl, "POST", LAUNCH, payload, owner, headers)
            assert status == expected, (status, result)
            return result

        for kind in ("rust", "node", "rust", "node"):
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
            (work / PATH).write_text("operation-side contents")
            source = work / ("read-" + location["pane_id"])
            result = work / ("read-result-" + location["pane_id"])
            source.touch()
            ssh.until(result.is_file)
            call = json.loads(result.read_text())
            assert call["code"] == 0 and not call["stderr"], (call["code"], call["stderr"])
            assert len(call["stdout"].splitlines()) == 1
            assert json.loads(call["stdout"]) == {"path": PATH, "text": BODY}
            ssh.until(lambda: extension_query(root, kind, row["request_id"])[0]["state"] == "launched")
            runs.append((row, location, recorded))

        row, location, env = runs[0]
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
        denied(cli(sodactl, env, PATH), 1)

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
        denied(cli(sodactl, env, PATH), 1)

        _, _, env = runs[2]
        moved = project.with_name("previous-project")
        project.rename(moved)
        try:
            project.mkdir(mode=0o700)
            (project / PATH).write_text("replacement contents")
            denied(cli(sodactl, env, PATH), 1)
        finally:
            if project.exists():
                (project / PATH).unlink(missing_ok=True)
                project.rmdir()
            moved.rename(project)
        denied(cli(sodactl, env, PATH), 1)

        _, _, env = runs[3]
        good = cli(sodactl, env, PATH)
        assert good.returncode == 0 and json.loads(good.stdout) == {"path": PATH, "text": BODY}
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
        denied(cli(sodactl, env, PATH), 1)
    finally:
        remote_screen.close()
        screen.close()


def main():
    ssh.binary, rust, node, sodactl = (str(Path(item).resolve(strict=True)) for item in sys.argv[1:])
    ssh.cli_binary = sodactl
    with tempfile.TemporaryDirectory(prefix="soda-ssh-project-read-") as temporary:
        root = Path(temporary)
        env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
        project = root / "project"
        project.mkdir(mode=0o700)
        (project / "task.md").write_text("initial fixture request\n")
        (project / PATH).write_text(BODY)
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
                install_engine(root, sodactl)
                astate = root / "A"
                ssh.catalog(astate, bstate)
                with ssh.server(astate, aenv, root) as (a, aurl, atoken):
                    ssh.until(lambda: peer.traces and peer.traces[0].roundtrip or peer.errors, 22)
                    assert not peer.errors
                    exercise(aurl, atoken, astate, burl, btoken, peer, workspace,
                             rows, project, root, sodactl)
                    ssh.stop_a(a)
                ssh.until(lambda: peer.done == peer.executions or peer.errors)
                assert not peer.errors
            finally:
                peer.close()
            b.send_signal(signal.SIGTERM)
            assert b.wait(timeout=15) == 0 and b.stderr.read() == b""
    print(json.dumps({"actual_open_ssh_project_read": True, "sdk_runs": ["rust", "node", "rust", "node"],
                      "utf8_bytes": len(BODY.encode()), "stopped_pane_denied": True,
                      "closed_app_denied": True, "physical_replacement_denied": True, "disconnected_denied": True}))


if __name__ == "__main__":
    main()
