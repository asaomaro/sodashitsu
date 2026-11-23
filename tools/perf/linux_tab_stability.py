"""Compare Linux PSS while both the early and late windows are still under load."""
from statistics import median

WORKLOAD = "ansi-loop-v1"
QUICK_SECONDS = 17


def memory_windows(trial, seconds):
    start = trial["inputStartMs"]
    end = trial["inputEndMs"]
    width = seconds * 1000
    if end - start < 2 * width:
        raise ValueError("the two stability windows would overlap")
    samples = trial["samples"]
    early = [row["memoryBytes"] for row in samples if start <= row["elapsedMs"] < start + width]
    late = [row["memoryBytes"] for row in samples if end - width < row["elapsedMs"] <= end]
    # An absolute slot immediately outside the real replay boundary can remove
    # one observation. More missing slots would not represent the two windows.
    if not early or not late or min(len(early), len(late)) < seconds - 1:
        raise ValueError("stability windows do not contain enough in-load measurements")
    early_pss, late_pss = median(early), median(late)
    if early_pss <= 0 or late_pss <= 0:
        raise ValueError("invalid PSS in the stability windows")
    return {
        "early": {"samples": len(early), "pssMedianBytes": early_pss},
        "late": {"samples": len(late), "pssMedianBytes": late_pss},
        "ratio": late_pss / early_pss,
    }


def compare_stability(entries, panes, settings):
    section = settings["stability"]
    comparison = {"panes": panes, "maxMemoryRatio": section["maxMemoryRatio"]}
    for side in ("reference", "candidate"):
        samples = [
            dict(round=entry["round"], **memory_windows(
                entry["collector"]["trial"], section["comparisonWindowSeconds"]))
            for entry in entries if entry["panes"] == panes and entry["implementation"] == side
        ]
        if len(samples) != settings["load"]["repetitions"]:
            raise ValueError("stability comparison requires every paired replay")
        comparison[side] = samples
    comparison["meetsStabilityBudget"] = all(
        row["ratio"] <= section["maxMemoryRatio"] for row in comparison["candidate"]
    )
    return comparison
