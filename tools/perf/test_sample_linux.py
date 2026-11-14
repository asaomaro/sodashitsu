#!/usr/bin/env python3
import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('sample_linux', Path(__file__).with_name('sample_linux.py'))
p = importlib.util.module_from_spec(spec); spec.loader.exec_module(p)

class FakeClock:
    def __init__(self): self.value = 0.0
    def now(self): return self.value
    def sleep(self, delay): self.value += delay

class SamplerTests(unittest.TestCase):
    def stat(self, ticks=10, started=55):
        tail = ['S'] + ['0']*25
        tail[11], tail[12], tail[19] = str(ticks), '2', str(started)
        return '7 (name with spaces and ) parens) '+' '.join(tail)
    def test_stat_fields_and_memory_units(self):
        self.assertEqual(p.parse_stat(self.stat()), (12, 55))
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp); d = root / '7'; d.mkdir()
            (d/'stat').write_text(self.stat()); (d/'smaps_rollup').write_text('Rss: 10 kB\nPss: 6 kB\n')
            result = p.snapshot([7], root)[7]
            self.assertEqual((result['pss'], result['rss']), (6144, 10240))
    def snapshots(self, identities, ticks):
        iterator = iter(zip(identities, ticks))
        def read(pids):
            identity, cpu = next(iterator)
            return {pid: {'ticks': cpu, 'startTime': identity, 'pss': 4096, 'rss': 8192} for pid in pids}
        return read
    def test_cpu_one_core_scale_and_group_sums(self):
        clock = FakeClock()
        result = p.collect([7, 8], count=2, interval=1, warmup=0,
                           reader=self.snapshots([55]*4, [0, 0, 50, 100]),
                           clock=clock.now, sleep=clock.sleep, ticks_per_second=100)
        self.assertIsNone(result['trial']['failure'])
        self.assertEqual([s['cpuPercent'] for s in result['trial']['samples']], [100, 100])
        self.assertEqual(result['trial']['samples'][0]['memoryBytes'], 8192)
    def test_pid_reuse_fails_and_keeps_previous_samples(self):
        clock = FakeClock()
        result = p.collect([7], count=2, warmup=0, reader=self.snapshots([55,55,55,99], [0,0,50,0]),
                           clock=clock.now, sleep=clock.sleep, ticks_per_second=100)
        self.assertIn('identity changed', result['trial']['failure'])
        self.assertEqual(len(result['trial']['samples']), 1)
    def test_read_cost_does_not_accumulate_sampling_drift(self):
        clock = FakeClock()
        base = self.snapshots([55]*4, [0,0,0,0])
        def read(pids):
            clock.value += 0.1
            return base(pids)
        result = p.collect([7], count=2, warmup=0, reader=read, clock=clock.now, sleep=clock.sleep, ticks_per_second=100)
        self.assertIsNone(result['trial']['failure'])
        elapsed = [s['elapsedMs'] for s in result['trial']['samples']]
        self.assertAlmostEqual(elapsed[0], 1100); self.assertAlmostEqual(elapsed[1], 2100)
    def test_duplicates_and_bad_schedules_rejected(self):
        for kwargs in [{'pids':[7,7]}, {'pids':[]}, {'pids':[7],'interval':float('nan')}, {'pids':[7],'warmup':-1}]:
            with self.assertRaises(ValueError): p.collect(**kwargs)

if __name__ == '__main__': unittest.main()
