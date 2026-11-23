"""Time one new snapshot for the fixed first pane through a direct management WS."""
from hashlib import sha256
import json
import subprocess
from struct import unpack_from
from time import monotonic_ns, sleep

from linux_tab_idle import utc_now
from linux_tab_rpc import FRAME_LIMIT, identity, request, topology
from smoke_terminal_viewer import screen


OPERATION = "management-initial-terminal-snapshot-to-complete-receive"
WARMUP_SNAPSHOTS = 3
# Every trial makes two ordinary requests. Keep both sides below the
# native 20/s ceiling, including the initial topology read.
INTERVAL_NS = 125_000_000


def command(stream, serial, method, params):
    stream.send(1, json.dumps({"id": serial, "method": method, "params": params},
                              separators=(",", ":")).encode())


def target(link):
    initial_timing, reply = request(link, 11)
    shape, _ = topology(reply, link.reference, link.projects)
    snapshot = reply["snapshot"]
    project = link.projects[0]
    observed = ([(pane["id"], pane["cwd"]) for pane in snapshot["panes"]] if link.reference else
                [(pane["id"], pane["content"]["cwd"])
                 for tab in snapshot["workspaces"][0]["tabs"] for pane in tab["panes"]])
    [pane] = [identity(pane) for pane, directory in observed if directory == str(project)]
    run = None if link.reference else identity(link.runs[pane])
    return pane, run, project.name.upper(), shape, initial_timing


def node_snapshot(frame, pane, dimensions):
    identifier = pane.encode("ascii")
    header = 2 + len(identifier)
    if (len(frame) < header + 4 or frame[:2] != bytes((2, len(identifier)))
            or frame[2:header] != identifier or unpack_from("<HH", frame, header) != dimensions):
        raise ValueError("Node snapshot target or geometry differs")
    return frame[header + 4:]


def native_snapshot(parts, pane, run, dimensions):
    header, *chunks, end = parts
    sequence = header["sequence"]
    if (header["event"] != "terminal_begin" or end["event"] != "terminal_commit"
            or header["base_sequence"] is not None or header["alternate_active"]
            or (header["cols"], header["rows"]) != dimensions
            or end["exit"] is not None or end["error"] is not None):
        raise ValueError("Rust did not return a complete new normal-buffer snapshot")
    if any((row["pane_id"], row["run_id"], row["sequence"]) != (pane, run, sequence) for row in parts):
        raise ValueError("Rust snapshot target or sequence differs")
    if any(item["event"] != "terminal_rows" for item in chunks):
        raise ValueError("Rust snapshot frames are out of order")
    rows = {}
    for chunk in chunks:
        for row in chunk["rows"]:
            if row["key"] in rows:
                raise ValueError("Rust supplied a duplicate row definition")
            rows[row["key"]] = row["text"].rstrip()
    sections = [header[kind] for kind in ("normal", "alternate")]
    if (any(section["history"] != 0 or len(section["lines"]) != dimensions[1] for section in sections)
            or {key for section in sections for key in section["lines"]} != rows.keys()):
        raise ValueError("Rust snapshot rows or actual scrollback differ")
    if any(rows[key] for key in header["alternate"]["lines"]):
        raise ValueError("Rust snapshot held alternate buffer content")
    return sequence, {
        "active": "normal", "history": 0, "cursor": header["normal"]["cursor"],
        "cursorHidden": not header["cursor"]["visible"],
        "lines": [rows[key] for key in header["normal"]["lines"]],
    }


def receive(link, serial, pane, run):
    reference = link.reference
    request_id = str(serial) if reference else serial
    method, params = (
        ("pane.subscribe", {"paneId": pane, "scrollbackLines": 5000}) if reference else
        ("pane_subscribe", {"pane_id": pane, "run_id": run})
    )
    payload = json.dumps({"id": request_id, "method": method, "params": params},
                         separators=(",", ":")).encode()
    sent = monotonic_ns()
    link.stream.send(1, payload)
    completed, reply = None, None
    parts, raw_parts = [], []
    for _ in range(FRAME_LIMIT):
        opcode, frame = link.stream.frame()
        arrival = monotonic_ns()
        if opcode == 9:
            link.stream.send(10, frame)
        elif reference and opcode == 2:
            if completed is not None:
                raise ValueError("Node sent more than one initial snapshot")
            raw_parts.append(frame)
            completed = arrival
        elif opcode == 1:
            packet = json.loads(frame)
            if "id" in packet:
                if reply is not None or packet["id"] != request_id or "error" in packet:
                    raise ValueError("subscribe reply did not match the pending request")
                reply = packet["result"]
            elif not reference and packet.get("event") in ("terminal_begin", "terminal_rows", "terminal_commit"):
                if completed is not None:
                    raise ValueError("Rust sent additional data after the initial snapshot")
                raw_parts.append(frame)
                parts.append(packet)
                if packet["event"] == "terminal_commit":
                    completed = arrival
            elif "event" not in packet:
                raise ValueError("unknown management response")
        else:
            raise ValueError("unexpected data while reading a snapshot")
        if completed is not None and reply is not None:
            timing = {
                "requestId": request_id, "pane": pane, "run": run,
                "sentAtNs": sent, "receivedAtNs": completed, "milliseconds": (completed - sent) / 1_000_000,
                "bytes": sum(map(len, raw_parts)), "frames": len(raw_parts), "failure": None, "noise": [],
                "framesSha256": sha256(b"".join(raw_parts)).hexdigest(),
            }
            return timing, reply, raw_parts, parts
    raise ValueError("initial snapshot did not complete within the message limit")


def unsubscribe(link, serial, pane, run, sequence):
    if sequence is not None:
        command(link.stream, 0, "pane_ack", {"pane_id": pane, "run_id": run, "sequence": sequence})
    expected = {} if link.reference else {"unsubscribed": True}
    request_id = str(serial) if link.reference else serial
    if link.reference:
        command(link.stream, request_id, "pane.unsubscribe", {"paneId": pane})
    else:
        command(link.stream, request_id, "pane_unsubscribe", {"pane_id": pane})
    for _ in range(FRAME_LIMIT):
        opcode, frame = link.stream.frame()
        if opcode == 9:
            link.stream.send(10, frame)
            continue
        if opcode == 8 and len(frame) >= 2:
            raise ValueError(f"management connection closed with code {int.from_bytes(frame[:2], 'big')}")
        if opcode != 1:
            raise ValueError(f"unexpected opcode {opcode} after snapshot unsubscribe")
        packet = json.loads(frame)
        if "id" in packet:
            if packet["id"] != request_id or packet.get("result") != expected:
                raise ValueError("unsubscribe reply did not match the pending request")
            return
        if "event" not in packet or packet["event"].startswith("terminal_"):
            raise ValueError("unexpected snapshot event after completion")
    raise ValueError("subscription did not close before the next sample")


def verify_snapshot(link, reply, raw_parts, parts, pane, run, dimensions, marker, cache):
    sequence = None
    if link.reference:
        if reply != {"cols": dimensions[0], "rows": dimensions[1]}:
            raise ValueError("Node subscription reply dimensions differ")
        data = node_snapshot(raw_parts[0], pane, dimensions)
        digest = sha256(data).hexdigest()
        if digest not in cache:
            observed = screen(data, dimensions)
            cache[digest] = {k: observed[k] for k in ("active", "history", "cursor", "cursorHidden", "lines")}
        observed = cache[digest]
    else:
        if reply != {"subscribed": True}:
            raise ValueError("Rust failed to subscribe to the selected run")
        sequence, observed = native_snapshot(parts, pane, run, dimensions)
    expected = {"active": "normal", "history": 0, "cursor": [len(marker), 0], "cursorHidden": False,
                "lines": [marker] + [""] * (dimensions[1] - 1)}
    if observed != expected:
        fields = ", ".join(key for key in expected if observed[key] != expected[key])
        raise ValueError("snapshot does not match the fixed screen: " + fields)
    return sequence, observed


def take_snapshot_group(binary, settings, panes, count, *, observe):
    entry = {"panes": panes, "round": 1, "startedAt": utc_now(), "failure": None,
             "warmup": [], "samples": []}
    stage = "prepare"
    validating = None
    try:
        with observe(binary, panes, settings) as link:
            entry["roles"] = link.roles
            entry["connectionsBefore"] = link.connections_before
            stage = "select the fixed pane"
            pane, run, marker, entry["topology"], entry["initialLayoutRpc"] = target(link)
            entry["target"] = {"pane": pane, "run": run, "marker": marker}
            geometry = settings["columns"], settings["rows"]
            last_sent = 0
            cache = {}
            for index in range(-WARMUP_SNAPSHOTS, count):
                stage = "read complete snapshot"
                sleep(max(0, last_sent + INTERVAL_NS - monotonic_ns()) / 1_000_000_000)
                serial = 101 + (index + WARMUP_SNAPSHOTS) * 2
                timing, reply, raw, parts = receive(link, serial, pane, run)
                timing["index"] = index if index >= 0 else index + WARMUP_SNAPSHOTS
                entry["samples" if index >= 0 else "warmup"].append(timing)
                validating = timing
                last_sent = timing["sentAtNs"]
                stage = "validate the fixed screen"
                sequence, observed = verify_snapshot(link, reply, raw, parts, pane, run, geometry, marker, cache)
                entry["screen"] = observed
                timing["sequence"] = sequence
                stage = "close that subscription"
                unsubscribe(link, serial + 1, pane, run, sequence)
                validating = None
            stage = "verify direct pairs and restored terminal"
        entry["connectionsAfter"] = link.connections_after
        if entry["connectionsBefore"] != entry["connectionsAfter"]:
            raise ValueError("direct socket owners or endpoints changed")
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
