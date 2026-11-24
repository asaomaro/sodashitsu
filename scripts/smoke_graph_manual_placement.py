#!/usr/bin/env python3
"""Verify corrected placement and frame overlap rejection with real management sockets."""
from contextlib import ExitStack
from pathlib import Path
import sys
import tempfile

from smoke_agent_graph_links import add, read, update
from smoke_cli_graph_reads import cli
from smoke_graph_arrangement import arrangement, arrangement_state, points
from smoke_graph_positions import move
from smoke_operator_requests import call, login, server, setup_screen


def requested(screen, inquiry, revision, moves):
    return screen.request(inquiry, "graph_arrangement_move", {
        "base_revision": revision,
        "moves": [{"pane_id": pane, "x": x, "y": y} for pane, (x, y) in moves.items()],
    })


def run(binary, root):
    with server(root) as (url, token), ExitStack() as stack:
        owner, viewer = (login(url, token) for _ in range(2))
        first, second = (setup_screen(stack, url, cookie) for cookie in (owner, viewer))

        def create():
            return call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": "/bin/cat"},
                        cookie=owner, expected=201)[1]["pane_id"]

        a, b, c = create(), create(), create()
        original = arrangement(first, 1)
        assert original == arrangement(second, 1)
        assert original["revision"] == 1
        assert points(original) == {a: (40.0, 60.0), b: (40.0, -100.0), c: (40.0, 220.0)}
        denied = update(first, 4, 1, [add(a, b, {"kind": "supervise"}), move(a, 40.0, -100.0)])
        assert denied["error"]["code"] == "frame_overlap"
        assert arrangement(second, 4) == original
        assert read(first, 5) == {"revision": 1, "links": [], "paused": False}

        first_move = requested(first, 6, 1, {a: (40.0, -100.0)})["result"]
        assert first_move["revision"] == 2 and arrangement(second, 6) == first_move
        assert points(first_move) == {a: (40.0, -260.0), b: (40.0, -100.0), c: (40.0, 220.0)}
        stale = requested(second, 7, 1, {b: (770.375, 100.125)})
        assert stale["error"]["code"] == "revision_conflict"

        reset = update(first, 7, 2, [move(a, 40.0, 60.0)])["result"]
        assert reset["revision"] == 3 and not reset["links"]
        moved = requested(second, 8, 3, {a: (40.125, 220.875), b: (40.125, 60.875)})["result"]
        assert moved["revision"] == 4 and arrangement(first, 8) == moved
        assert points(moved) == {a: (40.125, 540.875), b: (40.125, 380.875), c: (40.0, 220.0)}
        explicit = second.request(9, "graph_layout_get")["result"]
        assert explicit["revision"] == 4 and points(explicit) == {
            a: (40.125, 540.875), b: (40.125, 380.875),
        }

        linked = update(first, 9, 4, [add(a, c, {"kind": "supervise"})])["result"]
        assert linked["revision"] == 5
        final = arrangement(second, 10)
        assert final["revision"] == 5 and points(final) == points(moved)

        run_id = call(url, f"/api/v1/panes/{a}/status", cookie=owner)[1]["run_id"]
        second.subscribe(a, run_id)
        marker = "MANUAL_GRAPH_PTY_WORKS"
        assert second.input(a, run_id, (marker + "\n").encode())
        while marker not in second.text():
            second.event()
        graph = cli(binary, url, owner, ("show", "--json"))
        assert graph["links"] == linked["links"] and graph["revision"] == 5
    print("ok graph manual placement: direct rejection, corrected movement, fractional spacing, two sockets and PTY",
          flush=True)

    with server(root) as (url, token), ExitStack() as stack:
        assert token is None
        first, second = (setup_screen(stack, url, cookie) for cookie in (owner, viewer))
        saved = arrangement(first, 1)
        assert saved == arrangement(second, 1)
        assert arrangement_state(saved) == arrangement_state(final)
        assert cli(binary, url, owner, ("show", "--json"))["links"] == linked["links"]
    print("ok graph manual placement: restart restores exact manual and automatic positions")


def move_before_initial_read(root):
    with server(root) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        workspace = call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": "/bin/cat"},
                         cookie=cookie, expected=201)[1]
        a = workspace["pane_id"]
        b = call(url, "/api/v1/workspace-operations", {
            "op": "add_tab", "workspace_id": workspace["workspace_id"], "cwd": str(root), "shell": "/bin/cat",
        }, cookie=cookie)[1]["pane_id"]
        writer, reader = (setup_screen(stack, url, cookie) for _ in range(2))
        assert read(writer, 1)["revision"] == 0
        saved = requested(writer, 2, 0, {a: (1_000_000.0, 1_000_000.0)})["result"]
        assert saved["revision"] == 1 and not saved["unplaced"]
        assert points(saved) == {a: (1_000_000.0, 1_000_000.0), b: (280.0, 60.0)}
        assert arrangement_state(arrangement(reader, 1)) == arrangement_state(saved)
        assert writer.request(3, "graph_layout_get")["result"]["positions"] == [
            {"pane_id": a, "x": 1_000_000.0, "y": 1_000_000.0},
        ]

    with server(root) as (url, token), ExitStack() as stack:
        assert token is None
        restarted = setup_screen(stack, url, cookie)
        assert arrangement_state(arrangement(restarted, 1)) == arrangement_state(saved)
    print("ok graph manual placement: one revision completes initial positions and survives a second reader and restart")


if __name__ == "__main__":
    assert len(sys.argv) == 3, "pass absolute paths to soda and sodactl"
    binary = Path(sys.argv[2]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="soda-graph-manual-placement-") as temporary:
        root = Path(temporary)
        starting_empty = root / "starting-empty"
        starting_empty.mkdir()
        run(binary, root)
        move_before_initial_read(starting_empty)
