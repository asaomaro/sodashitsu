"""Measure an authenticated layout RPC over the direct management connection."""
from hashlib import sha256
import json
from math import isfinite
import subprocess
from time import monotonic_ns, sleep
from uuid import UUID

from linux_tab_idle import utc_now


OPERATION = "management-layout-request-to-reply"
WARMUP_REQUESTS = 3
INTERVAL_NS = 80_000_000
FRAME_LIMIT = 128


def identity(value):
    if str(UUID(value)) != value:
        raise ValueError("invalid layout identity")
    return value


def topology(result, reference, projects):
    snapshot = result["snapshot"]
    [workspace] = snapshot["workspaces"]
    if reference:
        if snapshot["protocol"] != 1:
            raise ValueError("incorrect Node protocol")
        [tab] = snapshot["tabs"]
        panes = snapshot["panes"]
        if workspace["tabIds"] != [tab["id"]] or tab["workspaceId"] != workspace["id"]:
            raise ValueError("the observed tab is outside the workspace")
        if any(pane["tabId"] != tab["id"] or pane["status"] != "running" or pane.get("virtual")
               for pane in panes):
            raise ValueError("the reply included an unexpected terminal")
        focus_fields = ("workspaceId", "tabId", "paneId")
        active, focused, zoom = (workspace["activeTabId"], tab["focusedPaneId"], tab["zoomedPaneId"])
        directories = {identity(pane["id"]): pane["cwd"] for pane in panes}
        fields = {"kind": "type", "pane": "paneId", "direction": "dir", "first": "a", "second": "b"}
    else:
        if result["schema_version"] != 1:
            raise ValueError("incorrect Rust protocol")
        [tab] = workspace["tabs"]
        panes = tab["panes"]
        if any(pane["content"]["kind"] != "terminal" for pane in panes):
            raise ValueError("the reply included an unexpected terminal")
        focus_fields = ("workspace_id", "tab_id", "pane_id")
        active, focused, zoom = (workspace["active_tab_id"], tab["focused_pane_id"], tab["zoomed_pane_id"])
        directories = {identity(pane["id"]): pane["content"]["cwd"] for pane in panes}
        fields = {"kind": "kind", "pane": "pane_id", "direction": "direction",
                  "first": "first", "second": "second"}
    expected = {str(project): project.name for project in projects}
    focus = tuple(snapshot["focus"][name] for name in focus_fields)
    stable_ids = identity(workspace["id"]), identity(tab["id"]), identity(focused)
    if (focus != stable_ids or active != tab["id"] or zoom is not None or focused not in directories
            or len(directories) != len(panes) or len(directories) != len(expected)
            or set(directories.values()) != set(expected) or workspace["cwd"] not in expected):
        raise ValueError("unexpected workspaces, panes or focus in the reply")
    seen = set()

    def walk(node):
        kind = node[fields["kind"]]
        if kind == "pane":
            pane = node[fields["pane"]]
            if pane in seen or pane not in directories:
                raise ValueError("the layout referenced an unexpected pane")
            seen.add(pane)
            return expected[directories[pane]]
        direction = node[fields["direction"]]
        ratio = node["ratio"]
        if kind != "split" or direction not in ("right", "down") or not isfinite(ratio) or not 0 < ratio < 1:
            raise ValueError("unexpected split geometry")
        return [direction, ratio, walk(node[fields["first"]]), walk(node[fields["second"]])]

    layout = walk(tab["layout"])
    if seen != set(directories):
        raise ValueError("the returned layout omitted a pane")
    shape = [expected[workspace["cwd"]], expected[directories[focused]], layout]
    return shape, [stable_ids, sorted(directories.items()), tab["layout"], result.get("clientId")]


def request(link, serial):
    reqid = str(serial) if link.reference else serial
    spec = ({"method": "client.hello", "params": {"protocol": 1, "kind": "desktop"}}
            if link.reference else {"method": "state_read"})
    message = json.dumps({"id": reqid, **spec}, separators=(",", ":")).encode()
    sent = monotonic_ns()
    link.stream.send(1, message)
    for ignored in range(FRAME_LIMIT):
        opcode, frame = link.stream.frame()
        read = monotonic_ns()
        if opcode == 9:
            link.stream.send(10, frame)
            continue
        if opcode != 1:
            raise ValueError("unexpected management frame")
        reply = json.loads(frame)
        if "id" not in reply:
            if "event" not in reply:
                raise ValueError("unidentified management frame")
            continue
        if type(reply["id"]) is not type(reqid) or reply["id"] != reqid or "error" in reply:
            raise ValueError("management RPC returned a different request or failed")
        return ({"requestId": reqid, "replyId": reply["id"], "sentAtNs": sent,
                 "receivedAtNs": read, "milliseconds": (read - sent) / 1_000_000,
                 "bytes": len(frame), "ignoredEvents": ignored, "failure": None, "noise": []},
                reply["result"])
    raise ValueError("management RPC exceeded the available event window")


def take_rpc_group(binary, settings, panes, count, *, observe):
    entry = {"panes": panes, "round": 1, "startedAt": utc_now(), "failure": None,
             "warmup": [], "samples": []}
    stage = "prepare"
    validating = None
    try:
        with observe(binary, panes, settings) as link:
            entry["roles"] = link.roles
            stage = "management RPC"
            earlier = None
            last_sent = 0
            for index in range(-WARMUP_REQUESTS, count):
                sleep(max(0, last_sent + INTERVAL_NS - monotonic_ns()) / 1_000_000_000)
                timing, reply = request(link, index + WARMUP_REQUESTS + 1)
                timing["index"] = index if index >= 0 else index + WARMUP_REQUESTS
                group = entry["samples"] if index >= 0 else entry["warmup"]
                group.append(timing)
                validating = timing
                last_sent = timing["sentAtNs"]
                shape, ids = topology(reply, link.reference, link.projects)
                if earlier is None:
                    earlier = shape, ids
                    entry["topology"] = shape
                    encoded_ids = json.dumps(ids, sort_keys=True, separators=(",", ":"))
                    entry["layoutIdentitySha256"] = sha256(encoded_ids.encode()).hexdigest()
                if earlier != (shape, ids):
                    raise ValueError("management layout changed during measurement")
                validating = None
            stage = "restore"
    except (OSError, ValueError, KeyError, TypeError, AssertionError, subprocess.SubprocessError) as error:
        entry["failure"] = f"{stage}: {str(error) or type(error).__name__}"
        if validating is not None:
            validating["failure"] = entry["failure"]
        samples = entry["samples"]
        if len(samples) == count and samples[-1]["failure"] is None:
            samples[-1]["failure"] = entry["failure"]
        while len(samples) < count:
            samples.append({"index": len(samples), "failure": "failed or not run after " + entry["failure"], "noise": []})
    entry["finishedAt"] = utc_now()
    return entry
