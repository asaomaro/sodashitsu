"""Prove that the two measured clients reach the isolated IPv4 server directly."""
from pathlib import Path
import re
import socket
import sys
from time import monotonic, sleep
from urllib.parse import urlsplit

SOCKET = re.compile(r"socket:\[(\d+)\]")


def established(pid):
    """Return the local and peer addresses of TCP sockets owned by this PID."""
    proc = Path("/proc") / str(pid)
    inodes = set()
    for descriptor in (proc / "fd").iterdir():
        try:
            match = SOCKET.fullmatch(str(descriptor.readlink()))
        except FileNotFoundError:
            # A process can close unrelated descriptors during the scan.
            continue
        if match:
            inodes.add(match[1])

    addresses = []
    for row in (proc / "net/tcp").read_text().splitlines()[1:]:
        fields = row.split()
        if fields[3] == "01" and fields[9] in inodes:
            addresses.append((fields[1], fields[2]))
    return addresses


def verify_connections(url, server, viewer, owner, *, settle_seconds=0):
    endpoint = urlsplit(url)
    if endpoint.scheme != "http" or endpoint.hostname != "127.0.0.1" or not endpoint.port:
        raise ValueError("direct comparison requires the isolated IPv4 loopback listener")
    if len({server, viewer, owner}) != 3:
        raise ValueError("the server, TUI and size owner require separate PIDs")
    address = int.from_bytes(socket.inet_aton(endpoint.hostname), sys.byteorder)
    target = f"{address:08X}:{endpoint.port:04X}"
    deadline = monotonic() + settle_seconds
    while True:
        servers = [remote for local, remote in established(server) if local == target]
        viewers = [local for local, remote in established(viewer) if remote == target]
        owners = [local for local, remote in established(owner) if remote == target]
        if (len(viewers) == len(owners) == 1 and viewers != owners
                and sorted(servers) == sorted(viewers + owners)):
            return
        remaining = deadline - monotonic()
        if remaining <= 0:
            raise ValueError("TUI and size owner did not connect directly to the isolated server")
        sleep(min(remaining, 0.1))
