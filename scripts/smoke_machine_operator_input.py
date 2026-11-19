#!/usr/bin/env python3
"""Drive consecutive A/B follow-ups from both SDKs to real owned PTYs."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import signal
import sys
import tempfile
import time
import uuid

from native_ws import WebSocket
import smoke_machine_ssh as ssh
from smoke_machine_operator import LAUNCH, extension_query, seed


def install_agent(root, sodactl):
    agent = root / "bin" / "claude"
    agent.write_text(f"#!/usr/bin/python3\nSODACTL = {sodactl!r}\n" + """
import json, os, pathlib, select, subprocess, time, tty

tty.setraw(0)
pane = os.environ["SODA_PANE_ID"]
session = "fixture-" + pane
input_path = pathlib.Path("received-" + pane)
observe = pathlib.Path("report-" + pane)
ready = pathlib.Path("engine-ready-" + pane)

def hook(name, **extra):
    fields = dict(hook_event_name=name, session_id=session, **extra)
    result = subprocess.run([SODACTL, "agent", "report-hook", "--engine", "claude"],
                            input=json.dumps(fields), text=True, capture_output=True, timeout=3)
    assert result.returncode == 0 and not result.stdout and not result.stderr

hook("SessionStart", source="startup")
with input_path.open("ab", buffering=0) as f:
    ready.touch()
    deadline = time.monotonic() + 60
    while time.monotonic() < deadline:
        if observe.exists():
            observe.unlink()
            hook("Notification", notification_type="idle_prompt", message="fixture only")
        if select.select([0], [], [], .025)[0]:
            data = os.read(0, 4096)
            if not data:
                break
            f.write(data)
""")
    agent.chmod(0o700)


def prompt(root, kind, payload, action):
    replies = extension_query(root, kind, json.dumps(dict(payload, action=action)))
    assert len(replies) == 1, "expected a single SDK receipt"
    return replies[0]


def exercise(aurl, atoken, astate, peer, workspace, receipts, project, root):
    boot = json.loads((astate / "bridge.json").read_text())["server_instance_id"]
    owner, _, scope, _, connection = ssh.check_management(aurl, atoken, boot, peer.instance)
    work = astate / "machine-work" / peer.instance / workspace
    typed = []
    running = []
    screen = WebSocket(aurl, owner.split("=", 1)[1])
    try:
        headers = {"Soda-Connection-Id": screen.connection}

        def post(payload, expected):
            code, _, reply = ssh.http(aurl, "POST", LAUNCH, payload, owner, headers)
            assert code == expected, (code, reply)
            return reply

        for kind in ("rust", "node"):
            row = receipts[kind][0]
            assert row["kind"] == "claude"
            operation = str(uuid.uuid4())
            proposal = dict(
                action="launch", operation_id=operation, request_id=row["request_id"],
                scope_id=scope, connection_id=connection, workspace_id=workspace,
            )
            post(proposal, 202)
            current = {}

            def started():
                current.update(post(dict(action="status", operation_id=operation), 200))
                assert current["state"] not in ("failed", "unknown"), current
                return current["state"] == "launched"

            ssh.until(started)
            pane = current["location"]["pane_id"]
            run = current["location"]["run_id"]
            ssh.until(lambda: (work / ("engine-ready-" + pane)).exists())
            received = work / ("received-" + pane)
            signal_waiting = work / ("report-" + pane)
            assert received.read_bytes() == b""
            ssh.until(lambda: extension_query(root, kind, row["request_id"])[0]["state"] == "launched")
            target = {key: row[key] for key in ("pane_id", "instance_id", "request_id")}
            notices = b""
            file_bytes = 0
            staged_paths = []
            history = []
            for position in (1, 2):
                relative = f"{kind}-additional-{position}.md"
                prefix = f"private fixture body {position}\n".encode()
                private = prefix + b"\x1b" * (64 * 1024 - len(prefix))
                (project / relative).write_bytes(private)
                queue = dict(target, task_file=relative)
                receipt = prompt(root, kind, queue, "prompt")
                assert receipt["state"] == "queued", receipt
                status = dict(target, instruction_id=receipt["instruction_id"])
                if history:
                    # The second instruction requires a fresh ready report.
                    time.sleep(3.2)
                assert prompt(root, kind, status, "prompt_status") == receipt
                assert received.read_bytes() == notices
                (project / relative).unlink()
                signal_waiting.touch()

                def sent():
                    result = prompt(root, kind, status, "prompt_status")
                    assert result["state"] in ("queued", "delivering", "sent"), result
                    return result["state"] == "sent"

                ssh.until(sent, 15)
                filename = f'{receipt["instruction_id"]}.md'
                staged = work / ".soda-prompts" / filename
                assert staged.stat().st_mode & 0o777 == 0o600
                body = staged.read_bytes()
                assert body == private
                staged_paths.append(staged)
                file_bytes += len(body)
                notices += f"Read .soda-prompts/{filename} and carry out the additional instruction.\r".encode()
                ssh.until(lambda: received.stat().st_size >= len(notices))
                assert received.read_bytes() == notices
                history.append((queue, status, dict(receipt, state="sent")))

            assert len({entry[2]["instruction_id"] for entry in history}) == 2
            assert all(path.is_file() for path in staged_paths)
            for queue, status, receipt in history:
                assert prompt(root, kind, queue, "prompt") == receipt
                assert prompt(root, kind, status, "prompt_status") == receipt
            signal_waiting.touch()
            ssh.until(lambda: not signal_waiting.exists())
            # Another eligible report cannot replay either completed instruction.
            time.sleep(3.2)
            assert received.read_bytes() == notices
            running.append((pane, run, staged_paths))
            typed.append({"sdk": kind, "instructions": len(history), "notice_bytes": len(notices),
                          "snapshot_bytes": file_bytes})

        def stop_run(selected):
            pane, run, paths = selected
            assert all(path.is_file() for path in paths)
            code, _, _ = ssh.http(aurl, "POST", f"/api/v1/panes/{pane}/stop", cookie=owner,
                                  extra_headers={**headers, "Soda-Run-Id": run})
            assert code == 200
            ssh.until(lambda: not any(path.exists() for path in paths))

        with ThreadPoolExecutor(max_workers=2) as executor:
            list(executor.map(stop_run, running))
    finally:
        screen.close()
    return typed


def main():
    ssh.binary, rust, node, sodactl = (str(Path(item).resolve(strict=True)) for item in sys.argv[1:])
    with tempfile.TemporaryDirectory(prefix="soda-ssh-operator-input-") as temporary:
        root = Path(temporary)
        env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
        project = root / "project"
        project.mkdir(mode=0o700)
        (project / "task.md").write_text("initial fixture request\n")
        bstate = root / "B"
        workspace, paths, _ = seed(bstate, env, root, project, rust, node, observe=True, claude=True)
        with ssh.server(bstate, env, root) as (b, _, _):
            ssh.until(lambda: all(path.is_file() for path in paths.values()))
            rows = {kind: json.loads(path.read_text()) for kind, path in paths.items()}
            instance = json.loads((bstate / "bridge.json").read_text())["server_instance_id"]
            peer = ssh.Peer(root, bstate, instance)
            try:
                aenv = ssh.ssh_environment(root, env, peer)
                aenv["PATH"] = str(root / "bin")
                install_agent(root, sodactl)
                astate = root / "A"
                ssh.catalog(astate, bstate)
                with ssh.server(astate, aenv, root) as (a, aurl, atoken):
                    ssh.until(lambda: peer.traces and peer.traces[0].roundtrip or peer.errors, 22)
                    assert not peer.errors
                    typed = exercise(aurl, atoken, astate, peer, workspace, rows, project, root)
                    ssh.stop_a(a, connected=True)
                ssh.until(lambda: peer.done == peer.executions or peer.errors)
                assert not peer.errors
            finally:
                peer.close()
            b.send_signal(signal.SIGTERM)
            assert b.wait(timeout=15) == 0 and b.stderr.read() == b""
    print(json.dumps({"scope": "actual A wait hooks, native PTY and OpenSSH to B SDKs",
                      "actual_additional_input": typed, "duplicate_input_denied": True,
                      "staged_file_removed_after_stop": True, "stopped_concurrently": True}))


if __name__ == "__main__":
    main()
