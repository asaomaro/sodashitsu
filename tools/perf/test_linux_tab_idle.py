#!/usr/bin/env python3
import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import linux_tab_idle as idle


def collector_result(*times):
    return {"trial": {
        "failure": None,
        "sampleIntervalMs": 1000,
        "noise": [],
        "samples": [{"elapsedMs": time, "memoryBytes": 4096, "cpuPercent": 0.0} for time in times],
    }}


@contextmanager
def observed(*_args):
    yield {"server": 10, "tui": 11}


class CalibrationFailureTests(unittest.TestCase):
    def test_mismatched_reference_is_rejected_before_any_trial(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "result.json"
            args = argparse.Namespace(binary=Path("soda"), commit="f" * 40, quick=True, out=output)
            with patch.object(idle, "take_trial") as trial:
                with self.assertRaises(SystemExit):
                    idle.calibration(args, identify=lambda _: "actual", expected_artifact="expected")
            trial.assert_not_called()
            self.assertFalse(output.exists())

    def test_geometry_checks_the_latest_complete_size(self):
        def reject_wrong_size(ready):
            self.assertFalse(ready())
            raise TimeoutError

        with tempfile.TemporaryDirectory() as directory:
            project = Path(directory)
            (project / "sizes").write_text("132x43\n1132x43\n")
            with patch.object(idle.fixture, "http", return_value=(200, {}, None)):
                with patch.object(idle.fixture, "until", side_effect=reject_wrong_size):
                    with self.assertRaises(TimeoutError):
                        idle.check_geometry("http://unused", "", SimpleNamespace(connection="connection"),
                                            {"pane": "run"}, {"pane": project}, {"columns": 132, "rows": 43})

    def test_interval_failure_preserves_raw_samples(self):
        raw = collector_result(1450, 1550)
        with patch.object(idle, "collect", return_value=raw):
            entry = idle.take_trial(Path("soda"), {"idle": {"schedulingToleranceMs": 500}},
                                    1, 0, 2, 0, observe=observed)
        self.assertEqual(entry["failure"], "sampling schedule exceeded tolerance")
        self.assertEqual(entry["collector"]["trial"]["noise"], ["sample 2 exceeded the sample interval tolerance"])
        self.assertEqual(len(entry["collector"]["trial"]["samples"]), 2)
        self.assertEqual(idle.summarize(1, [entry])["samples"], 0)

    def test_phase_failure_is_detected_at_an_acceptable_interval(self):
        raw = collector_result(1400, 2600)
        with patch.object(idle, "collect", return_value=raw):
            entry = idle.take_trial(Path("soda"), {"idle": {"schedulingToleranceMs": 500}},
                                    1, 0, 2, 0, observe=observed)
        self.assertEqual(entry["failure"], "sampling schedule exceeded tolerance")
        self.assertEqual(entry["collector"]["trial"]["noise"], ["sample 2 exceeded the scheduled time tolerance"])

    def test_artifact_integrity_failure_preserves_output_without_valid_summary(self):
        def trial(_binary, _settings, panes, _index, _count, _warmup, *, observe):
            return {"panes": panes, "collector": collector_result(1000, 2000), "failure": None}

        for final_digest, changed in [("different", True), (FileNotFoundError(), None)]:
            with self.subTest(changed=changed), tempfile.TemporaryDirectory() as directory:
                output = Path(directory) / "result.json"
                args = argparse.Namespace(binary=Path("soda"), commit="f" * 40, quick=True, out=output)
                with patch.object(idle, "take_trial", trial), patch.object(idle, "print", create=True):
                    with patch.object(idle, "artifact_digest", side_effect=["original", final_digest]) as identify:
                        self.assertEqual(idle.calibration(args, identify=identify), 3)
                record = json.loads(output.read_text())
                self.assertEqual(record["artifactChanged"], changed)
                self.assertTrue(record["artifactIntegrityFailure"])
                self.assertEqual(len(record["trials"]), 3)
                self.assertEqual(len(record["trials"][0]["collector"]["trial"]["samples"]), 2)
                self.assertTrue(all(row["samples"] == 0 and row["pssBytes"] is None for row in record["summary"]))


if __name__ == "__main__":
    unittest.main()
