#!/usr/bin/env python3
"""Unit tests for sample_windows.py and windows_paired_perf.py."""

import json
import sys
import unittest
from pathlib import Path

PERF_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(PERF_DIR))

import protocol
import sample_windows as sw
import windows_paired_perf as wp


class WindowsPerfTests(unittest.TestCase):
    def test_descendant_pids_and_sleep_guard(self):
        table = {10: (1, "root.exe"), 20: (10, "gpu.exe"), 30: (20, "child.exe"), 99: (1, "other.exe")}
        self.assertEqual(sw.descendant_pids(table, [10]), [10, 20, 30])

        now = [1000]

        def fake_clock():
            return now[0]

        def fake_sleep(sec):
            # Simulate early wakeup on first call, then exact target
            now[0] += max(1, int(sec * 1_000_000_000))

        reached = sw.sleep_until_ns(10_000_000, clock=fake_clock, sleep=fake_sleep)
        self.assertGreaterEqual(reached, 10_000_000)

    def test_desktop_manifest_passes_protocol_validate(self):
        cond = protocol.protocol()
        cond_hash = protocol.digest((json.dumps(cond, ensure_ascii=False, indent=2) + "\n").encode())
        trials = []
        for idx in range(3):
            samples = [
                {
                    "elapsedMs": float((s + 1) * 1000),
                    "privateBytes": 12_000_000,
                    "workingSetBytes": 20_000_000,
                    "cpuPercent": 0.05,
                    "pidCount": 1,
                }
                for s in range(180)
            ]
            trials.append(
                {
                    "implementation": "candidate",
                    "panes": 0,
                    "failure": None,
                    "collector": {
                        "trial": {
                            "index": idx,
                            "warmupSeconds": 60,
                            "sampleIntervalMs": 1000,
                            "failure": None,
                            "noise": [],
                            "samples": samples,
                        }
                    },
                }
            )
        meta = {
            "sourceCommit": "0" * 40,
            "artifactSha256": "1" * 64,
            "featureSetSha256": "2" * 64,
            "hardware": "Test CPU",
            "os": "Windows 11",
            "runtime": "rustc 1.100.0",
            "powerMode": "Balanced",
            "platform": "windows",
            "memoryUnit": "bytes",
            "cpuUnit": "one-core-percent",
            "processRoles": ["desktop"],
            "effectiveSettings": {"scenario": "desktop-standby"},
        }
        for metric in ("private-bytes", "working-set"):
            m = wp.build_desktop_manifest(trials, "candidate", metric, cond, cond_hash, meta)
            res = protocol.validate(m, cond)
            self.assertTrue(res["validRecord"], f"{metric}: {res}")
            self.assertTrue(res["eligibleRecord"], f"{metric}: {res}")
            self.assertEqual(res["failures"], 0)

    def test_compare_desktop_and_tui_budgets(self):
        cond = protocol.protocol()

        def mk_trial(side, panes, priv, ws, cpu):
            return {
                "implementation": side,
                "panes": panes,
                "failure": None,
                "collector": {
                    "trial": {
                        "samples": [
                            {"elapsedMs": 1000.0, "privateBytes": priv, "workingSetBytes": ws, "cpuPercent": cpu}
                        ]
                    }
                },
            }

        desk = wp.compare_desktop(
            [
                mk_trial("reference", 0, 200_000_000, 300_000_000, 0.2),
                mk_trial("candidate", 0, 20_000_000, 40_000_000, 0.01),
            ],
            cond["budgets"],
        )
        self.assertTrue(desk["meetsPrivateBytesBudget"])
        self.assertTrue(desk["meetsWorkingSetBudget"])
        self.assertTrue(desk["meetsCpuBudget"])

        tui = wp.compare_tui(
            [
                mk_trial("reference", 1, 100_000_000, 120_000_000, 1.0),
                mk_trial("candidate", 1, 15_000_000, 25_000_000, 0.1),
            ],
            1,
            cond["budgets"],
        )
        self.assertTrue(tui["meetsPrivateBytesBudget"])
        self.assertTrue(tui["meetsCpuBudget"])


if __name__ == "__main__":
    unittest.main()
