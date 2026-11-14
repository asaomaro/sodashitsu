#!/usr/bin/env python3
"""Alternate two explicit finite Rust engine artifacts; not formal product performance."""
import argparse
import hashlib
import json
from pathlib import Path
import statistics
import sys

from terminal_engine_memory import INPUT, RICH_INPUT, ProtocolError, available_memory, digest, run_trial


def summarize_pairs(trials, repetitions):
    if any(t['failure'] is not None or t['exit'] != 0 for t in trials):
        raise ProtocolError('failed trial cannot be a successful paired comparison')
    output = []
    for profile, panes, state in sorted({(t['profile'], t['panes'], t['state']) for t in trials}):
        row = {'profile': profile, 'panes': panes, 'state': state}
        for role in ['baseline', 'candidate']:
            items = [t for t in trials if (t['profile'], t['panes'], t['state'], t['comparisonRole'])
                     == (profile, panes, state, role)]
            if sorted(t['repetition'] for t in items) != list(range(repetitions)):
                raise ProtocolError('paired repetitions missing or duplicated')
            pss, rss, cpu, wall = [], [], [], []
            for trial in items:
                raw = trial['phases']['natural']['trial']
                if raw['failure'] is not None or not raw['samples']:
                    raise ProtocolError('failed paired collector')
                pss.append(statistics.median(s['memoryBytes'] for s in raw['samples']))
                rss.append(statistics.median(s['rssBytes'] for s in raw['samples']))
                cpu.append(trial['cpuTicksAtReady'] / trial['clockTicksPerSecond'])
                wall.append(trial['readyElapsedSeconds'])
            row[role] = {'medianPssBytes': statistics.median(pss), 'medianRssBytes': statistics.median(rss),
                         'medianReadyCpuSeconds': statistics.median(cpu), 'medianReadyWallSeconds': statistics.median(wall),
                         'minTrialPssBytes': min(pss), 'maxTrialPssBytes': max(pss)}
        if row['baseline']['medianPssBytes'] <= 0:
            raise ProtocolError('baseline PSS must be positive')
        row['candidateToBaselinePssRatio'] = row['candidate']['medianPssBytes'] / row['baseline']['medianPssBytes']
        old_cpu = row['baseline']['medianReadyCpuSeconds']
        row['candidateToBaselineReadyCpuRatio'] = (row['candidate']['medianReadyCpuSeconds'] / old_cpu) if old_cpu else None
        output.append(row)
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--baseline', type=Path, required=True)
    parser.add_argument('--candidate', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--smoke', action='store_true')
    args = parser.parse_args()
    if sys.platform != 'linux':
        parser.error('Linux proc required')
    artifacts = {role: {'path': str(path.resolve()), 'sha256': digest(path)}
                 for role, path in [('baseline', args.baseline), ('candidate', args.candidate)]}
    settings = {'panes': [1] if args.smoke else [9, 32], 'profiles': [6, 11], 'states': ['history', 'rich'],
                'repetitions': 1 if args.smoke else 3, 'columns': 132, 'rows': 43, 'scrollback': 5000,
                'smoke': args.smoke, 'historyInputSha256': hashlib.sha256(INPUT).hexdigest(),
                'richInputSha256': hashlib.sha256(RICH_INPUT).hexdigest(),
                'readyCostScope': 'startup plus construction/parse; not formal load CPU'}
    record = {'schemaVersion': 1, 'kind': 'preliminary paired finite Rust engines', 'formalPerformancePass': False,
              'artifacts': artifacts, 'settings': settings, 'trials': [], 'summary': [], 'failure': None}
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open('x') as output:
        output.write(json.dumps(record, indent=2) + '\n')
    try:
        for profile in settings['profiles']:
            for state in settings['states']:
                for panes in settings['panes']:
                    if panes == 32 and available_memory() < 1024 ** 3:
                        raise ProtocolError('less than 1GiB available before paired 32-pane trial')
                    for repetition in range(settings['repetitions']):
                        order = ['baseline', 'candidate'] if repetition % 2 == 0 else ['candidate', 'baseline']
                        for role in order:
                            command = [artifacts[role]['path'], str(panes), str(profile), state]
                            trial = run_trial(command, 'candidate', panes, profile, state, repetition, args.smoke)
                            trial['comparisonRole'] = role
                            record['trials'].append(trial)
                            args.out.write_text(json.dumps(record, indent=2) + '\n')
                            print(role, panes, profile, state, repetition, 'failed' if trial['failure'] else 'recorded', flush=True)
                            if trial['failure']:
                                raise ProtocolError('paired trial failed; raw retained')
        record['summary'] = summarize_pairs(record['trials'], settings['repetitions'])
    except (OSError, ValueError, KeyError) as error:
        record['failure'] = str(error)
    except KeyboardInterrupt:
        record['failure'] = 'interrupted'
    finally:
        args.out.write_text(json.dumps(record, indent=2) + '\n')
    print('paired engine diagnostics; no formal performance pass')
    return 1 if record['failure'] else 0


if __name__ == '__main__':
    raise SystemExit(main())
