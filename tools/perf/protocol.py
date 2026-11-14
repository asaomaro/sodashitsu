#!/usr/bin/env python3
"""Fixed measurement inputs and record validation. Never declares a performance pass."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import statistics
import sys

REPO = Path(__file__).resolve().parents[2]
SIZE = 1024 * 1024

def digest(data):
    return hashlib.sha256(data).hexdigest()

def ansi_corpus():
    block = ('\x1b[0m操舵室 ANSI / Unicode 😀 e\u0301\r\n'
             '\x1b[31mred\x1b[0m \x1b[2K\rprogress\r\n').encode()
    return block * (SIZE // len(block)) + b' ' * (SIZE % len(block))

def protocol():
    design = '.aidev/works/20261114-rust-migration/design.md'
    baseline = '.aidev/works/20261114-rust-migration/evidence/'
    return {
        'schemaVersion': 1, 'protocolId': 'sodashitsu-perf-v1', 'state': 'protocol-only; not compared',
        'authority': {'path': design, 'sha256': digest((REPO / design).read_bytes())},
        'panes': [1, 9, 32], 'columns': 132, 'rows': 43, 'scrollback': 5000,
        'idle': {'warmupSeconds': 60, 'sampleSeconds': 180, 'repetitions': 3, 'sampleIntervalMs': 1000, 'schedulingToleranceMs': 500},
        'load': {'corpusBytes': SIZE, 'bytesPerSecond': 64 * 1024, 'repetitions': 3, 'drainRequired': True},
        'startupSamples': 30, 'latencySamples': 30,
        'stability': {'seconds': 1800, 'comparisonWindowSeconds': 300, 'maxMemoryRatio': 1.05},
        'corpus': {'path': 'ansi-load.bin', 'sha256': digest(ansi_corpus()), 'coverage': 'deterministic text ANSI/Unicode only; image/query/resize/reconnect are separate cases'},
        'budgets': {'serverTuiMemoryRatio': 0.70, 'idleCpuRatio': 0.80, 'idleCpuFloorPercent': 0.5,
                    'loadCpuRatio': 1.0, 'desktopPrivateRatio': 0.50, 'desktopWorkingSetRatio': 0.60,
                    'desktopPssRatio': 0.60, 'productTotalRatio': 1.05,
                    'latencyRatio': 1.10, 'latencySlackMs': 5, 'startupRatio': 1.10, 'startupSlackMs': 50,
                    'webviewCloseSeconds': 5},
        'preliminaryBaseline': [{'path': baseline + name, 'sha256': digest((REPO / (baseline + name)).read_bytes())}
                                for name in ['baseline-environment.json', 'baseline-summary.json', 'baseline-server-1.json', 'baseline-server-2.json', 'baseline-server-3.json']],
        'limitations': ['Preliminary baseline is 5s warmup/30s sampling, not this formal protocol.',
                        'Reference source/dist equivalence is unverified in that preliminary baseline.',
                        'New/reference formal comparison runs alternately only after matching implementations exist.',
                        'This tool validates supplied records, not their physical collection or achieved budgets.'],
    }

def require(condition, message):
    if not condition:
        raise ValueError(message)

def finite(value, name, minimum=0):
    require(type(value) in (int, float) and math.isfinite(value) and value >= minimum, name)

def sha_field(value, name):
    require(isinstance(value, str) and len(value) == 64 and all(c in '0123456789abcdef' for c in value), name)

def validate(record, conditions):
    require(isinstance(record, dict), 'measurement root must be an object')
    require(isinstance(conditions, dict), 'conditions root must be an object')
    require(type(record.get('schemaVersion')) is int and record.get('schemaVersion') == 1 and record.get('protocolId') == conditions['protocolId'], 'wrong protocol')
    require(record.get('protocolSha256') == digest((json.dumps(conditions, ensure_ascii=False, indent=2)+'\n').encode()), 'conditions hash differs')
    require(record.get('implementation') in ['reference', 'candidate'], 'implementation')
    require(type(record.get('synthetic')) is bool, 'synthetic marker required')
    require(record.get('scenario') in ['idle', 'load', 'startup', 'latency', 'stability'], 'scenario')
    metadata = record['metadata']
    require(isinstance(metadata, dict), 'metadata must be an object')
    for key in ['sourceCommit', 'artifactSha256', 'hardware', 'os', 'runtime', 'powerMode', 'effectiveSettings', 'featureSetSha256', 'processRoles', 'platform', 'memoryMetric', 'memoryUnit', 'cpuUnit']:
        require(key in metadata, 'missing metadata '+key)
    require(isinstance(metadata['sourceCommit'], str) and len(metadata['sourceCommit']) == 40 and all(c in '0123456789abcdef' for c in metadata['sourceCommit']), 'source commit')
    sha_field(metadata['artifactSha256'], 'artifact hash'); sha_field(metadata['featureSetSha256'], 'feature hash')
    for key in ['hardware', 'os', 'runtime', 'powerMode']:
        require(isinstance(metadata[key], str) and bool(metadata[key]), key)
    require(isinstance(metadata['effectiveSettings'], dict), 'effective settings')
    require(isinstance(metadata['processRoles'], list) and bool(metadata['processRoles']) and all(isinstance(v, str) and v for v in metadata['processRoles']), 'process roles')
    require(metadata['memoryUnit'] == 'bytes' and metadata['cpuUnit'] == 'one-core-percent', 'measurement units')
    require(metadata['platform'] in ['linux', 'windows', 'macos'], 'platform')
    allowed_metrics = ['private-bytes', 'working-set'] if metadata['platform'] == 'windows' and record.get('targetGroup') == 'native-desktop' else ['private-bytes'] if metadata['platform'] == 'windows' else ['pss']
    require(metadata['memoryMetric'] in allowed_metrics, 'memory metric must match platform/group')
    require(record.get('targetGroup') in ['server-tui', 'native-desktop', 'product-total'], 'target group')
    require(type(record.get('paneCount')) is int and record.get('paneCount') in ([0] if record['targetGroup'] == 'native-desktop' else conditions['panes']), 'pane count')
    require(record.get('columns') == conditions['columns'] and record.get('rows') == conditions['rows'] and record.get('scrollback') == conditions['scrollback'], 'terminal settings')
    if record['targetGroup'] == 'native-desktop':
        require(record.get('webviewOpen') is False, 'standby desktop must close WebView')
    roles = set(metadata['processRoles'])
    role_sets = {'server-tui': {'server', 'tui', 'pty-helper', 'terminal-worker'},
                 'native-desktop': {'desktop', 'desktop-core', 'desktop-ui', 'media-helper'},
                 'product-total': {'server', 'tui', 'pty-helper', 'terminal-worker', 'desktop', 'desktop-core',
                                   'desktop-ui', 'media-helper', 'extension-node', 'extension-native',
                                   'voice-python', 'webview', 'web-browser'}}
    require(roles <= role_sets[record['targetGroup']], 'role excluded from target group')
    if record['targetGroup'] == 'server-tui':
        require({'server', 'tui'} <= roles, 'server and TUI roles required')
    elif record['targetGroup'] == 'native-desktop':
        require('desktop' in roles or {'desktop-core', 'desktop-ui'} <= roles, 'desktop role required')
    else:
        require('server' in roles, 'product server role required')
    if record['scenario'] == 'startup':
        require(record.get('temperature') in ['cold', 'warm'], 'startup cold/warm marker')
    elif record['scenario'] == 'latency':
        require(isinstance(record.get('operation'), str) and bool(record['operation']), 'latency operation')
    trials = record['trials']; require(isinstance(trials, list), 'trials')
    scenario = record['scenario']
    required_count = 30 if scenario in ['startup', 'latency'] else 3
    require(len(trials) == required_count, 'all trials including failures must be retained')
    failures = 0; values = []
    for index, trial in enumerate(trials):
        require(isinstance(trial, dict), 'trial must be an object')
        require(type(trial.get('index')) is int and trial.get('index') == index, 'trial order/index')
        require('failure' in trial and isinstance(trial.get('noise'), list) and all(isinstance(n, str) for n in trial['noise']), 'failure/noise records required')
        require(trial['failure'] is None or isinstance(trial['failure'], str) and bool(trial['failure']), 'failure shape')
        if trial['failure'] is not None:
            failures += 1; continue
        if scenario in ['startup', 'latency']:
            finite(trial['milliseconds'], 'timing milliseconds'); values.append(trial['milliseconds'])
            continue
        samples = trial['samples']; require(isinstance(samples, list) and bool(samples), 'raw samples required')
        require(trial.get('sampleIntervalMs') == conditions['idle']['sampleIntervalMs'], 'nominal sample interval')
        last = 0
        for sample_index, sample in enumerate(samples):
            require(isinstance(sample, dict), 'sample must be an object')
            finite(sample['elapsedMs'], 'sample elapsed')
            tolerance = conditions['idle']['schedulingToleranceMs']
            require(abs((sample['elapsedMs'] - last) - 1000) <= tolerance, 'sampling interval outside tolerance')
            require(abs(sample['elapsedMs'] - (sample_index+1)*1000) <= tolerance, 'sampling phase drift')
            last = sample['elapsedMs']
            finite(sample['memoryBytes'], 'memory bytes'); finite(sample['cpuPercent'], 'CPU percent')
        if scenario == 'idle':
            require(trial.get('warmupSeconds') == conditions['idle']['warmupSeconds'], 'exact warmup required')
            require(len(samples) == 180 and 180000 <= last <= 180000+tolerance, 'idle sampling duration/count')
        elif scenario == 'load':
            require(trial.get('inputBytes') == SIZE and trial.get('bytesPerSecond') == 65536 and trial.get('drained') is True, 'load bytes/rate/drain')
            require(record.get('corpusSha256') == conditions['corpus']['sha256'], 'wrong corpus')
            for key in ['inputStartMs', 'inputEndMs', 'drainedAtMs']:
                finite(trial[key], key)
            require(trial['inputStartMs'] <= tolerance, 'input must start with the measurement window')
            duration = trial['inputEndMs'] - trial['inputStartMs']
            require(16000 <= duration <= 16000+tolerance, 'replay duration/rate mismatch')
            require(trial['drainedAtMs'] >= trial['inputEndMs'], 'drain must follow replay')
            require(0 <= last - trial['drainedAtMs'] <= 1000+tolerance, 'samples must cover drain without extra idle')
        else:
            require(len(samples) >= 1800 and last >= 1800000, 'stability duration/count')
            require(trial.get('workloadId') == 'ansi-loop-v1', 'stability constant workload required')
            require(record.get('corpusSha256') == conditions['corpus']['sha256'], 'stability corpus')
            require(trial.get('inputBytes') == 1800*65536 and trial.get('bytesPerSecond') == 65536 and trial.get('drained') is True, 'stability bytes/rate/drain')
            for key in ['inputStartMs', 'inputEndMs', 'drainedAtMs']:
                finite(trial[key], key)
            require(trial['inputStartMs'] <= tolerance, 'stability input start')
            duration = trial['inputEndMs'] - trial['inputStartMs']
            require(1800000 <= duration <= 1800000+tolerance, 'stability input duration')
            require(trial['drainedAtMs'] >= trial['inputEndMs'], 'stability drain must follow input')
            require(0 <= last - trial['drainedAtMs'] <= 1000+tolerance, 'stability sampling must cover drain')
            require(sum(sample['elapsedMs'] <= trial['inputEndMs']+tolerance for sample in samples) >= 1800, 'stability load samples')
    result = {'validRecord': True, 'eligibleRecord': not failures and not record['synthetic'] and metadata['platform'] != 'macos', 'failures': failures,
              'synthetic': record['synthetic'], 'formalResult': 'not-compared', 'collectorLimitations': ['macOS PSS collector is unverified'] if metadata['platform'] == 'macos' else []}
    if values and not failures:
        result['medianMs'] = statistics.median(values)
        result['p95Ms'] = sorted(values)[math.ceil(0.95 * len(values))-1]
    return result

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='command', required=True)
    generate = sub.add_parser('generate'); generate.add_argument('output'); generate.add_argument('--check', action='store_true')
    check = sub.add_parser('validate'); check.add_argument('manifest'); check.add_argument('--conditions', default='fixtures/perf/conditions.json')
    args = parser.parse_args()
    try:
        if args.command == 'generate':
            root = Path(args.output); outputs = {'conditions.json': (json.dumps(protocol(), ensure_ascii=False, indent=2)+'\n').encode(), 'ansi-load.bin': ansi_corpus()}
            if args.check:
                for name, data in outputs.items(): require((root / name).read_bytes() == data, 'regeneration differs: '+name)
            else:
                root.mkdir(parents=True, exist_ok=True)
                for name, data in outputs.items(): (root / name).write_bytes(data)
            print('performance protocol/corpus: '+('regeneration matches' if args.check else 'prepared; formal comparison not run'))
            return 0
        conditions = json.loads(Path(args.conditions).read_text()); require(conditions == protocol(), 'conditions differ from approved protocol inputs')
        record = json.loads(Path(args.manifest).read_text()); result = validate(record, conditions)
        print(json.dumps(result, ensure_ascii=False, indent=2))
        return 0 if result['eligibleRecord'] else 3
    except (ValueError, KeyError, TypeError, OSError) as error:
        print('performance record rejected: '+str(error), file=sys.stderr); return 2

if __name__ == '__main__':
    raise SystemExit(main())
