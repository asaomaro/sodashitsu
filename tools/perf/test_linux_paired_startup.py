from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest

from linux_paired_startup import (
    EXPECTED_TIMES, compare_results, latency, manifests, metadata_for,
    same_topology, schedule, stamp, state_digest,
)
from linux_tab_idle import ROOT


class PairedStartupTests(unittest.TestCase):
    def test_formal_schedule_has_360_unique_slots_with_adjacent_alternating_pairs(self):
        order = list(schedule([1, 9, 32], 30))
        self.assertEqual(len(order), 360)
        self.assertEqual(len(set(order)), 360)
        self.assertEqual(len({stamp(i) for i in range(360)}), 360)
        self.assertEqual(set(Counter(entry[1:] for entry in order).values()), {30})
        for a, b in zip(order[::2], order[1::2], strict=True):
            self.assertEqual(a[:3], b[:3])
            self.assertNotEqual(a[-1], b[-1])
        self.assertEqual(order[0][-1], order[13][-1])
        self.assertNotEqual(order[0][-1], order[12][-1])

    def test_clock_metric_finishes_at_the_outer_read_and_rejects_inversions(self):
        clock = dict(zip(EXPECTED_TIMES, (10, 20, 30, 40, 50, 1_000_010)))
        self.assertEqual(latency(clock), 1.0)
        clock["markersNs"] = 51
        with self.assertRaises(ValueError):
            latency(clock)

    def test_saved_state_fingerprint_follows_relative_names_and_content(self):
        with tempfile.TemporaryDirectory() as directory:
            left, right = (Path(directory) / label for label in ("left", "right"))
            for path in (left, right):
                path.mkdir()
                (path / "state").write_bytes(b"saved")
                (path / "config").symlink_to("state")
            self.assertEqual(state_digest(left), state_digest(right))
            (right / "state").write_bytes(b"changed")
            self.assertNotEqual(state_digest(left), state_digest(right))

    def test_formal_groups_require_all_samples_and_apply_50_ms_or_ten_percent(self):
        raw = (ROOT / "fixtures/perf/conditions.json").read_bytes()
        conditions = json.loads(raw)
        meta = metadata_for(
            SimpleNamespace(power_mode="fixture", commit="a" * 40,
                            rust_sha256="b" * 64, rust_runtime="Rust test"),
            conditions, {"node": {"version": "fixture"}},
        )
        trials = [
            {"index": index, "panes": panes, "temperature": temperature, "implementation": side,
             "noise": [], "failure": None,
             "milliseconds": ((100 if temperature == "cold" else 1000) + index
                              + (0 if side == "reference" else 51)),
             "topology": [panes]}
            for index, panes, temperature, side in schedule(conditions["panes"], 30)
        ]
        records = list(manifests(trials, conditions, sha256(raw).hexdigest(), meta))
        validity, comparisons = compare_results(records, conditions)
        self.assertTrue(all(group["eligibleRecord"] for group in validity))
        self.assertEqual(comparisons[0]["reference"]["p95Ms"], 128)
        self.assertEqual(comparisons[0]["p95LimitMs"], 178)
        self.assertFalse(comparisons[0]["meetsLatencyBudget"])
        self.assertTrue(comparisons[1]["meetsLatencyBudget"])
        first = trials[0]
        first["failure"] = "observation failed"
        _, failed = compare_results(records, conditions)
        self.assertEqual(failed[0]["failure"], "not all prescribed trials succeeded")
        self.assertTrue(same_topology(trials))
        first.update(failure=None, topology=["other"])
        self.assertFalse(same_topology(trials))
        _, mismatched = compare_results(records, conditions)
        self.assertEqual(mismatched[0]["failure"], "startup layouts differ across trials or products")


if __name__ == "__main__":
    unittest.main()
