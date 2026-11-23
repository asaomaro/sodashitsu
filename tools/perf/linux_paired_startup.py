#!/usr/bin/env python3
"""Measure physical cold and warm startup to a usable WSL2 TUI tab."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import tempfile

from linux_paired_idle import FEATURES, SIDES, canonical_hash, host_metadata, journal_line, sha256_arg
from linux_startup_fixture import Product, open_trial, prepare_warm
from linux_startup_tty import MARKER_ALPHABET, OBSERVER
from linux_tab_idle import ROOT, artifact_digest, isolate, utc_now
from node_reference_artifact import REFERENCE, identify
from protocol import validate

TEMPERATURES = ("cold", "warm")
EXPECTED_TIMES = ("spawnNs", "readyNs", "tuiLaunchNs", "markersNs", "keyNs", "displayNs")
FEATURES = {
    **FEATURES,
    "startupStart": "actual isolated server child spawn",
    "startupEnd": "first pane key response fully read from physical TUI after all pane markers",
    "startupInput": "one plain j from the outer TTY",
    "startupTemperature": "cold fresh app state; warm own product saved state copied per trial",
    "osPageCache": "untouched",
    "operatorInputDuringSample": True,
}
FAILURES = (OSError, ValueError, KeyError, IndexError, TypeError, AssertionError, subprocess.SubprocessError)


def schedule(panes, repetitions):
    for index in range(repetitions):
        for lane, count in enumerate(panes):
            for offset, temperature in enumerate(TEMPERATURES):
                order = SIDES if (index + lane + offset) % 2 == 0 else tuple(reversed(SIDES))
                for side in order:
                    yield index, count, temperature, side


def stamp(index):
    bank = len(MARKER_ALPHABET)
    if not 0 <= index < bank * bank:
        raise ValueError("startup generation exhausted")
    left, right = divmod(index, bank)
    return MARKER_ALPHABET[left] + MARKER_ALPHABET[right]


def state_digest(root):
    records = []
    for path in sorted(root.rglob("*")):
        rel = path.relative_to(root).as_posix()
        if path.is_symlink():
            records.append([rel, "link", os.readlink(path)])
        elif path.is_file():
            records.append([rel, "file", artifact_digest(path)])
        elif not path.is_dir():
            raise ValueError("warm state contains a non-file entry")
    return canonical_hash(records)


def latency(timing):
    milestones = [timing[name] for name in EXPECTED_TIMES]
    if any(type(value) is not int or value < 0 for value in milestones) or milestones != sorted(milestones):
        raise ValueError("startup milestones are not in physical clock order")
    if milestones[0] == milestones[-1]:
        raise ValueError("startup recorded no elapsed time")
    return (milestones[-1] - milestones[0]) / 1_000_000


def trace_trial(product, root, previous, sample):
    timing = {}
    entry = {
        **sample, "startedAt": utc_now(), "timing": timing,
        "failure": None, "noise": [], "hostLoadBefore": os.getloadavg(),
    }
    stage = "prepare"
    try:
        if entry["temperature"] == "warm" and previous is None:
            raise ValueError("initial warm fixture failed")
        seed = previous[0] if previous else None
        case, state = open_trial(root, entry["panes"], seed=seed)
        if previous:
            expected = previous[1]
            if state_digest(seed.content) != expected or state_digest(state.content) != expected:
                raise ValueError("warm copy differed from the fixed saved state")
            entry["savedStateSha256"] = expected
        stage = "server/TUI startup and verification"
        _token, evidence = product.observe(case, state, entry["generation"], timing, seed=seed)
        entry.update(milliseconds=latency(timing), **evidence)
    except FAILURES as error:
        entry["failure"] = f"{stage}: {str(error) or type(error).__name__}"
    entry.update(finishedAt=utc_now(), hostLoadAfter=os.getloadavg())
    return entry


def prepare_seeds(root, products, panes, log):
    seeds = {}
    journal = []
    for lane, count in enumerate(panes):
        order = SIDES if lane % 2 == 0 else tuple(reversed(SIDES))
        for offset, side in enumerate(order):
            generation = stamp(len(MARKER_ALPHABET) ** 2 - 1 - (lane * len(SIDES) + offset))
            record = {"kind": "warm-seed", "implementation": side, "panes": count,
                      "generation": generation, "startedAt": utc_now(), "failure": None}
            try:
                seed, timing, evidence = prepare_warm(products[side], root / f"seed-{side}-{count}", count, generation)
                digest = state_digest(seed.content)
                seeds[side, count] = (seed, digest)
                record.update(savedStateSha256=digest, timing=timing, **evidence)
            except FAILURES as error:
                record["failure"] = str(error) or type(error).__name__
            record["finishedAt"] = utc_now()
            journal.append(record)
            journal_line(log, record)
            print(f"warm seed, {count} pane(s), {side}: {record['failure'] or 'prepared'}", flush=True)
    return seeds, journal


def metadata_for(args, settings, build):
    observer = ROOT / "web/scripts/observe-tui.mjs"
    base = host_metadata(args, settings, FEATURES)
    base["screenObserverSha256"] = artifact_digest(observer)
    base["streamingObserverSha256"] = artifact_digest(OBSERVER)
    return {
        "reference": {
            **base, "sourceCommit": REFERENCE, "artifactSha256": canonical_hash(build),
            "runtime": "Node.js " + build["node"]["version"],
            "warmPaneStart": "normal restored PTYs",
        },
        "candidate": {
            **base, "sourceCommit": args.commit, "artifactSha256": args.rust_sha256,
            "runtime": args.rust_runtime, "warmPaneStart": "normal start of saved stopped panes",
        },
    }


def manifests(trials, settings, conditions_hash, metadata):
    for count in settings["panes"]:
        for temperature in TEMPERATURES:
            for side in SIDES:
                yield {
                    "schemaVersion": 1,
                    "protocolId": settings["protocolId"],
                    "protocolSha256": conditions_hash,
                    "implementation": side,
                    "synthetic": False,
                    "scenario": "startup",
                    "targetGroup": "server-tui",
                    "temperature": temperature,
                    "paneCount": count,
                    "columns": settings["columns"],
                    "rows": settings["rows"],
                    "scrollback": settings["scrollback"],
                    "metadata": metadata[side],
                    "trials": [entry for entry in trials if
                               (entry["panes"], entry["temperature"], entry["implementation"]) == (count, temperature, side)],
                }


def compare_results(records, settings):
    validation = [validate(item, settings) for item in records]
    budgets = settings["budgets"]
    comparisons = []
    for index in range(0, len(records), 2):
        reference, candidate = records[index:index + 2]
        tested, proposed = validation[index:index + 2]
        result = {"panes": reference["paneCount"], "temperature": reference["temperature"]}
        if not tested["eligibleRecord"] or not proposed["eligibleRecord"]:
            result["failure"] = "not all prescribed trials succeeded"
        elif not same_topology(reference["trials"] + candidate["trials"]):
            result["failure"] = "startup layouts differ across trials or products"
        else:
            limit = max(tested["p95Ms"] * budgets["startupRatio"], tested["p95Ms"] + budgets["startupSlackMs"])
            result.update(
                reference={key: tested[key] for key in ("p95Ms", "medianMs")},
                candidate={key: proposed[key] for key in ("p95Ms", "medianMs")},
                p95LimitMs=limit,
                meetsLatencyBudget=proposed["p95Ms"] <= limit,
            )
        comparisons.append(result)
    return validation, comparisons


def same_topology(trials):
    known = {}
    for entry in trials:
        if entry["failure"] is not None:
            continue
        initial = known.setdefault(entry["panes"], entry["topology"])
        if initial != entry["topology"]:
            return False
    return True


def artifact_error(args, original):
    try:
        if identify(args.archive, args.source, args.node) != original or artifact_digest(args.binary) != args.rust_sha256:
            return "fixed artifact changed during startup measurements"
    except FAILURES as error:
        return "could not verify fixed artifacts after measurement: " + str(error)
    return None


def run(args):
    args.node = args.node.resolve(strict=True)
    args.source = args.source.resolve(strict=True)
    args.archive = args.archive.resolve(strict=True)
    build = identify(args.archive, args.source, args.node)
    if build != json.loads(args.provenance.read_text()):
        raise SystemExit("reference artifact does not match the supplied build record")
    if artifact_digest(args.binary) != args.rust_sha256:
        raise SystemExit("candidate artifact does not match the supplied SHA-256")
    conditions = (ROOT / "fixtures/perf/conditions.json").read_bytes()
    conditions_hash = sha256(conditions).hexdigest()
    settings = json.loads(conditions)
    panes = settings["panes"]
    repetitions = 1 if args.quick else settings["startupSamples"]
    metadata = metadata_for(args, settings, build)
    pairs = tuple(schedule(panes, repetitions))
    document = {
        "schemaVersion": 1, "kind": "linux-paired-startup", "quick": args.quick,
        "startedAt": utc_now(), "conditionsSha256": conditions_hash,
        "metadata": metadata, "referenceBuild": build,
        "schedule": {"trials": [list(item) for item in pairs], "perGroup": repetitions},
    }
    products = {
        "reference": Product(args.node, settings, args.source),
        "candidate": Product(args.binary, settings, observer_runtime=args.node),
    }
    results = []
    journal = args.out.with_name(args.out.name + ".trials.jsonl")
    with tempfile.TemporaryDirectory(prefix="soda-startup-") as scratch, journal.open("x") as log:
        root = Path(scratch)
        journal_line(log, document)
        seeds, preparation = prepare_seeds(root, products, panes, log)
        for serial, (index, count, temperature, side) in enumerate(pairs):
            sample = {"index": index, "trial": serial, "panes": count, "generation": stamp(serial),
                      "temperature": temperature, "implementation": side}
            previous = seeds.get((side, count)) if temperature == "warm" else None
            entry = trace_trial(products[side], root / f"trial-{serial}", previous, sample)
            results.append(entry)
            journal_line(log, entry)
            print(f"trial {index + 1}, {temperature}, {count} pane(s), {side}: {entry['failure'] or 'sampled'}", flush=True)
    changed = artifact_error(args, build)
    document.update(finishedAt=utc_now(), trials=results, preparation=preparation, artifactError=changed)
    valid = changed is None and all(entry["failure"] is None for entry in results + preparation)
    if not same_topology(results):
        document["validationError"] = "startup layouts differ across trials, temperatures or products"
        valid = False
    if not args.quick:
        records = list(manifests(results, settings, conditions_hash, metadata))
        document["manifests"] = records
        try:
            validation, comparisons = compare_results(records, settings)
            document["validation"] = validation
            if changed is None:
                document["comparison"] = comparisons
            valid = valid and all(item.get("meetsLatencyBudget") is True for item in comparisons)
        except (ValueError, KeyError) as error:
            document["validationError"] = str(error)
            valid = False
    with args.out.open("x") as output:
        json.dump(document, output, ensure_ascii=False, indent=2)
        output.write("\n")
    return 0 if valid else 3


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path, help="fixed Rust release soda")
    parser.add_argument("--commit", required=True, help="full Rust source commit")
    parser.add_argument("--rust-sha256", required=True, type=sha256_arg)
    parser.add_argument("--rust-runtime", required=True)
    parser.add_argument("--node", required=True, type=Path)
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--source", required=True, type=Path)
    parser.add_argument("--provenance", required=True, type=Path)
    parser.add_argument("--power-mode", required=True)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--quick", action="store_true", help="verify both live paths without formal results")
    parser.add_argument("--parent-namespaces", nargs=3, help=argparse.SUPPRESS)
    return isolate(parser.parse_args(), parser, __file__, run)


if __name__ == "__main__":
    raise SystemExit(main())
