#!/usr/bin/env python3
"""Actual process stdio: keep stdin open while SDK close must let Node exit."""
import json
import os
from pathlib import Path
import selectors
import subprocess
import sys
import tempfile
import time
import uuid

node = str(Path(sys.argv[1]).resolve(strict=True))
example = str(Path(sys.argv[2]).resolve(strict=True))
with tempfile.TemporaryDirectory(prefix="soda-node-sdk-stdio-") as directory:
    env = {key: os.environ[key] for key in ("PATH", "LANG", "LC_ALL", "TZ")
           if key in os.environ}
    env["HOME"] = directory
    run_id = str(uuid.uuid4())
    env.update(SODA_EXTENSION_ID="observer", SODA_EXTENSION_RUN_ID=run_id)
    methods = ["ext.features", "ext.panes"]
    hello = {"type": "ext.hello", "v": 1, "runId": run_id,
             "extension": {"id": "observer", "scope": "user"}, "allow": [],
             "onUnresponsive": "pass", "methods": methods,
             "events": ["ext.hello", "ext.result", "ext.error", "ext.dropped", "ext.panes"],
             "display": {"features": [], "scriptEnabled": False, "limits": {}},
             "limits": {"lineBytes": 4194304, "requestsPerSec": 50,
                        "inputBytesPerSec": 2097152, "outQueueLines": 512,
                        "displays": 16, "displayBytes": 8388608}}
    process = subprocess.Popen([node, example, "--close"], cwd=directory, env=env,
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                               stderr=subprocess.PIPE)
    try:
        process.stdin.write((json.dumps(hello) + "\n").encode())
        process.stdin.flush()
        seen = set()
        pending = b""
        deadline = time.monotonic() + 8
        with selectors.DefaultSelector() as selector:
            selector.register(process.stdout, selectors.EVENT_READ)
            while len(seen) < 3:
                remaining = deadline - time.monotonic()
                assert remaining > 0 and selector.select(remaining), "SDK request timeout"
                chunk = os.read(process.stdout.fileno(), 8192)
                assert chunk, "SDK exited before all requests"
                pending += chunk
                assert len(pending) <= 4 * 1024 * 1024
                while b"\n" in pending:
                    line, pending = pending.split(b"\n", 1)
                    request = json.loads(line)
                    assert set(request) == {"id", "method"}
                    assert str(uuid.UUID(request["id"])) == request["id"]
                    assert request["id"] not in seen
                    seen.add(request["id"])
                    method = request["method"]
                    response = {"type": "ext.result", "id": request["id"], "ok": True}
                    if method == "ext.features":
                        response["result"] = {"methods": methods}
                    elif method == "ext.panes":
                        response["result"] = []
                    else:
                        assert method == "ext.approve"
                        response.update(ok=False, error={"code": "unsupported", "message": "not offered"})
                    process.stdin.write((json.dumps(response) + "\n").encode())
                    process.stdin.flush()
        assert not pending
        # Intentionally DO NOT close stdin/communicate before waiting for exit.
        assert process.wait(timeout=3) == 0
        assert process.stdout.read() == b""
        events = [json.loads(line) for line in process.stderr.read().splitlines()]
        assert any(event.get("event") == "verified" for event in events)
        assert {"event": "closed", "singleton": True} in events
        print("node-sdk: current NDJSON, explicit close with open stdin, actual process exit and permanent stdio claim passed")
    finally:
        if process.poll() is None:
            process.kill()
            process.wait(timeout=3)
        for pipe in (process.stdin, process.stdout, process.stderr):
            pipe.close()
