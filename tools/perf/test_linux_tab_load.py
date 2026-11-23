import unittest

from linux_paired_idle import compare
from linux_tab_load import add_replay
from pty_load import BLOCK_BYTES, NANOSECONDS


class ReplaySchedule(unittest.TestCase):
    def setUp(self):
        self.start = NANOSECONDS
        self.request = {"bytes": 2 * BLOCK_BYTES, "corpusBytes": 2 * BLOCK_BYTES,
                        "bytesPerSecond": BLOCK_BYTES, "sha256": "fixture"}
        self.receipt = {
            "failure": None, "corpusSha256": "fixture", "inputStartNs": self.start,
            "inputEndNs": 3 * NANOSECONDS,
            "blocks": [{"bytes": BLOCK_BYTES, "writtenAtNs": second * NANOSECONDS} for second in (2, 3)],
        }
        self.trial = {"samples": [{"elapsedMs": 3000}]}

    def test_replay_covers_the_physical_display(self):
        add_replay(self.trial, self.receipt, 3 * NANOSECONDS + 1, self.start, self.request, 500)
        self.assertTrue(self.trial["drained"])
        self.assertEqual(self.trial["inputEndMs"], 2000)
        self.assertEqual(self.trial["inputBytes"], 8192)

    def test_missing_final_output_or_short_measurement_is_rejected(self):
        for marker in [None, 5 * NANOSECONDS]:
            with self.assertRaisesRegex(ValueError, "drain marker|samples"):
                add_replay(self.trial, self.receipt, marker, self.start, self.request, 500)

    def test_burst_before_its_slot_is_rejected(self):
        self.receipt["blocks"][0]["writtenAtNs"] -= 1
        with self.assertRaisesRegex(ValueError, "scheduled deadline"):
            add_replay(self.trial, self.receipt, 3 * NANOSECONDS, self.start, self.request, 500)

    def test_load_comparison_does_not_apply_the_idle_floor(self):
        def row(side, cpu, memory):
            return {"panes": 1, "implementation": side, "failure": None, "collector": {
                "trial": {"samples": [{"elapsedMs": 1000, "cpuPercent": cpu, "memoryBytes": memory}]}
            }}
        trial = [row("reference", .1, 100), row("candidate", .2, 65)]
        result = compare(trial, 1, {"serverTuiMemoryRatio": .7, "loadCpuRatio": 1}, scenario="load")
        self.assertFalse(result["meetsLoadCpuBudget"])
        self.assertTrue(result["meetsPssBudget"])
        self.assertEqual(result["cpuLimitPercent"], .1)


if __name__ == "__main__":
    unittest.main()
