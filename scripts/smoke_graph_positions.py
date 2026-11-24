#!/usr/bin/env python3
"""Verify the release server's node positions and ordinary graph clients."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path
import sys
import tempfile

from smoke_agent_graph_links import add, read, update
from smoke_cli_graph_reads import cli
from smoke_operator_requests import call, login, server, setup_screen


def move(pane, x, y):
    return {"op": "move_node", "pane_id": pane, "x": x, "y": y}


def layout(screen, inquiry):
    reply = screen.request(inquiry, "graph_layout_get")
    assert "result" in reply, reply
    return reply["result"]


def expected(revision, points):
    return {"revision": revision,
            "positions": [{"pane_id": pane, "x": x, "y": y}
                          for pane, (x, y) in sorted(points.items())]}


def run(binary, root):
    with server(root) as (url, token), ExitStack() as stack:
        owner, other = (login(url, token) for _ in range(2))
        first, second = (setup_screen(stack, url, cookie) for cookie in (owner, other))

        def create():
            return call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": "/bin/cat"},
                        cookie=owner, expected=201)[1]

        kept, cleared, removed = (create() for _ in range(3))
        a, b, c = (node["pane_id"] for node in (kept, cleared, removed))
        positions = {a: (-345.625, 45.75), b: (1_000_000.0, -1_000_000.0), c: (0.0, 8.125)}
        assert layout(first, 1) == layout(second, 1) == expected(0, {})
        operations = [move(pane, *point) for pane, point in positions.items()]
        operations.append(add(a, b, {"kind": "supervise"}))
        saved = update(first, 2, 0, operations)["result"]
        assert set(saved) == {"revision", "paused", "links"} and saved["revision"] == 1
        assert layout(second, 2) == expected(1, positions)

        # Both sockets start with the same confirmed revision.
        attempts = [(a, (-31.375, 400.125)), (b, (600.875, -9.625))]
        with ThreadPoolExecutor(max_workers=2) as pool:
            futures = [pool.submit(update, screen, 3, 1, [move(pane, *point)])
                       for screen, (pane, point) in zip((first, second), attempts)]
            outcomes = [future.result(timeout=10) for future in futures]
        winner, = [index for index, reply in enumerate(outcomes) if "result" in reply]
        loser = outcomes[1 - winner]
        assert loser["error"]["code"] == "revision_conflict"
        pane, point = attempts[winner]
        positions[pane] = point
        assert layout(first, 4) == layout(second, 4) == expected(2, positions)

        stale = update(first, 5, 2, [move(a, 3.75, 4.125), move(c, 1_000_000.5, 1.0)])
        assert stale["error"]["code"] == "invalid_request"
        assert layout(second, 5) == expected(2, positions)
        cleared_update = update(first, 6, 2, [{"op": "clear_position", "pane_id": b}])["result"]
        assert cleared_update["revision"] == 3 and cleared_update["links"] == saved["links"]
        del positions[b]
        assert layout(second, 6) == expected(3, positions)

        path = f"/api/v1/panes/{a}"
        run_id = call(url, path + "/status", cookie=owner)[1]["run_id"]
        call(url, path + "/stop", cookie=owner, connection=first.connection, run=run_id, method="POST")
        assert layout(second, 7) == expected(3, positions)
        call(url, f"/api/v1/workspaces/{removed['workspace_id']}", cookie=owner, method="DELETE")
        del positions[c]
        assert layout(second, 8) == expected(3, positions)
        deleted = update(first, 7, 3, [move(a, 2.25, 0.0), move(c, 3.75, 4.625)])
        assert deleted["error"]["code"] == "invalid_request"
        assert layout(second, 9) == expected(3, positions)
        graph = cli(binary, url, owner, ("show", "--json"))
        assert graph["revision"] == 3 and graph["links"] == saved["links"]
        assert read(second, 10) == cleared_update
    print("ok graph positions: independent sockets, exact bounds, conflict, stopped pane, deleted pane, ordinary CLI",
          flush=True)

    with server(root) as (url, token), ExitStack() as stack:
        assert token is None
        view = setup_screen(stack, url, owner)
        assert layout(view, 1) == expected(3, positions)
        assert set(positions) == {a}
        assert read(view, 2) == cleared_update
        graph = cli(binary, url, owner, ("show", "--json"))
        assert graph["links"] == saved["links"] and graph["revision"] == 3
    print("ok graph positions: restart keeps the exact fractional coordinates and excludes cleared and closed panes")


if __name__ == "__main__":
    assert len(sys.argv) == 3, "pass absolute paths to soda and sodactl"
    binary = Path(sys.argv[2]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="soda-graph-positions-") as temporary:
        run(binary, Path(temporary))
