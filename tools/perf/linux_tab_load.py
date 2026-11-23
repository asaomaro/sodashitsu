"""Measure the actual terminal replay until its last output is visible on the outer PTY."""
from hashlib import sha256
import json
import subprocess

from linux_tab_idle import ROOT, schedule_errors, utc_now
from linux_tab_stability import WORKLOAD
from pty_load import BLOCK_BYTES, END, NANOSECONDS, signal_replay, watch_output
from sample_linux import collect
from smoke_terminal_viewer import screen

DRAIN_DEADLINE_SECONDS = 10


def load_input(settings, *, seconds=None):
    path = ROOT / "fixtures" / "perf" / settings["corpus"]["path"]
    data = path.read_bytes()
    digest = sha256(data).hexdigest()
    if digest != settings["corpus"]["sha256"] or len(data) != settings["load"]["corpusBytes"]:
        raise ValueError("fixed corpus identity does not match the measurement conditions")
    rate = settings["load"]["bytesPerSecond"]
    count = len(data) if seconds is None else seconds * rate
    return {"corpus": str(path), "sha256": digest, "bytes": count, "corpusBytes": len(data),
            "bytesPerSecond": rate}


def add_replay(trial, receipt, marker_at, start, request, tolerance):
    """Record the worker's raw output schedule and reject incomplete or late writes."""
    if receipt["failure"] is not None:
        raise ValueError("replay failed: " + receipt["failure"])
    if receipt["corpusSha256"] != request["sha256"]:
        raise ValueError("replay did not use the fixed corpus")
    if marker_at is None:
        raise ValueError("outer terminal did not show the drain marker")
    started, ended = receipt["inputStartNs"], receipt["inputEndNs"]
    if not start <= started <= ended <= marker_at:
        raise ValueError("replay and display timings did not follow the measurement clock")
    if not trial["samples"] or trial["samples"][-1]["elapsedMs"] < (marker_at - start) / 1_000_000:
        raise ValueError("resource samples did not cover the displayed result")
    total = 0
    previous = started
    maximum_late_ns = 0
    for block in receipt["blocks"]:
        size, written = block["bytes"], block["writtenAtNs"]
        if not 0 < size == min(BLOCK_BYTES, request["bytes"] - total) or not previous <= written <= ended:
            raise ValueError("replay block size or order changed")
        total += size
        planned = started + total * NANOSECONDS // request["bytesPerSecond"]
        if written < planned:
            raise ValueError("replay burst arrived before its scheduled deadline")
        maximum_late_ns = max(maximum_late_ns, written - planned)
        previous = written
    if total != request["bytes"] or maximum_late_ns > tolerance * 1_000_000:
        raise ValueError("replay size or rate exceeded the fixed tolerance")
    trial.update(
        drained=True, inputBytes=total, bytesPerSecond=request["bytesPerSecond"],
        inputStartMs=(started - start) / 1_000_000,
        inputEndMs=(ended - start) / 1_000_000,
        drainedAtMs=(marker_at - start) / 1_000_000,
        maximumBlockLagMs=maximum_late_ns / 1_000_000,
    )
    if request["bytes"] > request["corpusBytes"]:
        trial["workloadId"] = WORKLOAD


def take_load_trial(binary, settings, panes, index, request, *, observe):
    entry = {"panes": panes, "round": index + 1, "startedAt": utc_now(), "failure": None}
    stage = "prepare"
    try:
        with observe(binary, panes, settings) as terminal:
            entry["roles"] = terminal.roles
            stage = "collect"
            start_ns = None
            seconds = request["bytes"] // request["bytesPerSecond"]
            reported_window = 0

            def begin(start):
                nonlocal start_ns
                start_ns = round(start * NANOSECONDS)
                signal_replay(terminal.directory, request)

            def finished(now):
                nonlocal reported_window
                now_ns = round(now * NANOSECONDS)
                elapsed = (now_ns - start_ns) // NANOSECONDS
                window = elapsed // 300
                if seconds >= 1800 and window > reported_window:
                    reported_window = window
                    print(f"continuous replay: {elapsed}/{seconds} seconds sampled", flush=True)
                return drain.marker_at is not None and drain.marker_at <= now_ns

            with watch_output(terminal.fd) as drain:
                fragment = collect(list(terminal.roles.values()), count=seconds + DRAIN_DEADLINE_SECONDS,
                                   warmup=0, index=index, begin=begin, stop_when=finished)
            entry["collector"] = fragment
            trial = fragment["trial"]
            receipt_path = terminal.directory / "replay.json"
            if receipt_path.exists():
                entry["replay"] = json.loads(receipt_path.read_bytes())
            if drain.failure:
                raise ValueError(drain.failure)
            if trial["failure"] is not None:
                raise ValueError(trial["failure"])
            stage = "replay and drain"
            if drain.marker_at is None:
                raise ValueError("no terminal drain observed before the sampling deadline")
            receipt = entry["replay"]
            dimensions = (settings["columns"], settings["rows"])
            lines = screen(drain.paint, dimensions)["lines"]
            if not any(END.decode() in line for line in lines):
                raise ValueError("outer ANSI rendering did not contain the final marker")
            tolerance = settings["idle"]["schedulingToleranceMs"]
            add_replay(trial, receipt, drain.marker_at, start_ns, request, tolerance)
            errors = schedule_errors(trial, tolerance)
            trial["noise"].extend(errors)
            if errors:
                raise ValueError("sampling schedule exceeded tolerance")
            stage = "restore"
    except (OSError, ValueError, KeyError, AssertionError, subprocess.SubprocessError) as error:
        entry["failure"] = f"{stage}: {type(error).__name__}"
        if isinstance(error, ValueError):
            entry["failureDetail"] = str(error)
    entry["finishedAt"] = utc_now()
    return entry
