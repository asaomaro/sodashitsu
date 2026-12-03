#!/usr/bin/env python3
"""Standalone SDK example contract. Fake NDJSON peer, never server authorization."""
import json
import os
from pathlib import Path
import selectors
import subprocess
import sys
import tempfile
import time
import uuid


def new_id():
    return str(uuid.uuid4())


def exercise(command, kind):
    with tempfile.TemporaryDirectory(prefix="soda-display-example-") as directory:
        env = {key: os.environ[key] for key in ("PATH", "LANG", "LC_ALL", "TZ") if key in os.environ}
        env["HOME"] = directory
        run, pane, workspace, epoch = (new_id() for _ in range(4))
        methods = ["ext.features", "ext.panes", "display.set", "display.list", "display.features", "display.send", "display.close"]
        hello = {"type": "ext.hello", "v": 1, "runId": run,
                 "extension": {"id": "display-example", "scope": "user"}, "allow": ["script-html"],
                 "onUnresponsive": "pass", "methods": methods,
                 "events": ["ext.hello", "ext.result", "ext.error", "ext.dropped", "ext.panes", "display.action", "display.closed"],
                 "display": {"features": ["panel", "band", "text", "html", "script-html"], "scriptEnabled": False, "limits": {}},
                 "limits": {"lineBytes": 4194304, "requestsPerSec": 50, "inputBytesPerSec": 2097152,
                            "outQueueLines": 512, "displays": 16, "displayBytes": 8388608}}
        process = subprocess.Popen(command, cwd=directory, env=env, stdin=subprocess.PIPE,
                                   stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        faces, requests, logs = {}, [], []
        script_enabled = False
        pending = {"out": b"", "err": b""}
        selector = selectors.DefaultSelector()
        selector.register(process.stdout, selectors.EVENT_READ, "out")
        selector.register(process.stderr, selectors.EVENT_READ, "err")

        def write(value):
            process.stdin.write((json.dumps(value) + "\n").encode())
            process.stdin.flush()

        def action(name, action):
            face = faces[name]
            write({"type": "display.action", "paneId": pane, "displayId": face["id"],
                   "version": face["version"], "name": name, "operationId": new_id(),
                   "action": action, "at": "2026-11-17T00:00:00.000Z"})

        def reply(request):
            assert set(request).issubset({"id", "method", "params"})
            assert str(uuid.UUID(request["id"])) == request["id"]
            assert all(previous["id"] != request["id"] for previous in requests)
            requests.append(request)
            method, params = request["method"], request.get("params")
            if method == "ext.panes":
                assert params is None
                result = [{"id": pane, "workspaceId": workspace, "cwd": directory}]
            elif method == "display.set":
                assert params["paneId"] == pane
                assert set(params).issubset({"paneId", "name", "kind", "format", "title", "size", "content", "dock", "edge"})
                assert len(params["content"].encode()) <= 2097152
                name = params["name"]
                assert name in ("sdk-panel", "sdk-band", "sdk-script")
                assert (params.get("dock"), params.get("edge")) == {
                    "sdk-panel": ("left", None), "sdk-band": (None, "bottom"), "sdk-script": ("right", None)
                }[name]
                previous = faces.get(name)
                face = {"pane_id": pane, "id": previous["id"] if previous else new_id(), "version": new_id(),
                        "name": name, "owner": {"run_id": run, "extension_id": "display-example", "scope": "user"},
                        "kind": params["kind"], "format": params["format"], "title": params.get("title"),
                        "size": params.get("size", 320 if params["kind"] == "panel" else 32),
                        "collapsed": False, "expires_at_ms": None}
                for field in ("dock", "edge"):
                    if field in params:
                        face[field] = params[field]
                faces[name] = face
                result = {"display": face, "epoch": epoch, "renderers": {"panel": 1, "band": 1, "actions": 1, "scriptHtml": 1, "collapse": 1}}
            elif method == "display.features":
                assert params is None
                result = {"features": ["panel", "band", "html", "script-html"], "scriptEnabled": script_enabled,
                          "limits": {}, "epoch": epoch, "renderers": {"panel": 1, "band": 1, "actions": 1, "scriptHtml": 1, "collapse": 1}}
            elif method == "display.send":
                assert set(params) == {"paneId", "name", "data"}
                assert params["paneId"] == pane and params["name"] == "sdk-script"
                assert params["data"]["max"] == 18446744073709551615
                result = {"queued": 1}
            else:
                assert method == "display.close"
                assert params == {"paneId": pane, "all": True}
                result = {"closed": sorted(faces)}
            write({"type": "ext.result", "id": request["id"], "ok": True, "result": result})

        def until(predicate):
            deadline = time.monotonic() + 8
            while not predicate():
                remaining = deadline - time.monotonic()
                assert remaining > 0, "example did not reach the current SDK contract milestone"
                ready = selector.select(remaining)
                assert ready, "example SDK request timed out"
                for key, _ in ready:
                    source = key.data
                    chunk = os.read(key.fileobj.fileno(), 8192)
                    assert chunk, "example exited before the contract milestone"
                    pending[source] += chunk
                    assert len(pending[source]) <= 4 * 1024 * 1024
                    while b"\n" in pending[source]:
                        line, pending[source] = pending[source].split(b"\n", 1)
                        value = json.loads(line)
                        if source == "out":
                            reply(value)
                        else:
                            logs.append(value)

        def sets():
            return [request for request in requests if request["method"] == "display.set"]

        def sends():
            return [request for request in requests if request["method"] == "display.send"]

        try:
            write(hello)
            until(lambda: len(sets()) == 2)
            original_panel = faces["sdk-panel"].copy()
            action("sdk-panel", "increment")
            until(lambda: len(sets()) == 4)
            assert faces["sdk-panel"]["id"] == original_panel["id"]
            assert faces["sdk-panel"]["version"] != original_panel["version"]
            assert "count 1" in sets()[2]["params"]["content"]
            action("sdk-panel", "script")
            until(lambda: len(sets()) == 6)
            assert "スクリプト表示は許可されていません" in sets()[4]["params"]["content"]
            assert "sdk-script" not in faces
            script_enabled = True
            action("sdk-panel", "script")
            until(lambda: "sdk-script" in faces)
            action("sdk-script", "script-ready")
            until(lambda: len(sends()) == 1)
            assert sends()[0]["params"]["data"]["count"] == 1
            # A queued older closed notification cannot clear the current script target.
            write({"type": "display.closed", "paneId": pane, "displayId": faces["sdk-script"]["id"],
                   "version": new_id(), "name": "sdk-script", "reason": "dismissed", "at": "2026-11-17T00:00:00.000Z"})
            action("sdk-script", "ping")
            until(lambda: len(sends()) == 2)
            assert sends()[1]["params"]["data"]["count"] == 2
            action("sdk-panel", "close")
            until(lambda: requests[-1]["method"] == "display.close")
            process.stdin.close()
            assert process.wait(timeout=3) == 0
            assert process.stdout.read() == b""
            print(f"display example {kind}: actual stdio/SDK calls, current target, action/send/close passed (fake peer)")
        finally:
            selector.close()
            if process.poll() is None:
                process.kill()
                process.wait(timeout=3)
            for pipe in (process.stdin, process.stdout, process.stderr):
                pipe.close()


if __name__ == "__main__":
    rust, node, javascript = (str(Path(arg).resolve(strict=True)) for arg in sys.argv[1:4])
    version=subprocess.check_output([node,"-p","process.versions.node"],text=True).strip()
    assert int(version.split(".")[0])>=24,"the current SDK requires Node 24 or later"
    exercise([rust], "rust")
    exercise([node, javascript], "node")
