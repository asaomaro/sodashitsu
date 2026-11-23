#!/usr/bin/env python3
"""Exercise committed supervision settings with a release server, CLI, and real PTYs."""
from contextlib import ExitStack
from pathlib import Path
import sys
import tempfile
import time

from smoke_agent_graph_links import add, update, wait_for
from smoke_cli_approval_reply import terminal
from smoke_cli_graph_reads import cli
from smoke_operator_requests import call, login, server, setup_screen

BODY_START = b"\x1b[200~"
SUBMITTED = b"\x1b[201~\r"


def wait_for_packet(path, offset, expected, omitted=()):
    deadline = time.monotonic() + 12
    while True:
        packet = path.read_bytes()[offset:]
        if packet.endswith(SUBMITTED):
            break
        assert time.monotonic() < deadline, (offset, len(packet))
        time.sleep(.02)
    assert packet.startswith(BODY_START) and packet.count(BODY_START) == 1, packet
    text = packet.decode()
    assert "あなたは Sodashitsu の監督役です" in text
    assert "sodactl graph show --json --url URL" in text
    assert all(pane in text for pane in expected), text
    assert all(pane not in text for pane in omitted), text
    return offset + len(packet)


def run(binary, root):
    target = root / "supervisor"
    launcher = terminal(target, binary, "codex")
    capture = target / "bytes"
    phase = target / "phase"
    phase.touch()

    def members(document):
        return {entry["from"]: entry["id"] for entry in document["links"]}

    def link(source):
        return {**add(source, supervisor, {"kind": "supervise"}), "limit": 1}

    def apply(ws, revision, operations):
        reply = update(ws, 21, revision, operations)
        assert "result" in reply, reply
        document = reply["result"]
        assert document["revision"] == revision + 1, document
        return document

    with server(root) as (url, token), ExitStack() as stack:
        cookie = login(url, token)
        ws = setup_screen(stack, url, cookie)

        def create(shell):
            return call(url, "/api/v1/workspaces", {"cwd": str(root), "shell": str(shell)},
                        cookie=cookie, expected=201)[1]

        def graph(*args):
            return cli(binary, url, cookie, args)

        supervisor = create(launcher)["pane_id"]
        a, b, c = (create("/bin/cat")["pane_id"] for _ in range(3))
        route = f"/api/v1/panes/{supervisor}"
        wait_for(capture.exists)
        apply(ws, 0, [link(a)])
        added = apply(ws, 1, [link(b)])
        time.sleep(2.25)
        assert capture.read_bytes() == b""
        assert graph("history", "--json") == {"runs": []}
        phase.unlink()
        first_end = wait_for_packet(capture, 0, (a, b), (c,))
        for line in members(added).values():
            wait_for(lambda: len(graph("history", line, "--json")["runs"]) == 1)
            assert graph("history", line, "--json")["runs"][0]["result"] == "sent"
        current = graph("show", "--json")
        assert current["revision"] == added["revision"]
        assert all(not entry["paused"] and entry["limit"] == 1 for entry in current["links"])

        paused = apply(ws, 2, [{"op": "pause_all", "paused": True},
                               {"op": "remove", "id": members(added)[b]}, link(c)])
        run_id = call(url, route + "/status", cookie=cookie)[1]["run_id"]
        manual = b"ordinary input during a global pause"
        assert ws.input(supervisor, run_id, manual)
        wait_for(lambda: capture.read_bytes()[first_end:] == manual)
        time.sleep(2.30)
        assert capture.read_bytes()[first_end:] == manual
        assert graph("history", members(paused)[c], "--json") == {"runs": []}
        resumed = apply(ws, 3, [{"op": "pause_all", "paused": False}])
        second_end = wait_for_packet(capture, first_end + len(manual), (a, c), (b,))
        wait_for(lambda: len(graph("history", members(resumed)[c], "--json")["runs"]) == 1)
        assert capture.stat().st_size == second_end
        assert graph("show", "--json")["revision"] == 4
        wait_for(lambda: not graph("show", "--json")["paused"])
    print("ok supervision: real group, blocked wait, global pause, manual PTY input, history and unchanged limits",
          flush=True)

    with server(root) as (url, token), ExitStack() as stack:
        assert token is None
        ws = setup_screen(stack, url, cookie)
        active = call(url, route + "/status", cookie=cookie)[1]
        if active["pid"] is None:
            call(url, route + "/start", cookie=cookie, method="POST")
        wait_for(lambda: capture.exists() and capture.stat().st_size == 0)
        saved = cli(binary, url, cookie, ("show", "--json"))
        assert saved["revision"] == 4 and members(saved) == members(resumed)
        time.sleep(4.8)
        assert capture.read_bytes() == b"", "restored supervision was delivered again"
        assert cli(binary, url, cookie, ("history", "--json")) == {"runs": []}

        revised = apply(ws, 4, [{"op": "remove", "id": members(saved)[a]}])
        new_end = wait_for_packet(capture, 0, (c,), (a, b))
        line = members(revised)[c]
        wait_for(lambda: len(cli(binary, url, cookie, ("history", line, "--json"))["runs"]) == 1)
        assert cli(binary, url, cookie, ("history", line, "--json"))["runs"][0]["result"] == "sent"
        assert capture.stat().st_size == new_end
    print("ok supervision: no restored prompt, then one current prompt after a new membership change")


if __name__ == "__main__":
    assert len(sys.argv) == 3, "pass absolute paths to soda and sodactl"
    binary = Path(sys.argv[2]).resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="soda-supervision-notice-") as directory:
        run(binary, Path(directory))
