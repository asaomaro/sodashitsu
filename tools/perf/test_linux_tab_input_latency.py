from contextlib import contextmanager
from types import SimpleNamespace
import unittest

from linux_tab_input_latency import compare_input, take_input_group


class TypingExperiment(unittest.TestCase):
    def test_failed_key_has_no_replay_and_every_later_sample_is_reported(self):
        targets = []
        attempts = []

        @contextmanager
        def observed(*args):
            yield SimpleNamespace(roles={"server": 1, "tui": 2}, fd=20, verify_input=targets.append)

        def measure(fd, sequence, geometry):
            attempts.append((fd, sequence, geometry))
            return {"failure": "no matching cell" if sequence == 5 else None,
                    "milliseconds": 3, "noise": []}

        record = take_input_group(None, {"columns": 132, "rows": 43}, 1, 30,
                                  observe=observed, measure=measure)
        self.assertEqual([entry[1] for entry in attempts], [1, 2, 3, 4, 5])
        self.assertEqual(targets, [])
        self.assertEqual(len(record["warmup"]), 3)
        self.assertEqual([row["index"] for row in record["samples"]], list(range(30)))
        self.assertIsNone(record["samples"][0]["failure"])
        self.assertEqual(record["samples"][1]["failure"], "no matching cell")
        self.assertTrue(record["samples"][29]["failure"].startswith("not run"))

    def test_both_branches_of_the_latency_budget(self):
        values = lambda percentile: {"p95Ms": percentile, "medianMs": percentile - 1}
        budgets = {"latencyRatio": 1.1, "latencySlackMs": 5}
        self.assertTrue(compare_input(1, values(9), values(13), budgets)["meetsLatencyBudget"])
        self.assertFalse(compare_input(1, values(9), values(15), budgets)["meetsLatencyBudget"])
        self.assertTrue(compare_input(32, values(89), values(97), budgets)["meetsLatencyBudget"])
        self.assertFalse(compare_input(32, values(89), values(99), budgets)["meetsLatencyBudget"])


if __name__ == "__main__":
    unittest.main()
