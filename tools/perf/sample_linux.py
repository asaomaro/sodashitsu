#!/usr/bin/env python3
"""Read explicit Linux PIDs; records raw PSS/RSS/CPU without reading argv or environment."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import sys
import time

class SampleError(ValueError):
    pass

def parse_stat(text):
    tail = text.rsplit(')', 1)[1].split()
    if len(tail) < 20 or tail[0] in ['Z', 'X']:
        raise SampleError('target exited or stat invalid')
    ticks, started = int(tail[11]) + int(tail[12]), int(tail[19])
    if ticks < 0 or started < 0:
        raise SampleError('invalid CPU counters')
    return ticks, started

def snapshot(pids, proc=Path('/proc')):
    result = {}
    for pid in pids:
        directory = proc / str(pid)
        ticks, started = parse_stat((directory / 'stat').read_text())
        text = (directory / 'smaps_rollup').read_text()
        values = {}
        for name in ['Pss', 'Rss']:
            found = re.search(r'^'+name+r':\s+(\d+)\s+kB\s*$', text, re.M)
            if not found:
                raise SampleError('required memory counters missing')
            values[name] = int(found[1]) * 1024
        # A second identity check detects PID reuse across separate proc reads.
        _, after = parse_stat((directory / 'stat').read_text())
        if after != started:
            raise SampleError('target identity changed')
        result[pid] = {'ticks': ticks, 'startTime': started, 'pss': values['Pss'], 'rss': values['Rss']}
    return result

def collect(pids, count=180, interval=1.0, warmup=60.0, index=0,
            reader=snapshot, clock=time.monotonic, sleep=time.sleep, ticks_per_second=None,
            begin=None, stop_when=None):
    if not pids or len(set(pids)) != len(pids) or any(type(pid) is not int or pid <= 0 for pid in pids):
        raise ValueError('distinct positive PIDs required')
    if type(count) is not int or count < 1 or not math.isfinite(interval) or interval <= 0 or not math.isfinite(warmup) or warmup < 0:
        raise ValueError('invalid sampling schedule')
    hz = ticks_per_second if ticks_per_second is not None else os.sysconf('SC_CLK_TCK')
    if type(hz) is not int or hz <= 0:
        raise ValueError('invalid clock tick frequency')
    trial = {'index': index, 'warmupSeconds': warmup, 'sampleIntervalMs': interval*1000,
             'failure': None, 'noise': [], 'samples': []}
    identities = {}
    try:
        initial = reader(pids); identities = {pid: initial[pid]['startTime'] for pid in pids}
        sleep(warmup)
        previous = reader(pids); previous_time = start = clock()
        for pid in pids:
            if previous[pid]['startTime'] != identities[pid]:
                raise SampleError('target identity changed during warmup')
        if begin is not None:
            begin(start)
        for sample_index in range(count):
            sleep(max(0, start + (sample_index+1)*interval - clock()))
            current = reader(pids); now = clock()
            if now <= previous_time:
                raise SampleError('sampling clock did not advance')
            delta = 0
            for pid in pids:
                if current[pid]['startTime'] != identities[pid]:
                    raise SampleError('target identity changed during sampling')
                change = current[pid]['ticks'] - previous[pid]['ticks']
                if change < 0:
                    raise SampleError('CPU counter decreased')
                delta += change
            trial['samples'].append({'elapsedMs': (now-start)*1000,
                                     'memoryBytes': sum(v['pss'] for v in current.values()),
                                     'rssBytes': sum(v['rss'] for v in current.values()),
                                     'cpuPercent': delta / hz / (now-previous_time)*100})
            previous, previous_time = current, now
            if stop_when is not None and stop_when(now):
                break
    except (OSError, ValueError, KeyError, IndexError) as error:
        trial['failure'] = str(error) if isinstance(error, SampleError) else 'target unavailable or proc data invalid'
    return {'schemaVersion': 1, 'kind': 'collector-fragment; not a formal result',
            'collectorSha256': hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
            'pids': pids, 'startTimes': identities, 'memoryMetric': 'pss', 'memoryUnit': 'bytes',
            'cpuUnit': 'one-core-percent', 'clockTicksPerSecond': hz, 'trial': trial}

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--pid', type=int, action='append', required=True)
    parser.add_argument('--count', type=int, default=180); parser.add_argument('--interval', type=float, default=1)
    parser.add_argument('--warmup', type=float, default=60); parser.add_argument('--index', type=int, default=0)
    parser.add_argument('--out', required=True); args = parser.parse_args()
    if sys.platform != 'linux':
        raise SystemExit('Linux proc collector is unavailable')
    try:
        result = collect(args.pid, args.count, args.interval, args.warmup, args.index)
    except ValueError as error:
        raise SystemExit(str(error)) from error
    path = Path(args.out); path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(result, indent=2)+'\n')
    print('collector fragment saved; formal comparison not run')
    return 3 if result['trial']['failure'] else 0

if __name__ == '__main__': raise SystemExit(main())
