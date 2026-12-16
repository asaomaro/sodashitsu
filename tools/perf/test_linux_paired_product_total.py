#!/usr/bin/env python3
"""Unit tests for linux_paired_product_total.py and linux_webview_close.py."""
from __future__ import annotations

from hashlib import sha256
import json
from pathlib import Path
import sys
import unittest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tools/perf"))

from linux_paired_product_total import (  # noqa: E402
    EXT_MARKER,
    PANE_FIXTURE_MARKER,
    build_manifest,
    classify_process_group,
    compare_group,
)
from linux_webview_close import build_manifest as build_wv_manifest  # noqa: E402
from protocol import validate  # noqa: E402


class ProductTotalPerfTests(unittest.TestCase):
    def setUp(self) -> None:
        self.conditions = json.loads((REPO / "fixtures/perf/conditions.json").read_text(encoding="utf-8"))
        self.conditions_hash = sha256(
            (json.dumps(self.conditions, ensure_ascii=False, indent=2) + "\n").encode()
        ).hexdigest()

    def _base_meta(self, roles: list[str]) -> dict:
        return {
            "sourceCommit": "a" * 40,
            "artifactSha256": "b" * 64,
            "hardware": "test-cpu",
            "os": "Linux 6.6 (x86_64)",
            "runtime": "rustc 1.100.0",
            "powerMode": "Balanced",
            "effectiveSettings": {"test": True},
            "featureSetSha256": "c" * 64,
            "processRoles": roles,
            "platform": "linux",
            "memoryMetric": "pss",
            "memoryUnit": "bytes",
            "cpuUnit": "one-core-percent",
        }

    def test_classify_product_total_and_rejects_unclassified_or_missing(self) -> None:
        table = {
            10: (1, 100, "soda", "soda serve"),
            11: (10, 101, "node", f"/usr/bin/node /tmp/{EXT_MARKER}"),
            12: (10, 102, "python3", f"/usr/bin/python3 /tmp/{PANE_FIXTURE_MARKER}"),
            13: (10, 103, "python3", "/usr/bin/python3 worker.py --managed"),
            20: (1, 104, "soda", "soda --url http://127.0.0.1:9999"),
            30: (1, 105, "chrome", "chrome --headless"),
            31: (30, 106, "chrome", "chrome --type=renderer"),
            40: (1, 107, "soda-desktop", "soda-desktop-assistant portrait"),
        }
        roots = {"server": 10, "tui": 20, "web-browser": 30, "desktop": 40}
        assigned, errors = classify_process_group(roots, target_group="product-total", table=table)
        self.assertEqual(errors, [])
        self.assertEqual(assigned[10][1], "server")
        self.assertEqual(assigned[11][1], "extension-node")
        self.assertEqual(assigned[13][1], "voice-python")
        self.assertNotIn(12, assigned)  # synthetic pane fixture excluded
        self.assertEqual(assigned[31][1], "web-browser")
        self.assertEqual(assigned[40][1], "desktop")

        # Unclassified child under server must fail
        bad_table = {**table, 14: (10, 108, "mystery", "mystery --rogue")}
        _, errs = classify_process_group(roots, target_group="product-total", table=bad_table)
        self.assertTrue(any("unclassified" in e for e in errs))

        # Missing extension-node must fail
        missing_ext = {k: v for k, v in table.items() if k != 11}
        _, errs2 = classify_process_group(roots, target_group="product-total", table=missing_ext)
        self.assertTrue(any("extension-node" in e for e in errs2))

    def test_full_length_synthetic_manifests_pass_protocol_validate(self) -> None:
        # 1. product-total idle (180 samples x 3 trials)
        idle_samples = [{"elapsedMs": (i + 1) * 1000, "memoryBytes": 100_000_000, "cpuPercent": 1.0} for i in range(180)]
        idle_trials = [
            {
                "implementation": "candidate",
                "panes": 1,
                "round": r + 1,
                "failure": None,
                "collector": {"trial": {"warmupSeconds": 60, "sampleIntervalMs": 1000, "samples": idle_samples, "noise": []}},
            }
            for r in range(3)
        ]
        m_idle = build_manifest(
            idle_trials,
            "candidate",
            1,
            "idle",
            "product-total",
            self.conditions,
            self.conditions_hash,
            self._base_meta(["server", "tui", "extension-node", "web-browser", "desktop"]),
        )
        self.assertTrue(validate(m_idle, self.conditions)["eligibleRecord"])

        # 2. product-total load (16s replay + drain x 3 trials)
        load_samples = [{"elapsedMs": (i + 1) * 1000, "memoryBytes": 120_000_000, "cpuPercent": 5.0} for i in range(17)]
        load_trials = [
            {
                "implementation": "candidate",
                "panes": 9,
                "round": r + 1,
                "failure": None,
                "collector": {
                    "trial": {
                        "sampleIntervalMs": 1000,
                        "samples": load_samples,
                        "noise": [],
                        "inputBytes": 1024 * 1024,
                        "bytesPerSecond": 65536,
                        "drained": True,
                        "inputStartMs": 10.0,
                        "inputEndMs": 16050.0,
                        "drainedAtMs": 16500.0,
                    }
                },
            }
            for r in range(3)
        ]
        m_load = build_manifest(
            load_trials,
            "candidate",
            9,
            "load",
            "product-total",
            self.conditions,
            self.conditions_hash,
            self._base_meta(["server", "tui", "extension-node", "web-browser", "desktop"]),
        )
        self.assertTrue(validate(m_load, self.conditions)["eligibleRecord"])

        # 3. native-desktop standby (pane 0, webviewOpen=false, 3 trials)
        desk_trials = [
            {
                "implementation": "candidate",
                "panes": 0,
                "round": r + 1,
                "failure": None,
                "collector": {"trial": {"warmupSeconds": 60, "sampleIntervalMs": 1000, "samples": idle_samples, "noise": []}},
            }
            for r in range(3)
        ]
        m_desk = build_manifest(
            desk_trials,
            "candidate",
            0,
            "desktop-standby",
            "native-desktop",
            self.conditions,
            self.conditions_hash,
            self._base_meta(["desktop"]),
        )
        self.assertTrue(validate(m_desk, self.conditions)["eligibleRecord"])

        # 4. webview-close latency (30 trials, product-total pane 1)
        wv_trials = [{"index": i, "failure": None, "noise": [], "milliseconds": 250.0 + i} for i in range(30)]
        m_wv = build_wv_manifest(wv_trials, self.conditions, self.conditions_hash, self._base_meta(["server", "webview"]))
        self.assertTrue(validate(m_wv, self.conditions)["eligibleRecord"])

    def test_compare_group_budgets(self) -> None:
        def mk(side: str, pss: int, cpu: float) -> list[dict]:
            return [
                {
                    "implementation": side,
                    "panes": 0,
                    "round": r + 1,
                    "failure": None,
                    "collector": {
                        "trial": {
                            "samples": [
                                {"elapsedMs": 1000, "memoryBytes": pss, "cpuPercent": cpu},
                                {"elapsedMs": 2000, "memoryBytes": pss, "cpuPercent": cpu},
                            ]
                        }
                    },
                }
                for r in range(3)
            ]

        cmp_desk = compare_group(mk("reference", 200_000_000, 0.4) + mk("candidate", 50_000_000, 0.2), 0, "desktop-standby", "native-desktop", self.conditions["budgets"])
        self.assertTrue(cmp_desk["meetsPssBudget"])
        self.assertTrue(cmp_desk["meetsCpuBudget"])


if __name__ == "__main__":
    unittest.main()
