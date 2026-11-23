import json
import unittest

from linux_paired_idle import ROOT, SIDES, canonical_hash, compare, manifest, observations
from protocol import digest, validate


def settings():
    raw = (ROOT / "fixtures/perf/conditions.json").read_bytes()
    return json.loads(raw), digest(raw)


def entry(side, round_number, *, failed=False, pss=100, cpu=1):
    return {
        "panes": 1,
        "round": round_number,
        "implementation": side,
        "failure": "isolated test failure" if failed else None,
        "collector": {"trial": {
            "warmupSeconds": 60,
            "sampleIntervalMs": 1000,
            "noise": [],
            "samples": [{"elapsedMs": index * 1000, "memoryBytes": pss, "cpuPercent": cpu}
                        for index in range(1, 181)],
        }},
    }


class PairedIdle(unittest.TestCase):
    def test_every_pane_and_round_uses_both_implementations_in_rotating_order(self):
        sequence = list(observations([1, 9, 32], 3))
        self.assertEqual(len(sequence), 18)
        self.assertEqual(sequence[:4], [(0, 1, "reference"), (0, 1, "candidate"),
                                        (0, 9, "candidate"), (0, 9, "reference")])
        for index in range(3):
            for panes in (1, 9, 32):
                self.assertEqual({side for r, count, side in sequence if r == index and count == panes},
                                 set(SIDES))
        self.assertEqual(sequence[6:8], [(1, 1, "candidate"), (1, 1, "reference")])

    def test_parent_validator_retains_failure_and_refuses_missing_trial(self):
        conditions, conditions_hash = settings()
        metadata = dict(
            sourceCommit="a" * 40, artifactSha256="b" * 64, hardware="fixture", os="Linux",
            runtime="test runtime", powerMode="fixed", effectiveSettings={}, featureSetSha256=canonical_hash({}),
            processRoles=["server", "tui"], platform="linux", memoryMetric="pss", memoryUnit="bytes",
            cpuUnit="one-core-percent",
        )
        trials = [entry("reference", index, failed=index == 2) for index in (1, 2, 3)]
        trials.append(entry("candidate", 1))
        record = manifest(trials, "reference", 1, conditions, conditions_hash, metadata)
        self.assertEqual([item["index"] for item in record["trials"]], [0, 1, 2])
        self.assertEqual(record["trials"][1]["failure"], "isolated test failure")
        parsed = validate(record, conditions)
        self.assertFalse(parsed["eligibleRecord"])
        self.assertEqual(parsed["failures"], 1)
        record["trials"].pop()
        with self.assertRaisesRegex(ValueError, "all trials including failures"):
            validate(record, conditions)

    def test_comparison_uses_memory_median_and_the_cpu_floor(self):
        conditions, _ = settings()
        trials = [entry("reference", index, pss=100, cpu=0.1) for index in (1, 2, 3)]
        trials += [entry("candidate", index, pss=pss, cpu=0.3)
                   for index, pss in enumerate((50, 60, 200), 1)]
        result = compare(trials, 1, conditions["budgets"])
        self.assertEqual(result["pssRatio"], 0.6)
        self.assertEqual(result["cpuLimitPercent"], 0.5)
        self.assertTrue(result["meetsPssBudget"])
        self.assertTrue(result["meetsIdleCpuBudget"])


if __name__ == "__main__":
    unittest.main()
