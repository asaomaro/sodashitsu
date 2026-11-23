from contextlib import contextmanager
import json
from pathlib import Path
from types import SimpleNamespace
from unittest import TestCase
from unittest.mock import patch
from uuid import UUID

from linux_tab_rpc import request, take_rpc_group, topology


PROJECTS = tuple(map(Path, ("/private/p0", "/private/p1")))
WORKSPACE, TAB, ONE, TWO = (str(UUID(int=value)) for value in range(1, 5))


def rust_layout():
    return {"schema_version": 1, "snapshot": {
        "workspaces": [{
            "id": WORKSPACE, "cwd": str(PROJECTS[0]), "active_tab_id": TAB, "tabs": [{
                "id": TAB, "focused_pane_id": ONE, "zoomed_pane_id": None,
                "panes": [
                    {"id": pane, "content": {"kind": "terminal", "cwd": str(cwd)}}
                    for pane, cwd in zip((ONE, TWO), PROJECTS, strict=True)
                ],
                "layout": {"kind": "split", "direction": "right", "ratio": .5,
                           "first": {"kind": "pane", "pane_id": ONE},
                           "second": {"kind": "pane", "pane_id": TWO}},
            }],
        }],
        "focus": {"workspace_id": WORKSPACE, "tab_id": TAB, "pane_id": ONE},
    }}


def node_layout():
    return {"clientId": "fixture", "snapshot": {
        "protocol": 1,
        "workspaces": [{"id": WORKSPACE, "cwd": str(PROJECTS[0]), "activeTabId": TAB, "tabIds": [TAB]}],
        "tabs": [{"id": TAB, "workspaceId": WORKSPACE, "focusedPaneId": ONE, "zoomedPaneId": None,
                  "layout": {"type": "split", "dir": "right", "ratio": .5,
                             "a": {"type": "pane", "paneId": ONE},
                             "b": {"type": "pane", "paneId": TWO}}}],
        "panes": [{"id": pane, "cwd": str(cwd), "status": "running", "tabId": TAB}
                  for pane, cwd in zip((ONE, TWO), PROJECTS, strict=True)],
        "focus": {"workspaceId": WORKSPACE, "tabId": TAB, "paneId": ONE},
    }}


class Stream:
    def __init__(self, messages):
        self.messages = iter(messages)
        self.sent = []

    def frame(self):
        return next(self.messages)

    def send(self, opcode, data):
        self.sent.append((opcode, data))


class LayoutRpc(TestCase):
    def test_management_shapes_match_but_duplicates_and_omissions_fail(self):
        node = node_layout()
        rust = rust_layout()
        self.assertEqual(topology(node, True, PROJECTS)[0], topology(rust, False, PROJECTS)[0])
        node["snapshot"]["tabs"][0]["layout"]["b"]["paneId"] = ONE
        with self.assertRaisesRegex(ValueError, "unexpected pane"):
            topology(node, True, PROJECTS)
        workspace = rust["snapshot"]["workspaces"][0]
        workspace["tabs"][0]["layout"] = {"kind": "pane", "pane_id": ONE}
        with self.assertRaisesRegex(ValueError, "omitted a pane"):
            topology(rust, False, PROJECTS)

    def test_only_the_full_correlated_frame_finishes_the_timing(self):
        stream = Stream([(9, b"x"), (1, b'{"event":"state_changed"}'),
                         (1, b'{"id":7,"result":{"fixture":true}}')])
        link = SimpleNamespace(reference=False, stream=stream)
        with patch("linux_tab_rpc.monotonic_ns", side_effect=(1_000_000, 2_000_000, 3_000_000, 4_000_000)):
            sample, result = request(link, 7)
        self.assertEqual(json.loads(stream.sent[0][1]), {"id": 7, "method": "state_read"})
        self.assertEqual(stream.sent[1], (10, b"x"))
        self.assertEqual((sample["milliseconds"], sample["ignoredEvents"]), (3, 2))
        self.assertEqual(result, {"fixture": True})
        link.stream = Stream([(1, b'{"id":7,"result":{}}')])
        link.reference = True
        with self.assertRaisesRegex(ValueError, "different request"):
            request(link, 7)

    def test_a_topology_failure_is_attached_to_the_observed_sample(self):
        @contextmanager
        def observed(*_args):
            yield SimpleNamespace(roles={}, reference=False, projects=PROJECTS)

        responses = [rust_layout() for _ in range(5)]
        responses[3]["snapshot"]["focus"]["pane_id"] = TWO
        samples = [({"sentAtNs": serial, "failure": None}, result)
                   for serial, result in enumerate(responses)]
        with (patch("linux_tab_rpc.request", side_effect=samples),
              patch("linux_tab_rpc.sleep")):
            group = take_rpc_group(None, {}, 2, 3, observe=observed)
        self.assertEqual(len(group["warmup"]), 3)
        self.assertEqual(len(group["samples"]), 3)
        self.assertEqual(group["samples"][0]["failure"], group["failure"])
        self.assertIn("not run", group["samples"][1]["failure"])
