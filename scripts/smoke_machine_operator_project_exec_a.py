"""Exercise the bundled CLI in four real A PTYs over system OpenSSH to B."""

import json
import os
from pathlib import Path
import signal
import sys
import tempfile
import time
import uuid

from native_ws import WebSocket
import smoke_machine_ssh as ssh
from smoke_machine_operator import LAUNCH, seed
from smoke_machine_operator_project_exec import gone


CONTROLLER = r'''
import json
import os
from pathlib import Path
import socket
import subprocess
import threading
import time
import uuid

assert os.isatty(0) and os.isatty(1)
assert not ({"SODA_SESSION", "SODA_TOKEN"} & os.environ.keys())
Path("paired").mkdir(mode=0o700, exist_ok=True)
Path("paired/site").write_text("A")
prefix = Path("exec-fixture-" + os.environ["SODA_PANE_ID"])
Path(str(prefix) + "-ready").touch()

def save(path, value):
    temp = path.with_suffix(".tmp")
    temp.write_text(json.dumps(value))
    temp.replace(path)

def discard_start(listener, marker, errors):
    try:
        # A and B keep the real SSH connection. Discard just the first local
        # CLI's start receipt after the authenticated request ran on B.
        client, _ = listener.accept()
        with client, socket.socket(socket.AF_UNIX) as upstream:
            client.settimeout(8)
            upstream.settimeout(8)
            upstream.connect("\0" + os.environ["SODA_PANE_SOCKET"])
            with client.makefile("rb") as in_a, upstream.makefile("rb") as from_a:
                header = in_a.readline(1025)
                assert json.loads(header)["operation"] == "operator_project_exec_start"
                upstream.sendall(header)
                ack = from_a.readline(1025)
                assert json.loads(ack)["result"]["status"] == "running"
                client.sendall(ack)
                body = in_a.readline(112 * 1024 + 2)
                assert json.loads(body)["action"] == "start"
                upstream.sendall(body)
                response = json.loads(from_a.read(800 * 1024 + 2))
                assert response["exec_id"] == json.loads(body)["exec_id"]
                assert response["result"]["status"] in ("accepted", "exited")
                for _ in range(300):
                    if marker.is_file():
                        break
                    time.sleep(.02)
                assert marker.is_file()

        # Deny the automatic probe at the fixture socket only, so the test
        # can recover explicitly through the genuine same-pane socket.
        follow, _ = listener.accept()
        with follow, follow.makefile("rb") as stream:
            follow.settimeout(8)
            assert json.loads(stream.readline(1025))["operation"] == "operator_project_exec_status"
            follow.sendall(b'{"version":1,"error":{"code":"stale_pane"}}\n')
    except Exception as error:
        errors.append(str(error))

def mcp_call(plan):
    messages = [json.dumps(message) + "\n" for message in plan["mcp"]]
    if not plan.get("discard_mcp_receipt"):
        process = subprocess.run(MCP_ARGV, input="".join(messages), capture_output=True,
                                 text=True, cwd="paired", env=MCP_ENV, timeout=14)
        return {"code": process.returncode, "stdout": process.stdout,
                "stderr": process.stderr}
    # Negotiate with the real MCP child, then lose only the stdout pipe
    # while its stdin can still submit the authorized start.
    with subprocess.Popen(MCP_ARGV, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, text=True, cwd="paired", env=MCP_ENV) as process:
        process.stdin.write(messages[0])
        process.stdin.flush()
        initialized = process.stdout.readline()
        assert json.loads(initialized)["id"] == plan["mcp"][0]["id"]
        process.stdout.close()
        process.stdin.write("".join(messages[1:]))
        process.stdin.close()
        process.wait(timeout=14)
        return {"code": process.returncode, "stdout": initialized,
                "stderr": process.stderr.read()}

for index in range(32):
    base = Path(f"{prefix}-{index}")
    task = base.with_suffix(".command")
    while not task.is_file():
        time.sleep(.02)
    plan = json.loads(task.read_text())
    if "mcp" in plan:
        save(base.with_suffix(".result"), mcp_call(plan))
        continue
    if "file" in plan:
        process = subprocess.run([SODACTL, "work", "file", *plan["file"]],
                                 capture_output=True, text=True,
                                 cwd="paired", timeout=14)
        save(base.with_suffix(".result"), {"code": process.returncode,
             "stdout": process.stdout, "stderr": process.stderr})
        continue
    child_env = os.environ.copy()
    errors = []
    if "lose_receipt_after" in plan:
        name = "sodashitsu-pane-" + str(uuid.uuid4())
        listener = socket.socket(socket.AF_UNIX)
        listener.settimeout(12)
        listener.bind("\0" + name)
        listener.listen(1)
        child_env["SODA_PANE_SOCKET"] = name
        proxy = threading.Thread(target=discard_start,
                                 args=(listener, Path(plan["lose_receipt_after"]), errors),
                                 daemon=True)
        proxy.start()
    with subprocess.Popen([SODACTL, "work", "exec", *plan["args"]],
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                          cwd="paired", env=child_env) as process:
        save(base.with_suffix(".pid"), process.pid)
        stdout, stderr = process.communicate(timeout=35)
    if "lose_receipt_after" in plan:
        proxy.join(timeout=14)
        listener.close()
        assert not proxy.is_alive()
    save(base.with_suffix(".result"), {
        "code": process.returncode, "stdout": stdout, "stderr": stderr, "proxy_errors": errors,
    })
'''


def install_engine(root, sodactl):
    engine = root / "bin" / "codex"
    engine.write_text(
        f"#!/usr/bin/python3\nSODACTL = {sodactl!r}\n"
        "MCP_ARGV = [SODACTL, 'work', 'mcp']\nMCP_ENV = None\n" + CONTROLLER,
    )
    engine.chmod(0o700)


class Pane:
    def __init__(self, sdk, work, location):
        self.sdk = sdk
        self.prefix = work / ("exec-fixture-" + location["pane_id"])
        self.next = 0
        ssh.until(lambda: Path(str(self.prefix) + "-ready").is_file())

    def begin(self, *args, lose_receipt_after=None):
        request = {"args": args}
        if lose_receipt_after is not None:
            request["lose_receipt_after"] = str(lose_receipt_after)
        return self.submit(request)

    def submit(self, request):
        base = Path(f"{self.prefix}-{self.next}")
        self.next += 1
        pending = base.with_suffix(".tmp")
        pending.write_text(json.dumps(request))
        pending.replace(base.with_suffix(".command"))
        return base

    def call(self, *args, code=0, lose_receipt_after=None):
        return result(self.begin(*args, lose_receipt_after=lose_receipt_after), code)


def record_attempt(base):
    report = base.with_suffix(".result")
    ssh.until(report.is_file, 18)
    return json.loads(report.read_text())


def result(base, code):
    attempt = record_attempt(base)
    assert attempt["code"] == code and not attempt["proxy_errors"], attempt
    if code == 2:
        assert not attempt["stdout"] and set(json.loads(attempt["stderr"])) == {"error"}
        return None
    assert not attempt["stderr"] and len(attempt["stdout"].splitlines()) == 1, attempt
    data = json.loads(attempt["stdout"])
    assert set(data) == {"exec_id", "result"} and str(uuid.UUID(data["exec_id"])) == data["exec_id"]
    return data


def expected_output(stdout, stderr):
    return {"stdout": stdout, "stderr": stderr,
            "stdout_truncated": False, "stderr_truncated": False}


def shell_script(prefix, hold=30):
    return (f"printf started; printf error >&2; printf '%s' \"$$\" > {prefix}.pid; "
            f"/usr/bin/touch {prefix}.ready; /bin/sleep {hold}; /usr/bin/touch {prefix}.leaked")


def start_args(command, identity, timeout=7000):
    return ["--cwd", "paired", "--id", identity, "--timeout", str(timeout), "--", command]

def basic(pane, cwd, index):
    identity = str(uuid.uuid4())
    invoked = f"count-{index}"
    script = (f"printf x >> {invoked}; if read -r message; then exit 50; fi; "
              "pwd -P; /bin/cat site; printf warning >&2; exit 19")
    value = pane.call(*start_args(script, identity), code=1)
    assert value == {"exec_id": identity, "result": {
        "status": "exited", "code": 19, "output": expected_output(f"{cwd}\nB", "warning"),
    }}, value
    assert pane.call("status", identity) == value
    assert (cwd / invoked).read_bytes() == b"x"
    pane.call("--cwd", "../other", "--", "exit 0", code=2)
    return identity


def check_reaped(cwd, prefix):
    pid = int((cwd / f"{prefix}.pid").read_text())
    assert gone(pid) and not (cwd / f"{prefix}.leaked").exists()


def timeout(pane, cwd):
    prefix = f"time-{pane.sdk}"
    identity = str(uuid.uuid4())
    value = pane.call(*start_args(shell_script(prefix), identity, 1200), code=124)
    assert value == {"exec_id": identity, "result": {
        "status": "timed_out", "output": expected_output("started", "error"),
    }}, value
    check_reaped(cwd, prefix)


def interrupt(pane, cwd):
    prefix = f"interrupt-{pane.sdk}"
    identity = str(uuid.uuid4())
    base = pane.begin(*start_args(shell_script(prefix), identity, 20_000))
    ssh.until(lambda: (cwd / f"{prefix}.ready").is_file() and base.with_suffix(".pid").is_file())
    os.kill(int(base.with_suffix(".pid").read_text()), signal.SIGINT)
    assert result(base, 130) == {"exec_id": identity, "result": {
        "status": "cancelled", "output": expected_output("started", "error"),
    }}
    check_reaped(cwd, prefix)


def recover_lost_receipt(pane, cwd):
    marker = cwd / f"lost-{pane.sdk}.effect"
    identity = str(uuid.uuid4())
    value = pane.call(*start_args(f"printf x >> {marker.name}; printf recovered", identity),
                      code=1, lose_receipt_after=marker)
    assert value == {"exec_id": identity, "result": {"status": "outcome_unknown"}}, value
    disposition = pane.call("status", identity)
    assert disposition == {"exec_id": identity, "result": {
        "status": "exited", "code": 0, "output": expected_output("recovered", ""),
    }}, disposition
    assert marker.read_bytes() == b"x"
    different = f"wrong-{pane.sdk}.effect"
    repeated = pane.call(*start_args(f"/usr/bin/touch {different}", identity), code=1)
    assert repeated == {"exec_id": identity, "result": {"status": "outcome_unknown"}}, repeated
    assert pane.call("status", identity) == disposition and not (cwd / different).exists()


def explicit_cancel(pane, cwd):
    prefix = f"explicit-{pane.sdk}"
    marker = cwd / f"{prefix}.ready"
    identity = str(uuid.uuid4())
    value = pane.call(*start_args(shell_script(prefix), identity, 20_000),
                      code=1, lose_receipt_after=marker)
    assert value == {"exec_id": identity, "result": {"status": "outcome_unknown"}}, value
    assert pane.call("status", identity) == {"exec_id": identity, "result": {"status": "accepted"}}
    value = pane.call("cancel", identity)
    assert value["exec_id"] == identity and value["result"]["status"] in ("accepted", "cancelled")

    def cancelled():
        value = pane.call("status", identity)
        if value["result"]["status"] == "accepted":
            return False
        assert value == {"exec_id": identity, "result": {
            "status": "cancelled", "output": expected_output("started", "error"),
        }}, value
        return True

    ssh.until(cancelled)
    check_reaped(cwd, prefix)


def launch_panes(aurl, owner, scope, connection, workspace, rows, work,
                 sdks=("rust", "node", "rust", "node")):
    runs = []
    screen = WebSocket(aurl, owner.split("=", 1)[1])
    try:
        headers = {"Soda-Connection-Id": screen.connection}

        def post(body, expected):
            status, _, reply = ssh.http(aurl, "POST", LAUNCH, body, owner, headers)
            assert status == expected, (status, reply)
            return reply

        for sdk in sdks:
            operation = str(uuid.uuid4())
            row = rows[sdk].pop(0)
            post(dict(action="launch", operation_id=operation, request_id=row["request_id"],
                      scope_id=scope, connection_id=connection, workspace_id=workspace), 202)
            receipt = {}

            def launched():
                receipt.update(post(dict(action="status", operation_id=operation), 200))
                assert receipt["state"] not in ("failed", "unknown"), receipt
                return receipt["state"] == "launched"

            ssh.until(launched)
            runs.append(Pane(sdk, work, receipt["location"]))
    finally:
        screen.close()
    return runs


def disconnect(aurl, owner, peer):
    catalogue = ssh.cli_command(aurl, owner, ["machine", "list"])
    machine = catalogue["machines"][0]["id"]
    reference = ["--runtime-id", catalogue["runtime_id"], "--operation-id", str(uuid.uuid4())]
    receipt = ssh.cli_command(aurl, owner, [
        "machine", "disable", machine, *reference, "--expected-revision", catalogue["revision"],
    ])
    assert receipt["status"] == "accepted"

    def disconnected():
        receipt = ssh.cli_command(aurl, owner, ["machine", "status", *reference])
        assert receipt["status"] not in ("failed", "cancelled", "unknown"), receipt
        return receipt["status"] == "succeeded"

    ssh.until(disconnected, 18)
    ssh.until(lambda: peer.done == peer.executions or peer.errors)
    assert not peer.errors


def disconnect_and_reap(aurl, owner, panes, cwd, peer, observe):
    live = []
    earliest_expiry = time.monotonic() + 60
    for pane in panes:
        prefix = f"disconnect-{pane.sdk}"
        identity = str(uuid.uuid4())
        base = pane.begin(*start_args(shell_script(prefix, hold=90), identity, 60_000))
        ssh.until(lambda: (cwd / f"{prefix}.ready").is_file())
        assert not gone(int((cwd / f"{prefix}.pid").read_text()))
        live.append((pane, identity, prefix, base))
    assert observe()["status"] == "exited"

    assert all(not gone(int((cwd / f"{prefix}.pid").read_text())) for _, _, prefix, _ in live)
    disconnect(aurl, owner, peer)
    ssh.until(lambda: all(gone(int((cwd / f"{prefix}.pid").read_text()))
                          for _, _, prefix, _ in live), 6)
    for _, _, prefix, _ in live:
        check_reaped(cwd, prefix)
    assert time.monotonic() < earliest_expiry
    for pane, identity, prefix, base in live:
        assert result(base, 1) == {"exec_id": identity, "result": {"status": "outcome_unknown"}}
        value = pane.call("status", identity, code=1)
        assert value == {"exec_id": identity, "result": {"status": "rejected", "error": "stale_pane"}}, value
        fresh = str(uuid.uuid4())
        forbidden = f"after-{prefix}.effect"
        value = pane.call(*start_args(f"/usr/bin/touch {forbidden}", fresh), code=1)
        assert value == {"exec_id": fresh, "result": {"status": "not_sent", "error": "stale_pane"}}, value
        assert not (cwd / forbidden).exists()


def exercise(aurl, atoken, astate, peer, workspace, rows, cwd):
    boot = json.loads((astate / "bridge.json").read_text())["server_instance_id"]
    owner, _, scope, _, connection = ssh.check_management(aurl, atoken, boot, peer.instance)
    work = astate / "machine-work" / peer.instance / workspace
    panes = launch_panes(aurl, owner, scope, connection, workspace, rows, work)

    identities = [basic(pane, cwd, index) for index, pane in enumerate(panes)]
    foreign = panes[0].call("status", identities[1], code=1)
    assert foreign == {"exec_id": identities[1], "result": {
        "status": "rejected", "error": "not_found",
    }}, foreign
    outside = cwd.parent.parent / "outside"
    outside.mkdir()
    (cwd.parent / "linked").symlink_to(outside, target_is_directory=True)
    for pane, directory in zip(panes, ("missing", "linked")):
        value = pane.call("--cwd", directory, "--", "/usr/bin/touch escaped", code=1)
        assert value["result"] == {"status": "start_failed"}, value
    assert not (outside / "escaped").exists() and not any(cwd.parent.rglob("escaped"))
    for pane in panes[:2]:
        timeout(pane, cwd)
        interrupt(pane, cwd)
    for pane in panes[2:]:
        recover_lost_receipt(pane, cwd)
        explicit_cancel(pane, cwd)
    paired = work / "paired"
    assert (paired / "site").read_text() == "A"
    assert not any(paired.glob("count-*")) and not any(paired.glob("lost-*.effect"))
    disconnect_and_reap(
        aurl, owner, panes[2:], cwd, peer,
        lambda: panes[0].call("status", identities[0])["result"],
    )


def run_fixture(exercise_cases, *, arguments=None, install=install_engine, engine="codex",
                separate_home=False):
    if arguments is None:
        arguments = sys.argv[1:]
    ssh.binary, rust, node, sodactl = (str(Path(item).resolve(strict=True)) for item in arguments)
    ssh.cli_binary = sodactl
    with tempfile.TemporaryDirectory(prefix="soda-ssh-operator-exec-a-") as temporary:
        root = Path(temporary)
        home = root
        if separate_home:
            home = root / "home"
            home.mkdir(mode=0o700)
        env = {"HOME": str(home), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
        project = root / "project"
        cwd = project / "paired"
        cwd.mkdir(parents=True, mode=0o700)
        (project / "task.md").write_text("isolated operator exec fixture")
        (cwd / "site").write_text("B")
        state = root / "B"
        workspace, receipts, token = seed(
            state, env, root, project, rust, node, observe=True, claude=engine == "claude",
        )
        with ssh.server(state, env, root) as (server, _, restart_token):
            assert restart_token is None and token
            ssh.until(lambda: all(path.is_file() for path in receipts.values()))
            rows = {sdk: json.loads(path.read_text()) for sdk, path in receipts.items()}
            instance = json.loads((state / "bridge.json").read_text())["server_instance_id"]
            peer = ssh.Peer(root, state, instance)
            peer.server_pid = server.pid
            try:
                aenv = ssh.ssh_environment(root, env, peer)
                aenv["PATH"] = str(root / "bin")
                install(root, sodactl)
                astate = root / "A"
                ssh.catalog(astate, state)
                with ssh.server(astate, aenv, root) as (a, aurl, atoken):
                    ssh.until(lambda: peer.traces and peer.traces[0].roundtrip or peer.errors, 22)
                    assert not peer.errors
                    exercise_cases(aurl, atoken, astate, peer, workspace, rows, cwd)
                    ssh.stop_a(a)
            finally:
                peer.close()
            server.send_signal(signal.SIGTERM)
            assert server.wait(timeout=15) == 0 and server.stderr.read() == b""


def main():
    run_fixture(exercise)
    print(json.dumps({
        "actual_open_ssh_project_exec_a": True,
        "sdk_ptys": ["rust", "node", "rust", "node"],
        "b_fixed_cwd_and_both_streams": 4,
        "execution_deadline_reaps": 2,
        "ctrl_c_reaps_same_id": 2,
        "standalone_cancel_reaps_same_id": 2,
        "lost_receipt_recovers_once": 2,
        "reused_id_with_other_input_does_not_adopt_old_result": 2,
        "physical_disconnect_reaps_and_refuses": 2,
        "held_login_survives_approval_window": True,
        "short_channel_slots_are_free_during_long_execution": True,
        "invalid_cwd_and_other_operator_denied": True,
    }))


if __name__ == "__main__":
    main()
