"""Collect key-to-paint timings on one already fixed Linux terminal tab."""
import subprocess

from linux_tab_idle import utc_now
from pty_input_latency import measure_key

OPERATION = "outer-key-to-painted-cell"
WARMUP_KEYS = 3


def take_input_group(binary, settings, panes, count, *, observe, measure=measure_key):
    entry = {"panes": panes, "round": 1, "startedAt": utc_now(), "failure": None,
             "warmup": [], "samples": []}
    stage = "prepare"
    try:
        with observe(binary, panes, settings) as terminal:
            entry["roles"] = terminal.roles
            dimensions = (settings["columns"], settings["rows"])
            stage = "typing"
            for index in range(-WARMUP_KEYS, count):
                sample = measure(terminal.fd, index + WARMUP_KEYS + 1, dimensions)
                sample["index"] = index if index >= 0 else index + WARMUP_KEYS
                group = entry["samples"] if index >= 0 else entry["warmup"]
                group.append(sample)
                if sample["failure"] is not None:
                    raise ValueError(sample["failure"])
            terminal.verify_input(WARMUP_KEYS + count)
            stage = "restore"
    except (OSError, ValueError, KeyError, AssertionError, subprocess.SubprocessError) as error:
        message = str(error)
        entry["failure"] = f"{stage}: {message or type(error).__name__}"
        samples = entry["samples"]
        if len(samples) == count and samples[-1]["failure"] is None:
            samples[-1]["failure"] = entry["failure"]
        while len(samples) < count:
            samples.append({"index": len(samples), "failure": "not run after " + entry["failure"], "noise": []})
    entry["finishedAt"] = utc_now()
    return entry


def compare_input(panes, reference, candidate, budgets, *, operation=OPERATION):
    baseline = reference["p95Ms"]
    observed = candidate["p95Ms"]
    limit = max(baseline * budgets["latencyRatio"], baseline + budgets["latencySlackMs"])
    return {
        "panes": panes,
        "operation": operation,
        "reference": {"p95Ms": baseline, "medianMs": reference["medianMs"]},
        "candidate": {"p95Ms": observed, "medianMs": candidate["medianMs"]},
        "p95LimitMs": limit,
        "meetsLatencyBudget": observed <= limit,
    }
