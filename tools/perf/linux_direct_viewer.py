"""Prove that the two measured clients reach the isolated IPv4 server directly."""
import os
from pathlib import Path
import re
import socket
import sys
from time import monotonic, sleep
from urllib.parse import urlsplit

SOCKET = re.compile(r"socket:\[(\d+)\]")


def socket_inodes(pid):
    inodes = set()
    for descriptor in (Path("/proc") / str(pid) / "fd").iterdir():
        try:
            match = SOCKET.fullmatch(str(descriptor.readlink()))
        except FileNotFoundError:
            # A process can close unrelated descriptors during the scan.
            continue
        if match:
            inodes.add(match[1])
    return inodes


def established_rows(pid):
    """Read the IPv4 table shared by processes in the same network namespace."""
    table = Path("/proc") / str(pid) / "net/tcp"
    for row in table.read_text().splitlines()[1:]:
        fields = row.split()
        if fields[3] == "01":
            yield fields[9], fields[1], fields[2]


def established(pid):
    """Return the local and peer addresses of TCP sockets owned by this PID."""
    inodes = socket_inodes(pid)
    return [(local, peer) for inode, local, peer in established_rows(pid) if inode in inodes]


def established_snapshot(server, viewer, owner):
    """Match all roles against one table, with descriptor samples bracketing the read."""
    pids = (viewer, owner, server)
    before = {pid: socket_inodes(pid) for pid in pids}
    rows = tuple(established_rows(server))
    result = {}
    for pid in pids:
        observed = before[pid] | socket_inodes(pid)
        result[pid] = [(local, peer) for inode, local, peer in rows if inode in observed]
    return result


def proc_address(host, port):
    address = int.from_bytes(socket.inet_aton(host), sys.byteorder)
    return f"{address:08X}:{port:04X}"


def verify_connections(url, server, viewer, owner, *, settle_seconds=0, extra=None):
    endpoint = urlsplit(url)
    if endpoint.scheme != "http" or endpoint.hostname != "127.0.0.1" or not endpoint.port:
        raise ValueError("direct comparison requires the isolated IPv4 loopback listener")
    if len({server, viewer, owner}) != 3:
        raise ValueError("the server, TUI and size owner require separate PIDs")
    target = proc_address(endpoint.hostname, endpoint.port)
    extra_endpoints = []
    if extra is not None:
        extra_endpoint = proc_address(*extra.getsockname())
        if (proc_address(*extra.getpeername()) != target
                or (extra_endpoint, target) not in established(os.getpid())):
            raise ValueError("RPC probe did not connect directly to the isolated server")
        extra_endpoints.append(extra_endpoint)
    deadline = monotonic() + settle_seconds
    while True:
        servers = [remote for local, remote in established(server) if local == target]
        viewers = [local for local, remote in established(viewer) if remote == target]
        owners = [local for local, remote in established(owner)
                  if remote == target and local not in extra_endpoints]
        if (len(viewers) == len(owners) == 1 and viewers != owners
                and sorted(servers) == sorted(viewers + owners + extra_endpoints)):
            sockets = [
                {"role": "tui", "pid": viewer, "local": viewers[0], "server": target},
                {"role": "size-owner", "pid": owner, "local": owners[0], "server": target},
            ]
            sockets.extend({"role": "probe", "pid": os.getpid(), "local": local, "server": target}
                           for local in extra_endpoints)
            return {"listener": target, "serverPid": server, "accepted": sorted(servers), "sockets": sockets}
        remaining = deadline - monotonic()
        if remaining <= 0:
            raise ValueError("TUI and size owner did not connect directly to the isolated server")
        sleep(min(remaining, 0.1))
