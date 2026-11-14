#!/usr/bin/env python3
"""Regression tests for validation false positives; every input is synthetic."""
from pathlib import Path
import json
import shutil
import subprocess
import sys
import tempfile
import unittest

REPO = Path(__file__).resolve().parents[2]
CHECK = REPO / 'tools/compat/check.py'

class CheckerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='soda-contract-check-')
        self.root = Path(self.temp.name) / 'contracts'
        shutil.copytree(REPO / 'fixtures/contracts', self.root)
    def tearDown(self):
        self.temp.cleanup()
    def run_check(self, optimized=False):
        args = [sys.executable, *(['-O'] if optimized else []), str(CHECK), str(self.root)]
        return subprocess.run(args, capture_output=True, text=True, check=False)
    def test_original_passes(self):
        self.assertEqual(self.run_check().returncode, 0)
    def test_empty_expected_is_rejected(self):
        path = self.root / 'rpc-params.ndjson'
        rows = [json.loads(line) for line in path.read_text().splitlines()]
        rows[0]['expected'] = {}
        path.write_text(''.join(json.dumps(r)+'\n' for r in rows))
        self.assertNotEqual(self.run_check().returncode, 0)
    def test_optimized_run_is_rejected(self):
        path = self.root / 'inventory.json'
        rows = json.loads(path.read_text())
        rows[0]['status'] = 'verified'
        path.write_text(json.dumps(rows))
        self.assertNotEqual(self.run_check(optimized=True).returncode, 0)
    def test_discovery_entry_cannot_claim_verified(self):
        path = self.root / 'inventory.json'
        rows = json.loads(path.read_text())
        row = next(r for r in rows if r['transport'] == 'cli')
        row['status'] = 'verified'
        path.write_text(json.dumps(rows))
        self.assertNotEqual(self.run_check().returncode, 0)
    def test_missing_evidence_fixture_is_rejected(self):
        path = self.root / 'inventory.json'
        rows = json.loads(path.read_text())
        row = next(r for r in rows if r['transport'] == 'migration-evidence')
        row['request_fixture'] = 'missing-fixture.json'
        path.write_text(json.dumps(rows))
        self.assertNotEqual(self.run_check().returncode, 0)
    def test_removing_all_evidence_rows_is_rejected(self):
        path = self.root / 'inventory.json'
        rows = [r for r in json.loads(path.read_text()) if r['transport'] != 'migration-evidence']
        path.write_text(json.dumps(rows))
        manifest_path = self.root / 'manifest.json'
        data = json.loads(manifest_path.read_text())
        data['entryCounts'] = {kind: sum(r['transport'] == kind for r in rows)
                               for kind in {r['transport'] for r in rows}}
        manifest_path.write_text(json.dumps(data))
        self.assertNotEqual(self.run_check().returncode, 0)
    def test_missing_ws_fixture_or_fragment_is_rejected(self):
        for target in ['missing-rpc-fixture.ndjson', 'rpc-params.ndjson#rpc:missing-method']:
            path = self.root / 'inventory.json'; rows = json.loads(path.read_text())
            row = next(r for r in rows if r['transport'] == 'ws-json')
            row['request_fixture'] = target; path.write_text(json.dumps(rows))
            self.assertNotEqual(self.run_check().returncode, 0)
    def test_unknown_local_evidence_is_rejected(self):
        path = self.root / 'manifest.json'
        data = json.loads(path.read_text())
        data['localEvidence'][0]['id'] = 'not-reviewed'
        path.write_text(json.dumps(data))
        self.assertNotEqual(self.run_check().returncode, 0)
    def test_blocked_case_cannot_claim_captured(self):
        path = self.root / 'rpc-params.ndjson'
        rows = [json.loads(line) for line in path.read_text().splitlines()]
        rows[0]['expected'] = {'blocked': True, 'reason': 'synthetic failure'}
        path.write_text(''.join(json.dumps(r)+'\n' for r in rows))
        self.assertNotEqual(self.run_check().returncode, 0)

if __name__ == '__main__':
    unittest.main()
