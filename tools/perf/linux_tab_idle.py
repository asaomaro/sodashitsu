#!/usr/bin/env python3
"""Calibrate the isolated Linux Rust server and tab viewer using the proc collector."""
import argparse
from contextlib import ExitStack, contextmanager, nullcontext
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
from statistics import median
import subprocess
import sys
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))

from native_ws import WebSocket
from linux_direct_viewer import verify_connections
from linux_rpc_wire import management_link
import smoke_machine_ssh as fixture
from smoke_terminal_cycle import edit
from smoke_terminal_input import restored, start_probe
from smoke_terminal_reconnect import reconnect_tap
from smoke_terminal_tab import INNER, make_tab, positions, viewer
from smoke_terminal_viewer import OPEN, login, outer, query_session
from sample_linux import collect
from pty_load import LoadTerminal, prepare_replay, with_load
from pty_input_latency import TypingTerminal, with_input_latency

SIZE_OWNER_PING_SECONDS = 20


@contextmanager
def keep_size_owner(socket):
    """Keep the independent size owner's transport live without application requests."""
    stop = threading.Event()
    failures = []
    payload = b"soda-idle-size-owner"

    def maintain():
        try:
            while not stop.wait(SIZE_OWNER_PING_SECONDS):
                socket.send(9, payload)
                deadline = time.monotonic() + 4
                while time.monotonic() < deadline:
                    opcode, received = socket.frame()
                    if opcode == 10 and received == payload:
                        break
                    if opcode == 9:
                        socket.send(10, received)
                    if opcode == 8:
                        raise AssertionError("size-controller WS closed")
                else:
                    raise TimeoutError("size-controller WS did not answer the ping")
        except (OSError, AssertionError) as error:
            failures.append(error)

    worker = threading.Thread(target=maintain, daemon=True)
    worker.start()
    try:
        yield
    finally:
        stop.set()
        worker.join(timeout=5)
    assert not worker.is_alive(), "size-controller reader did not finish"
    if failures:
        raise AssertionError("size-controller WS did not stay live") from failures[0]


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
        fixture.until(lambda: sizes.read_bytes().splitlines()[-1:] == [expected_size])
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
def direct_viewer(soda, url, tab, projects, cookie, pid_path, dimensions):
    with outer(soda, url, tab, cookie, pid_path, selector="--tab",
               dimensions=dimensions, interactive=True) as (terminal, attrs):
        baseline = start_probe(terminal)
        terminal.until(OPEN, baseline)
        for project in projects.values():
            terminal.until(project.name.upper().encode(), baseline)
        yield terminal, attrs, baseline, None


def snapshot_program():
    original = r"\x1b[2J\x1b[H"
    assert INNER.count(original) == 1
    return INNER.replace(original, r"\x1b[2J\x1b[3J\x1b[H", 1)


@contextmanager
def observed_tab(binary, count, settings, *, paired=False, load=False, latency=False, layout_rpc=False, snapshot=False):
    if snapshot and not layout_rpc or sum((load, latency, layout_rpc)) > 1 or (latency or layout_rpc) and not paired:
        raise ValueError("the measurement needs its own paired terminal fixture")
    fixture.binary = str(binary)
    with tempfile.TemporaryDirectory(prefix="soda-rust-idle-") as directory, ExitStack() as stack:
        root = Path(directory)
        script = root / "inner"
        program = with_input_latency(INNER) if latency else with_load(INNER) if load else INNER
        script.write_text(snapshot_program() if snapshot else program)
        script.chmod(0o700)
        env = {"PATH": "/usr/bin:/bin", "HOME": directory, "TMPDIR": directory, "LANG": "C.UTF-8"}
        work = prepare_replay(root, env) if load else None
        server, url, token = stack.enter_context(fixture.server(root / "state", env, root))
        cookie = login(url, token)
        setup = WebSocket(url, query_session(cookie))
        stack.callback(setup.socket.close)
        tab, targets, projects = make_tab(root, url, cookie, setup, script, count)
        first_pane = next(iter(projects))
        if latency or layout_rpc:
            edit(url, cookie, {"op": "focus_pane", "pane_id": first_pane})
        check_geometry(url, cookie, setup, targets, projects, settings)
        if not paired:
            setup.socket.close()
        expected_sizes = [(project / "sizes").read_bytes() for project in projects.values()]
        pid_path = root / "viewer.pid"
        dimensions = settings["columns"], settings["rows"]
        viewer_cookie = login(url, token)
        if paired:
            view = direct_viewer(str(binary), url, tab, projects, viewer_cookie, pid_path, dimensions)
        else:
            tap = stack.enter_context(reconnect_tap(url))
            tap.idle_timeout = 45
            view = viewer(str(binary), tap, tab, targets, projects, viewer_cookie,
                          pid_path, dimensions=dimensions)
        with view as (terminal, attrs, baseline, start):
            positions(terminal.data, dimensions, tab, targets, projects, interactive=paired)
            roles = {"server": server.pid, "tui": int(pid_path.read_text())}
            assert roles["server"] != roles["tui"]
            for pid in roles.values():
                assert os.path.samefile(f"/proc/{pid}/exe", binary)
            if paired:
                verify_connections(url, server.pid, roles["tui"], os.getpid())
            with keep_size_owner(setup) if paired else nullcontext():
                if layout_rpc:
                    with management_link(url, login(url, token), roles, os.getpid(),
                                         projects.values(), reference=False, runs=targets) as link:
                        yield link
                elif latency:
                    yield TypingTerminal(roles, terminal.fd, tuple(projects.values()))
                else:
                    yield LoadTerminal(roles, terminal.fd, work) if work else roles
            if paired:
                verify_connections(url, server.pid, roles["tui"], os.getpid())
                assert setup.request(61, "ping")["result"] == {"pong": True}
                assert [(project / "sizes").read_bytes() for project in projects.values()] == expected_sizes
                if not latency:
                    assert all((project / "received").stat().st_size == 0 for project in projects.values())
                for pane, run in targets.items():
                    status, _, result = fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=cookie)
                    assert status == 200 and result["status"] == "running" and result["run_id"] == run
            else:
                assert len(tap.sockets) == 1
                assert not any(event["method"] in ("pane_resize", "pane_input")
                               for event in tap.commands[start:])
            os.write(terminal.fd, b"\x02q")
            restored(terminal, baseline, attrs, 0, owned=paired)


def utc_now():
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def artifact_digest(binary):
    with binary.open("rb") as artifact:
        return hashlib.file_digest(artifact, "sha256").hexdigest()


def schedule_errors(trial, tolerance):
    interval = trial["sampleIntervalMs"]
    previous = 0
    errors = []
    for slot, sample in enumerate(trial["samples"], start=1):
        elapsed = sample["elapsedMs"]
        if abs(elapsed - slot * interval) > tolerance:
            errors.append(f"sample {slot} exceeded the scheduled time tolerance")
        if abs(elapsed - previous - interval) > tolerance:
            errors.append(f"sample {slot} exceeded the sample interval tolerance")
        previous = elapsed
    return errors


def take_trial(binary, settings, panes, index, sample_count, warmup, *, observe=observed_tab):
    entry = {"panes": panes, "round": index + 1, "startedAt": utc_now(), "failure": None}
    stage = "prepare"
    try:
        with observe(binary, panes, settings) as roles:
            entry["roles"] = roles
            stage = "collect"
            fragment = collect(list(roles.values()), count=sample_count, warmup=warmup, index=index)
            entry["collector"] = fragment
            trial = fragment["trial"]
            if trial["failure"] is not None:
                entry["failure"] = trial["failure"]
            elif len(trial["samples"]) != sample_count:
                entry["failure"] = "incomplete sample schedule"
            tolerance = settings["idle"]["schedulingToleranceMs"]
            errors = schedule_errors(trial, tolerance)
            trial["noise"].extend(errors)
            if errors and entry["failure"] is None:
                entry["failure"] = "sampling schedule exceeded tolerance"
            stage = "restore"
    except (OSError, ValueError, KeyError, AssertionError, subprocess.SubprocessError) as error:
        entry["failure"] = f"{stage}: {type(error).__name__}"
    entry["finishedAt"] = utc_now()
    return entry


def summarize(panes, trials):
    sizes = []
    weighted_cpu = 0.0
    elapsed = 0.0
    successes = 0
    for trial in trials:
        if trial["panes"] != panes or trial["failure"] is not None:
            continue
        successes += 1
        previous = 0.0
        for sample in trial["collector"]["trial"]["samples"]:
            sizes.append(sample["memoryBytes"])
            delta = sample["elapsedMs"] - previous
            weighted_cpu += sample["cpuPercent"] * delta
            elapsed += delta
            previous = sample["elapsedMs"]
    return {
        "panes": panes,
        "successfulTrials": successes,
        "samples": len(sizes),
        "pssBytes": {"minimum": min(sizes), "median": median(sizes), "maximum": max(sizes)} if sizes else None,
        "meanCpuPercent": weighted_cpu / elapsed if elapsed else None,
    }


def local_namespaces():
    return tuple(os.readlink(f"/proc/self/ns/{name}") for name in ("mnt", "net", "pid"))


def calibration(args, *, observe=observed_tab, identify=artifact_digest, expected_artifact=None, context=None):
    before = identify(args.binary)
    if expected_artifact is not None and before != expected_artifact:
        raise SystemExit("reference artifact does not match the supplied build record")
    conditions = ROOT / "fixtures/perf/conditions.json"
    conditions_bytes = conditions.read_bytes()
    settings = json.loads(conditions_bytes)
    warmup, sample_count, repetitions = (1, 2, 1) if args.quick else (5, 20, 3)
    kernel = os.uname()
    record = {
        "schemaVersion": 1,
        "kind": "linux-rust-idle-calibration",
        "sourceCommit": args.commit,
        "artifactSha256": before,
        "conditionsSha256": hashlib.sha256(conditions_bytes).hexdigest(),
        "platform": {"os": kernel.sysname, "kernel": kernel.release, "machine": kernel.machine,
                     "logicalCpusAvailable": len(os.sched_getaffinity(0))},
        "processRoles": ["server", "tui"],
        "terminal": {name: settings[name] for name in ("columns", "rows", "scrollback", "panes")},
        "scenario": "idle tab viewer, one synthetic blocking PTY per pane, no preloaded scrollback",
        "schedule": {"warmupSeconds": warmup, "intervalMs": 1000,
                     "samplesPerTrial": sample_count, "repetitions": repetitions},
        "startedAt": utc_now(),
        "trials": [],
    }
    if context is not None:
        record.update(context)
    for index in range(repetitions):
        for panes in settings["panes"]:
            trial = take_trial(args.binary, settings, panes, index, sample_count, warmup, observe=observe)
            record["trials"].append(trial)
            print(f"round {index + 1}, {panes} pane(s): {trial['failure'] or 'sampled'}", flush=True)
    record["finishedAt"] = utc_now()
    record["artifactIntegrityFailure"] = None
    try:
        record["artifactChanged"] = identify(args.binary) != before
        if record["artifactChanged"]:
            record["artifactIntegrityFailure"] = "artifact changed during calibration"
    except (OSError, ValueError, KeyError, subprocess.SubprocessError):
        record["artifactChanged"] = None
        record["artifactIntegrityFailure"] = "artifact unreadable at the end of calibration"
    eligible = [] if record["artifactIntegrityFailure"] else record["trials"]
    record["summary"] = [summarize(panes, eligible) for panes in settings["panes"]]
    with args.out.open("x") as destination:
        json.dump(record, destination, indent=2)
        destination.write("\n")
    return 3 if record["artifactIntegrityFailure"] or any(trial["failure"] for trial in record["trials"]) else 0


def isolate(args, parser, script, run):
    if sys.platform != "linux":
        parser.error("the Linux proc collector is required")
    if not re.fullmatch(r"[0-9a-f]{40}", args.commit):
        parser.error("a full source commit is required")
    args.binary = args.binary.resolve(strict=True)
    if args.out.exists():
        parser.error("the output already exists")
    own = local_namespaces()
    if args.parent_namespaces is None:
        env = dict(os.environ)
        env.pop("SODA_SESSION", None)
        return subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private",
                               "--net", "--pid", "--fork", "--kill-child", "--mount-proc",
                               sys.executable, str(Path(script).resolve()), *sys.argv[1:],
                               "--parent-namespaces", *own], env=env).returncode
    if any(current == parent for current, parent in zip(own, args.parent_namespaces, strict=True)):
        parser.error("the calibration requires private mount, network and PID namespaces")
    subprocess.run(["ip", "link", "set", "lo", "up"], check=True, timeout=4)
    return run(args)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--quick", action="store_true", help="verify the complete setup with fewer samples")
    parser.add_argument("--parent-namespaces", nargs=3, help=argparse.SUPPRESS)
    return isolate(parser.parse_args(), parser, __file__, calibration)


if __name__ == "__main__":
    raise SystemExit(main())
