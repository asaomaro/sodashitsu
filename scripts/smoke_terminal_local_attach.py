"""Observe private terminal attachment with real isolated Linux PTYs."""
from contextlib import ExitStack, contextmanager
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import termios

from native_ws import WebSocket
from smoke_terminal_clipboard import selection, x11
from smoke_terminal_cycle import NEXT, QUIT
from smoke_terminal_input import restored, start_probe
from smoke_terminal_tab import DIMENSIONS, INNER, make_tab
from smoke_terminal_tab_clipboard import IMAGE, set_focus
from smoke_terminal_tab_input import delivered, focused, order, read
from smoke_terminal_viewer import OPEN, fixture, login, outer, query_session

SOURCE = "--state-dir"


def environment(root):
    return {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}


def session_count(state):
    return len(json.loads((state / "auth.json").read_bytes())["sessions"])


@contextmanager
def without_tcp():
    subprocess.run(["ip", "link", "set", "lo", "down"], check=True)
    try:
        yield
    finally:
        subprocess.run(["ip", "link", "set", "lo", "up"], check=True)


def denied(soda, state, tab, root):
    previous = session_count(state) if (state / "auth.json").exists() else None
    with outer(soda, str(state), tab, None, root / "denied.pid",
               selector="--tab", source=SOURCE, dimensions=DIMENSIONS) as (terminal, attrs):
        then = terminal.until(b"VIEWER_STATUS_1")
        assert b"local terminal connection failed" in terminal.data[:then]
        assert OPEN not in terminal.data[:then]
        assert termios.tcgetattr(terminal.fd) == attrs
        os.write(terminal.fd, b"shell\n")
        terminal.until(b"RESTORED_READ_shell", then)
    if previous is not None:
        assert session_count(state) == previous


def server_group(stack, root, count):
    root.mkdir()
    program = root / "inner"
    program.write_text(INNER)
    program.chmod(0o700)
    state = root / "state"
    process, url, token = stack.enter_context(fixture.server(state, environment(root), root))
    operator = login(url, token)
    control = WebSocket(url, query_session(operator))
    stack.callback(control.socket.close)
    group = make_tab(root, url, operator, control, program, count)
    return process, state, url, operator, control, group


def active_without_tcp(soda, root, display, first, second):
    _, state, url, operator, control, group = first
    _, second_state, _, _, _, (other_tab, _, others) = second
    tab, _, projects = group
    left, right = order(control, tab)
    set_focus(url, operator, left)
    baseline = session_count(state)
    guest_baseline = session_count(second_state)
    with without_tcp():
        with socket.socket() as unavailable:
            unavailable.settimeout(1)
            port = int(url.rsplit(":", 1)[1])
            assert unavailable.connect_ex(("127.0.0.1", port)) != 0
        with outer(soda, str(state), tab, None, root / "local-tab.pid",
                   selector="--tab", source=SOURCE, interactive=True, extra_env=display,
                   dimensions=DIMENSIONS) as (terminal, attrs):
            start = start_probe(terminal)
            terminal.until(OPEN, start)
            focused(terminal, left, projects, start)
            assert session_count(state) == baseline
            assert session_count(second_state) == guest_baseline
            os.write(terminal.fd, b"local-left")
            delivered(projects[left], b"local-left")
            after = len(terminal.data)
            os.write(terminal.fd, NEXT)
            focused(terminal, right, projects, after)
            with selection(display, "image/png", IMAGE):
                os.write(terminal.fd, b"\x16")
                fixture.until(lambda: bool(read(projects[right])))
                path = Path(os.fsdecode(read(projects[right])))
                assert path.parent == state / "clipboard-images" and path.read_bytes() == IMAGE
            assert not any(project.name.upper().encode() in terminal.data for project in others.values())
            assert all(read(project) == b"" for project in others.values())
            os.write(terminal.fd, QUIT)
            restored(terminal, start, attrs, 0, owned=True)
        fixture.until(lambda: session_count(state) == baseline)
        assert session_count(second_state) == guest_baseline
    print("ok private local TUI drew, typed, switched and pasted the PNG without TCP or a persisted grant", flush=True)

    copied = root / "copied-state"
    copied.mkdir(mode=0o700)
    shutil.copy2(state / "bridge.json", copied / "bridge.json")
    denied(soda, copied, tab, root)
    assert session_count(state) == baseline
    print("ok a copied record in another state root could not mint a session", flush=True)

    pane = next(iter(others))
    with outer(soda, str(second_state), pane, None, root / "local-pane.pid", source=SOURCE,
               interactive=True, dimensions=DIMENSIONS) as (terminal, attrs):
        start = start_probe(terminal)
        terminal.until(others[pane].name.upper().encode(), start)
        assert b"local-left" not in terminal.data
        os.write(terminal.fd, b"local-other")
        delivered(others[pane], b"local-other")
        viewer = root / "local-pane.pid"
        fixture.until(lambda: viewer.exists() and viewer.stat().st_size > 0)
        os.kill(int(viewer.read_text()), signal.SIGTERM)
        restored(terminal, start, attrs, 0, owned=True)
    fixture.until(lambda: session_count(second_state) == guest_baseline)
    assert read(projects[left]) == b"local-left"
    print("ok a second real server had a separate session and SIGTERM restored the outer TTY", flush=True)
    return other_tab


def exit_with_paused_server(soda, root, first):
    process, state, _, _, _, (tab, _, projects) = first
    baseline = session_count(state)
    pane = root / "paused-server.pid"
    with outer(soda, str(state), tab, None, pane, selector="--tab", source=SOURCE,
               interactive=True, dimensions=DIMENSIONS) as (terminal, attrs):
        start = start_probe(terminal)
        terminal.until(OPEN, start)
        for project in projects.values():
            terminal.until(project.name.upper().encode(), start)
        os.kill(process.pid, signal.SIGSTOP)
        try:
            os.write(terminal.fd, QUIT)
            restored(terminal, start, attrs, 0, owned=True)
        finally:
            os.kill(process.pid, signal.SIGCONT)
    current = session_count(state)
    assert current == baseline, f"local terminal grant was persisted: baseline={baseline}, after exit={current}"
    print("ok a clean exit with a paused server did not leave a durable grant", flush=True)


def active(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-local-tui-") as directory, ExitStack() as stack:
        root = Path(directory)
        display = stack.enter_context(x11(root))
        first = server_group(stack, root / "first", 2)
        second = server_group(stack, root / "second", 1)
        fresh = session_count(first[1])
        tab = first[-1][0]
        redirected = subprocess.run([soda, "tui", SOURCE, str(first[1]), "--tab", tab],
                                    stdin=subprocess.DEVNULL, capture_output=True, timeout=3)
        assert redirected.returncode == 2 and b"foreground Linux terminal" in redirected.stderr
        assert session_count(first[1]) == fresh
        print("ok the redirected CLI rejected before allocating a session", flush=True)

        other_tab = active_without_tcp(soda, root, display, first, second)
        exit_with_paused_server(soda, root, first)
        process, state, *_ = second
        process.terminate()
        assert process.wait(timeout=12) == 0
        denied(soda, state, other_tab, root)
        assert first[0].poll() is None
        print("ok the stopped server could not be attached and the first server stayed running", flush=True)


if __name__ == "__main__":
    soda = str(Path(sys.argv[1]).resolve(strict=True))
    namespaces = [os.readlink(f"/proc/self/ns/{name}") for name in ("mnt", "net")]
    if len(sys.argv) == 5 and sys.argv[2] == "--isolated":
        assert all(actual != parent for actual, parent in zip(namespaces, sys.argv[3:], strict=True))
        active(soda)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net",
                        sys.executable, str(Path(__file__).resolve()), soda, "--isolated", *namespaces], check=True)
