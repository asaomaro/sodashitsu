import os
import pty
from select import select
import tty
import unittest

from pty_load import BLOCK_BYTES, END, FINAL_PAINT, SYNC_END, SYNC_START, replay, watch_output


class LoadReplay(unittest.TestCase):
    def test_bytes_and_timing_include_partially_written_blocks(self):
        data = bytes(range(256)) * 31
        recorded = bytearray()
        report = {}
        now = 0

        def sleep(seconds):
            nonlocal now
            now += round(seconds * 1_000_000_000)

        def partial(remaining):
            part = remaining[:347]
            recorded.extend(part)
            return len(part)

        replay(data, BLOCK_BYTES, partial, report, clock=lambda: now, sleep=sleep)
        self.assertEqual(bytes(recorded), data + FINAL_PAINT)
        self.assertEqual(report["inputStartNs"], 0)
        self.assertEqual(report["inputEndNs"], len(data) * 1_000_000_000 // BLOCK_BYTES)
        self.assertEqual(sum(item["bytes"] for item in report["blocks"]), len(data))
        self.assertEqual(report["blocks"][0]["writtenAtNs"], 1_000_000_000)

    def test_repeated_corpus_wraps_and_keeps_a_final_partial_block(self):
        corpus = b"A" * BLOCK_BYTES + b"B" * BLOCK_BYTES
        output = bytearray()
        report = {}
        now = 0

        def sleep(seconds):
            nonlocal now
            now += round(seconds * 1_000_000_000)

        def write(data):
            output.extend(data)
            return len(data)

        replay(corpus, BLOCK_BYTES, write, report, clock=lambda: now, sleep=sleep,
               output_bytes=3 * BLOCK_BYTES + 100)
        self.assertEqual(output, corpus + b"A" * BLOCK_BYTES + b"B" * 100 + FINAL_PAINT)
        self.assertEqual([block["bytes"] for block in report["blocks"]], [BLOCK_BYTES] * 3 + [100])
        self.assertEqual(report["inputEndNs"], (3 * BLOCK_BYTES + 100) * 1_000_000_000 // BLOCK_BYTES)

    def test_split_end_marker_must_come_from_the_outer_pty(self):
        master, slave = pty.openpty()
        try:
            tty.setraw(slave)
            with watch_output(master) as drain:
                os.write(slave, SYNC_START + b"ANSI " + END[:3])
                self.assertIsNone(drain.marker_at)
                os.write(slave, b"\x1b[1;6H" + END[3:] + SYNC_END)
                for _ in range(100):
                    if drain.marker_at is not None:
                        break
                    select([], [], [], .01)
                self.assertIsNotNone(drain.marker_at)
                self.assertIsNone(drain.failure)
        finally:
            os.close(slave)
            os.close(master)


if __name__ == "__main__":
    unittest.main()
