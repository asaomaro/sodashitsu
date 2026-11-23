"""Checks for fresh snapshot framing and the physical receive boundary."""
import json
import struct
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import linux_tab_snapshot as snapshot


PANE = "819c0386-c609-4855-8789-25917e7d0f40"
RUN = "36f922bd-9462-41a6-9416-32fb145fc04f"
DIMENSIONS = (132, 2)


def begin():
    return {"event": "terminal_begin", "pane_id": PANE, "run_id": RUN, "sequence": "1",
            "base_sequence": None, "alternate_active": False, "cols": 132, "rows": 2,
            "normal": {"history": 0, "cursor": [6, 0], "lines": ["first", "empty"]},
            "alternate": {"history": 0, "cursor": [0, 0], "lines": ["a1", "a2"]},
            "cursor": {"visible": True}}


def rows():
    return {"event": "terminal_rows", "pane_id": PANE, "run_id": RUN, "sequence": "1",
            "rows": [{"key": "first", "text": "P0100 "}, {"key": "empty", "text": ""},
                     {"key": "a1", "text": ""}, {"key": "a2", "text": ""}]}


def commit():
    return {"event": "terminal_commit", "pane_id": PANE, "run_id": RUN, "sequence": "1",
            "exit": None, "error": None}


def text(message):
    return 1, json.dumps(message).encode()


class Wire:
    def __init__(self, *frames):
        self.frames = iter(frames)
        self.writes = []

    def send(self, opcode, data):
        self.writes.append((opcode, data))

    def frame(self):
        return next(self.frames)


class Snapshot(unittest.TestCase):
    def test_reference_measurement_stops_on_snapshot_before_rpc_reply(self):
        binary = bytes((2, len(PANE))) + PANE.encode() + struct.pack("<HH", *DIMENSIONS) + b"data"
        stream = Wire((2, binary), text({"id": "100", "result": {"cols": 132, "rows": 2}}))
        with patch.object(snapshot, "monotonic_ns", side_effect=[100, 140, 300]):
            timing, _, raw, _ = snapshot.receive(SimpleNamespace(reference=True, stream=stream), 100, PANE, None)
        self.assertEqual(timing["receivedAtNs"], 140)
        self.assertEqual(timing["frames"], 1)
        self.assertEqual(snapshot.node_snapshot(raw[0], PANE, DIMENSIONS), b"data")
        for bad in [binary[:30], binary.replace(PANE.encode(), RUN.encode()), bytes((1,)) + binary[1:]]:
            with self.assertRaises(ValueError):
                snapshot.node_snapshot(bad, PANE, DIMENSIONS)

    def test_native_stops_at_commit_and_proves_new_buffer_and_exact_rows(self):
        stream = Wire(text({"id": 101, "result": {"subscribed": True}}),
                      text(begin()), text(rows()), text(commit()))
        with patch.object(snapshot, "monotonic_ns", side_effect=[100, 130, 190, 220, 240]):
            timing, _, _, parts = snapshot.receive(SimpleNamespace(reference=False, stream=stream), 101, PANE, RUN)
        self.assertEqual(timing["receivedAtNs"], 240)
        self.assertEqual(timing["frames"], 3)
        sequence, value = snapshot.native_snapshot(parts, PANE, RUN, DIMENSIONS)
        self.assertEqual(sequence, "1")
        self.assertEqual(value["lines"], ["P0100", ""])
        for change in [
            [dict(begin(), base_sequence="1"), rows(), commit()],
            [begin(), dict(rows(), run_id=PANE), commit()],
            [begin(), dict(rows(), rows=[rows()["rows"][0]]), commit()],
            [begin(), commit(), rows()],
        ]:
            with self.assertRaises(ValueError):
                snapshot.native_snapshot(change, PANE, RUN, DIMENSIONS)

    def test_native_ack_and_unsubscribe_only_follow_complete_sample(self):
        stream = Wire(text({"id": 102, "result": {"unsubscribed": True}}))
        snapshot.unsubscribe(SimpleNamespace(reference=False, stream=stream), 102, PANE, RUN, "1")
        self.assertEqual([json.loads(data)["method"] for _, data in stream.writes],
                         ["pane_ack", "pane_unsubscribe"])
        self.assertEqual(json.loads(stream.writes[1][1])["params"], {"pane_id": PANE})


if __name__ == "__main__":
    unittest.main()
