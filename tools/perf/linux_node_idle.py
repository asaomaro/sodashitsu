#!/usr/bin/env python3
"""Calibrate the fixed Node server and its standard interactive TUI in isolation."""
import argparse
from contextlib import ExitStack, contextmanager, suppress
from functools import partial
from hashlib import sha256
import json
import os
from pathlib import Path
import pty
import re
import select
import signal
import socket
import subprocess
import tempfile
import termios
import time

from linux_direct_viewer import verify_connections
from linux_tab_idle import SIZE_OWNER_PING_SECONDS, calibration, isolate, snapshot_program
from linux_rpc_wire import management_link, reference_cookie
from node_reference_artifact import REFERENCE, identify
from pty_load import LoadTerminal, prepare_replay, with_load
from pty_input_latency import TypingTerminal, with_input_latency
from smoke_machine_ssh import until
from smoke_terminal_tab import INNER
from smoke_terminal_viewer import OPEN, Outer, resize, screen

CLOSE = b"\x1b[?1049l"


def terminate(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def close_setup_input(pipe):
    with suppress(BrokenPipeError):
        pipe.close()


def reap_setup(process):
    try:
        process.wait(timeout=3)
    except subprocess.TimeoutExpired:
        terminate(process)


@contextmanager
def standard_tui(binary, entry, project, state, env, dimensions, *, trace_factory=Outer):
    read_gate, write_gate = os.pipe()
    pid, fd = pty.fork()
    if not pid:
        try:
            os.close(write_gate)
            if os.read(read_gate, 1) != b"1":
                os._exit(125)
            os.close(read_gate)
            resize(0, *dimensions)
            os.chdir(project)
            os.execve(binary, [binary, entry, "--state-dir", state], env)
        finally:
            os._exit(127)
    os.close(read_gate)
    attrs = termios.tcgetattr(fd)
    os.write(write_gate, b"1")
    os.close(write_gate)
    reaped = False
    try:
        trace = trace_factory(fd)
        yield pid, trace
        os.kill(pid, signal.SIGTERM)
        trace.until(CLOSE)
        assert termios.tcgetattr(fd) == attrs

        def exited():
            nonlocal reaped
            changed, status = os.waitpid(pid, os.WNOHANG)
            if changed:
                reaped = True
                assert os.waitstatus_to_exitcode(status) == 0
            return reaped

        until(exited, timeout=5)
    finally:
        os.close(fd)
        if not reaped:
            try:
                os.killpg(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            os.waitpid(pid, 0)


def wait_screen(trace, dimensions, ready):
    deadline = time.monotonic() + 8
    while True:
        rows = screen(trace.data, dimensions)["lines"]
        if ready(rows):
            return
        left = deadline - time.monotonic()
        assert left > 0, "expected Node TUI view did not render"
        readable, _, _ = select.select([trace.fd], [], [], left)
        assert readable
        data = os.read(trace.fd, 65536)
        assert data
        trace.data.extend(data)
        assert len(trace.data) <= 2 * 1024 * 1024


def assert_geometry(projects, dimensions):
    expected = f"{dimensions[0]}x{dimensions[1]}".encode()
    for pane in projects:
        sizes = pane / "sizes"
        until(lambda: sizes.is_file() and sizes.read_bytes().splitlines()[-1:] == [expected])


@contextmanager
def observed_node_tab(binary, count, settings, *, source, paired=False, load=False, latency=False, layout_rpc=False, snapshot=False):
    if snapshot and not layout_rpc or sum((load, latency, layout_rpc)) > 1 or (latency or layout_rpc) and not paired:
        raise ValueError("the measurement needs its own paired terminal fixture")
    entry = source / "packages/server/dist/main.js"
    addon = (source / "packages/server/node_modules/node-pty/prebuilds/linux-x64/pty.node").resolve(strict=True)
    dimensions = settings["columns"], settings["rows"]
    with tempfile.TemporaryDirectory(prefix="soda-node-idle-") as directory, ExitStack() as cleanup:
        root = Path(directory)
        projects = [root / f"p{count:02d}{index:02d}" for index in range(count)]
        project = projects[0]
        project.mkdir()
        state = root / "state"
        shell = root / "inner"
        program = with_input_latency(INNER) if latency else with_load(INNER) if load else INNER
        shell.write_text(snapshot_program() if snapshot else program)
        shell.chmod(0o700)
        env = {"PATH": f"{binary.parent}:/usr/bin:/bin", "LANG": "C.UTF-8", "HOME": directory,
               "TMPDIR": directory, "XDG_CONFIG_HOME": str(root / "config"), "TERM": "xterm-256color"}
        work = prepare_replay(root, env) if load else None
        with socket.socket() as reservation:
            reservation.bind(("127.0.0.1", 0))
            port = str(reservation.getsockname()[1])
        url = f"http://127.0.0.1:{port}"
        log = root / "startup"
        with log.open("xb") as output:
            server = subprocess.Popen(
                [binary, entry, "serve", "--host", "127.0.0.1", "--port", port, "--state-dir", state,
                 "--shell", shell, "--scrollback", str(settings["scrollback"])],
                cwd=project, env=env, stdout=output, stderr=output, start_new_session=True)
        cleanup.callback(terminate, server)

        def started():
            assert server.poll() is None
            return b"(token " in log.read_bytes()
        until(started, timeout=15)
        token = re.search(rb"#token=([^\s]+)", log.read_bytes())
        assert token is not None
        owner = Path(__file__).with_name("node_reference_layout.mjs")
        keepalive = [str(SIZE_OWNER_PING_SECONDS)] if paired else []
        if latency or layout_rpc:
            keepalive.append("1")
        setup = subprocess.Popen(
            [binary, owner, source, url, root, str(count),
             *(str(value) for value in dimensions), str(settings["scrollback"]), *keepalive],
            env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        cleanup.callback(setup.stdout.close)
        cleanup.callback(reap_setup, setup)
        cleanup.callback(close_setup_input, setup.stdin)
        setup.stdin.write(token[1] + b"\n")
        setup.stdin.flush()
        readable, _, _ = select.select([setup.stdout], [], [], 22)
        assert readable and setup.stdout.readline() == b"layout-ready\n"
        assert_geometry(projects, dimensions)
        for pane in projects:
            until((pane / "received").is_file)
        before_sizes = [(pane / "sizes").read_bytes() for pane in projects]
        with standard_tui(binary, entry, project, state, env, dimensions) as (tui, trace):
            trace.until(OPEN)
            wait_screen(trace, dimensions, lambda rows: any("はじめる" in row for row in rows))
            os.write(trace.fd, b"\r")
            wait_screen(trace, dimensions, lambda rows: any("Esc で閉じる" in row for row in rows))
            os.write(trace.fd, b"\x1b")
            markers = [pane.name.upper() for pane in projects]
            wait_screen(trace, dimensions, lambda rows: all(
                sum(row.count(marker) for row in rows) == 1 for marker in markers))
            assert all((pane / "sizes").read_bytes() == size for pane, size in zip(projects, before_sizes))
            assert not any((pane / "received").stat().st_size for pane in projects)
            roles = {"server": server.pid, "tui": tui}
            assert server.pid != tui
            assert all(os.path.samefile(f"/proc/{pid}/exe", binary) for pid in roles.values())
            maps = Path(f"/proc/{server.pid}/maps").read_text()
            assert any(line.endswith(f" {addon}") for line in maps.splitlines())
            if paired:
                # The normal local login and size-owner login may briefly leave
                # pooled HTTP connections. Start measuring only after they close.
                verify_connections(url, server.pid, tui, setup.pid, settle_seconds=8)
            if layout_rpc:
                cookie = reference_cookie(url, token[1].decode())
                with management_link(url, cookie, roles, setup.pid, projects, reference=True) as link:
                    yield link
            elif latency:
                yield TypingTerminal(roles, trace.fd, tuple(projects))
            else:
                yield LoadTerminal(roles, trace.fd, work) if work else roles
            assert setup.poll() is None and server.poll() is None
            if paired:
                verify_connections(url, server.pid, tui, setup.pid)
            assert all((pane / "sizes").read_bytes() == size for pane, size in zip(projects, before_sizes))
            if not latency:
                assert not any((pane / "received").stat().st_size for pane in projects)
        assert server.poll() is None


def run(args):
    source = args.source.resolve(strict=True)
    archive = args.archive.resolve(strict=True)
    with args.provenance.open() as stream:
        expected = json.load(stream)

    def artifact(binary):
        record = identify(archive, source, binary)
        return sha256(json.dumps(record, sort_keys=True, separators=(",", ":")).encode()).hexdigest()

    expected_digest = sha256(json.dumps(expected, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
    context = {
        "kind": "linux-node-idle-calibration",
        "scenario": "standard interactive TUI, one synthetic blocking PTY per pane, no preloaded scrollback",
        "buildRecord": expected,
        "extraConnection": "one authenticated desktop size owner, outside the measured role group",
    }
    return calibration(args, observe=partial(observed_node_tab, source=source), identify=artifact,
                       expected_artifact=expected_digest, context=context)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True, help="Node executable from the build record")
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--provenance", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--quick", action="store_true")
    parser.add_argument("--parent-namespaces", nargs=3, help=argparse.SUPPRESS)
    args = parser.parse_args()
    args.commit = REFERENCE
    return isolate(args, parser, __file__, run)


if __name__ == "__main__":
    raise SystemExit(main())
