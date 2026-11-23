"""Type both modified-key formats in an isolated XTerm and inspect real PTYs."""
from contextlib import ExitStack, contextmanager
from dataclasses import dataclass
import fcntl
import os
from pathlib import Path
import pty
import select
import shlex
import shutil
import struct
import subprocess
import sys
import tempfile
import termios
import tty

from native_ws import WebSocket
from smoke_terminal_clipboard import delay_upload, selection, sent, terminate, x11
from smoke_terminal_input import BEGIN_PASTE, END_PASTE, requests
from smoke_terminal_tab import DIMENSIONS, INNER, make_tab
from smoke_terminal_tab_clipboard import IMAGE, set_focus
from smoke_terminal_tab_input import delivered, order, read, verify_targets
from smoke_terminal_viewer import fixture, login, management_tap, query_session, screen


@dataclass
class Xterm:
    typing: tuple
    environment: dict
    relay: subprocess.Popen
    terminal: subprocess.Popen
    slave: int
    attributes: list
    dimensions: tuple
    incoming: Path
    outgoing: Path

    def keys(self, *keys):
        subprocess.run([*self.typing, "key", "--delay", "75", *keys],
                       env=self.environment, check=True, timeout=4)

    def paint(self, pane, label, after=0, *, multipane=False):
        heading = f"input {pane[:8]}" if multipane else f"/ {pane[:8]} / input"

        def visible():
            assert self.terminal.poll() is None and self.relay.poll() is None
            return self.outgoing.exists() and all(marker in self.outgoing.read_bytes()[after:]
                for marker in (heading.encode(), label.encode()))

        fixture.until(visible)
        frame = screen(self.outgoing.read_bytes(), self.dimensions)
        assert frame["active"] == "alternate"
        assert heading in frame["lines"][0] and label in "\n".join(frame["lines"])

    def restore(self):
        self.keys("ctrl+b", "q")
        assert self.relay.wait(timeout=5) == 0
        assert termios.tcgetattr(self.slave) == self.attributes
        assert screen(self.outgoing.read_bytes(), self.dimensions)["active"] == "normal"


@contextmanager
def xterm(soda, target, selector, format_number, tap, session, root, display):
    binary = os.environ.get("SODA_TEST_XTERM") or shutil.which("xterm")
    xdotool = os.environ.get("SODA_TEST_XDOTOOL") or shutil.which("xdotool")
    assert binary and xdotool, "xterm and xdotool are required"
    environment = {**display, "PATH": "/usr/bin:/bin", "SHELL": "/bin/sh",
                   "LANG": "C.UTF-8", "TERM": "xterm-256color", "SODA_SESSION": query_session(session)}
    xdotool_environment = dict(display)
    if libraries := os.environ.get("SODA_TEST_XDOTOOL_LIBRARIES"):
        xdotool_environment["LD_LIBRARY_PATH"] = libraries
    incoming = root / f"xterm-{format_number}.input"
    outgoing = root / f"xterm-{format_number}.output"
    command = shlex.join([soda, "tui", "--input", "--url", tap.url, selector, target])
    with ExitStack() as stack:
        master, slave = pty.openpty()
        stack.callback(os.close, master)
        stack.callback(os.close, slave)
        tty.setraw(slave)
        errors = stack.enter_context((root / f"xterm-{format_number}.log").open("wb"))
        columns, rows = DIMENSIONS
        terminal = subprocess.Popen([binary, "-geometry", f"{columns}x{rows}",
            "-title", f"Sodashitsu test XTerm {format_number}", "-xrm", "*modifyOtherKeys: 2",
            "-xrm", f"*formatOtherKeys: {format_number}", f"-S{os.ttyname(slave)}/{master}"],
            env=environment, pass_fds=(master,), stderr=errors)
        stack.callback(terminate, terminal)
        assert select.select([slave], [], [], 4)[0], "XTerm did not write its window ID to the test PTY"
        window_id = int(os.read(slave, 200).strip(), 16)
        attrs = termios.tcgetattr(slave)
        rows, columns, _, _ = struct.unpack("HHHH", fcntl.ioctl(slave, termios.TIOCGWINSZ, bytes(8)))
        assert (columns, rows) == DIMENSIONS
        relay = subprocess.Popen(["script", "-q", "-e", "-f", "-I", str(incoming), "-O", str(outgoing),
                                  "-c", command], env=environment, stdin=slave, stdout=slave, stderr=slave)
        stack.callback(terminate, relay)
        yield Xterm((xdotool, "windowfocus", "--sync", str(window_id)), xdotool_environment,
                    relay, terminal, slave, attrs, (columns, rows), incoming, outgoing), master


def expected_sequence(format_number, code):
    if format_number == 0:
        return f"\x1b[27;5;{code}~".encode()
    return f"\x1b[{code};5u".encode()


def positive(soda, tap, root, display, group, control, url, operator, token, format_number):
    tab, targets, projects = group
    visible = order(control, tab)
    left, *rest = visible
    multipane = bool(rest)
    set_focus(url, operator, left)
    tab_or_pane = tab if multipane else left
    first = len(tap.commands)
    label = projects[left].name.upper()
    before_ready = tap.hold_confirmation(left) if multipane else None
    with xterm(soda, tab_or_pane, "--tab" if multipane else "--pane", format_number,
               tap, login(url, token), root, display) as (window, master):
        if before_ready is not None:
            try:
                assert before_ready.held.wait(4)
                window.keys("ctrl+a")
                extension = expected_sequence(format_number, 97)
                fixture.until(lambda: window.incoming.exists() and extension in window.incoming.read_bytes())
                assert label.encode() not in window.outgoing.read_bytes()
                assert not requests(tap, first) and read(projects[left]) == b""
            finally:
                before_ready.release.set()
        window.paint(left, label, multipane=multipane)
        fixture.until(lambda: {(item["params"]["pane_id"], item["params"]["run_id"])
                               for item in tap.commands[first:] if item["method"] == "pane_ack"}
                              == set(targets.items()))
        window.keys("ctrl+a", "alt+x", "shift+a", "ctrl+slash", "ctrl+shift+b", "q", "Up")
        expected = b"\x01\x1bxA\x1f\x02q\x1b[A"
        delivered(projects[left], expected)
        os.write(master, b"\x1b[?1u\x1b[97;5:3u\x1b[;5u\x1b[=1u\x1b[27~"
                 + BEGIN_PASTE + "日本".encode() + END_PASTE)
        expected += "日本".encode()
        delivered(projects[left], expected)
        delivered_by_pane = {left: expected}
        if multipane:
            right = rest[0]
            initial = window.outgoing.stat().st_size
            window.keys("ctrl+b", "Tab")
            window.paint(right, projects[right].name.upper(), initial, multipane=True)
            with selection(display, "image/png", IMAGE):
                window.keys("ctrl+shift+v")
                delivered(projects[right], b"\x16")
                before_upload = len(tap.commands)
                held = delay_upload(tap, right)
                try:
                    window.keys("ctrl+v")
                    assert held.held.wait(4) and held.response.startswith(b"HTTP/1.1 201")
                    assert read(projects[right]) == b"\x16"
                finally:
                    held.release.set()
                (pasted,) = sent(tap, before_upload, 1)
                path = Path(os.fsdecode(pasted))
                assert path.parent == root / "state/clipboard-images" and path.read_bytes() == IMAGE
                delivered_by_pane[right] = b"\x16" + pasted
                delivered(projects[right], delivered_by_pane[right])
            assert expected_sequence(format_number, 118) in window.incoming.read_bytes()
            initial = window.outgoing.stat().st_size
            window.keys("ctrl+b", "shift+Tab")
            window.paint(left, label, initial, multipane=True)
        window.restore()
        forwarded = window.incoming.read_bytes()
        assert expected_sequence(format_number, 97) in forwarded
        assert expected_sequence(format_number, 98) in forwarded
        verify_targets(tap, first, targets, delivered_by_pane)
    mode = "tab" if multipane else "single pane"
    print(f"ok physical XTerm format {format_number} drove {mode}, with exact selected-run input and TTY restoration",
          flush=True)
    if before_ready is not None:
        print("ok a physical extended key entered before confirmed paint was discarded instead of replayed", flush=True)


def main(soda):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-tui-keys-") as directory, ExitStack() as stack:
        root = Path(directory)
        display = stack.enter_context(x11(root))
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        env = {"PATH": "/usr/bin:/bin", "HOME": directory, "TMPDIR": directory, "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(root / "state", env, root))
        operator = login(url, token)
        control = WebSocket(url, query_session(operator))
        stack.callback(control.socket.close)
        tap = stack.enter_context(management_tap(url))
        for count, format_number in ((1, 1), (2, 0)):
            group = make_tab(root, url, operator, control, program, count)
            positive(soda, tap, root, display, group, control, url, operator, token, format_number)


if __name__ == "__main__":
    soda = str(Path(sys.argv[1]).resolve(strict=True))
    namespaces = [os.readlink(f"/proc/self/ns/{name}") for name in ("mnt", "net")]
    if len(sys.argv) == 5 and sys.argv[2] == "--isolated":
        assert all(actual != parent for actual, parent in zip(namespaces, sys.argv[3:], strict=True))
        main(soda)
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net",
                        sys.executable, str(Path(__file__).resolve()), soda, "--isolated", *namespaces], check=True)
