"""Exercise the operator-only command service through isolated system OpenSSH."""

import hashlib
import json
import os
from pathlib import Path
import signal
import sys
import tempfile
import uuid

from smoke_machine_operator import login, raw_link, seed
from smoke_machine_operator_project_edit import launch
import smoke_machine_ssh as ssh

BASE = "/api/v1/internal/work/operator-project-exec/"
REPLY_BYTES = 800 * 1024
OUTPUT_BYTES = 64 * 1024


def call(bridge, realm, kind, request, expected=200, *, channel_kind="operator-requests", method="POST"):
    response = bridge.http(realm, BASE + kind, method, request, kind=channel_kind,
                           max_reply=REPLY_BYTES + 8192)
    headers, divider, body = response.partition(b"\r\n\r\n")
    assert divider and headers.split(b" ", 2)[1] == str(expected).encode(), headers
    assert b"set-cookie" not in headers.lower()
    assert b"cache-control: no-store" in headers.lower()
    value = json.loads(body)
    if expected != 200:
        assert set(value) == {"error"}
        return None
    correlation = ("workspace_id", "request_id", "run_id", "exec_id")
    assert set(value) == set(correlation) | {"result"}
    assert all(value[key] == request[key] for key in correlation)
    return value["result"]


def new_job(scope):
    return dict(scope, exec_id=str(uuid.uuid4()))


def proposal(job, script, *, directory="", timeout_ms=7000):
    return dict(job, command=script, directory=directory, timeout_ms=timeout_ms)


def expected_input(start):
    digest = hashlib.sha256(b"sodashitsu-project-exec-v1")
    for key in ("command", "directory"):
        value = start[key].encode("utf-8")
        digest.update(len(value).to_bytes(8, "big"))
        digest.update(value)
    digest.update(start["timeout_ms"].to_bytes(16, "big"))
    return digest.hexdigest()


def terminal(bridge, realm, job):
    result = None

    def finished():
        nonlocal result
        result = call(bridge, realm, "status", job)
        return result["status"] != "accepted"

    ssh.until(finished)
    return result


def discard_reply(bridge, channel):
    # The request has already started a fixture shell. Close only this HTTP
    # channel and discard frames from its unread response until acknowledged.
    bridge.control(14, channel, {"reason": "cancelled"})
    for _ in range(128):
        frame, target, data = bridge.read()
        if target == channel:
            if frame == 15:
                return
            if frame in (11, 13):
                continue
        bridge.handle_control(frame, target, data)
    raise AssertionError("unobserved start channel did not close")


def gone(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return True
    return False


def one_execution(bridge, realm, foreign, scope, project, sdk):
    directory = f"{sdk} nested"
    cwd = project / directory
    cwd.mkdir()
    job = new_job(scope)
    script = ("printf x >> invocations; /usr/bin/touch ready; "
              "while [ ! -f release ]; do /bin/sleep .01; done; "
              "pwd -P; printf 'stderr' >&2; exit 19")
    start = proposal(job, script, directory=directory)
    call(bridge, foreign, "start", start, 404)
    call(bridge, realm, "start", start, 404, channel_kind="http")
    call(bridge, realm, "start", start, 404, method="GET")
    call(bridge, realm, "start", dict(start, directory="../outside"), 400)
    call(bridge, realm, "status", dict(job, command="unexpected"), 400)
    call(bridge, realm, "status", dict(job, run_id=str(uuid.uuid4())), 404)
    call(bridge, realm, "status", job, 404)
    channel = bridge.begin_http(realm, BASE + "start", "POST", start, kind="operator-requests")
    ssh.until(lambda: (cwd / "ready").is_file())
    discard_reply(bridge, channel)
    assert call(bridge, realm, "status", job) == {"status": "accepted"}
    assert call(bridge, realm, "start", start) == {"status": "accepted"}
    call(bridge, realm, "start", dict(start, timeout_ms=6999), 409)
    (cwd / "release").touch()
    done = terminal(bridge, realm, job)
    assert done == {
        "status": "exited", "code": 19,
        "output": {"stdout": str(cwd.resolve()) + "\n", "stderr": "stderr",
                   "stdout_truncated": False, "stderr_truncated": False},
    }, done
    assert call(bridge, realm, "start", start) == done
    assert (cwd / "invocations").read_bytes() == b"x"

    job = new_job(scope)
    large = ("/usr/bin/head -c 70000 /dev/zero & "
             "/usr/bin/head -c 71000 /dev/zero >&2 & wait")
    assert call(bridge, realm, "start", proposal(job, large)) == {"status": "accepted"}
    done = terminal(bridge, realm, job)
    assert done["status"] == "exited" and done["code"] == 0
    assert done["output"] == {
        "stdout": "\0" * OUTPUT_BYTES, "stderr": "\0" * OUTPUT_BYTES,
        "stdout_truncated": True, "stderr_truncated": True,
    }


def deadline_execution(bridge, realm, scope, project, sdk):
    directory = f"deadline-{sdk}"
    cwd = project / directory
    cwd.mkdir()
    job = new_job(scope)
    script = ("printf started; printf error >&2; printf '%s' \"$$\" > pid; "
              "/bin/sleep 10; /usr/bin/touch leaked")
    assert call(bridge, realm, "start", proposal(job, script, directory=directory,
                                                 timeout_ms=1500)) == {"status": "accepted"}
    done = terminal(bridge, realm, job)
    assert done == {
        "status": "timed_out",
        "output": {"stdout": "started", "stderr": "error",
                   "stdout_truncated": False, "stderr_truncated": False},
    }, done
    assert gone(int((cwd / "pid").read_text())) and not (cwd / "leaked").exists()


def process_jobs(bridge, realm, scopes, project):
    records = []
    for name, sdk in (("cancel-a", "rust"), ("cancel-b", "node"),
                      ("disconnect-rust", "rust"), ("disconnect-node", "node")):
        disconnect = name.startswith("disconnect-")
        sleep_seconds, timeout_ms = (60, 45000) if disconnect else (45, 35000)
        script = ("printf started; printf error >&2; printf '%s' \"$$\" > pid; "
                  f"/usr/bin/touch ready; /bin/sleep {sleep_seconds}; /usr/bin/touch leaked")
        cwd = project / name
        cwd.mkdir()
        job = new_job(scopes[sdk])
        records.append((job, proposal(job, script, directory=name, timeout_ms=timeout_ms), cwd))
    for _, start, cwd in records[:2]:
        assert call(bridge, realm, "start", start) == {"status": "accepted"}
        ssh.until(lambda: (cwd / "ready").is_file())
    a, b, *held = records
    a_pid = int((a[2] / "pid").read_text())
    b_pid = int((b[2] / "pid").read_text())
    assert not gone(a_pid) and not gone(b_pid)
    call(bridge, realm, "start", held[0][1], 429)
    assert call(bridge, realm, "status", a[0]) == {"status": "accepted"}
    for (job, start, cwd), pid in ((a, a_pid), (b, b_pid)):
        variations = (
            dict(start, command=start["command"] + "; exit 0"),
            dict(start, directory=""),
            dict(start, timeout_ms=start["timeout_ms"] + 1),
        )
        for different in variations:
            guard = dict(job, expected_input=expected_input(different))
            call(bridge, realm, "status", guard, 409)
            call(bridge, realm, "cancel", guard, 409)
        assert not gone(pid)
        guard = dict(job, expected_input=expected_input(start))
        assert call(bridge, realm, "status", guard) == {"status": "accepted"}
        call(bridge, realm, "cancel", guard)
        done = terminal(bridge, realm, job)
        assert done == {
            "status": "cancelled",
            "output": {"stdout": "started", "stderr": "error",
                       "stdout_truncated": False, "stderr_truncated": False},
        }, done
        assert gone(pid) and not (cwd / "leaked").exists()
    running = []
    for job, start, cwd in held:
        assert call(bridge, realm, "start", start) == {"status": "accepted"}
        ssh.until(lambda: (cwd / "ready").is_file())
        pid = int((cwd / "pid").read_text())
        assert not gone(pid)
        running.append((job, start, cwd, pid))
    return running


def main():
    soda, rust, node = (str(Path(item).resolve(strict=True)) for item in sys.argv[1:])
    ssh.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-ssh-project-exec-") as temporary:
        root = Path(temporary)
        env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
        project = root / "project"
        project.mkdir(mode=0o700)
        (project / "task.md").write_text("isolated operator exec fixture")
        state = root / "B"
        workspace, rows, token = seed(state, env, root, project, rust, node, observe=True)
        with ssh.server(state, env, root) as (server, url, restart_token):
            assert restart_token is None
            ssh.until(lambda: all(path.is_file() for path in rows.values()))
            instance = json.loads((state / "bridge.json").read_text())["server_instance_id"]
            peer = ssh.Peer(root, state, instance)
            try:
                cookie = login(url, token)
                for kind in ("start", "status", "cancel"):
                    assert ssh.http(url, "POST", BASE + kind, {}, cookie)[0] == 404
                with raw_link(peer, env, root) as bridge:
                    realm = bridge.realm()["realm_id"]
                    foreign = bridge.realm()["realm_id"]
                    scopes = {}
                    for sdk in ("rust", "node"):
                        row = json.loads(rows[sdk].read_text())[0]
                        scope = launch(bridge, realm, workspace, row)
                        scopes[sdk] = scope
                        one_execution(bridge, realm, foreign, scope, project, sdk)
                        deadline_execution(bridge, realm, scope, project, sdk)
                    running = process_jobs(bridge, realm, scopes, project)
                    assert all(not gone(pid) for _, _, _, pid in running)
                for _, _, directory, pid in running:
                    ssh.until(lambda: gone(pid))
                    assert not (directory / "leaked").exists()
                with raw_link(peer, env, root) as new_link:
                    new_realm = new_link.realm()["realm_id"]
                    for job, start, _, _ in running:
                        call(new_link, new_realm, "status", job, 404)
                        call(new_link, new_realm, "start", start, 404)
                        call(new_link, new_realm, "cancel", job, 404)
                ssh.until(lambda: peer.done == peer.executions or peer.errors)
                assert not peer.errors and peer.executions == 2
            finally:
                peer.close()
            server.send_signal(signal.SIGTERM)
            assert server.wait(timeout=15) == 0 and server.stderr.read() == b""
    print(json.dumps({
        "actual_open_ssh_project_exec_b": True,
        "sdk_runs": ["rust", "node"],
        "lost_http_response_recovers_once": True,
        "fixed_cwd_and_both_streams": True,
        "per_stream_limit": OUTPUT_BYTES,
        "deadline_reaped_after_wire_submission": 2,
        "retired_circuit_reaped_pids": 2,
        "two_live_slots_cancel_and_reuse": True,
        "different_live_input_checks": 12,
        "link_disconnect_reaps_and_denies_old_scope": True,
        "foreign_actor_generic_and_public_routes_denied": True,
    }))


if __name__ == "__main__":
    main()
