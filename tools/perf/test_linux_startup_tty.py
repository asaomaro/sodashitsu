from pathlib import Path
import os
import pty
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from linux_startup_tty import (
    TimedOuter, marker, marker_points, observe_input, receipt_name, size_name,
    startup_program, validate_receipts, viewport_reader,
)
from smoke_terminal_tab import INNER
from smoke_terminal_viewer import resize


class StartupTtyTests(unittest.TestCase):
    def test_timestamp_is_from_the_first_physical_read_covering_complete_marker(self):
        trace = TimedOuter(-1)
        with patch("linux_startup_tty.time.monotonic_ns", side_effect=(5, 9, 13)):
            trace.record(b"one P0100")
            trace.record(b"AAT two")
            trace.record(b"later")
        end = trace.until(b"P0100AAT")
        self.assertEqual(trace.capture(end), (b"one P0100AAT two", 9))
        self.assertRaises(ValueError, trace.capture, 99)

    def test_actual_outer_pty_key_and_distinct_record_for_each_new_process(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            project = root / "p0100"
            project.mkdir()
            program = root / "inner"
            program.write_text(startup_program(INNER))
            program.chmod(0o700)
            for stamp in ("ZZ", "A0"):
                (root / "startup-generation").write_text(stamp)
                master, slave = pty.openpty()
                try:
                    resize(slave, 132, 43)
                    with subprocess.Popen(
                        [program], stdin=slave, stdout=slave, stderr=slave, cwd=project,
                    ) as process:
                        try:
                            measured = observe_input(TimedOuter(master), (project,), stamp)
                            self.assertIn(marker(project, stamp), measured.ready_screen)
                            self.assertIn(marker(project, stamp, response=True), measured.reply_screen)
                            self.assertTrue(all(a != b for a, b in zip(
                                marker(project, stamp), marker(project, stamp, response=True), strict=True,
                            )))
                            self.assertLessEqual(measured.ready_ns, measured.key_ns)
                            self.assertLessEqual(measured.key_ns, measured.reply_ns)
                            self.assertEqual(validate_receipts((project,), stamp, (132, 43)), [["132x43"]])
                        finally:
                            process.terminate()
                            process.wait(timeout=5)
                finally:
                    os.close(master)
                    os.close(slave)
            for name in (receipt_name, size_name):
                self.assertNotEqual(name("ZZ"), name("A0"))
                self.assertTrue(all((project / name(stamp)).is_file() for stamp in ("ZZ", "A0")))
            self.assertRaises(ValueError, receipt_name, "../")

    def test_final_display_validation_rejects_an_old_missing_or_duplicated_marker(self):
        first = Path("p0900")
        second = Path("p0901")
        markers = [marker(first, "AA"), marker(second, "AA")]
        for lines, valid in [
            (["P0900AAT    P0901AAT"], True),
            (["P0900ZZT    P0901AAT"], False),
            (["P0900AAT    P0901AAT", "P0901AAT"], False),
        ]:
            with self.subTest(lines=lines):
                def decode(_view, _dimensions):
                    return {"active": "alternate", "lines": lines}
                if valid:
                    self.assertEqual(
                        marker_points(b"", markers, decode=decode, dimensions=(132, 43)),
                        [(0, 0), (0, 12)],
                    )
                else:
                    with self.assertRaises(ValueError):
                        marker_points(b"", markers, decode=decode, dimensions=(132, 43))

    def test_streaming_viewport_reassembles_delta_cells_without_replaying_the_prefix(self):
        trace = TimedOuter(-1)
        with viewport_reader((132, 43)) as reader:
            trace.record(b"\x1b[?1049h\x1b[2;10HP0900AAT")
            self.assertEqual(reader.observe(trace, ["P0900AAT", "P0900AAR"]), ("alternate", [1, 0]))
            trace.record(b"\x1b[2;17HR")
            self.assertEqual(reader.observe(trace, ["P0900AAT", "P0900AAR"]), ("alternate", [0, 1]))
            self.assertEqual(reader.observe(trace, ["P0900AAR"]), ("alternate", [1]))
            trace.record(b"\x1b[?1049l")
            self.assertEqual(reader.observe(trace, ["P0900AAR"]), ("normal", [0]))


if __name__ == "__main__":
    unittest.main()
