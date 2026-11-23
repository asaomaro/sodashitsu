import unittest

from linux_tab_stability import compare_stability, memory_windows


class StabilityWindows(unittest.TestCase):
    def test_drain_samples_cannot_hide_in_load_growth(self):
        trial = {"inputStartMs": 10, "inputEndMs": 6010, "samples": [
            {"elapsedMs": ms, "memoryBytes": size}
            for ms, size in [(0, 800), (1000, 100), (2000, 100), (3000, 350),
                             (4000, 350), (5000, 106), (6000, 106), (7000, 50)]
        ]}
        result = memory_windows(trial, 2)
        self.assertEqual(result["early"], {"samples": 2, "pssMedianBytes": 100})
        self.assertEqual(result["late"], {"samples": 2, "pssMedianBytes": 106})
        self.assertEqual(result["ratio"], 1.06)

    def test_pair_is_rejected_when_required_runs_are_missing(self):
        settings = {"load": {"repetitions": 3},
                    "stability": {"comparisonWindowSeconds": 300, "maxMemoryRatio": 1.05}}
        with self.assertRaisesRegex(ValueError, "every paired replay"):
            compare_stability([], 32, settings)

    def test_impossible_or_incomplete_windows_are_rejected(self):
        with self.assertRaisesRegex(ValueError, "overlap"):
            memory_windows({"inputStartMs": 0, "inputEndMs": 3000}, 2)
        with self.assertRaisesRegex(ValueError, "enough"):
            memory_windows({"inputStartMs": 0, "inputEndMs": 8000, "samples": []}, 4)


if __name__ == "__main__":
    unittest.main()
