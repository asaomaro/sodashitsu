#!/usr/bin/env python3
"""Check the saved automatic arrangement from real management connections."""
from contextlib import ExitStack
from pathlib import Path
import sys
import tempfile

from smoke_agent_graph_links import add, read, update
from smoke_cli_graph_reads import cli
from smoke_graph_positions import move
from smoke_operator_requests import call, login, server, setup_screen


def arrangement(screen, inquiry):
    response = screen.request(inquiry, "graph_arrangement_get")
    assert "result" in response, response
    result = response["result"]
    present = {pane["pane_id"]
               for workspace in result["workspaces"]
               for tab in workspace["tabs"]
               for pane in tab["panes"]}
    coordinates = [position["pane_id"] for position in result["positions"]]
    assert len(coordinates) == len(set(coordinates))
    assert not set(coordinates).intersection(result["unplaced"])
    assert set(coordinates).union(result["unplaced"]) == present
    return result


def points(placement):
    return {position["pane_id"]: (position["x"], position["y"])
            for position in placement["positions"]}


def arrangement_state(view):
    return view["revision"], view["positions"], view["frames"], view["unplaced"]


def run(binary, root):
    with server(root) as (url, token), ExitStack() as stack:
        owner, viewer = (login(url, token) for _ in range(2))
        first, second = (setup_screen(stack, url, cookie) for cookie in (owner, viewer))

        def create():
            return call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": "/bin/cat"},
                        cookie=owner, expected=201)[1]

        left, below = create(), create()
        a, b = left["pane_id"], below["pane_id"]
        initial = arrangement(first, 1)
        assert initial["revision"] == 1
        assert initial == arrangement(second, 1)
        assert points(initial) == {a: (40.0, 60.0), b: (40.0, -100.0)}
        assert [frame["workspace_id"] for frame in initial["frames"]] == [
            left["workspace_id"], below["workspace_id"],
        ]
        assert first.request(9, "graph_layout_get")["result"] == {
            "revision": 1, "positions": [],
        }

        extra = create()
        c = extra["pane_id"]
        manual = (600.625, 300.125)
        changed = update(first, 10, 1, [move(a, *manual), add(a, c, {"kind": "supervise"})])["result"]
        assert changed["revision"] == 2
        placed = arrangement(second, 10)
        assert placed["revision"] == 3 and arrangement(first, 11) == placed
        assert points(placed) == {a: manual, b: (40.0, -100.0), c: (40.0, 60.0)}
        stale = update(first, 12, 2, [move(a, -380.125, -40.125)])
        assert stale["error"]["code"] == "revision_conflict"

        path = f"/api/v1/panes/{a}/status"
        run_id = call(url, path, cookie=viewer)[1]["run_id"]
        second.subscribe(a, run_id)
        marker = "ARRANGEMENT_PTY_WORKS"
        assert second.input(a, run_id, (marker + "\n").encode())
        while marker not in second.text():
            second.event()

        call(url, f"/api/v1/workspaces/{below['workspace_id']}", cookie=owner, method="DELETE")
        removed = arrangement(second, 13)
        assert removed["revision"] == 4 and points(removed) == {a: manual, c: (40.0, 60.0)}
        cleared = update(first, 13, 4, [{"op": "clear_position", "pane_id": a}])["result"]
        assert cleared["revision"] == 5
        assert first.request(14, "graph_layout_get")["result"] == {"revision": 5, "positions": []}
        automatic = arrangement(first, 15)
        assert automatic["revision"] == 6 and automatic == arrangement(second, 15)
        assert points(automatic)[c] == (40.0, 60.0) and points(automatic)[a] != manual
        assert set(points(automatic)) == {a, c}
        graph = cli(binary, url, owner, ("show", "--json"))
        assert graph["revision"] == 6 and graph["links"] == changed["links"]
        assert read(second, 16)["links"] == graph["links"]
    print("ok graph arrangement: two management connections, current panes, saved positions, PTY input and CLI",
          flush=True)

    with server(root) as (url, token), ExitStack() as stack:
        assert token is None
        first, second = (setup_screen(stack, url, cookie) for cookie in (owner, viewer))
        restored = arrangement(first, 1)
        assert restored == arrangement(second, 1)
        assert arrangement_state(restored) == arrangement_state(automatic)
        assert cli(binary, url, owner, ("show", "--json"))["links"] == graph["links"]
    print("ok graph arrangement: restart retains automatic coordinates and frames without advancing revision")


if __name__ == "__main__":
    assert len(sys.argv) == 3, "pass absolute paths to soda and sodactl"
    binary = Path(sys.argv[2]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="soda-graph-arrangement-") as temporary:
        run(binary, Path(temporary))
