"""Save chunked bytes through a live management scope and read them inside its PTY."""
import base64
from contextlib import ExitStack
import hashlib
import http.client
import json
from pathlib import Path
import shlex
import socket
import stat
import sys
import tempfile
import time
from urllib.parse import urlsplit

from native_ws import WebSocket
from smoke_terminal_input import create_pane
from smoke_terminal_viewer import fixture, login, query_session, wait_for_panel


def upload(url, cookie, connection, pane, run, name, chunks, length):
    server = urlsplit(url)
    client = http.client.HTTPConnection(server.hostname, server.port, timeout=65)
    encoded = base64.urlsafe_b64encode(name.encode()).decode().rstrip("=")
    try:
        client.request("POST", f"/api/v1/panes/{pane}/dropped-file", body=chunks,
            headers={"Cookie": cookie, "Origin": url, "Soda-Connection-Id": connection,
                     "Soda-Run-Id": run, "Soda-File-Name": encoded,
                     "Soda-File-Length": str(length)}, encode_chunked=True)
        response = client.getresponse()
        return response.status, json.loads(response.read(8192))
    finally:
        client.close()


def main(binary):
    fixture.binary = binary
    with tempfile.TemporaryDirectory(prefix="soda-native-dropped-file-") as directory, ExitStack() as stack:
        root = Path(directory)
        project = root / "project"
        project.mkdir()
        state = root / "state"
        environment = {"PATH": "/usr/bin:/bin", "HOME": str(root), "LANG": "C.UTF-8"}
        process, url, token = stack.enter_context(fixture.server(state, environment, root))
        cookie = login(url, token)
        pane, run = create_pane(url, cookie, project, Path("/bin/sh"))
        management = WebSocket(url, query_session(cookie))
        observer = WebSocket(url, query_session(cookie))
        stack.callback(management.socket.close)
        stack.callback(observer.socket.close)
        observer.subscribe(pane, run)
        observation = project / "observed.sha256"
        chunks = [bytes(range(256)) * 271, b"\0\xfftail\n"]
        body = b"".join(chunks)
        status, result = upload(url, cookie, management.connection, pane, run,
            "受取 ' notes/?.bin", iter(chunks), len(body))
        assert status == 201, (status, result)
        assert list(result) == ["path"], result
        path = Path(result["path"])
        assert path.is_relative_to(state / "dropped-files")
        assert path.name == "受取 ' notes__.bin", path.name
        assert stat.S_IMODE(path.stat().st_mode) == 0o600
        assert stat.S_IMODE(path.parent.stat().st_mode) == 0o700
        assert path.read_bytes() == body
        command = f"sha256sum < {shlex.quote(str(path))} > observed.sha256 && printf 'DROP_%s\\n' OK\r"
        observer.input(pane, run, command.encode())
        wait_for_panel(observer, "DROP_OK")
        assert observation.read_text().split()[0] == hashlib.sha256(body).hexdigest()
        status, empty = upload(url, cookie, management.connection, pane, run, "empty", iter(()), 0)
        assert status == 201 and Path(empty["path"]).stat().st_size == 0, (status, empty)
        maximum = 256 * 1024 * 1024
        block = bytes(range(256)) * 256
        began = time.monotonic()
        status, large = upload(url, cookie, management.connection, pane, run,
            "maximum.dat", (block for _ in range(maximum // len(block))), maximum)
        assert status == 201, (status, large)
        print(f"256 MiB confirmed in {time.monotonic() - began:.3f}s", flush=True)
        large_path = Path(large["path"])
        assert large_path.stat().st_size == maximum
        with large_path.open("rb") as stored:
            assert all(stored.read(len(block)) == block for _ in range(maximum // len(block)))
            assert stored.read(1) == b""
        status, oversized = upload(url, cookie, management.connection, pane, run,
            "oversized.dat", iter(()), maximum + 1)
        assert (status, oversized) == (413, {"error": {"code": "dropped_file_limit"}})
        def slow_chunks():
            yield b"a"
            for byte in (b"b", b"c", b"d"):
                time.sleep(7)
                yield byte

        scoped = WebSocket(url, query_session(cookie))
        stack.callback(scoped.socket.close)
        began = time.monotonic()
        status, slow = upload(url, cookie, scoped.connection, pane, run, "slow.dat", slow_chunks(), 4)
        assert status == 201, (status, slow)
        assert time.monotonic() - began >= 20 and Path(slow["path"]).read_bytes() == b"abcd"
        before = set((state / "dropped-files").iterdir())
        status, result = upload(url, cookie, management.connection, pane, run,
            "incomplete.dat", iter([b"short"]), 8)
        assert (status, result) == (400, {"error": {"code": "dropped_file_invalid"}})
        management.close()
        shutdown = WebSocket(url, query_session(cookie))
        stack.callback(shutdown.socket.close)
        status, result = upload(url, cookie, management.connection, pane, run,
            "closed.dat", iter([b"x"]), 1)
        assert (status, result) == (401, {"error": {"code": "authentication_required"}})
        assert set((state / "dropped-files").iterdir()) == before
        endpoint = urlsplit(url)
        with socket.create_connection((endpoint.hostname, endpoint.port), timeout=6) as unfinished:
            unfinished.sendall((
                f"POST /api/v1/panes/{pane}/dropped-file HTTP/1.1\r\n"
                f"Host: {endpoint.netloc}\r\nOrigin: {url}\r\nCookie: {cookie}\r\n"
                f"Soda-Connection-Id: {shutdown.connection}\r\nSoda-Run-Id: {run}\r\n"
                "Soda-File-Name: c3RvcC5iaW4\r\nSoda-File-Length: 1234\r\n"
                "Content-Length: 1234\r\n\r\npartial"
            ).encode())
            fixture.until(lambda: any((state / "dropped-files").glob(".soda-tmp-*/stop.bin")))
            process.terminate()
            assert process.wait(timeout=12) == 0, "server did not gracefully drain an active upload"
        assert set((state / "dropped-files").iterdir()) == before
        print("PASS local file upload: chunked HTTP, empty and 256 MiB, private path, bytes verified in PTY, owner closed and graceful stop")


if __name__ == "__main__":
    main(sys.argv[1])
