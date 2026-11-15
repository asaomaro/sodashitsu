#!/usr/bin/env python3
import copy
import json
import subprocess
import sys
import tempfile
from pathlib import Path
import unittest

import terminal_engine_memory as p
from compare_cells import summarize_pairs


def ready(implementation='candidate'):
    value = {'schemaVersion': 2, 'implementation': implementation, 'panes': 1,
            'state': 'empty', 'columns': 132, 'rows': 43, 'scrollback': 5000,
            'histories': [0], 'inputBytes': 0, 'firstLine': '', 'cursor': [0, 0],
            'alternateActive': False}
    if implementation == 'reference':
        value['profile'] = 6
    else:
        value['widthSource'] = 'unicode-width'
    return value


def sample(pids, count, **kwargs):
    return {'trial': {'failure': None, 'samples': [
        {'memoryBytes': 100, 'rssBytes': 200} for _ in range(count)]}}


def child(value=None, after=''):
    return [sys.executable, '-u', '-c',
            'import json,sys\nprint(' + repr(json.dumps(ready() if value is None else value)) +
            ',flush=True)\n' + after + '\nsys.stdin.readline()\n']


def manifest_for(artifact):
    return {'artifactSha256': p.digest(artifact), 'packageArtifacts': {
        name: {'version': 'test', 'resolvedEntry': str(artifact), 'sha256': p.digest(artifact)}
        for name in ['@xterm/headless', '@xterm/addon-serialize', '@xterm/addon-unicode11']}}


class RunnerTests(unittest.TestCase):
    def test_native_ready_rejects_old_handshake_and_width_selection(self):
        value = ready()
        for key, bad in [('schemaVersion', 1), ('widthSource', 'Mirror6'), ('profile', 6)]:
            wrong = dict(value, **{key: bad})
            with self.assertRaises(p.ProtocolError):
                p.validate_ready(wrong, 'candidate', 1, 6, 'empty')
        reference = dict(value, implementation='reference', profile=11)
        reference.pop('widthSource')
        p.validate_ready(reference, 'reference', 1, 11, 'empty')
        with self.assertRaises(p.ProtocolError):
            p.validate_ready(reference, 'reference', 1, 6, 'empty')

    def test_rich_ready_requires_actual_combining_text_and_encoded_input_bytes(self):
        value = dict(ready(), state='rich', histories=[5000], inputBytes=len(p.RICH_INPUT),
                     firstLine='e\u0301漢字 LINK', cursor=[0, 42])
        p.validate_ready(value, 'candidate', 1, 6, 'rich')
        value['firstLine'] = r'\x1b[38;2;12;34;56m'
        with self.assertRaisesRegex(p.ProtocolError, 'firstLine'):
            p.validate_ready(value, 'candidate', 1, 6, 'rich')

    def test_ready_cost_records_are_process_counters_not_idle_sample_cpu(self):
        result = p.run_trial(child(), 'candidate', 1, 6, 'empty', 0, sampler=sample)
        self.assertIsNone(result['failure'])
        self.assertGreater(result['readyElapsedSeconds'], 0)
        self.assertGreater(result['clockTicksPerSecond'], 0)
        self.assertGreaterEqual(result['cpuTicksAtReady'], 0)
        self.assertGreater(result['processStartTime'], 0)

    def test_paired_stats_keep_artifact_roles_and_repetitions_distinct(self):
        trials = []
        for role, memory, ticks in [('baseline', 200, 20), ('candidate', 100, 10)]:
            for repetition in range(3):
                fragment = sample([], 5)
                for item in fragment['trial']['samples']:
                    item['memoryBytes'] = memory
                trials.append({'profile': 6, 'panes': 32, 'state': 'rich', 'comparisonRole': role,
                               'repetition': repetition, 'failure': None, 'exit': 0,
                               'phases': {'natural': fragment}, 'cpuTicksAtReady': ticks,
                               'clockTicksPerSecond': 100, 'readyElapsedSeconds': .5})
        result = summarize_pairs(trials, 3)[0]
        self.assertEqual(result['candidateToBaselinePssRatio'], .5)
        self.assertEqual(result['candidateToBaselineReadyCpuRatio'], .5)
        with self.assertRaisesRegex(p.ProtocolError, 'repetitions'):
            summarize_pairs(trials[:-1], 3)
    def test_observation_types_and_real_history_cannot_be_faked(self):
        value = ready()
        p.validate_ready(value, 'candidate', 1, 6, 'empty')
        for key, bad in [('schemaVersion', True), ('histories', [5000]), ('cursor', [0, 42]),
                         ('firstLine', 'x'), ('inputBytes', 732000), ('alternateActive', 0)]:
            wrong = dict(value, **{key: bad})
            with self.assertRaisesRegex(p.ProtocolError, key):
                p.validate_ready(wrong, 'candidate', 1, 6, 'empty')

    def test_partial_stdout_timeout_and_eof_are_collected_and_reaped(self):
        for code, expected in [('import sys;sys.stdout.write("{");sys.stdout.flush();sys.stdin.read()', 'timeout'),
                               ('print("{bad}",flush=True)', 'JSON'),
                               ('pass', 'EOF')]:
            result = p.run_trial([sys.executable, '-u', '-c', code], 'candidate', 1, 6, 'empty', 0,
                                 sampler=sample, timeout=.15)
            self.assertIn(expected, result['failure'])
            self.assertIsNotNone(result['exit'])
            self.assertEqual(result['phases'], {})

    def test_failed_collector_fragment_is_retained_and_never_summarized(self):
        def failed(pids, count, **kwargs):
            return {'trial': {'failure': 'identity changed', 'samples': [{'memoryBytes': 100}]}}
        result = p.run_trial(child(), 'candidate', 1, 6, 'empty', 0, sampler=failed)
        self.assertIn('collector', result['failure'])
        self.assertEqual(result['phases']['natural']['trial']['failure'], 'identity changed')
        with self.assertRaises(p.ProtocolError):
            p.summarize([result], 1)

    def test_closed_child_stdin_cannot_erase_ready_and_collector_evidence(self):
        command = [sys.executable, '-u', '-c',
                   'import os,sys,time;os.close(0);print(' + repr(json.dumps(ready())) +
                   ',flush=True);time.sleep(5)']
        result = None
        try:
            result = p.run_trial(command, 'candidate', 1, 6, 'empty', 0, sampler=sample)
        except BrokenPipeError:
            pass
        self.assertIsNotNone(result, 'cleanup must not erase a failed trial record')
        self.assertIsNotNone(result['failure'])
        self.assertEqual(result['ready'], ready())
        self.assertIn('natural', result['phases'])
        self.assertIsNotNone(result['exit'])

    def test_unsuccessful_exit_and_bad_gc_acknowledgment_are_failures(self):
        nonzero = p.run_trial(child(after='sys.stdin.readline();sys.exit(7)'),
                             'candidate', 1, 6, 'empty', 0, sampler=sample)
        self.assertEqual(nonzero['exit'], 7)
        self.assertIsNotNone(nonzero['failure'])
        wrong_gc = p.run_trial(child(ready('reference'), 'sys.stdin.readline();print("{}",flush=True)'),
                              'reference', 1, 6, 'empty', 0, sampler=sample)
        self.assertIn('acknowledgment', wrong_gc['failure'])
        self.assertIn('natural', wrong_gc['phases'])
        self.assertNotIn('postGC', wrong_gc['phases'])

    def test_gc_phases_and_repetition_medians_are_kept_separate(self):
        trials = []
        for implementation in ['reference', 'candidate']:
            for repetition in range(3):
                phases = {'natural': sample([], 5)}
                if implementation == 'reference':
                    phases['postGC'] = sample([], 5)
                    phases['natural']['trial']['samples'] = [
                        {'memoryBytes': 1000, 'rssBytes': 2000}] * 5
                    phases['postGC']['trial']['samples'] = [
                        {'memoryBytes': (repetition + 1) * 100, 'rssBytes': 400}] * 5
                trials.append({'profile': 6, 'panes': 1, 'state': 'empty', 'implementation': implementation,
                               'repetition': repetition, 'failure': None, 'exit': 0, 'phases': phases})
        result = p.summarize(trials, 3)[0]
        self.assertEqual(result['reference_natural']['medianPssBytes'], 1000)
        self.assertEqual(result['reference_postGC']['medianPssBytes'], 200)
        self.assertEqual(result['candidateToReferencePssRatio'], .5)
        with self.assertRaisesRegex(p.ProtocolError, 'repetitions'):
            p.summarize(trials[:-1], 3)
        duplicate = copy.deepcopy(trials); duplicate[-1]['repetition'] = 1
        with self.assertRaisesRegex(p.ProtocolError, 'repetitions'):
            p.summarize(duplicate, 3)

    def test_previous_output_is_never_replaced(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp); artifact = root / 'child.mjs'; artifact.write_text('// artifact')
            manifest = root / 'manifest.json'; manifest.write_text(json.dumps(manifest_for(artifact)))
            output = root / 'previous.json'; output.write_text('retained failure evidence')
            result = subprocess.run([sys.executable, str(Path(p.__file__)), '--reference-child', str(artifact),
                                     '--reference-manifest', str(manifest), '--candidate', sys.executable,
                                     '--out', str(output), '--smoke'], capture_output=True, text=True, timeout=10)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(output.read_text(), 'retained failure evidence')

    def test_changed_width_addon_is_rejected_before_launch_or_result_creation(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp); artifact = root / 'child.mjs'; artifact.write_text('// artifact')
            value = manifest_for(artifact)
            value['packageArtifacts']['@xterm/addon-unicode11']['sha256'] = '0' * 64
            manifest = root / 'manifest.json'; manifest.write_text(json.dumps(value))
            output = root / 'run.json'
            result = subprocess.run([sys.executable, str(Path(p.__file__)), '--reference-child', str(artifact),
                                     '--reference-manifest', str(manifest), '--candidate', sys.executable,
                                     '--out', str(output), '--smoke'], capture_output=True, text=True, timeout=10)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('dependency artifact differs', result.stderr)
            self.assertFalse(output.exists(), 'changed addon must be rejected before starting a run')

    def test_pinned_imports_keep_measured_artifacts_when_package_links_change(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'package.json').write_text('{}')
            packages = root / 'node_modules/@xterm'; packages.mkdir(parents=True)
            for name in ['a', 'b']:
                folder = root / name; folder.mkdir()
                (folder / 'package.json').write_text('{"main":"index.cjs"}')
                (folder / 'index.cjs').write_text('module.exports={Terminal:{marker:' + json.dumps(name) +
                                               '},SerializeAddon:{},Unicode11Addon:{marker:' + json.dumps(name) + '}}')
            names = ['headless', 'addon-serialize', 'addon-unicode11']
            artifacts = {}
            for name in names:
                (packages / name).symlink_to(root / 'a', target_is_directory=True)
                artifacts['@xterm/' + name] = {'resolvedEntry': str(root / 'a/index.cjs')}
            helper = (p.ROOT / 'tools/perf/engine_module_imports.mjs').as_uri()
            generator = 'import {moduleImports} from ' + json.dumps(helper) + ';console.log(moduleImports(' + \
                        json.dumps(str(root / 'package.json')) + ',' + json.dumps(artifacts) + '));'
            imports = subprocess.check_output(['node', '--input-type=module', '-e', generator], text=True)
            # The old physical entry remains present; only the package resolution changes.
            for name in names:
                (packages / name).unlink()
                (packages / name).symlink_to(root / 'b', target_is_directory=True)
            source = "import {createRequire} from 'node:module';\n" + imports + \
                     "\nconsole.log(Terminal.marker,require(unicode11Entry).Unicode11Addon.marker);"
            output = subprocess.check_output(['node', '--input-type=module', '-e', source], text=True)
            self.assertEqual(output.strip(), 'a a', 'changed package links must not change measured artifacts')


if __name__ == '__main__':
    unittest.main()
