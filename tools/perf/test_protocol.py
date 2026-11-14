#!/usr/bin/env python3
import importlib.util
import json
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location('perf_protocol', Path(__file__).with_name('protocol.py'))
p = importlib.util.module_from_spec(spec); spec.loader.exec_module(p)

class ProtocolTests(unittest.TestCase):
    def record(self, scenario='idle'):
        conditions = p.protocol()
        record = {'schemaVersion': 1, 'protocolId': conditions['protocolId'],
                  'protocolSha256': p.digest((json.dumps(conditions, ensure_ascii=False, indent=2)+'\n').encode()),
                  'implementation': 'reference', 'synthetic': True, 'scenario': scenario, 'targetGroup': 'server-tui',
                  'paneCount': 1, 'columns': 132, 'rows': 43, 'scrollback': 5000,
                  'metadata': {'sourceCommit': 'a'*40, 'artifactSha256': 'b'*64, 'hardware': 'synthetic CPU',
                               'os': 'synthetic Linux', 'runtime': 'synthetic runtime', 'powerMode': 'test',
                               'effectiveSettings': {}, 'featureSetSha256': 'c'*64, 'processRoles': ['server','tui'],
                               'platform': 'linux', 'memoryMetric': 'pss', 'memoryUnit': 'bytes', 'cpuUnit': 'one-core-percent'},
                  'trials': [{'index': i, 'failure': None, 'noise': [], 'warmupSeconds': 60, 'sampleIntervalMs': 1000,
                              'samples': [{'elapsedMs': (j+1)*1000, 'memoryBytes': 1024, 'cpuPercent': 0.5} for j in range(180)]} for i in range(3)]}
        return record, conditions
    def test_synthetic_record_never_claims_formal_pass(self):
        record, conditions = self.record(); result = p.validate(record, conditions)
        self.assertFalse(result['eligibleRecord']); self.assertEqual(result['formalResult'], 'not-compared')
    def test_preliminary_warmup_is_rejected(self):
        record, conditions = self.record(); record['trials'][0]['warmupSeconds'] = 5
        with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_failure_retained_is_not_eligible(self):
        record, conditions = self.record(); record['synthetic'] = False; record['trials'][1]['failure'] = 'synthetic failure'
        self.assertFalse(p.validate(record, conditions)['eligibleRecord'])
        record['trials'].pop()
        with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_nonfinite_negative_boolean_metrics_rejected(self):
        for bad in [float('nan'), float('inf'), -1, True]:
            record, conditions = self.record(); record['trials'][0]['samples'][0]['memoryBytes'] = bad
            with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_wrong_dimensions_units_protocol_and_sample_order_rejected(self):
        for key, value in [('columns', 80), ('paneCount', 2), ('protocolSha256', 'd'*64)]:
            record, conditions = self.record(); record[key] = value
            with self.assertRaises(ValueError): p.validate(record, conditions)
        record, conditions = self.record(); record['metadata']['memoryUnit'] = 'MiB'
        with self.assertRaises(ValueError): p.validate(record, conditions)
        record, conditions = self.record(); record['trials'][0]['samples'][1]['elapsedMs'] = 1
        with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_p95_is_nearest_rank_and_timings_need_30_samples(self):
        record, conditions = self.record('latency'); record['operation'] = 'synthetic snapshot'
        record['trials'] = [{'index': i, 'failure': None, 'noise': [], 'milliseconds': i+1} for i in range(30)]
        self.assertEqual(p.validate(record, conditions)['p95Ms'], 29)
        record['trials'].pop()
        with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_load_requires_exact_corpus_rate_and_drain(self):
        record, conditions = self.record('load'); record['corpusSha256'] = conditions['corpus']['sha256']
        for trial in record['trials']:
            trial.update(inputBytes=p.SIZE, bytesPerSecond=65536, drained=True, inputStartMs=0, inputEndMs=16000, drainedAtMs=16000)
            trial['samples'] = trial['samples'][:16]
        self.assertTrue(p.validate(record, conditions)['validRecord'])
        record['trials'][0]['drained'] = False
        with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_platform_metric_and_pane_boolean_rejected(self):
        record, conditions = self.record(); record['metadata']['memoryMetric'] = 'working-set'
        with self.assertRaises(ValueError): p.validate(record, conditions)
        record, conditions = self.record(); record['paneCount'] = True
        with self.assertRaises(ValueError): p.validate(record, conditions)
        record, conditions = self.record(); record['metadata']['processRoles'] = ['server']
        with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_failed_timing_does_not_emit_partial_percentiles(self):
        record, conditions = self.record('latency'); record['operation'] = 'synthetic snapshot'
        record['trials'] = [{'index': i, 'failure': None, 'noise': [], 'milliseconds': i+1} for i in range(30)]
        record['trials'][0]['failure'] = 'synthetic timeout'
        result = p.validate(record, conditions)
        self.assertFalse(result['eligibleRecord']); self.assertNotIn('p95Ms', result)
    def test_idle_exact_schedule_and_no_burst_samples(self):
        for mutation in ['warmup', 'interval', 'burst']:
            record, conditions = self.record(); record['synthetic'] = False
            if mutation == 'warmup': record['trials'][0]['warmupSeconds'] = 600
            elif mutation == 'interval': record['trials'][0]['sampleIntervalMs'] = 30000
            else:
                for j, sample in enumerate(record['trials'][0]['samples'][:-1]): sample['elapsedMs'] = j+1
            with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_wrong_roles_do_not_become_eligible(self):
        record, conditions = self.record(); record['synthetic'] = False
        record['metadata']['processRoles'].append('external-agent')
        with self.assertRaises(ValueError): p.validate(record, conditions)
        record, conditions = self.record(); record['targetGroup'] = 'native-desktop'; record['paneCount'] = 0; record['webviewOpen'] = False
        with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_load_sample_window_must_cover_replay_and_drain(self):
        record, conditions = self.record('load'); record['corpusSha256'] = conditions['corpus']['sha256']
        for trial in record['trials']:
            trial.update(inputBytes=p.SIZE, bytesPerSecond=65536, drained=True, inputStartMs=0, inputEndMs=16000, drainedAtMs=16000)
            trial['samples'] = trial['samples'][:16]
        self.assertTrue(p.validate(record, conditions)['validRecord'])
        record['trials'][0]['samples'] = [{'elapsedMs': 1000, 'memoryBytes': 1024, 'cpuPercent': 0}]
        with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_wrong_root_trial_and_sample_types_rejected(self):
        _, conditions = self.record()
        with self.assertRaises(ValueError): p.validate([], conditions)
        record, conditions = self.record(); record['trials'][0] = []
        with self.assertRaises(ValueError): p.validate(record, conditions)
        record, conditions = self.record(); record['trials'][0]['samples'][0] = 1
        with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_cli_wrong_root_has_exit_two(self):
        import tempfile
        import subprocess
        import sys
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / 'invalid.json'; path.write_text('[]')
            result = subprocess.run([sys.executable, str(p.REPO / 'tools/perf/protocol.py'), 'validate', str(path), '--conditions', str(p.REPO / 'fixtures/perf/conditions.json')], capture_output=True, text=True)
            self.assertEqual(result.returncode, 2)
            self.assertNotIn('Traceback', result.stderr)
    def stability_record(self):
        record, conditions = self.record('stability'); record['corpusSha256'] = conditions['corpus']['sha256']
        for trial in record['trials']:
            trial.update(workloadId='ansi-loop-v1', inputBytes=1800*65536, bytesPerSecond=65536,
                         drained=True, inputStartMs=0, inputEndMs=1800000, drainedAtMs=1800000)
            trial['samples'] = [{'elapsedMs': (j+1)*1000, 'memoryBytes': 1024, 'cpuPercent': 0.5} for j in range(1800)]
        return record, conditions
    def test_stability_constant_workload_and_corpus_are_required(self):
        record, conditions = self.stability_record(); self.assertTrue(p.validate(record, conditions)['validRecord'])
        for field in ['workloadId', 'inputBytes', 'bytesPerSecond', 'drained', 'inputStartMs', 'inputEndMs', 'drainedAtMs']:
            changed = json.loads(json.dumps(record)); del changed['trials'][0][field]
            with self.assertRaises((ValueError, KeyError)): p.validate(changed, conditions)
        del record['corpusSha256']
        with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_stability_wrong_rate_or_duration_and_sampling_phase_rejected(self):
        record, conditions = self.stability_record(); record['trials'][0]['bytesPerSecond'] = 1
        with self.assertRaises(ValueError): p.validate(record, conditions)
        record, conditions = self.stability_record(); record['trials'][0]['inputEndMs'] = 1000
        with self.assertRaises(ValueError): p.validate(record, conditions)
        record, conditions = self.stability_record()
        for j, sample in enumerate(record['trials'][0]['samples']): sample['elapsedMs'] = (j+1)*1100
        record['trials'][0]['drainedAtMs'] = 1980000
        with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_stability_sampling_phase_drift_with_same_duration_rejected(self):
        record, conditions = self.stability_record()
        for j, sample in enumerate(record['trials'][0]['samples']):
            sample['elapsedMs'] = (j+1)*1100 if j < 900 else 990000+(j-899)*900
        self.assertEqual(record['trials'][0]['samples'][-1]['elapsedMs'], 1800000)
        with self.assertRaises(ValueError): p.validate(record, conditions)
    def test_corpus_exact_size_valid_utf8_and_deterministic(self):
        self.assertEqual(len(p.ansi_corpus()), p.SIZE); self.assertEqual(p.ansi_corpus(), p.ansi_corpus())
        self.assertIn('操舵室', p.ansi_corpus().decode('utf8'))

if __name__ == '__main__': unittest.main()
