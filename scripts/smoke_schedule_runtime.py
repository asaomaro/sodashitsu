#!/usr/bin/env python3
"""Exercise authenticated scheduling on an isolated native soda binary."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import selectors
import subprocess
import sys
import tempfile
import time
from urllib.error import HTTPError
from urllib.request import ProxyHandler, Request, build_opener

from native_ws import WebSocket

SCHEDULES = "/api/v1/schedules"
OPENER = build_opener(ProxyHandler({}))


def line(stream):
    with selectors.DefaultSelector() as waiting:
        waiting.register(stream, selectors.EVENT_READ)
        assert waiting.select(10), "isolated server readiness deadline"
        return json.loads(stream.readline())


@contextmanager
def start(soda, root):
    env = {"HOME": str(root / "home"), "PATH": os.defpath, "LANG": "C.UTF-8",
           "SODA_SCHEDULE_SMOKE_VALUE": "current"}
    process = subprocess.Popen(
        [soda, "serve", "--state-dir", root / "state", "--listen", "127.0.0.1:0"],
        cwd=root, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    )
    try:
        ready = line(process.stdout)
        assert ready["event"] == "ready" and ready["api_version"] == 1
        yield process, ready["url"]
    finally:
        if process.poll() is None:
            stop(process)


def stop(process):
    process.terminate()
    try:
        process.communicate(timeout=12)
    finally:
        if process.poll() is None:
            process.kill()
            process.communicate(timeout=5)
    assert process.returncode == 0, "isolated soda did not shut down cleanly"


def http(url, method, path, payload=None, cookie=None, expected=200):
    headers = {}
    data = None
    if payload is not None:
        data = json.dumps(payload).encode()
        headers["Content-Type"] = "application/json"
    if cookie is not None:
        headers["Cookie"] = cookie
    request = Request(url + path, method=method, data=data, headers=headers)
    try:
        response = OPENER.open(request, timeout=5)
    except HTTPError as denied:
        response = denied
    with response:
        assert response.status == expected, (method, path, response.status, expected)
        raw = response.read(8 * 1024 * 1024 + 1)
        assert len(raw) <= 8 * 1024 * 1024
        return json.loads(raw), response.headers


def until(operation, timeout=8):
    end = time.monotonic() + timeout
    while True:
        result = operation()
        if result:
            return result
        assert time.monotonic() < end, "private schedule fixture deadline"
        time.sleep(.02)


def clock():
    return time.time_ns() // 1_000_000


def make_job(workspace, command, *, enabled=False, trigger=None, timeout=20):
    return {"label": "隔離した予約", "enabled": enabled,
            "trigger": {"kind": "once", "at_ms": clock()} if trigger is None else trigger,
            "action": {"kind": "command", "workspace_id": workspace, "command": command},
            "timeout_seconds": timeout}


def select(document, *, run=None, job=None, finished=False):
    return next((row for row in document["runs"]
                 if (run is None or row["id"] == run) and (job is None or row["job_id"] == job)
                 and (not finished or row["state"]["phase"] == "finished")), None)


def process_alive(pid):
    try:
        state = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[0]
    except FileNotFoundError:
        return False
    return state != "Z"


def exercise(soda, root):
    project = root / "workspace"
    project.mkdir()
    (root / "home").mkdir()
    path = root / "state" / "schedules.json"
    with start(soda, root) as (process, url):
        token = line(process.stderr)
        assert token["event"] == "token_created"
        http(url, "GET", SCHEDULES, expected=401)
        _, headers = http(url, "POST", "/api/v1/login", {"token": token["token"]})
        cookie = headers["Set-Cookie"].split(";", 1)[0]

        def call(method, endpoint=SCHEDULES, payload=None, expected=200):
            return http(url, method, endpoint, payload, cookie, expected)[0]

        workspace = call("POST", "/api/v1/workspaces",
                         {"cwd": str(project), "shell": "/bin/sh"}, 201)["workspace_id"]
        socket = WebSocket(url, cookie.split("=", 1)[1])
        try:
            revision = socket.request(2, "schedules_subscribe")["result"]["revision"]
            assert call("GET")["revision"] == revision == 0
            draft = make_job(workspace, "printf '%s:%s' \"$PWD\" \"$SODA_SCHEDULE_SMOKE_VALUE\"; exit 7")
            saved = call("POST", payload=draft, expected=201)
            changed = until(lambda: event_revision(socket))
            assert changed == saved["revision"] == call("GET")["revision"]
            job = f'{SCHEDULES}/{saved["id"]}'
            updated = call("PUT", job, dict(draft, label="更新済み"))
            assert updated["id"] == saved["id"] and updated["revision"] > changed
            run = call("POST", job + "/run", expected=202)["id"]
            result = until(lambda: select(call("GET"), run=run, finished=True))
            assert result["state"]["kind"] == "failed" and result["state"]["exit_code"] == 7
            assert result["state"]["output"] == f"{project}:current"
            assert result["state"]["at_ms"] >= result["started_ms"]
            call("DELETE", job)
            assert select(call("GET"), run=run, finished=True) == result
            assert socket.request(3, "schedules_unsubscribe")["result"]["unsubscribed"]
        finally:
            socket.close()

        child = make_job(workspace,
                         "sleep 600 & printf %s \"$!\" >descendant; printf %s \"$$\" >leader; wait")
        child_job = call("POST", payload=child, expected=201)["id"]
        child_run = call("POST", f"{SCHEDULES}/{child_job}/run", expected=202)["id"]
        pids = [int(until(lambda: read_pid(project / file))) for file in ("leader", "descendant")]
        assert all(process_alive(pid) for pid in pids)
        due = clock() + 4000
        offline_once = make_job(workspace, "printf once >>offline-once", enabled=True,
                                trigger={"kind": "once", "at_ms": due})
        once_id = call("POST", payload=offline_once, expected=201)["id"]
        offline_interval = make_job(workspace, "printf interval >>offline-interval", enabled=True,
                                    trigger={"kind": "interval", "start_ms": due, "every_minutes": 1})
        interval_id = call("POST", payload=offline_interval, expected=201)["id"]

        # Preserve the last image before graceful stop as a crash checkpoint.
        checkpoint = path.read_bytes()
        assert select(json.loads(checkpoint), run=child_run)["state"]["phase"] == "running"
        stop(process)
        saved = json.loads(path.read_bytes())
        assert select(saved, run=child_run)["state"]["kind"] == "interrupted"
        assert not Path(f"/proc/{pids[0]}").exists()
        until(lambda: not process_alive(pids[1]))
        assert not (project / "offline-once").exists()
        path.write_bytes(checkpoint)

    until(lambda: clock() > due + 20)
    with start(soda, root) as (_, url):
        once = until(lambda: select(call("GET"), job=once_id, finished=True))
        recovered = call("GET")
        assert once["id"] != child_run and once["state"]["kind"] == "succeeded"
        assert (project / "offline-once").read_text() == "once"
        assert not (project / "offline-interval").exists()
        assert select(recovered, run=child_run)["state"]["kind"] == "interrupted"
        assert len([row for row in recovered["runs"] if row["job_id"] == child_job]) == 1
        assert int((project / "leader").read_text()) == pids[0]
        interval = next(job for job in recovered["jobs"] if job["id"] == interval_id)
        assert interval["next_ms"] > due
        interval_run = call("POST", f"{SCHEDULES}/{interval_id}/run", expected=202)["id"]
        assert interval_run not in {child_run, once["id"]}
        assert until(lambda: select(call("GET"), run=interval_run, finished=True))["state"]["kind"] == "succeeded"
        assert (project / "offline-interval").read_text() == "interval"
    print("native schedules: current auth, revisions, cwd/environment/exit, deletion history, "
          "group stop, restored interrupted ID, overdue once and skipped interval passed")


def event_revision(socket):
    event = socket.event()
    return event.get("revision") if event.get("event") == "schedules_changed" else None


def read_pid(path):
    try:
        value = path.read_text()
    except FileNotFoundError:
        return None
    return int(value) if value else None


if __name__ == "__main__":
    assert len(sys.argv) == 2, "expected absolute release soda binary"
    binary = Path(sys.argv[1]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="soda-schedules-smoke-") as directory:
        exercise(binary, Path(directory))
