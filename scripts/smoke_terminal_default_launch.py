"""Observe the default Linux terminal entry on real PTYs in private namespaces."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
import fcntl
import os
from pathlib import Path
import pty
import re
import signal
import subprocess
import sys
import tempfile
import termios
import time

from smoke_terminal_cycle import QUIT, edit
from smoke_terminal_input import INNER, MARKER, create_pane, restored, start_probe
from smoke_terminal_viewer import COLUMNS, OPEN, ROWS, Outer, fixture, login, resize

OUTER = r"""
pid_path=$1
shift
IFS= read -r ready
printf '\033[2J\033[HOUTER_BASELINE\033[3;5H\033[?25l'
exec 3<&0
"$@" <&3 &
viewer=$!
exec 3<&-
printf '%s\n' "$viewer" > "$pid_path"
wait "$viewer"
printf '\r\nVIEWER_STATUS_%d\r\n' "$?"
IFS= read -r response
printf '\r\nRESTORED_READ_%s\r\n' "$response"
"""
URL = rb"Sodashitsu is available at (http://127\.0\.0\.1:[0-9]+)"
TOKEN = rb"Initial browser login token: ([A-Za-z0-9_-]{43})"
STARTED = MARKER.encode()


@contextmanager
def outer(soda, arguments, pid_path, cwd, environment, *, dimensions=(COLUMNS, ROWS)):
    pid, fd = pty.fork()
    if pid == 0:
        try:
            resize(0, *dimensions)
            os.chdir(cwd)
            os.execve("/bin/sh", ["/bin/sh", "-c", OUTER, "viewer", str(pid_path),
                                  soda, *arguments], environment)
        finally:
            os._exit(127)
    try:
        yield Outer(fd), termios.tcgetattr(fd)
    finally:
        os.close(fd)
        try:
            os.killpg(pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        os.waitpid(pid, 0)


def daemons(soda, state):
    command = [os.fsencode(soda), b"__serve-detached", b"--state-dir", os.fsencode(state), b""]
    result = []
    for path in Path("/proc").glob("[0-9]*/cmdline"):
        try:
            if path.read_bytes().split(b"\0") == command:
                result.append(int(path.parent.name))
        except FileNotFoundError:
            pass
    return result


def enter(terminal):
    start = start_probe(terminal)
    terminal.until(OPEN, start)
    terminal.until(STARTED, start)
    return start


def leave(terminal, start, attrs):
    os.write(terminal.fd, QUIT)
    restored(terminal, start, attrs, 0, owned=True)


def workspaces(url, cookie):
    status, _, document = fixture.http(url, "GET", "/api/v1/state", cookie=cookie)
    assert status == 200
    return document["snapshot"]["workspaces"]


def pane_run(url, cookie, pane):
    status, _, body = fixture.http(url, "GET", f"/api/v1/panes/{pane}/status", cookie=cookie)
    assert status == 200 and body["status"] == "running"
    return body["run_id"]


def has_terminate_handler(pid_path):
    if not pid_path.exists() or not pid_path.stat().st_size:
        return False
    pid = int(pid_path.read_text())
    status = Path(f"/proc/{pid}/status").read_text()
    handled = next(line.split()[1] for line in status.splitlines() if line.startswith("SigCgt:"))
    return bool(int(handled, 16) & (1 << (signal.SIGTERM - 1)))


def concurrent(soda, root, state, environment):
    projects = [root / "first-project", root / "second-project"]
    launchers = [root / "first.pid", root / "second.pid"]
    for directory in projects:
        directory.mkdir()
    with ExitStack() as stack:
        a, attrs_a = stack.enter_context(outer(soda, [], launchers[0], projects[0], environment))
        b, attrs_b = stack.enter_context(outer(soda, ["--state-dir", str(state)], launchers[1],
                                               projects[1], environment))
        os.write(a.fd, b"\n")
        os.write(b.fd, b"\n")
        with ThreadPoolExecutor(max_workers=2) as probes:
            first = probes.submit(enter, a)
            second = probes.submit(enter, b)
            start_a, start_b = first.result(), second.result()
        notices = re.findall(URL, a.data[:start_a]) + re.findall(URL, b.data[:start_b])
        tokens = re.findall(TOKEN, a.data[:start_a]) + re.findall(TOKEN, b.data[:start_b])
        assert len(notices) == len(tokens) == 1, "exactly one launching TTY must get readiness"
        url, token = notices[0].decode(), tokens[0].decode()
        operator = login(url, token)
        [daemon] = daemons(soda, state)
        assert os.getsid(daemon) == os.getpgid(daemon) == daemon
        for launcher in launchers:
            assert os.getsid(int(launcher.read_text())) != daemon
        [project] = workspaces(url, operator)
        selected = Path(project["cwd"])
        assert selected in projects
        [tab] = project["tabs"]
        [pane] = tab["panes"]
        run = pane_run(url, operator, pane["id"])
        for terminal, message in [(a, b"FROM_A"), (b, b"FROM_B")]:
            os.write(terminal.fd, message)
            fixture.until(lambda: message in (selected / "received").read_bytes())
        assert (selected / "received").read_bytes() == b"FROM_AFROM_B"
        assert not (next(cwd for cwd in projects if cwd != selected) / "received").exists()
        leave(a, start_a, attrs_a)
        assert pane_run(url, operator, pane["id"]) == run
        leave(b, start_b, attrs_b)
    print("ok two real TTYs shared one detached server, one initial token and the same inner run", flush=True)

    with outer(soda, [], root / "again.pid", projects[1], environment) as (terminal, attrs):
        os.write(terminal.fd, b"\n")
        start = enter(terminal)
        assert not re.search(TOKEN, terminal.data)
        assert daemons(soda, state) == [daemon]
        assert pane_run(url, operator, pane["id"]) == run
        os.kill(int((root / "again.pid").read_text()), signal.SIGTERM)
        restored(terminal, start, attrs, 0, owned=True)
    assert pane_run(url, operator, pane["id"]) == run
    print("ok attaching again reused the same run and SIGTERM restored the outer terminal", flush=True)

    os.kill(daemon, signal.SIGTERM)
    fixture.until(lambda: not daemons(soda, state), timeout=12)
    with outer(soda, [], root / "restarted.pid", projects[1], environment) as (terminal, attrs):
        os.write(terminal.fd, b"\n")
        start = enter(terminal)
        new_url = re.search(URL, terminal.data[:start])[1].decode()
        assert not re.search(TOKEN, terminal.data)
        new_cookie = login(new_url, token)
        [recovered] = workspaces(new_url, new_cookie)
        assert recovered["id"] == project["id"] and recovered["active_tab_id"] == tab["id"]
        assert pane_run(new_url, new_cookie, pane["id"]) != run
        leave(terminal, start, attrs)
    [daemon] = daemons(soda, state)
    os.kill(daemon, signal.SIGTERM)
    fixture.until(lambda: not daemons(soda, state), timeout=12)
    print("ok a later server restored the saved tab and pane under a new run without a new token", flush=True)


def refused(soda, root, environment):
    impossible = root / "non-terminal"
    redirected = subprocess.run([soda, "--state-dir", str(impossible)], env=environment,
                                stdin=subprocess.DEVNULL, capture_output=True, timeout=3)
    assert redirected.returncode == 2 and b"foreground Linux terminal" in redirected.stderr
    assert not impossible.exists()

    nested = root / "nested"
    wrong = root / "not-a-directory"
    wrong.write_bytes(b"original")
    for state, extra, code, marker in [
        (nested, {"SODA_PANE_ID": "fixture"}, 2, b"inside a Sodashitsu pane"),
        (wrong, {}, 1, b"invalid or unsafe current state"),
    ]:
        with outer(soda, ["--state-dir", str(state)], root / "refused.pid", root,
                   dict(environment, **extra)) as (terminal, attrs):
            os.write(terminal.fd, b"\n")
            end = terminal.until(f"VIEWER_STATUS_{code}".encode())
            assert marker in terminal.data[:end] and OPEN not in terminal.data[:end]
            assert termios.tcgetattr(terminal.fd) == attrs
            assert not daemons(soda, state)
    assert not nested.exists() and wrong.read_bytes() == b"original"
    print("ok non-TTY, nested and invalid state invocations were refused before creating a server", flush=True)

    corrupt = root / "corrupt"
    corrupt.mkdir(mode=0o700)
    record = corrupt / "session.json"
    record.write_bytes(b'{"version":99}')
    record.chmod(0o600)
    with outer(soda, ["--state-dir", str(corrupt)], root / "corrupt.pid", root, environment) as (terminal, attrs):
        os.write(terminal.fd, b"\n")
        end = terminal.until(b"VIEWER_STATUS_1")
        assert b"stopped before readiness (exit 1)" in terminal.data[:end]
        assert termios.tcgetattr(terminal.fd) == attrs
    assert record.read_bytes() == b'{"version":99}' and not daemons(soda, corrupt)
    print("ok the detached child reported startup failure and preserved corrupt native state", flush=True)

    busy = root / "held"
    busy.mkdir(mode=0o700)
    lock = os.open(busy / "server.lock", os.O_CREAT | os.O_RDWR, 0o600)
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        with outer(soda, ["--state-dir", str(busy)], root / "held.pid", root, environment) as (terminal, attrs):
            started = time.monotonic()
            os.write(terminal.fd, b"\n")
            end = terminal.until(b"VIEWER_STATUS_1", timeout=17)
            elapsed = time.monotonic() - started
            assert 14.5 <= elapsed < 17 and b"unavailable after 15 seconds" in terminal.data[:end]
            assert termios.tcgetattr(terminal.fd) == attrs
        cancelled = root / "cancelled.pid"
        with outer(soda, ["--state-dir", str(busy)], cancelled, root, environment) as (terminal, attrs):
            os.write(terminal.fd, b"\n")
            fixture.until(lambda: has_terminate_handler(cancelled))
            os.kill(int(cancelled.read_text()), signal.SIGTERM)
            end = terminal.until(b"VIEWER_STATUS_143", timeout=3)
            assert OPEN not in terminal.data[:end] and termios.tcgetattr(terminal.fd) == attrs
        assert not daemons(soda, busy) and sorted(p.name for p in busy.iterdir()) == ["server.lock"]
    finally:
        os.close(lock)
    print("ok an existing locked state without a server readiness record failed within the launch deadline", flush=True)
    print("ok SIGTERM cancelled the wait before the TUI changed the terminal", flush=True)


def restart_with_missing_project(soda, root, environment, shell):
    root.mkdir()
    bad, good = root / "missing-project", root / "healthy-project"
    bad.mkdir()
    good.mkdir()
    state = root / "state"
    with fixture.server(state, environment, root) as (_, url, token):
        cookie = login(url, token)
        left, _ = create_pane(url, cookie, bad, shell)
        result = edit(url, cookie, {"op": "split_pane", "pane_id": left, "direction": "right",
                                    "ratio": 0.5, "cwd": str(good), "shell": str(shell)})
        right = result["pane_id"]
        old_run = pane_run(url, cookie, right)
        edit(url, cookie, {"op": "focus_pane", "pane_id": left})
    bad.rename(root / "removed-project")

    with outer(soda, ["--state-dir", str(state)], root / "partial.pid", root,
               environment) as (terminal, attrs):
        os.write(terminal.fd, b"\n")
        try:
            start = enter(terminal)
        except AssertionError:
            if b"local terminal startup failed:" in terminal.data:
                raise AssertionError("one missing pane aborted startup before showing its healthy sibling")
            raise
        terminal.until(b"stopped", start)
        url = re.search(URL, terminal.data[:start])[1].decode()
        cookie = login(url, token)
        new_run = pane_run(url, cookie, right)
        assert old_run != new_run
        code, _, unavailable = fixture.http(url, "GET", f"/api/v1/panes/{left}/status", cookie=cookie)
        assert code == 200 and unavailable["status"] == "not_running"
        received = good / "received"
        previous = received.read_bytes()
        os.write(terminal.fd, b"HEALTHY_SIBLING")
        fixture.until(lambda: received.read_bytes() == previous + b"HEALTHY_SIBLING")
        leave(terminal, start, attrs)
    [daemon] = daemons(soda, state)
    os.kill(daemon, signal.SIGTERM)
    fixture.until(lambda: not daemons(soda, state), timeout=12)
    print("ok a missing saved pane left its healthy sibling displayed and able to receive input", flush=True)


def main(soda):
    fixture.binary = soda
    subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
    with tempfile.TemporaryDirectory(prefix="soda-default-tui-") as directory:
        root = Path(directory)
        shell = root / "inner"
        shell.write_text(INNER)
        shell.chmod(0o700)
        xdg = root / "state-home"
        environment = {"PATH": "/usr/bin:/bin", "TERM": "xterm-256color", "LANG": "C.UTF-8",
                       "HOME": directory, "XDG_STATE_HOME": str(xdg), "SHELL": str(shell)}
        refused(soda, root, environment)
        concurrent(soda, root, xdg / "sodashitsu-rust", environment)
        restart_with_missing_project(soda, root / "partial-restart", environment, shell)


if __name__ == "__main__":
    binary = str(Path(sys.argv[1]).resolve(strict=True))
    namespaces = [os.readlink(f"/proc/self/ns/{name}") for name in ("mnt", "net", "pid")]
    if len(sys.argv) == 6 and sys.argv[2] == "--isolated":
        assert all(a != b for a, b in zip(namespaces, sys.argv[3:], strict=True))
        main(binary)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private",
                        "--pid", "--fork", "--kill-child", "--mount-proc", "--net", sys.executable,
                        str(Path(__file__).resolve()), binary, "--isolated", *namespaces], check=True)
