import sys
from pathlib import Path
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))

from smoke_terminal_tab import INNER
from pty_input_latency import typing_marker, with_input_latency


class TypingFixture(unittest.TestCase):
    def test_each_adjacent_marker_forces_new_cells_without_collisions(self):
        markers = [typing_marker(sequence) for sequence in range(1, 34)]
        self.assertEqual(len(set(markers)), len(markers))
        for first, second in zip(markers, markers[1:]):
            self.assertTrue(all(old != new for old, new in zip(first, second)))

    def test_input_fixture_keeps_recording_inner_keys(self):
        program = with_input_latency(INNER)
        compile(program, "<synthetic-inner-terminal>", "exec")
        self.assertIn("    os.write(fd, data)", program)
        self.assertIn('Path.cwd().name.endswith("00")', program)


if __name__ == "__main__":
    unittest.main()
