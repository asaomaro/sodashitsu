#!/usr/bin/env python3
"""Calibrate the isolated Linux Rust server and tab viewer using the proc collector."""
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from native_ws import WebSocket
import smoke_machine_ssh as fixture
from smoke_terminal_input import restored
from smoke_terminal_reconnect import reconnect_tap
from smoke_terminal_tab import INNER, make_tab, positions, viewer
from smoke_terminal_viewer import login, query_session


def check_geometry(url, cookie, setup, targets, projects, settings):
    cols, rows = settings["columns"], settings["rows"]
    geometry = {"cols": cols, "rows": rows, "pixel_width": 0, "pixel_height": 0}
    for pane, run in targets.items():
        headers = {"Soda-Connection-Id": setup.connection, "Soda-Run-Id": run}
        status, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{pane}/resize", geometry, cookie,
                                    extra_headers=headers)
        assert status == 200
        expected_size = f"{cols}x{rows}".encode()
        sizes = projects[pane] / "sizes"
        fixture.until(lambda: sizes.read_bytes().rstrip().endswith(expected_size))
        other = WebSocket(url, query_session(cookie))
        try:
            other.subscribe(pane, run)
            deadline = time.monotonic() + 5
            while other.view is None:
                assert time.monotonic() < deadline
                other.event()
            assert (other.view["pane_id"], other.view["run_id"]) == (pane, run)
            assert (other.view["cols"], other.view["rows"]) == (cols, rows)
            assert other.view["limits"]["scrollback"] == settings["scrollback"]
        finally:
            other.socket.close()


@contextmanager
def observed_tab(binary, count, settings):
    fixture.binary = str(binary)
    with tempfile.TemporaryDirectory(prefix="soda-rust-idle-") as directory, ExitStack() as stack:
        root = Path(directory)
        script = root / "inner"
        script.write_text(INNER)
        script.chmod(0o700)
        env = {"PATH": "/usr/bin:/bin", "HOME": directory, "TMPDIR": directory, "LANG": "C.UTF-8"}
        server, url, token = stack.enter_context(fixture.server(root / "state", env, root))
        cookie = login(url, token)
        setup = WebSocket(url, query_session(cookie))
        try:
            tab, targets, projects = make_tab(root, url, cookie, setup, script, count)
            check_geometry(url, cookie, setup, targets, projects, settings)
        finally:
            setup.socket.close()
        tap = stack.enter_context(reconnect_tap(url))
        tap.idle_timeout = 45
        pid_path = root / "viewer.pid"
        dimensions = settings["columns"], settings["rows"]
        with viewer(str(binary), tap, tab, targets, projects, login(url, token),
                    pid_path, dimensions=dimensions) as (terminal, attrs, baseline, start):
            positions(terminal.data, dimensions, tab, targets, projects)
            assert len(tap.sockets) == 1
            roles = {"server": server.pid, "tui": int(pid_path.read_text())}
            assert roles["server"] != roles["tui"]
            for pid in roles.values():
                assert os.path.samefile(f"/proc/{pid}/exe", binary)
            yield roles
            assert len(tap.sockets) == 1
            assert not any(event["method"] in ("pane_input", "pane_resize") for event in tap.commands[start:])
            os.write(terminal.fd, b"\x02q")
            restored(terminal, baseline, attrs, 0, owned=False)
