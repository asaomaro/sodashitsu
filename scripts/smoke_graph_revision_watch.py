#!/usr/bin/env python3
"""Observe confirmed graph revisions on two live management connections."""

from contextlib import ExitStack
import json
from pathlib import Path
import struct
import sys
import tempfile
import uuid

from smoke_agent_graph_links import add, read, update
from smoke_graph_arrangement import arrangement
from smoke_graph_manual_placement import requested
from smoke_operator_requests import call, login, server, setup_screen


def receive_reply(screen, request_id, method):
    screen.send(1, json.dumps({"id": request_id, "method": method}).encode())
    while True:
        packet = screen.event()
        assert packet.get("event") != "graph_settings_changed", packet
        if packet.get("id") == request_id:
            return packet["result"]


def expect_revision(screen, subscription, revision):
    while True:
        packet = screen.event()
        if packet.get("event") == "graph_settings_changed":
            assert packet == {
                "event": "graph_settings_changed",
                "subscription_id": subscription,
                "state": {"kind": "current", "revision": revision},
            }, packet
            return


def run(root):
    with server(root) as (url, token), ExitStack() as stack:
        editor, observer = (login(url, token) for _ in range(2))
        writer = setup_screen(stack, url, editor)
        viewer = setup_screen(stack, url, observer)
        a, b = (
            call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": "/bin/cat"},
                 cookie=editor, expected=201)[1]["pane_id"]
            for _ in range(2)
        )
        first = arrangement(writer, 4)["revision"]
        watched = receive_reply(viewer, 4, "graph_settings_watch")
        assert watched["state"] == {"kind": "current", "revision": first}
        subscription = str(uuid.UUID(watched["subscription_id"]))
        assert viewer.request(5, "graph_history_watch")["result"]["subscription_id"]
        assert viewer.request(6, "graph_limit_watch")["result"]["subscription_id"]
        assert viewer.request(7, "graph_settings_unwatch", {
            "subscription_id": str(uuid.uuid4()),
        })["error"]["code"] == "not_found"

        linked = update(writer, 5, first, [add(a, b, {"kind": "supervise"})])["result"]
        assert linked["revision"] == first + 1
        expect_revision(viewer, subscription, first + 1)
        assert read(viewer, 8) == linked

        moved = requested(writer, 6, first + 1, {a: (600.125, 500.375)})["result"]
        assert moved["revision"] == first + 2
        expect_revision(viewer, subscription, first + 2)
        assert arrangement(viewer, 9) == moved
        run_id = call(url, f"/api/v1/panes/{a}/status", cookie=observer)[1]["run_id"]
        viewer.subscribe(a, run_id)
        marker = "GRAPH_REVISION_WATCH_INPUT"
        assert viewer.input(a, run_id, (marker + "\n").encode())
        while marker not in viewer.text():
            assert viewer.event().get("event") != "graph_settings_changed"

        assert viewer.request(10, "graph_settings_unwatch", {
            "subscription_id": subscription,
        })["result"]["completed"]
        result = update(writer, 7, first + 2, [{"op": "pause_all", "paused": True}])["result"]
        assert result["revision"] == first + 3
        resumed = receive_reply(viewer, 11, "graph_settings_watch")
        assert resumed["state"] == {"kind": "current", "revision": first + 3}
        assert resumed["subscription_id"] != subscription

        call(url, "/api/v1/logout", cookie=observer, method="POST")
        saved = update(writer, 8, first + 3, [{"op": "pause_all", "paused": False}])["result"]
        assert saved["revision"] == first + 4
        while True:
            opcode, data = viewer.frame()
            if opcode == 8:
                assert len(data) >= 2 and struct.unpack("!H", data[:2])[0] in (1000, 1008)
                break
            assert opcode == 1 and json.loads(data).get("event") != "graph_settings_changed"
        replacement = setup_screen(stack, url, login(url, token))
        new_watch = receive_reply(replacement, 4, "graph_settings_watch")
        assert new_watch["subscription_id"] != resumed["subscription_id"]
        assert new_watch["state"] == {"kind": "current", "revision": first + 4}
    print("ok graph revision: two management sockets, durable link and placement, PTY, unwatch and revocation")


if __name__ == "__main__":
    assert len(sys.argv) == 2, "pass the absolute path to soda"
    with tempfile.TemporaryDirectory(prefix="soda-graph-revision-") as directory:
        run(Path(directory))
