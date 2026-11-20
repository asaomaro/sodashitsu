"""Deliver schedules to actual foreground CLI sessions with official hooks."""

import json
from pathlib import Path
from queue import Empty
import shlex
import shutil
import sys
import tempfile

import smoke_machine_ssh as ssh
from smoke_machine_operator_real_input import (
    hook_events,
    require_no_model_input,
    run,
    wait_for_official_input,
)
from smoke_schedule_runtime import SCHEDULES, clock, http, line, select, start, stop, until


def login(url, token):
    _, headers = http(url, "POST", "/api/v1/login", {"token": token})
    return headers["Set-Cookie"].split(";", 1)[0]


def logout(url, owner):
    http(url, "POST", "/api/v1/logout", cookie=owner)
    http(url, "GET", SCHEDULES, cookie=owner, expected=401)


def check(engine, hits, url, token, owner, second_owner, root, locations):
    logout(url, second_owner)
    reported = wait_for_official_input(engine, url, owner, root, locations)
    planned = {}
    automatic_at = None
    for index, (sdk, location) in enumerate(locations):
        pane = location["pane_id"]
        payload = {key: location[key] for key in ("workspace_id", "run_id", "pane_id")}
        status, _, report = ssh.http(url, "POST", "/api/v1/agents/reported", payload, owner)
        assert status == 200 and report["agent"]["session_id"] == reported[pane][1], report
        assert all(report[key] == value for key, value in payload.items()), report
        automatic = index == 1
        if automatic:
            automatic_at = clock() + 3_000
            trigger = {"kind": "interval", "start_ms": automatic_at, "every_minutes": 1}
        else:
            trigger = {"kind": "once", "at_ms": clock()}
        message = f"Scheduled input from {sdk} on {engine} · 確認"
        draft = {
            "label": f"{engine} {sdk}",
            "enabled": automatic,
            "trigger": trigger,
            "action": {"kind": "agent", "pane_id": pane, "text": message},
            "timeout_seconds": 15,
        }
        saved, _ = http(url, "POST", SCHEDULES, draft, owner, 201)
        job = saved["id"]
        run_id = None
        if not automatic:
            started, _ = http(url, "POST", f"{SCHEDULES}/{job}/run", cookie=owner, expected=202)
            run_id = started["id"]
        planned[pane] = (message, job, run_id, sdk, payload)

    logout(url, owner)
    logged_out_at = clock()
    assert logged_out_at < automatic_at

    seen = set()
    for _ in planned:
        try:
            pane, model_text = hits.get(timeout=15)
        except Empty as error:
            reader = login(url, token)
            document, _ = http(url, "GET", SCHEDULES, cookie=reader)
            jobs = {entry[1] for entry in planned.values()}
            states = {row["job_id"]: row["state"] for row in document["runs"] if row["job_id"] in jobs}
            raise AssertionError(f"{engine} model delivery deadline: {states}") from error
        assert pane not in seen and pane in planned, pane
        expected, _, run_id, _, _ = planned[pane]
        assert model_text == expected, (pane, model_text)
        if run_id is None:
            assert clock() >= automatic_at
        seen.add(pane)
    require_no_model_input(hits, "a completed schedule replayed its input")

    reader = login(url, token)
    for pane, (_, job, run_id, sdk, payload) in planned.items():
        result = until(lambda: select(
            http(url, "GET", SCHEDULES, cookie=reader)[0],
            run=run_id, job=job, finished=True,
        ))
        assert result["state"]["kind"] == "sent" and result["state"]["exit_code"] is None, result
        if run_id is None:
            assert logged_out_at < automatic_at <= result["started_ms"]
            document, _ = http(url, "GET", SCHEDULES, cookie=reader)
            next_run, = (entry["next_ms"] for entry in document["jobs"] if entry["id"] == job)
            assert next_run > result["started_ms"]
        marker = json.loads((root / "isolated-model-input" / pane / "run.json").read_text())
        assert marker["run"] == payload["run_id"] and ssh.process_start(marker["pid"]) is not None
        location, _, report = ssh.http(url, "POST", "/api/v1/agents/reported", payload, reader)
        assert location == 200 and report["agent"]["session_id"] == reported[pane][1], report
        if engine == "codex":
            events = root / "isolated-model-input" / pane / "hooks.ndjson"
            def submissions():
                entries = [event for event in hook_events(events)
                           if event["hook_event_name"] == "UserPromptSubmit"]
                return entries if len(entries) >= 2 else None

            observed = until(submissions)
            assert len(observed) == 2 and all(event["session_id"] == reported[pane][1] for event in observed)
            assert observed[0]["turn_id"] != observed[1]["turn_id"]
        print(json.dumps({"engine": engine, "sdk": sdk, "schedule_run_id": result["id"],
                          "action": "auto-after-logout" if run_id is None else "manual",
                          "original_pane_run": True, "exact_model_input_once": True}), flush=True)


RECOVERY_PANE = r"""
import json
import os
from pathlib import Path
import subprocess
import tty

tty.setraw(0)
run = os.environ["SODA_PANE_RUN_ID"]
session = "schedule-recovery-" + run
os.write(1, "\x1b[2J\x1b[22;1H› \x1b[23;1H  ? for shortcuts\x1b[22;3H".encode())
with open("received-" + run, "ab", buffering=0) as data:
    def report(name, **fields):
        result = subprocess.run([SODACTL, "agent", "report-hook", "--engine", "codex"],
                                input=json.dumps(dict(hook_event_name=name, session_id=session, **fields)),
                                capture_output=True, text=True, check=True, timeout=5)
        assert not result.stderr, result.stderr
    report("SessionStart", source="startup")
    report("UserPromptSubmit", turn_id="recovery-turn")
    report("Stop", turn_id="recovery-turn", stop_hook_active=False)
    Path("reports-" + run).touch()
    while True:
        part = os.read(0, 4096)
        if not part:
            break
        data.write(part)
"""


def exercise_recovery(soda, sodactl, root):
    project = root / "project"
    project.mkdir()
    (root / "home").mkdir()
    program = project / "codex"
    shutil.copy2("/usr/bin/python3", program)
    script = project / "pane.py"
    script.write_text(f"SODACTL = {sodactl!r}\n" + RECOVERY_PANE)
    shell = project / "enter"
    shell.write_text(f"#!/bin/sh\nexec {shlex.quote(str(program))} {shlex.quote(str(script))}\n")
    shell.chmod(0o700)
    state = root / "state" / "schedules.json"
    message = "scheduled recovery input"

    with start(soda, root) as (process, url):
        boot = line(process.stderr)
        assert boot["event"] == "token_created"
        _, headers = http(url, "POST", "/api/v1/login", {"token": boot["token"]})
        owner = headers["Set-Cookie"].split(";", 1)[0]
        pane, _ = http(url, "POST", "/api/v1/workspaces",
                       {"cwd": str(project), "shell": str(shell)}, owner, 201)
        pane = pane["pane_id"]
        status_path = f"/api/v1/panes/{pane}/status"
        current, _ = http(url, "GET", status_path, cookie=owner)
        old_pane_run = current["run_id"]
        until(lambda: (project / f"reports-{old_pane_run}").exists(), timeout=4)
        due = clock() + 8_000
        draft = {"label": "Recovery", "enabled": True,
                 "trigger": {"kind": "once", "at_ms": due},
                 "action": {"kind": "agent", "pane_id": pane, "text": message},
                 "timeout_seconds": 10}
        saved, _ = http(url, "POST", SCHEDULES, draft, owner, 201)
        job = saved["id"]
        accepted, _ = http(url, "POST", f"{SCHEDULES}/{job}/run", cookie=owner, expected=202)
        old = accepted["id"]
        checkpoint = state.read_bytes()
        assert select(json.loads(checkpoint), run=old, job=job)["state"]["phase"] == "running"
        old_input = project / f"received-{old_pane_run}"
        until(lambda: old_input.read_bytes() == message.encode(), timeout=4)
        stop(process)
        stopped = select(json.loads(state.read_bytes()), run=old, job=job, finished=True)
        assert stopped["state"]["kind"] == "unknown", stopped
        assert old_input.read_bytes() == message.encode()
        state.write_bytes(checkpoint)

    with start(soda, root) as (_, url):
        document, _ = http(url, "GET", SCHEDULES, cookie=owner)
        restored = select(document, run=old, job=job, finished=True)
        assert restored["state"]["kind"] == "interrupted", restored
        assert [row["id"] for row in document["runs"] if row["job_id"] == job] == [old]
        current, _ = http(url, "GET", status_path, cookie=owner)
        assert current["status"] == "not_running"
        http(url, "POST", f"/api/v1/panes/{pane}/start", cookie=owner)
        current, _ = http(url, "GET", status_path, cookie=owner)
        new_pane_run = current["run_id"]
        assert new_pane_run != old_pane_run
        until(lambda: (project / f"reports-{new_pane_run}").exists(), timeout=4)
        received = project / f"received-{new_pane_run}"
        assert clock() < due
        assert received.read_bytes() == b""

        def new_result():
            document, _ = http(url, "GET", SCHEDULES, cookie=owner)
            rows = [row for row in document["runs"] if row["job_id"] == job and row["id"] != old]
            if rows and rows[0]["state"]["phase"] == "finished":
                assert len(rows) == 1
                assert select(document, run=old, job=job) == restored
                return rows[0]

        result = until(new_result, timeout=15)
        assert result["state"]["kind"] == "sent", result
        expected = message.encode() + b"\r"
        until(lambda: received.read_bytes() == expected)
        assert received.read_bytes() == expected
    print(json.dumps({"restored_without_replay": old, "next_schedule_delivery": result["id"]}), flush=True)


if __name__ == "__main__":
    if sys.argv[1] == "--recovery":
        _, soda, sodactl = sys.argv[1:]
        with tempfile.TemporaryDirectory(prefix="soda-schedule-agent-recover-") as temporary:
            exercise_recovery(Path(soda).resolve(strict=True),
                              str(Path(sodactl).resolve(strict=True)), Path(temporary))
    else:
        engine, executable, *arguments = sys.argv[1:]
        assert engine in ("claude", "codex")
        run(engine, executable, arguments,
            screen_only=False, deferred=False, codex_stop=engine == "codex", scenario=check)
