#!/usr/bin/env python3
"""Run the fixed WSL2/Linux server+TUI idle comparison with real PTYs."""
import argparse
from functools import partial
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess

from linux_node_idle import observed_node_tab
from linux_tab_idle import (
    ROOT, SIZE_OWNER_PING_SECONDS, artifact_digest, isolate, observed_tab, summarize, take_trial, utc_now,
)
from node_reference_artifact import REFERENCE, identify
from protocol import validate

SIDES = ("reference", "candidate")
FEATURES = {
    "view": "interactive local terminal tab",
    "webSocketConnections": ["terminal viewer", "terminal size controller"],
    "sizeControllerTransportPingSeconds": SIZE_OWNER_PING_SECONDS,
    "oneIdleShellPerPane": True,
    "preloadedScrollback": False,
    "enabledExternalProcesses": [],
    "operatorInputDuringSample": False,
}


def canonical_hash(document):
    return sha256(json.dumps(document, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def observations(panes, repetitions):
    for index in range(repetitions):
        for lane, count in enumerate(panes):
            order = SIDES if (index + lane) % 2 == 0 else reversed(SIDES)
            for side in order:
                yield index, count, side


def manifest(trials, side, panes, settings, conditions_hash, metadata):
    records = []
    for entry in trials:
        if entry["implementation"] != side or entry["panes"] != panes:
            continue
        trial = dict(entry.get("collector", {}).get("trial", {}))
        trial.update(index=entry["round"] - 1, failure=entry["failure"], noise=trial.get("noise", []))
        records.append(trial)
    return {
        "schemaVersion": 1,
        "protocolId": settings["protocolId"],
        "protocolSha256": conditions_hash,
        "implementation": side,
        "synthetic": False,
        "scenario": "idle",
        "targetGroup": "server-tui",
        "paneCount": panes,
        "columns": settings["columns"],
        "rows": settings["rows"],
        "scrollback": settings["scrollback"],
        "metadata": metadata,
        "trials": records,
    }


def compare(trials, panes, budgets):
    reference, candidate = [
        summarize(panes, [entry for entry in trials if entry["implementation"] == side])
        for side in SIDES
    ]
    memory = candidate["pssBytes"]["median"] / reference["pssBytes"]["median"]
    cpu_limit = max(reference["meanCpuPercent"] * budgets["idleCpuRatio"], budgets["idleCpuFloorPercent"])
    return {
        "panes": panes,
        "reference": reference,
        "candidate": candidate,
        "pssRatio": memory,
        "pssReductionPercent": (1 - memory) * 100,
        "meetsPssBudget": memory <= budgets["serverTuiMemoryRatio"],
        "cpuLimitPercent": cpu_limit,
        "meetsIdleCpuBudget": candidate["meanCpuPercent"] <= cpu_limit,
    }


def host_metadata(args, settings):
    kernel = os.uname()
    cpu = next(
        (line.partition(":")[2].strip() for line in Path("/proc/cpuinfo").read_text().splitlines()
         if line.startswith("model name")),
        kernel.machine,
    )
    return {
        "hardware": cpu,
        "os": f"{kernel.sysname} {kernel.release} ({kernel.machine})",
        "powerMode": args.power_mode,
        "effectiveSettings": {
            **FEATURES,
            "cpuAffinity": sorted(os.sched_getaffinity(0)),
            "columns": settings["columns"],
            "rows": settings["rows"],
            "scrollback": settings["scrollback"],
        },
        "featureSetSha256": canonical_hash(FEATURES),
        "processRoles": ["server", "tui"],
        "platform": "linux",
        "memoryMetric": "pss",
        "memoryUnit": "bytes",
        "cpuUnit": "one-core-percent",
    }


def journal_line(destination, record):
    destination.write(json.dumps(record) + "\n")
    destination.flush()
    os.fsync(destination.fileno())


def run(args):
    paths = {
        "reference": args.node.resolve(strict=True),
        "candidate": args.binary,
    }
    source = args.source.resolve(strict=True)
    archive = args.archive.resolve(strict=True)
    node_before = identify(archive, source, paths["reference"])
    expected = json.loads(args.provenance.read_text())
    if node_before != expected:
        raise SystemExit("reference artifact does not match the supplied build record")
    rust_before = artifact_digest(paths["candidate"])
    if rust_before != args.rust_sha256:
        raise SystemExit("candidate artifact does not match the supplied SHA-256")
    conditions = (ROOT / "fixtures/perf/conditions.json").read_bytes()
    settings = json.loads(conditions)
    conditions_hash = sha256(conditions).hexdigest()
    idle = settings["idle"]
    warmup, samples, repetitions = (
        (1, 2, 1) if args.quick else
        (idle["warmupSeconds"], idle["sampleSeconds"], idle["repetitions"])
    )
    common = host_metadata(args, settings)
    metadata = {
        "reference": dict(common, sourceCommit=REFERENCE, artifactSha256=canonical_hash(node_before),
                          runtime="Node.js " + node_before["node"]["version"]),
        "candidate": dict(common, sourceCommit=args.commit, artifactSha256=rust_before, runtime=args.rust_runtime),
    }
    record = {
        "schemaVersion": 1,
        "kind": "linux-paired-idle",
        "quick": args.quick,
        "startedAt": utc_now(),
        "conditionsSha256": conditions_hash,
        "schedule": {"warmupSeconds": warmup, "samplesPerTrial": samples, "repetitions": repetitions,
                     "intervalMs": idle["sampleIntervalMs"]},
        "metadata": metadata,
        "referenceBuild": node_before,
    }
    observe = {
        "reference": partial(observed_node_tab, source=source, paired=True),
        "candidate": partial(observed_tab, paired=True),
    }
    trials = []
    journal = args.out.with_name(args.out.name + ".trials.jsonl")
    with journal.open("x") as log:
        journal_line(log, record)
        for index, panes, side in observations(settings["panes"], repetitions):
            start_load = os.getloadavg()
            entry = take_trial(paths[side], settings, panes, index, samples, warmup, observe=observe[side])
            entry.update(implementation=side, hostLoadBefore=start_load, hostLoadAfter=os.getloadavg())
            trials.append(entry)
            journal_line(log, entry)
            print(f"round {index + 1}, {panes} pane(s), {side}: {entry['failure'] or 'sampled'}", flush=True)
    artifact_error = None
    try:
        if identify(archive, source, paths["reference"]) != node_before:
            artifact_error = "reference artifact changed"
        if artifact_digest(paths["candidate"]) != rust_before:
            artifact_error = "candidate artifact changed"
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        artifact_error = f"artifact became unreadable: {type(error).__name__}"
    record.update(finishedAt=utc_now(), trials=trials, artifactError=artifact_error)
    valid = artifact_error is None and all(entry["failure"] is None for entry in trials)
    if not args.quick:
        manifests = [
            manifest(trials, side, panes, settings, conditions_hash, metadata[side])
            for panes in settings["panes"]
            for side in SIDES
        ]
        record["manifests"] = manifests
        try:
            validation = [validate(item, settings) for item in manifests]
        except (ValueError, KeyError) as error:
            validation = []
            record["validationError"] = str(error)
        record["validation"] = validation
        valid = valid and bool(validation) and all(item["eligibleRecord"] for item in validation)
        if valid:
            record["comparison"] = [compare(trials, panes, settings["budgets"]) for panes in settings["panes"]]
    with args.out.open("x") as destination:
        json.dump(record, destination, ensure_ascii=False, indent=2)
        destination.write("\n")
    return 0 if valid else 3


def sha256_arg(value):
    if len(value) != 64 or any(byte not in "0123456789abcdef" for byte in value):
        raise argparse.ArgumentTypeError("expected a lowercase SHA-256")
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path, help="fixed Rust release soda binary")
    parser.add_argument("--commit", required=True, help="full Rust source commit")
    parser.add_argument("--rust-sha256", required=True, type=sha256_arg)
    parser.add_argument("--rust-runtime", required=True, help="rustc version used for the fixed artifact")
    parser.add_argument("--node", required=True, type=Path, help="Node executable from the build record")
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--source", required=True, type=Path)
    parser.add_argument("--provenance", required=True, type=Path)
    parser.add_argument("--power-mode", required=True, help="measured host power plan")
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--quick", action="store_true", help="check the live path without forming a comparison")
    parser.add_argument("--parent-namespaces", nargs=3, help=argparse.SUPPRESS)
    return isolate(parser.parse_args(), parser, __file__, run)


if __name__ == "__main__":
    raise SystemExit(main())
