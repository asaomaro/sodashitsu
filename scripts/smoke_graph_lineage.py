#!/usr/bin/env python3
"""Check graph lineage through the shipped CLI and isolated real terminals."""

from contextlib import ExitStack
import json
from pathlib import Path
import re
import shlex
import sys
import tempfile
import uuid

from smoke_operator_requests import call, login, server, setup_screen


def attach(stack, url, cookie, pane, run):
    socket = setup_screen(stack, url, cookie)
    socket.subscribe(pane, run)
    while socket.sequence is None:
        socket.event()
    return socket


def execute(socket, pane, run, command, marker):
    line = f"{command}; printf 'SODA_LINEAGE_%s:%s\\n' {marker} \"$?\"\n".encode()
    assert socket.input(pane, run, line)["accepted_bytes"] == len(line)
    pattern = re.compile(rf"SODA_LINEAGE_{marker}:(\d+)")
    while not (result := pattern.search(socket.text())):
        socket.event()
    return int(result[1])


def report(root, socket, pane, run, cli, session):
    event = root / "report.json"
    event.write_text(json.dumps({
        "hook_event_name": "SessionStart", "session_id": session, "source": "startup",
    }))
    command = f"/bin/cat {shlex.quote(str(event))} | {cli} agent report-hook --engine claude"
    assert execute(socket, pane, run, command, session) == 0


def exercise(root, cli):
    with server(root) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        session = root / "management-session"
        session.write_text(cookie.split("=", 1)[1])
        session.chmod(0o600)
        created = call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": "/bin/sh"},
                       cookie=cookie, expected=201)[1]
        parent = created["pane_id"]

        def run(pane):
            return call(url, f"/api/v1/panes/{pane}/status", cookie=cookie)[1]["run_id"]

        parent_run = run(parent)
        observer = setup_screen(stack, url, cookie)
        parent_terminal = attach(stack, url, cookie, parent, parent_run)
        manual = call(url, "/api/v1/workspace-operations", {
            "op": "split_pane", "pane_id": parent, "direction": "right",
            "ratio": .5, "cwd": str(root), "shell": "/bin/sh",
        }, cookie=cookie)[1]["pane_id"]
        assert observer.state()["snapshot"]["focus"]["pane_id"] == manual
        manual_run = run(manual)
        manual_terminal = attach(stack, url, cookie, manual, manual_run)
        report(root, manual_terminal, manual, manual_run, cli, "manual")
        initial = observer.request(4, "graph_links_get")["result"]
        assert initial["revision"] == 0 and initial["links"] == []
        print("ok graph lineage: a management split and its first hook report did not add lines")

        request = f'SODA_SESSION="$(/bin/cat {shlex.quote(str(session))})" {cli} pane split --current --direction down'
        rejected = root / "rejected.json"
        stale_run = f"SODA_PANE_RUN_ID={uuid.uuid4()}"
        assert execute(parent_terminal, parent, parent_run,
                       f"{stale_run} {request} 2> {shlex.quote(str(rejected))}", "stale") == 1
        assert json.loads(rejected.read_text())["error"]["message"] == "stale_pane"
        state = observer.state()["snapshot"]
        assert state["focus"]["pane_id"] == manual
        assert len(state["workspaces"][0]["tabs"][0]["panes"]) == 2
        print("ok graph lineage: an expired or foreign run claim did not create another terminal")

        response = root / "split.json"
        assert execute(parent_terminal, parent, parent_run,
                       f"{request} > {shlex.quote(str(response))}", "split") == 0
        child = json.loads(response.read_text())["result"]
        assert child["split"] and child["pane_id"] not in (manual, parent)
        assert child["run_id"] == run(child["pane_id"])
        layout = observer.state()["snapshot"]["workspaces"][0]["tabs"][0]["layout"]
        assert layout["second"]["pane_id"] == manual
        assert layout["first"]["direction"] == "down"
        assert layout["first"]["first"]["pane_id"] == parent
        assert layout["first"]["second"]["pane_id"] == child["pane_id"]
        assert observer.request(5, "graph_links_get")["result"] == initial

        registration = observer.request(6, "graph_settings_watch")["result"]
        terminal = attach(stack, url, cookie, child["pane_id"], child["run_id"])
        report(root, terminal, child["pane_id"], child["run_id"], cli, "child")
        while (packet := observer.event()).get("event") != "graph_settings_changed":
            pass
        assert packet["subscription_id"] == registration["subscription_id"]
        assert packet["state"] == {"kind": "current", "revision": 1}
        settings = observer.request(7, "graph_links_get")["result"]
        assert [row["rule"] for row in settings["links"]] == [
            {"kind": "supervise"}, {"kind": "approval", "mode": "notify", "output_lines": 40},
        ]
        assert all((row["from"], row["to"], row["limit"]) == (child["pane_id"], parent, 10)
                   for row in settings["links"])
        print("ok graph lineage: same-run CLI split and child hook published one confirmed revision")


if __name__ == "__main__":
    assert len(sys.argv) == 3, "pass the absolute paths to soda and sodactl"
    with tempfile.TemporaryDirectory(prefix="soda-graph-lineage-") as directory:
        exercise(Path(directory), shlex.quote(str(Path(sys.argv[2]).resolve(strict=True))))
