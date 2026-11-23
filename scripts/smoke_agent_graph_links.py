"""Observe local graph settings with a release server, real PTYs and two logins."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
import json
from pathlib import Path
import shlex
import tempfile
import time
import uuid

from smoke_operator_requests import call, login, server, setup_screen

EMPTY = {"revision": 0, "paused": False, "links": []}


def update(screen, inquiry, revision, operations):
    return screen.request(inquiry, "graph_links_update", {
        "base_revision": revision, "operations": operations,
    }, maximum=128 * 1024)


def read(screen, inquiry):
    return screen.request(inquiry, "graph_links_get")["result"]


def add(start, end, rule):
    return {"op": "add", "from": start, "to": end, "rule": rule, "limit": 10}


def wait_for(predicate):
    deadline = time.monotonic() + 5
    while not predicate():
        assert time.monotonic() < deadline, "PTY deadline"
        time.sleep(.02)


def exercise(root):
    port_trace = root / "physical-input"
    shell = root / "pty-receiver"
    shell.write_text("#!/bin/sh\n/usr/bin/stty -echo -icanon\nexec /usr/bin/tee "
                     + shlex.quote(str(port_trace)) + "\n")
    shell.chmod(0o700)
    path = root / "state" / "graph-links.json"
    trigger = {"kind": "trigger", "on": "done", "prompt": "確認用入力が送信された",
               "output_lines": 80, "when_busy": "wait"}
    approval = {"kind": "approval", "mode": "notify", "output_lines": 40}

    with server(root) as (url, token), ExitStack() as stack:
        owner, viewer = (login(url, token) for _ in range(2))
        ws1, ws2 = (setup_screen(stack, url, cookie) for cookie in (owner, viewer))

        def workspace(program):
            return call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": str(program)},
                        cookie=owner, expected=201)[1]

        def status(pane):
            return call(url, f"/api/v1/panes/{pane}/status", cookie=owner)[1]

        origin = workspace("/bin/cat")
        recipient = workspace(shell)
        survivor = workspace("/bin/cat")
        a, b, c = (row["pane_id"] for row in (origin, recipient, survivor))
        run = status(b)["run_id"]
        assert run and len({a, b, c}) == 3
        wait_for(port_trace.exists)
        assert port_trace.read_bytes() == b""
        assert read(ws1, 1) == read(ws2, 1) == EMPTY and not path.exists()

        operations = [add(a, b, trigger), add(b, a, {"kind": "supervise"}), add(a, c, approval)]
        with ThreadPoolExecutor(max_workers=2) as pool:
            waiting = [pool.submit(update, ws, 2, 0, operations) for ws in (ws1, ws2)]
            outcomes = [future.result(timeout=7) for future in waiting]
        winner, = [value["result"] for value in outcomes if "result" in value]
        loser, = [value["error"]["code"] for value in outcomes if "error" in value]
        assert loser == "revision_conflict"
        assert winner == read(ws1, 3) == read(ws2, 3)
        assert winner["revision"] == 1 and len(winner["links"]) == 3
        assert [(link["from"], link["to"], link["rule"]) for link in winner["links"]] == [
            (a, b, trigger), (b, a, {"kind": "supervise"}), (a, c, approval),
        ]
        assert all(uuid.UUID(link["id"]).version == 4 for link in winner["links"])
        saved = path.read_bytes()
        invalid = update(ws1, 4, 1, [{"op": "pause_all", "paused": True}, add(a, a, approval)])
        assert invalid["error"]["code"] == "invalid_request"
        assert path.read_bytes() == saved and read(ws2, 4) == winner
        assert port_trace.read_bytes() == b""
        marker = b"actual terminal input after graph edit"
        assert ws2.input(b, run, marker)
        wait_for(lambda: port_trace.read_bytes() == marker)

        keep = winner["links"][-1]["id"]
        committed = update(ws1, 5, 1, [
            {"op": "pause_link", "id": keep, "paused": True},
            {"op": "pause_all", "paused": True},
        ])["result"]
        assert committed["revision"] == 2 and committed["paused"] and committed["links"][-1]["paused"]

        call(url, f"/api/v1/panes/{b}/stop", cookie=owner, connection=ws1.connection,
             run=run, method="POST")
        wait_for(lambda: status(b)["pid"] is None)
        assert status(b)["status"] in ("exited", "not_running") and read(ws1, 6) == committed
        call(url, f"/api/v1/panes/{b}/start", cookie=owner, method="POST")
        restarted = status(b)
        assert restarted["status"] == "running" and restarted["run_id"] not in (None, run)
        assert read(ws1, 7) == committed

        before_close = path.read_bytes()
        call(url, f"/api/v1/workspaces/{recipient['workspace_id']}", cookie=owner, method="DELETE")
        remaining = read(ws1, 8)
        assert remaining == {"revision": 2, "paused": True, "links": [committed["links"][-1]]}
        assert path.read_bytes() == before_close
        assert update(ws2, 5, 2, [add(b, c, trigger)])["error"]["code"] == "invalid_request"

    with server(root) as (url, token), ExitStack() as stack:
        assert token is None
        ws1 = setup_screen(stack, url, owner)
        assert read(ws1, 1) == remaining
        assert path.read_bytes() == before_close
        final = update(ws1, 2, 2, [{"op": "pause_all", "paused": False}])["result"]
        assert final == {"revision": 3, "paused": False, "links": remaining["links"]}
        assert (path.stat().st_mode & 0o777) == 0o600
        assert not any(entry.name.startswith(".soda-tmp-") for entry in path.parent.iterdir())
        saved = json.loads(path.read_bytes())
        assert saved == {"schema_version": 1, **final}

    print("ok real PTYs and two physical management sockets, conflicting revision, atomic settings, "
          "one live input, PTY restart, both directions filtered, and durable resume", flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="soda-agent-graph-links-") as private:
        exercise(Path(private))
