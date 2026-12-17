#!/usr/bin/env python3
"""Run fixed WSL2/Linux server+TUI comparisons with real PTYs."""
import argparse
from functools import partial
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess

from linux_node_idle import observed_node_tab
from linux_tab_idle import (
    ROOT, SIZE_OWNER_PING_SECONDS, artifact_digest, isolate, observed_tab, snapshot_program, summarize, take_trial, utc_now,
)
from linux_tab_load import load_input, take_load_trial
from linux_tab_input_latency import OPERATION, WARMUP_KEYS, compare_input, take_input_group
from linux_tab_rpc import INTERVAL_NS, OPERATION as RPC_OPERATION, WARMUP_REQUESTS, take_rpc_group
from linux_tab_snapshot import (
    INTERVAL_NS as SNAPSHOT_INTERVAL_NS, OPERATION as SNAPSHOT_OPERATION, WARMUP_SNAPSHOTS, take_snapshot_group,
)
from linux_tab_stability import QUICK_SECONDS, WORKLOAD, compare_stability
from node_reference_artifact import REFERENCE, identify
from protocol import validate

SIDES = ("reference", "candidate")
TIMINGS = {"input-latency": OPERATION, "layout-rpc": RPC_OPERATION, "terminal-snapshot": SNAPSHOT_OPERATION}
FEATURES = {
    "view": "interactive local terminal tab",
    "webSocketConnections": ["terminal viewer", "terminal size controller"],
    "managementTransport": "direct TCP loopback, no intermediary",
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


def manifest(trials, side, panes, settings, conditions_hash, metadata, *, scenario="idle"):
    records = []
    for entry in trials:
        if entry["implementation"] != side or entry["panes"] != panes:
            continue
        if scenario in TIMINGS:
            records.extend(entry["samples"])
            continue
        trial = dict(entry.get("collector", {}).get("trial", {}))
        trial.update(index=entry["round"] - 1, failure=entry["failure"], noise=trial.get("noise", []))
        records.append(trial)
    record = {
        "schemaVersion": 1,
        "protocolId": settings["protocolId"],
        "protocolSha256": conditions_hash,
        "implementation": side,
        "synthetic": False,
        "scenario": scenario,
        "targetGroup": "server-tui",
        "paneCount": panes,
        "columns": settings["columns"],
        "rows": settings["rows"],
        "scrollback": settings["scrollback"],
        "metadata": metadata,
        "trials": records,
    }
    if scenario in ("load", "stability"):
        record["corpusSha256"] = settings["corpus"]["sha256"]
    if scenario in TIMINGS:
        record.update(scenario="latency", operation=TIMINGS[scenario])
    return record


def compare(trials, panes, budgets, *, scenario="idle"):
    reference, candidate = [
        summarize(panes, [entry for entry in trials if entry["implementation"] == side])
        for side in SIDES
    ]
    memory = candidate["pssBytes"]["median"] / reference["pssBytes"]["median"]
    record = {
        "panes": panes,
        "reference": reference,
        "candidate": candidate,
        "pssRatio": memory,
        "pssReductionPercent": (1 - memory) * 100,
        "meetsPssBudget": memory <= budgets["serverTuiMemoryRatio"],
    }
    baseline = reference["meanCpuPercent"]
    if scenario == "load":
        cpu_limit = baseline * budgets["loadCpuRatio"]
        record["meetsLoadCpuBudget"] = candidate["meanCpuPercent"] <= cpu_limit
    else:
        cpu_limit = max(baseline * budgets["idleCpuRatio"], budgets["idleCpuFloorPercent"])
        record["meetsIdleCpuBudget"] = candidate["meanCpuPercent"] <= cpu_limit
    record["cpuLimitPercent"] = cpu_limit
    return record


def host_metadata(args, settings, features=FEATURES):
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
            **features,
            "cpuAffinity": sorted(os.sched_getaffinity(0)),
            "columns": settings["columns"],
            "rows": settings["rows"],
            "scrollback": settings["scrollback"],
        },
        "featureSetSha256": canonical_hash(features),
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
    expected = json.loads(args.provenance.read_text())
    ref_commit = expected.get("sourceCommit", REFERENCE)
    node_before = identify(archive, source, paths["reference"], ref_commit)
    if node_before != expected:
        raise SystemExit("reference artifact does not match the supplied build record")
    rust_before = artifact_digest(paths["candidate"])
    if rust_before != args.rust_sha256:
        raise SystemExit("candidate artifact does not match the supplied SHA-256")
    conditions = (ROOT / "fixtures/perf/conditions.json").read_bytes()
    settings = json.loads(conditions)
    conditions_hash = sha256(conditions).hexdigest()
    idle = settings["idle"]
    scenario = args.scenario
    timing_input = scenario == "input-latency"
    timing_rpc = scenario == "layout-rpc"
    timing_snapshot = scenario == "terminal-snapshot"
    stability = scenario == "stability"
    replay_seconds = (QUICK_SECONDS if args.quick else settings["stability"]["seconds"]) if stability else None
    workload = load_input(settings, seconds=replay_seconds) if scenario in ("load", "stability") else None
    warmup, samples, repetitions = (
        (1, 2, 1) if args.quick else
        (idle["warmupSeconds"], idle["sampleSeconds"], idle["repetitions"])
    )
    if timing_input:
        repetitions = 1
        samples = 3 if args.quick else settings["latencySamples"]
        features = dict(FEATURES, oneIdleShellPerPane=False, operatorInputDuringSample=True,
                        inputOperation=OPERATION, inputPane="first visible pane")
        schedule = {"warmupKeys": WARMUP_KEYS, "measuredKeysPerPaneCount": samples,
                    "operation": OPERATION}
    elif timing_rpc:
        repetitions = 1
        samples = 3 if args.quick else settings["latencySamples"]
        features = dict(FEATURES, webSocketConnections=FEATURES["webSocketConnections"] + ["management RPC probe"],
                        operatorInputDuringSample=False, managementOperation=RPC_OPERATION)
        schedule = {"warmupRequests": WARMUP_REQUESTS, "measuredRequestsPerPaneCount": samples,
                    "minimumIntervalMs": INTERVAL_NS // 1_000_000, "operation": RPC_OPERATION}
    elif timing_snapshot:
        repetitions = 1
        samples = 3 if args.quick else settings["latencySamples"]
        features = dict(FEATURES, webSocketConnections=FEATURES["webSocketConnections"] + ["snapshot probe"],
                        operatorInputDuringSample=False, managementOperation=SNAPSHOT_OPERATION,
                        fixedSnapshotPane="first physical pane",
                        snapshotFixtureSha256=sha256(snapshot_program().encode()).hexdigest())
        schedule = {"warmupSnapshots": WARMUP_SNAPSHOTS, "measuredSnapshotsPerPaneCount": samples,
                    "minimumIntervalMs": SNAPSHOT_INTERVAL_NS // 1_000_000, "operation": SNAPSHOT_OPERATION}
    elif workload:
        repetitions = 1 if args.quick else settings["load"]["repetitions"]
        features = dict(FEATURES, oneIdleShellPerPane=False, operatorInputDuringSample=False,
                        replayPane="first visible pane; other panes remain idle",
                        corpusSha256=workload["sha256"], totalOutputBytes=workload["bytes"],
                        bytesPerSecond=workload["bytesPerSecond"])
        schedule = {"intervalMs": idle["sampleIntervalMs"], "repetitions": repetitions,
                    "outputSeconds": workload["bytes"] // workload["bytesPerSecond"]}
        if stability:
            features["workloadId"] = WORKLOAD
    else:
        features = FEATURES
        schedule = {"warmupSeconds": warmup, "samplesPerTrial": samples, "repetitions": repetitions,
                    "intervalMs": idle["sampleIntervalMs"]}
    common = host_metadata(args, settings, features)
    metadata = {
        "reference": dict(common, sourceCommit=ref_commit, artifactSha256=canonical_hash(node_before),
                          runtime="Node.js " + node_before["node"]["version"]),
        "candidate": dict(common, sourceCommit=args.commit, artifactSha256=rust_before, runtime=args.rust_runtime),
    }
    if scenario in TIMINGS:
        metadata["reference"]["sizeController"] = "fixed pane.attach dimensions on the owner connection"
        metadata["candidate"]["sizeController"] = "fixed pane resize dimensions on the owner connection"
    if timing_rpc:
        metadata["reference"]["method"] = "client.hello"
        metadata["candidate"]["method"] = "state_read"
    if timing_snapshot:
        metadata["reference"]["method"] = "pane.subscribe"
        metadata["candidate"]["method"] = "pane_subscribe"
        for side in SIDES:
            metadata[side]["snapshotObserverSha256"] = artifact_digest(ROOT / "web/scripts/observe-tui.mjs")
    record = {
        "schemaVersion": 1,
        "kind": "linux-paired-" + scenario,
        "quick": args.quick,
        "startedAt": utc_now(),
        "conditionsSha256": conditions_hash,
        "schedule": schedule,
        "metadata": metadata,
        "referenceBuild": node_before,
    }
    observe = {
        "reference": partial(observed_node_tab, source=source, paired=True, load=bool(workload),
                             latency=timing_input, layout_rpc=timing_rpc or timing_snapshot, snapshot=timing_snapshot),
        "candidate": partial(observed_tab, paired=True, load=bool(workload),
                             latency=timing_input, layout_rpc=timing_rpc or timing_snapshot, snapshot=timing_snapshot),
    }
    trials = []
    journal = args.out.with_name(args.out.name + ".trials.jsonl")
    with journal.open("x") as log:
        journal_line(log, record)
        for index, panes, side in observations(settings["panes"], repetitions):
            start_load = os.getloadavg()
            if timing_input:
                entry = take_input_group(paths[side], settings, panes, samples, observe=observe[side])
            elif timing_rpc:
                entry = take_rpc_group(paths[side], settings, panes, samples, observe=observe[side])
            elif timing_snapshot:
                entry = take_snapshot_group(paths[side], settings, panes, samples, observe=observe[side])
            elif workload:
                entry = take_load_trial(paths[side], settings, panes, index, workload, observe=observe[side])
            else:
                entry = take_trial(paths[side], settings, panes, index, samples, warmup, observe=observe[side])
            entry.update(implementation=side, hostLoadBefore=start_load, hostLoadAfter=os.getloadavg())
            trials.append(entry)
            journal_line(log, entry)
            print(f"round {index + 1}, {panes} pane(s), {side}: {entry['failure'] or 'sampled'}", flush=True)
    artifact_error = None
    try:
        if identify(archive, source, paths["reference"], ref_commit) != node_before:
            artifact_error = "reference artifact changed"
        if artifact_digest(paths["candidate"]) != rust_before:
            artifact_error = "candidate artifact changed"
        if workload and load_input(settings, seconds=replay_seconds) != workload:
            artifact_error = "fixed workload changed"
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        artifact_error = f"artifact became unreadable: {type(error).__name__}"
    record.update(finishedAt=utc_now(), trials=trials, artifactError=artifact_error)
    valid = artifact_error is None and all(entry["failure"] is None for entry in trials)
    if valid and timing_rpc:
        for panes in settings["panes"]:
            reference, candidate = [entry["topology"] for entry in trials if entry["panes"] == panes]
            if reference != candidate:
                record["validationError"] = f"different management layout for {panes} panes"
                valid = False
                break
    if valid and timing_snapshot:
        for panes in settings["panes"]:
            reference, candidate = [entry for entry in trials if entry["panes"] == panes]
            if reference["screen"] != candidate["screen"] or reference["topology"] != candidate["topology"]:
                record["validationError"] = f"different snapshot screen or topology for {panes} panes"
                valid = False
                break
    if not args.quick:
        manifests = [
            manifest(trials, side, panes, settings, conditions_hash, metadata[side], scenario=scenario)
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
        if valid and scenario in TIMINGS:
            operation = TIMINGS[scenario]
            record["comparison"] = [
                compare_input(panes, validation[index * 2], validation[index * 2 + 1],
                              settings["budgets"], operation=operation)
                for index, panes in enumerate(settings["panes"])
            ]
        elif valid and stability:
            try:
                record["comparison"] = [
                    compare_stability(trials, panes, settings) for panes in settings["panes"]
                ]
            except (ValueError, KeyError) as error:
                record["validationError"] = str(error)
                valid = False
        elif valid:
            record["comparison"] = [
                compare(trials, panes, settings["budgets"], scenario=scenario) for panes in settings["panes"]
            ]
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
    parser.add_argument("--scenario", choices=["idle", "load", "input-latency", "layout-rpc", "terminal-snapshot", "stability"], default="idle")
    parser.add_argument("--quick", action="store_true", help="check the live path without forming a comparison")
    parser.add_argument("--parent-namespaces", nargs=3, help=argparse.SUPPRESS)
    return isolate(parser.parse_args(), parser, __file__, run)


if __name__ == "__main__":
    raise SystemExit(main())
