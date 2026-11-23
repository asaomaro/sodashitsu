"""Isolated normal startup of both fixed products, with genuine saved warm profiles."""
from contextlib import ExitStack, contextmanager
from dataclasses import dataclass
import json
import os
from pathlib import Path
import re
import select
import shutil
import socket
import subprocess
import time
from urllib.parse import urlsplit

from linux_direct_viewer import established_snapshot, proc_address, verify_connections
from linux_node_idle import close_setup_input, reap_setup, standard_tui
from linux_startup_tty import (
    TimedOuter, generation, marker, observe_input, receipt_name, size_name,
    startup_program, validate_receipts, validate_screen, viewport_reader,
)
from linux_tab_idle import SIZE_OWNER_PING_SECONDS, fixture, keep_size_owner
from linux_tab_rpc import topology
from native_ws import WebSocket
from smoke_terminal_cycle import edit
from smoke_terminal_input import restored, start_probe
from smoke_terminal_tab import INNER, make_tab
from smoke_terminal_viewer import OPEN, login, outer, query_session

NODE_ONBOARDING = "はじめる"
NODE_HELP = "Esc で閉じる"
MAX_STARTUP_OUTPUT = 64 * 1024


def connections_at_ready(url, server, viewer, owner):
    endpoint = urlsplit(url)
    listener = proc_address(endpoint.hostname, endpoint.port)
    began = time.monotonic_ns()
    snapshot = established_snapshot(server, viewer, owner)
    ended_scan = time.monotonic_ns()
    accepted = sorted(remote for local, remote in snapshot[server] if local == listener)
    owners = {
        "tui": sorted(local for local, peer in snapshot[viewer] if peer == listener),
        "size-owner": sorted(local for local, peer in snapshot[owner] if peer == listener),
    }
    settled = verify_connections(url, server, viewer, owner, settle_seconds=8)
    if any(sock["local"] not in owners[sock["role"]] or sock["local"] not in accepted
           for sock in settled["sockets"]):
        raise ValueError(f"the direct management sockets changed after the readiness marker ({accepted=}, {owners=})")
    ended = set(accepted) - set(settled["accepted"])
    if not ended.issubset(set(owners["tui"] + owners["size-owner"])):
        raise ValueError(f"an extra TCP connection did not belong to either measured client ({accepted=}, {owners=})")
    return {
        "atReady": {"listener": listener, "serverPid": server, "owners": owners, "accepted": accepted,
                    "captureBoundsNs": [began, ended_scan]},
        "settled": settled,
        "endedAfterReady": sorted(ended),
    }


@dataclass(frozen=True)
class WorkingState:
    root: Path
    content: Path

    @property
    def state(self):
        return self.content / "state"

    def env(self, binary):
        return {
            "PATH": f"{binary.parent}:/usr/bin:/bin",
            "HOME": str(self.content / "home"),
            "TMPDIR": str(self.root / "tmp"),
            "XDG_CONFIG_HOME": str(self.content / "config"),
            "LANG": "C.UTF-8",
            "TERM": "xterm-256color",
        }

    def prepare(self):
        for path in (self.content / "home", self.content / "config", self.root / "tmp"):
            path.mkdir(mode=0o700, exist_ok=True, parents=True)


@dataclass(frozen=True)
class StartupFixture:
    root: Path
    panes: int

    @property
    def program(self):
        return self.root / "inner"

    @property
    def projects(self):
        return tuple(self.root / f"p{self.panes:02d}{index:02d}" for index in range(self.panes))

    def write_program(self):
        self.root.mkdir(mode=0o700)
        self.program.write_text(startup_program(INNER))
        self.program.chmod(0o700)

    def set_generation(self, value):
        (self.root / "startup-generation").write_text(generation(value))


@dataclass(frozen=True)
class Product:
    binary: Path
    settings: dict
    reference_source: Path | None = None
    observer_runtime: Path | None = None

    @property
    def dimensions(self):
        return self.settings["columns"], self.settings["rows"]

    @property
    def reference(self):
        return self.reference_source is not None

    def observe(self, session, state, stamp, timing, *, seed=None):
        session.set_generation(stamp)
        state.prepare()
        env = state.env(self.binary)
        reader_binary = self.binary if self.reference else self.observer_runtime
        with viewport_reader(self.dimensions, reader_binary) as reader:
            if self.reference:
                return self.node(session, state, env, stamp, timing, seed, reader)
            return self.rust(session, state, env, stamp, timing, seed, reader)

    def rust(self, session, state, env, stamp, timing, seed, reader):
        fixture.binary = str(self.binary)

        def before_spawn():
            timing["spawnNs"] = time.monotonic_ns()

        with ExitStack() as stack:
            server, url, issued = stack.enter_context(
                fixture.server(state.state, env, session.root, before_spawn=before_spawn)
            )
            timing["readyNs"] = time.monotonic_ns()
            token = issued if seed is None else seed.token
            if token is None or (seed is not None and issued is not None):
                raise ValueError("Rust startup did not use the fixture's prescribed authentication")
            cookie = login(url, token)
            owner = WebSocket(url, query_session(cookie))
            stack.callback(owner.socket.close)
            if seed is None:
                tab, targets, projects = make_tab(
                    session.root, url, cookie, owner, session.program, session.panes,
                    receipt=receipt_name(stamp),
                )
            else:
                tab, targets, projects = restored_rust_tab(url, cookie, owner, session, stamp)
            project_names = tuple(projects.values())
            if project_names != session.projects:
                raise ValueError("wrong order or CWD of the startup PTYs")
            edit(url, cookie, {"op": "focus_pane", "pane_id": next(iter(projects))})
            shape, identity = topology(owner.state(), False, project_names)
            resize_rust(url, cookie, owner, targets, projects, self.dimensions, stamp)
            viewer_cookie = login(url, token)
            pid_file = state.root / "viewer.pid"
            stack.enter_context(keep_size_owner(owner))
            timing["tuiLaunchNs"] = time.monotonic_ns()
            with outer(str(self.binary), url, tab, viewer_cookie, pid_file, selector="--tab",
                       dimensions=self.dimensions, interactive=True, trace_factory=TimedOuter) as (view, attrs):
                start = start_probe(view)
                view.until(OPEN, after=start)
                seen = observe_input(view, project_names, stamp, reader=reader)
                timing.update(markersNs=seen.ready_ns, keyNs=seen.key_ns, displayNs=seen.reply_ns)
                viewer_pid = int(pid_file.read_text())
                evidence = self.evidence(url, server.pid, viewer_pid, os.getpid(), seen, session, stamp, shape, identity, seed)
                if owner.request(61, "ping")["result"] != {"pong": True}:
                    raise ValueError("Rust size-owner no longer has the control connection")
                for pane, run in targets.items():
                    code, _, result = fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=cookie)
                    if code != 200 or result["run_id"] != run or result["status"] != "running":
                        raise ValueError("a different Rust terminal finished the startup input")
                os.write(view.fd, b"\x02q")
                restored(view, start, attrs, 0, owned=True)
        if server.returncode != 0:
            raise ValueError("Rust startup process did not exit normally")
        return token, evidence

    def node(self, session, state, env, stamp, timing, seed, reader):
        source = self.reference_source
        entry = source / "packages/server/dist/main.js"
        dimensions = self.dimensions
        with ExitStack() as stack:
            server, url, token = stack.enter_context(start_node_server(
                self.binary, entry, session, state, env, self.settings["scrollback"], timing, seed,
            ))
            owner, initial = stack.enter_context(node_size_owner(
                self.binary, source, url, token, session, env, dimensions, self.settings["scrollback"], seed,
            ))
            shape, identity = topology(initial, True, session.projects)
            for project in session.projects:
                wait_dimensions(project, stamp, dimensions)
            timing["tuiLaunchNs"] = time.monotonic_ns()
            with standard_tui(self.binary, entry, session.projects[0], state.state, env,
                              dimensions, trace_factory=TimedOuter) as (viewer_pid, view):
                view.until(OPEN)
                node_initial_view(view, marker(session.projects[0], stamp).decode(), reader, cold=seed is None)
                seen = observe_input(view, session.projects, stamp, reader=reader,
                                     forbidden=(NODE_ONBOARDING, NODE_HELP))
                timing.update(markersNs=seen.ready_ns, keyNs=seen.key_ns, displayNs=seen.reply_ns)
                evidence = self.evidence(url, server.pid, viewer_pid, owner.pid, seen, session, stamp, shape, identity, seed)
                addon = source / "packages/server/node_modules/node-pty/prebuilds/linux-x64/pty.node"
                if not any(line.endswith(f" {addon.resolve(strict=True)}")
                           for line in Path(f"/proc/{server.pid}/maps").read_text().splitlines()):
                    raise ValueError("Node server did not load the fixed real PTY implementation")
                if owner.poll() is not None:
                    raise ValueError("the Node size owner did not remain live")
        return token, evidence

    def evidence(self, url, server, viewer, size_owner, observed, session, stamp, shape, identity, seed):
        if server == viewer or any(not os.path.samefile(f"/proc/{pid}/exe", self.binary)
                                   for pid in (server, viewer)):
            raise ValueError("startup process roles are not the two fixed executables")
        connections = connections_at_ready(url, server, viewer, size_owner)
        if seed is not None and (shape != seed.topology or identity[:3] != seed.identity):
            raise ValueError("warm startup did not preserve the actual seeded workspace/tab/pane identities")
        return {
            "roles": {"server": server, "tui": viewer, "size-owner": size_owner},
            "connections": connections,
            "topology": shape,
            "identity": identity[:3],
            "sizes": validate_receipts(session.projects, stamp, self.dimensions),
            "screen": validate_screen(observed, session.projects, stamp, self.dimensions),
        }


@dataclass(frozen=True)
class WarmSeed:
    session: StartupFixture
    content: Path
    token: str
    topology: list
    identity: list


def restored_rust_tab(url, cookie, owner, session, stamp):
    [workspace] = owner.state()["snapshot"]["workspaces"]
    [tab] = workspace["tabs"]
    by_directory = {Path(pane["content"]["cwd"]): pane["id"] for pane in tab["panes"]}
    if set(session.projects) != set(by_directory) or len(tab["panes"]) != len(session.projects):
        raise ValueError("Rust warm geometry was not present in saved state")
    targets, projects = {}, {}
    for project in session.projects:
        pane = by_directory[project]
        code, _, prior = fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=cookie)
        if code != 200 or prior["status"] != "not_running" or prior["run_id"] is not None:
            raise ValueError("Rust warm fixture did not start with its saved stopped panes")
        code, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{pane}/start", cookie=cookie)
        if code != 200:
            raise ValueError("normal Rust pane start failed")
        code, _, result = fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=cookie)
        if code != 200 or result["status"] != "running" or not result["run_id"]:
            raise ValueError("the Rust pane was not running after its normal start")
        targets[pane] = result["run_id"]
        projects[pane] = project
        fixture.until((project / receipt_name(stamp)).is_file)
    return tab["id"], targets, projects


def wait_dimensions(project, stamp, dimensions):
    expected = f"{dimensions[0]}x{dimensions[1]}".encode()
    path = project / size_name(stamp)
    fixture.until(lambda: path.is_file() and path.read_bytes().splitlines()[-1:] == [expected])


def resize_rust(url, cookie, socket, targets, projects, dimensions, stamp):
    cols, rows = dimensions
    geometry = {"cols": cols, "rows": rows, "pixel_width": 0, "pixel_height": 0}
    for pane, run in targets.items():
        headers = {"Soda-Connection-Id": socket.connection, "Soda-Run-Id": run}
        code, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{pane}/resize", geometry, cookie,
                                  extra_headers=headers)
        if code != 200:
            raise ValueError("Rust size owner could not set the declared PTY dimensions")
        wait_dimensions(projects[pane], stamp, dimensions)


@contextmanager
def start_node_server(binary, entry, session, state, env, scrollback, timing, seed):
    if seed is None:
        session.projects[0].mkdir()
    with socket.socket() as reservation:
        reservation.bind(("127.0.0.1", 0))
        port = reservation.getsockname()[1]
    url = f"http://127.0.0.1:{port}"
    args = [binary, entry, "serve", "--host", "127.0.0.1", "--port", str(port),
            "--state-dir", state.state, "--shell", session.program, "--scrollback", str(scrollback)]
    timing["spawnNs"] = time.monotonic_ns()
    with subprocess.Popen(args, cwd=session.projects[0], env=env, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL, start_new_session=True) as process:
        try:
            banner = f"soda: listening on 127.0.0.1 port {port} (http)\n".encode()
            token = node_banner(process.stdout, banner, seed is None)
            timing["readyNs"] = time.monotonic_ns()
            yield process, url, token if seed is None else seed.token
        finally:
            if process.poll() is None:
                process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=5)
                raise ValueError("Node server could not stop normally")
        if process.returncode != 0:
            raise ValueError("Node startup process did not exit normally")


def node_banner(output, banner, needs_token):
    received = bytearray()
    deadline = time.monotonic() + 15
    while (left := deadline - time.monotonic()) > 0:
        if not select.select([output], [], [], left)[0]:
            break
        chunk = os.read(output.fileno(), 4096)
        if not chunk:
            break
        received.extend(chunk)
        if len(received) > MAX_STARTUP_OUTPUT:
            raise ValueError("Node startup output exceeded its bound")
        if banner in received:
            if not needs_token:
                return None
            token = re.search(rb"#token=([^\s]+)\n", received)
            if token is not None:
                return token[1].decode()
    raise ValueError("Node server did not show the expected ready event and initial authentication")


@contextmanager
def node_size_owner(binary, source, url, token, session, env, dimensions, scrollback, seed):
    script = Path(__file__).with_name("node_reference_layout.mjs")
    args = [binary, script, source, url, session.root, str(session.panes),
            *(str(value) for value in dimensions), str(scrollback), str(SIZE_OWNER_PING_SECONDS),
            "1", "cold" if seed is None else "warm"]
    with ExitStack() as stack:
        owner = subprocess.Popen(args, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                 stderr=subprocess.DEVNULL, bufsize=0)
        stack.callback(owner.stdout.close)
        stack.callback(reap_setup, owner)
        stack.callback(close_setup_input, owner.stdin)
        owner.stdin.write(token.encode() + b"\n")
        deadline = time.monotonic() + 20
        ready, state = stream_lines(owner.stdout, deadline)
        if ready != b"layout-ready":
            raise ValueError("the Node size owner did not publish readiness")
        yield owner, json.loads(state)


def stream_lines(stream, deadline):
    received = bytearray()
    while (left := deadline - time.monotonic()) > 0:
        if not select.select([stream], [], [], left)[0]:
            break
        chunk = os.read(stream.fileno(), 4096)
        if not chunk:
            break
        received.extend(chunk)
        if len(received) > MAX_STARTUP_OUTPUT:
            raise ValueError("size-owner readiness exceeded its output bound")
        if received.count(b"\n") >= 2:
            first, second, _ = received.split(b"\n", 2)
            return first, second
    raise ValueError("size-owner readiness did not arrive")


def node_initial_view(trace, first_marker, reader, *, cold):
    labels = [NODE_ONBOARDING, first_marker]
    counts = reader.wait(trace, labels, lambda counts: counts[0] or not cold and counts[1])
    if counts[0]:
        os.write(trace.fd, b"\r")
        reader.wait(trace, [NODE_HELP], lambda counts: counts[0] == 1)
        os.write(trace.fd, b"\x1b")


def prepare_warm(product, root, panes, stamp):
    root.mkdir(mode=0o700)
    session = StartupFixture(root / "fixture", panes)
    session.write_program()
    state = WorkingState(root / "prep", root / "seed")
    timing = {}
    token, observed = product.observe(session, state, stamp, timing)
    return WarmSeed(session, state.content, token, observed["topology"], observed["identity"]), timing, observed


def open_trial(root, panes, seed=None):
    root.mkdir(mode=0o700)
    content = root / "application"
    if seed is None:
        session = StartupFixture(root / "fixture", panes)
        session.write_program()
    else:
        session = seed.session
        shutil.copytree(seed.content, content, symlinks=True)
    return session, WorkingState(root, content)
