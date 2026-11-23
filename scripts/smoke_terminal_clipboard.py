"""Exercise the native clipboard with a real Linux display server and PTYs."""
import base64
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import secrets
import select
import shutil
import subprocess
import sys
import tempfile
import time

from native_ws import WebSocket
from smoke_terminal_cycle import NEXT, QUIT, move, painted, split, stop
from smoke_terminal_input import (
    BEGIN_PASTE, END_PASTE, INNER, create_pane, payload, requests, restored, start_probe,
)
from smoke_terminal_viewer import (
    fixture, login, management_tap, outer, query_session, suspended_output, wait_for_panel,
)

CONTROL_V = b"\x16"
MAX_IMAGE_BYTES = 16 * 1024 * 1024
IMAGES = {
    "png": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGNoAAAAggCBd81ytgAAAABJRU5ErkJggg==",
    "jpeg": ("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/wAALCAABAAEBAREA/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/9oACAEBAAA/ACv/2Q=="),
    "gif": "R0lGODdhAQABAIEAAICAgAAAAAAAAAAAACwAAAAAAQABAAAIBAABBAQAOw==",
    "webp": "UklGRiQAAABXRUJQVlA4IBgAAABQAQCdASoBAAEAAUAmJaQABHQAAORAAAA=",
}


def terminate(process):
    if process.poll() is None:
        process.terminate()
    try:
        process.wait(timeout=3)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait(timeout=3)


@contextmanager
def x11(root, *, screen=None, executable=None, server_args=()):
    binary = executable or os.environ.get("SODA_TEST_XVFB") or shutil.which("Xvfb")
    assert binary, "Xvfb is required (or set SODA_TEST_XVFB)"
    local_socket = root / "sockets"
    local_socket.mkdir()
    local_socket.chmod(0o1777)
    subprocess.run(["mount", "--bind", str(local_socket), "/tmp/.X11-unix"], check=True)
    subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
    auth = root / "auth"
    auth.touch(mode=0o600)
    display = ":92"
    subprocess.run(["xauth", "-f", str(auth), "add", display, "MIT-MAGIC-COOKIE-1", secrets.token_hex(16)], check=True)
    read_fd, write_fd = os.pipe()
    try:
        with (root / "xvfb.log").open("wb") as log:
            args = [binary, display, "-auth", str(auth), "-nolisten", "tcp", "-nolock",
                    "-displayfd", str(write_fd), *server_args]
            if screen is not None:
                args.extend(["-screen", "0", screen])
            server = subprocess.Popen(args, pass_fds=(write_fd,), stdout=log, stderr=log)
    finally:
        os.close(write_fd)
    try:
        with os.fdopen(read_fd) as ready:
            assert select.select([ready], [], [], 4)[0] and ready.readline().strip() == "92", (
                root / "xvfb.log").read_text()
        yield {"DISPLAY": display, "XAUTHORITY": str(auth), "HOME": str(root)}
    finally:
        terminate(server)
        subprocess.run(["umount", "/tmp/.X11-unix"], check=True)


@contextmanager
def wayland(root, resolution="320x200"):
    binary = os.environ.get("SODA_TEST_SWAY") or shutil.which("sway")
    assert binary, "Sway is required (or set SODA_TEST_SWAY)"
    runtime = root / "wayland"
    runtime.mkdir(mode=0o700)
    config = root / "sway.conf"
    config.write_text(f"xwayland disable\noutput HEADLESS-1 resolution {resolution}\n")
    environment = {"HOME": str(root), "XDG_RUNTIME_DIR": str(runtime),
        "PATH": os.environ.get("SODA_TEST_WL_CLIPBOARD_PATH", "/usr/bin:/bin")}
    compositor_env = {**environment, "WLR_BACKENDS": "headless", "WLR_RENDERER": "pixman",
        "WLR_HEADLESS_OUTPUTS": "1", "WLR_LIBINPUT_NO_DEVICES": "1"}
    if libraries := os.environ.get("SODA_TEST_SWAY_LIBRARIES"):
        compositor_env["LD_LIBRARY_PATH"] = libraries
    log_path = root / "sway.log"
    with log_path.open("wb") as log:
        compositor = subprocess.Popen([binary, "--config", str(config)], env=compositor_env,
            stdout=log, stderr=log)
    try:
        def socket():
            assert compositor.poll() is None, log_path.read_text()
            return next((item for item in runtime.glob("wayland-*") if item.is_socket()), None)

        fixture.until(socket, timeout=4)
        yield {**environment, "WAYLAND_DISPLAY": socket().name, "DISPLAY": ":92"}
    finally:
        terminate(compositor)


@contextmanager
def selection(environment, target, value):
    is_wayland = "WAYLAND_DISPLAY" in environment
    args = (["wl-copy", "--foreground", "--type", target] if is_wayland else
        ["xclip", "-quiet", "-selection", "clipboard", "-target", target, "-in"])
    with subprocess.Popen(args, stdin=subprocess.PIPE, stderr=subprocess.PIPE,
            env={"PATH": "/usr/bin:/bin", **environment}) as owner:
        try:
            owner.stdin.write(value)
            owner.stdin.close()
            if is_wayland:
                def selected():
                    assert owner.poll() is None, owner.stderr.read()
                    try:
                        targets = subprocess.run(["wl-paste", "--list-types"], env=environment,
                            capture_output=True, timeout=1)
                    except subprocess.TimeoutExpired:
                        return False
                    return targets.returncode == 0 and target.encode() in targets.stdout.split()

                fixture.until(selected, timeout=4)
            else:
                assert select.select([owner.stderr], [], [], 3)[0] and b"Waiting" in owner.stderr.readline()
            yield
        finally:
            terminate(owner)


def delay_upload(tap, pane):
    return tap.hold_http_response(f"POST /api/v1/panes/{pane}/clipboard-image ")


def sent(tap, start, count):
    fixture.until(lambda: len(requests(tap, start)) >= count)
    return [payload(item) for item in requests(tap, start)]


def slow_helper(root, name):
    tools = root / "bin"
    tools.mkdir()
    helper = tools / name
    helper.write_text('''#!/usr/bin/python3
import os
from pathlib import Path
import time

assert "SODA_SESSION" not in os.environ
Path(__file__).parent.parent.joinpath("helper.pid").write_text(str(os.getpid()))
time.sleep(30)
''')
    helper.chmod(0o700)
    return {"PATH": f"{tools}:/usr/bin:/bin"}, root / "helper.pid"


def trap_x11(root, environment):
    tools = root / "unexpected-x11"
    tools.mkdir()
    command = tools / "xclip"
    command.write_text(
        '#!/usr/bin/python3\nfrom pathlib import Path\nPath(__file__).with_suffix(".ran").touch()\n')
    command.chmod(0o700)
    return {**environment, "PATH": f"{tools}:{environment['PATH']}"}, command.with_suffix(".ran")


def main(soda, backend):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-native-tui-clipboard-") as directory, ExitStack() as stack:
        root = Path(directory)
        is_wayland = backend == "Wayland"
        xenv = stack.enter_context(wayland(root) if is_wayland else x11(root))
        if is_wayland:
            xenv, unexpected = trap_x11(root, xenv)
        projects = {name: root / name for name in "ab"}
        for project in projects.values():
            project.mkdir()
        received = {name: project / "received" for name, project in projects.items()}
        program = root / "inner"
        program.write_text(INNER.replace('INPUT_READY"', 'VISIBLE_" + Path.cwd().name.upper().encode()'))
        program.chmod(0o700)
        state = root / "state"
        _, url, token = stack.enter_context(fixture.server(state, {"PATH": "/usr/bin:/bin",
            "HOME": str(root), "LANG": "C.UTF-8"}, root))
        operator = login(url, token)
        a = create_pane(url, operator, projects["a"], program)
        b = split(url, operator, a[0], projects["b"], program)
        supervisor = WebSocket(url, query_session(operator))
        stack.callback(supervisor.socket.close)
        supervisor.subscribe(*b)
        wait_for_panel(supervisor, "VISIBLE_B")
        tap = stack.enter_context(management_tap(url))
        cookie = login(url, token)

        start = len(tap.commands)
        with outer(soda, tap.url, a[0], cookie, root / "clipboard.pid", interactive=True,
                extra_env=xenv) as (terminal, attrs):
            baseline = start_probe(terminal)
            painted(tap, terminal, baseline, start, *a, "A")
            expected = b""
            for kind, content in IMAGES.items():
                bracketed = kind != "png"
                if kind == "jpeg":
                    before = len(terminal.data)
                    start = len(tap.commands)
                    (projects["a"] / "application-mode").touch()
                    terminal.until(b"INPUT_APPLICATION", before)
                    fixture.until(lambda: any(item.get("method") == "pane_ack" for item in tap.commands[start:]))
                image = base64.b64decode(content)
                with selection(xenv, f"image/{kind}", image):
                    start = len(tap.commands)
                    os.write(terminal.fd, b"L" + CONTROL_V + b"R")
                    left, paste, right = sent(tap, start, 3)
                assert left == b"L" and right == b"R"
                if bracketed:
                    assert paste.startswith(BEGIN_PASTE) and paste.endswith(END_PASTE)
                    name = paste[len(BEGIN_PASTE):-len(END_PASTE)]
                else:
                    name = paste
                path = Path(os.fsdecode(name))
                suffix = "jpg" if kind == "jpeg" else kind
                assert path.parent == state / "clipboard-images" and path.suffix == f".{suffix}"
                assert path.read_bytes() == image
                expected += b"L" + paste + b"R"
                fixture.until(lambda: received["a"].read_bytes() == expected)

            with selection(xenv, "text/plain" if is_wayland else "UTF8_STRING", b"text stays in the outer clipboard"):
                start = len(tap.commands)
                os.write(terminal.fd, CONTROL_V + b"f")
                assert sent(tap, start, 2) == [CONTROL_V, b"f"]
            expected += CONTROL_V + b"f"
            fixture.until(lambda: received["a"].read_bytes() == expected)

            png = base64.b64decode(IMAGES["png"])
            for image, notice in [(b"not a png", b"invalid clipboard image"),
                    (png + bytes(MAX_IMAGE_BYTES + 1 - len(png)), b"clipboard image too large")]:
                start = len(tap.commands)
                before = len(terminal.data)
                with selection(xenv, "image/png", image):
                    os.write(terminal.fd, CONTROL_V)
                    terminal.until(notice, before)
                assert not requests(tap, start)
                assert len(list((state / "clipboard-images").iterdir())) == 4

            with selection(xenv, "image/png", png):
                gate = delay_upload(tap, a[0])
                start = len(tap.commands)
                os.write(terminal.fd, CONTROL_V)
                assert gate.held.wait(4) and gate.response.startswith(b"HTTP/1.1 201")
                os.write(terminal.fd, b"DROP" + NEXT)
                painted(tap, terminal, len(terminal.data), start, *b, "B")
                gate.release.set()
                os.write(terminal.fd, b"n")
                fixture.until(lambda: received["b"].read_bytes() == b"n")
                assert received["a"].read_bytes() == expected
                assert sent(tap, start, 1) == [b"n"]

                gate = delay_upload(tap, b[0])
                start = len(tap.commands)
                os.write(terminal.fd, CONTROL_V)
                assert gate.held.wait(4) and gate.response.startswith(b"HTTP/1.1 201")
                os.write(terminal.fd, b"DROPPED_ON_RESTART")
                stop(url, operator, supervisor, b)
                status, _, _ = fixture.http(url, "POST", f"/api/v1/panes/{b[0]}/start", cookie=operator)
                assert status == 200
                try:
                    restored(terminal, baseline, attrs, 0, owned=True)
                finally:
                    gate.release.set()
                assert received["b"].read_bytes() == b"n" and not requests(tap, start)

        cookie = login(url, token)
        start = len(tap.commands)
        with outer(soda, tap.url, a[0], cookie, root / "logout.pid", interactive=True,
                extra_env=xenv) as (terminal, attrs):
            baseline = start_probe(terminal)
            painted(tap, terminal, baseline, start, *a, "A")
            with selection(xenv, "image/png", png):
                gate = delay_upload(tap, a[0])
                start = len(tap.commands)
                os.write(terminal.fd, CONTROL_V)
                assert gate.held.wait(4) and gate.response.startswith(b"HTTP/1.1 201")
                os.write(terminal.fd, b"DROPPED_ON_LOGOUT")
                status, _, _ = fixture.http(url, "POST", "/api/v1/logout", cookie=cookie)
                assert status == 200
                try:
                    restored(terminal, baseline, attrs, 1, owned=True)
                finally:
                    gate.release.set()
                assert received["a"].read_bytes() == expected and not requests(tap, start)

        if is_wayland:
            assert not unexpected.exists(), "X11 helper ran in a live Wayland session"
            cookie = login(url, token)
            start = len(tap.commands)
            with outer(soda, tap.url, a[0], cookie, root / "missing-wayland.pid", interactive=True,
                    extra_env={**xenv, "WAYLAND_DISPLAY": str(root / "missing-wayland")}) as (terminal, attrs):
                baseline = start_probe(terminal)
                painted(tap, terminal, baseline, start, *a, "A")
                start = len(tap.commands)
                os.write(terminal.fd, CONTROL_V)
                assert sent(tap, start, 1) == [CONTROL_V]
                os.write(terminal.fd, QUIT)
                restored(terminal, baseline, attrs, 0, owned=True)
                assert not unexpected.exists(), "X11 helper ran when Wayland was unavailable"

        helper_env, marker = slow_helper(root, "wl-paste" if is_wayland else "xclip")
        cases = [("ssh", {"SSH_TTY": "/dev/pts/test"}), ("timeout", {}), ("quit", {})]
        if not is_wayland:
            cases.append(("remote-x11", {"DISPLAY": "localhost:10.0"}))
        for case, added in cases:
            cookie = login(url, token)
            start = len(tap.commands)
            pid_path = root / f"{case}.pid"
            with outer(soda, tap.url, a[0], cookie, pid_path, interactive=True,
                    extra_env={**xenv, **helper_env, **added}) as (terminal, attrs):
                baseline = start_probe(terminal)
                painted(tap, terminal, baseline, start, *a, "A")
                start = len(tap.commands)
                os.write(terminal.fd, CONTROL_V)
                if case in ("timeout", "quit"):
                    fixture.until(lambda: marker.exists() and marker.stat().st_size > 0)
                    process = Path(f"/proc/{marker.read_text()}")
                    assert process.exists()
                if case == "timeout":
                    # Start an actual blocked draw just before the read deadline.
                    time.sleep(1.5)
                    assert process.exists()
                    with suspended_output(pid_path):
                        draw = tap.hold_commit("INPUT_NORMAL")
                        (projects["a"] / "application-mode").unlink()
                        assert draw.held.wait(1)
                        draw.release.set()
                        fixture.until(lambda: not process.exists(), timeout=1.3)
                        assert not tap.acked(draw)
                        assert not requests(tap, start)
                if case != "quit":
                    assert sent(tap, start, 1) == [CONTROL_V]
                os.write(terminal.fd, QUIT)
                restored(terminal, baseline, attrs, 0, owned=True)
                if case in ("ssh", "remote-x11"):
                    assert not marker.exists()
                else:
                    assert not process.exists()
                    marker.unlink()
                if case == "quit":
                    assert not requests(tap, start)
        print(f"ok Linux {backend} clipboard: four real formats, ordered PTY paths, fallback, limits, switching and cancellation")


if __name__ == "__main__":
    soda = str(Path(sys.argv[1]).resolve(strict=True))
    namespaces = [os.readlink(f"/proc/self/ns/{name}") for name in ("mnt", "net")]
    if sys.argv[2:] == ["--wayland"]:
        main(soda, "Wayland")
    elif len(sys.argv) == 5 and sys.argv[2] == "--isolated":
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[3:], strict=True))
        main(soda, "X11")
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net", sys.executable,
            str(Path(__file__).resolve()), soda, "--isolated", *namespaces], check=True)
