#!/usr/bin/env python3
"""Isolated finite terminal engines. Preliminary PSS comparison, never a formal pass."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import select
import statistics
import subprocess
import sys
import tempfile
import time

from sample_linux import collect, parse_stat

ROOT = Path(__file__).resolve().parents[2]
INPUT = (('x' * 120 + '\r\n') * 6000).encode()
RICH_INPUT = ('\x1b[38;2;12;34;56m\x1b]8;id=shared;https://example.test/\x1b\\e\u0301漢字 LINK\x1b[0m\x1b]8;;\x1b\\\r\n' * 6000).encode()


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


class ProtocolError(ValueError):
    pass


class Lines:
    """Bounded byte reads: a partial line must not bypass the readiness timeout."""
    def __init__(self, pipe):
        self.pipe, self.pending = pipe, b''

    def read(self, timeout=45):
        deadline = time.monotonic() + timeout
        while b'\n' not in self.pending:
            remaining = deadline - time.monotonic()
            if remaining <= 0 or not select.select([self.pipe], [], [], remaining)[0]:
                raise ProtocolError('child line timeout')
            chunk = os.read(self.pipe.fileno(), 4096)
            if not chunk:
                raise ProtocolError('child EOF before complete line')
            self.pending += chunk
            if len(self.pending) > 65536:
                raise ProtocolError('child line exceeds 64KiB')
        line, self.pending = self.pending.split(b'\n', 1)
        try:
            value = json.loads(line)
        except (ValueError, UnicodeError) as error:
            raise ProtocolError('invalid child JSON') from error
        if not isinstance(value, dict):
            raise ProtocolError('child JSON must be an object')
        return value


def validate_ready(ready, implementation, panes, profile, state):
    if state not in ['empty', 'history', 'rich']:
        raise ProtocolError('unknown scenario')
    populated = state != 'empty'
    expected = {
        'schemaVersion': 2, 'implementation': implementation, 'panes': panes,
        'state': state, 'columns': 132, 'rows': 43, 'scrollback': 5000,
        'histories': [5000 if populated else 0] * panes,
        'inputBytes': {'empty': 0, 'history': len(INPUT), 'rich': len(RICH_INPUT)}[state],
        'firstLine': {'empty': '', 'history': 'x' * 120, 'rich': 'e\u0301漢字 LINK'}[state],
        'cursor': [0, 42 if populated else 0], 'alternateActive': False,
    }
    if implementation == 'candidate':
        expected['widthSource'] = 'unicode-width'
        if 'profile' in ready:
            raise ProtocolError('native candidate must not select a width profile')
    elif implementation == 'reference':
        expected['profile'] = profile
    else:
        raise ProtocolError('unknown implementation')
    # JSON true compares equal to Python 1; compare canonical JSON to retain exact types.
    for key, value in expected.items():
        if json.dumps(ready.get(key), sort_keys=True) != json.dumps(value, sort_keys=True):
            raise ProtocolError('child observation differs: ' + key)


def run_trial(command, implementation, panes, profile, state, repetition,
              smoke=False, sampler=collect, timeout=45):
    record = {'implementation': implementation, 'panes': panes, 'profile': profile,
              'state': state, 'repetition': repetition, 'command': command,
              'failure': None, 'phases': {}, 'exit': None, 'cleanupErrors': []}
    env = dict(os.environ)
    # Avoid ambient preload hooks in the measured Node child. No environment values are logged.
    env.pop('NODE_OPTIONS', None)
    env.pop('NODE_PATH', None)
    process = None
    with tempfile.TemporaryFile() as stderr:
        try:
            started = time.monotonic()
            process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                       stderr=stderr, env=env)
            record['pid'] = process.pid
            lines = Lines(process.stdout)
            ready = lines.read(timeout)
            record['ready'] = ready
            validate_ready(ready, implementation, panes, profile, state)
            record['readyElapsedSeconds'] = time.monotonic() - started
            ticks, identity = parse_stat(Path('/proc', str(process.pid), 'stat').read_text())
            record['cpuTicksAtReady'] = ticks
            record['processStartTime'] = identity
            record['clockTicksPerSecond'] = os.sysconf('SC_CLK_TCK')
            # Retain failed collector fragments too, rather than discarding their partial samples.
            count, interval, warmup = (2, .05, .05) if smoke else (5, .1, .2)
            def sample(phase):
                fragment = sampler([process.pid], count=count, interval=interval, warmup=warmup)
                record['phases'][phase] = fragment
                trial = fragment['trial']
                if trial['failure'] is not None or len(trial['samples']) != count:
                    raise ProtocolError('collector failed or samples missing')
            sample('natural')
            if implementation == 'reference':
                process.stdin.write(b'gc\n'); process.stdin.flush()
                if lines.read(timeout) != {'phase': 'postGC'}:
                    raise ProtocolError('invalid GC acknowledgment')
                sample('postGC')
            process.stdin.write(b'exit\n'); process.stdin.flush(); process.stdin.close()
            record['exit'] = process.wait(timeout=5)
            if record['exit'] != 0:
                raise ProtocolError('child exited unsuccessfully')
        except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
            record['failure'] = str(error)
        finally:
            if process is not None:
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=2)
                    except subprocess.TimeoutExpired:
                        process.kill(); process.wait()
                record['exit'] = process.returncode
                for pipe in [process.stdin, process.stdout]:
                    if pipe and not pipe.closed:
                        try:
                            pipe.close()
                        except OSError as error:
                            record['cleanupErrors'].append(str(error))
                            if record['failure'] is None:
                                record['failure'] = 'child pipe cleanup failed'
            stderr.seek(0)
            record['stderr'] = stderr.read().decode('utf8', errors='replace')
    return record


def summarize(trials, repetitions):
    if any(trial['failure'] is not None for trial in trials):
        raise ProtocolError('failed trial cannot be summarized as a successful comparison')
    groups = sorted({(t['profile'], t['panes'], t['state']) for t in trials})
    result = []
    for profile, panes, state in groups:
        row = {'profile': profile, 'panes': panes, 'state': state}
        for implementation in ['reference', 'candidate']:
            items = [t for t in trials if (t['profile'], t['panes'], t['state'], t['implementation'])
                     == (profile, panes, state, implementation)]
            if sorted(t['repetition'] for t in items) != list(range(repetitions)):
                raise ProtocolError('missing or duplicate repetitions')
            for phase in (['natural', 'postGC'] if implementation == 'reference' else ['natural']):
                pss, rss = [], []
                for trial in items:
                    raw = trial['phases'][phase]['trial']
                    if raw['failure'] is not None or not raw['samples'] or trial['exit'] != 0:
                        raise ProtocolError('unsuccessful measurement')
                    pss.append(statistics.median(s['memoryBytes'] for s in raw['samples']))
                    rss.append(statistics.median(s['rssBytes'] for s in raw['samples']))
                row[implementation + '_' + phase] = {
                    'medianPssBytes': statistics.median(pss), 'minTrialPssBytes': min(pss),
                    'maxTrialPssBytes': max(pss), 'medianRssBytes': statistics.median(rss),
                }
        old = row['reference_postGC']['medianPssBytes']
        new = row['candidate_natural']['medianPssBytes']
        row.update(candidateToReferencePssRatio=new / old, differencePssBytes=new - old)
        result.append(row)
    return result


def available_memory():
    for line in Path('/proc/meminfo').read_text().splitlines():
        if line.startswith('MemAvailable:'):
            return int(line.split()[1]) * 1024
    raise ProtocolError('MemAvailable unavailable')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--reference-child', type=Path, required=True)
    parser.add_argument('--reference-manifest', type=Path, required=True)
    parser.add_argument('--candidate', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--smoke', action='store_true')
    parser.add_argument('--rich', action='store_true', help='also compare RGB/link/combining-character history')
    args = parser.parse_args()
    if sys.platform != 'linux':
        parser.error('Linux proc PSS required')
    manifest = json.loads(args.reference_manifest.read_text())
    if manifest['artifactSha256'] != digest(args.reference_child):
        parser.error('prepared reference artifact differs from manifest')
    packages = manifest.get('packageArtifacts', {})
    if set(packages) != {'@xterm/headless', '@xterm/addon-serialize', '@xterm/addon-unicode11'}:
        parser.error('reference dependency provenance is incomplete')
    for package in packages.values():
        if digest(package['resolvedEntry']) != package['sha256']:
            parser.error('reference dependency artifact differs from manifest')
    candidate = args.candidate.resolve()
    settings = {'columns': 132, 'rows': 43, 'scrollback': 5000, 'panes': [1] if args.smoke else [1, 9, 32],
                'profiles': [6, 11], 'candidateWidthSource': 'unicode-width', 'states': ['empty', 'history'] + (['rich'] if args.rich else []),
                'repetitions': 1 if args.smoke else 3, 'smoke': args.smoke,
                'sampleCount': 2 if args.smoke else 5, 'intervalSeconds': .05 if args.smoke else .1,
                'warmupSeconds': .05 if args.smoke else .2, 'inputSha256': hashlib.sha256(INPUT).hexdigest(),
                'richInputSha256': hashlib.sha256(RICH_INPUT).hexdigest() if args.rich else None,
                'readyCostScope': 'process startup plus construction/parse; not formal load CPU'}
    record = {'schemaVersion': 1, 'kind': 'preliminary-terminal-engine-memory',
              'formalPerformancePass': False, 'settings': settings, 'reference': manifest,
              'candidate': {'artifactSha256': digest(candidate), 'checkoutHeadAtMeasurement': subprocess.check_output(
                  ['git', '-C', str(ROOT), 'rev-parse', 'HEAD'], text=True).strip(),
                  'buildProvenance': 'not inferred from checkout HEAD; verify the build separately',
                  'finiteJournalIncluded': True},
              'environment': {'os': platform.platform(), 'python': sys.version, 'node': subprocess.check_output(
                  ['node', '--version'], text=True).strip(), 'memAvailableBeforeBytes': available_memory(),
                  'cgroup': Path('/proc/self/cgroup').read_text(), 'nodeAmbientPreloadRemoved': True},
              'trials': [], 'summary': [], 'failure': None}
    args.out.parent.mkdir(parents=True, exist_ok=True)
    # Never replace a previous run, including one with failed trials.
    with args.out.open('x') as output:
        output.write(json.dumps(record, indent=2) + '\n')
    try:
        for profile in settings['profiles']:
            for state in settings['states']:
                for panes in settings['panes']:
                    if panes == 32 and available_memory() < 1024 ** 3:
                        raise ProtocolError('less than 1GiB available before 32-pane trial')
                    for repetition in range(settings['repetitions']):
                        order = ['reference', 'candidate'] if repetition % 2 == 0 else ['candidate', 'reference']
                        for implementation in order:
                            command = (['node', '--expose-gc', str(args.reference_child.resolve())]
                                       if implementation == 'reference' else [str(candidate)])
                            command += ([str(panes), str(profile), state] if implementation == 'reference'
                                        else [str(panes), state])
                            trial = run_trial(command, implementation, panes, profile, state, repetition, args.smoke)
                            record['trials'].append(trial)
                            args.out.write_text(json.dumps(record, indent=2) + '\n')
                            print(implementation, panes, profile, state, repetition,
                                  'failed' if trial['failure'] else 'recorded', flush=True)
                            if trial['failure']:
                                raise ProtocolError('trial failed; raw record retained')
        record['summary'] = summarize(record['trials'], settings['repetitions'])
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        record['failure'] = str(error)
    finally:
        args.out.write_text(json.dumps(record, indent=2) + '\n')
    print('preliminary engine comparison; not a formal product performance result')
    return 1 if record['failure'] else 0


if __name__ == '__main__':
    raise SystemExit(main())
