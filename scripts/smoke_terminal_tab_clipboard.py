"""Verify real Linux clipboard images, managed HTTP and scoped multipane PTY input."""
import base64
from contextlib import ExitStack
import fcntl
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import termios

from native_ws import WebSocket
from smoke_terminal_clipboard import (
    CONTROL_V, IMAGES, delay_upload, selection, sent, slow_helper, trap_x11, wayland, x11,
)
from smoke_terminal_cycle import NEXT, QUIT, edit, stop
from smoke_terminal_input import requests, restored
from smoke_terminal_reconnect import reconnect_tap
from smoke_terminal_tab import INNER, make_tab
from smoke_terminal_tab_input import delivered, focused, observe_for, operate, order, painted, read, verify_targets
from smoke_terminal_viewer import fixture, login, query_session

IMAGE = base64.b64decode(IMAGES["png"])


def set_focus(url, operator, pane):
    edit(url, operator, {"op": "focus_pane", "pane_id": pane})


def upload(tap, terminal, pane, data=CONTROL_V):
    gate = delay_upload(tap, pane)
    os.write(terminal.fd, data)
    assert gate.held.wait(4) and gate.response.startswith(b"HTTP/1.1 201"), "actual image upload did not reach HTTP 201"
    return gate


def image_and_switch(soda, tap, group, control, url, operator, token, root, env):
    tab, targets, projects = group
    left, right = order(control, tab)
    set_focus(url, operator, left)
    with operate(soda, tap, tab, login(url, token), root, extra_env=env) as (terminal, attrs, baseline, first):
        painted(tap, terminal, left, targets, projects, first, baseline)
        with selection(env, "image/png", IMAGE):
            gate = upload(tap, terminal, left, b"L" + CONTROL_V + b"R")
            try:
                observe_for(terminal, 0.15)
                verify_targets(tap, first, targets, {left: b"L"})
                assert read(projects[left]) == b"L" and read(projects[right]) == b""
            finally:
                gate.release.set()
            left_bytes, pasted, right_bytes = sent(tap, first, 3)
            assert left_bytes == b"L" and right_bytes == b"R"
            path = Path(os.fsdecode(pasted))
            assert path.parent == root / "state/clipboard-images"
            assert path.suffix == ".png" and path.read_bytes() == IMAGE
            expected = b"L" + pasted + b"R"
            delivered(projects[left], expected)
            verify_targets(tap, first, targets, {left: expected})

            start = len(tap.commands)
            gate = upload(tap, terminal, left)
            after = len(terminal.data)
            try:
                os.write(terminal.fd, b"DROP" + NEXT + b"ALSO DROP")
                focused(terminal, right, projects, after)
                assert not requests(tap, start)
            finally:
                gate.release.set()
            os.write(terminal.fd, b"new")
            delivered(projects[right], b"new")
            verify_targets(tap, start, targets, {right: b"new"})
            assert read(projects[left]) == expected

        target = "text/plain" if "WAYLAND_DISPLAY" in env else "UTF8_STRING"
        with selection(env, target, b"no image"):
            start = len(tap.commands)
            os.write(terminal.fd, CONTROL_V + b"f")
            assert sent(tap, start, 2) == [CONTROL_V, b"f"]
        delivered(projects[right], b"new" + CONTROL_V + b"f")
        verify_targets(tap, start, targets, {right: CONTROL_V + b"f"})
        os.write(terminal.fd, QUIT)
        restored(terminal, baseline, attrs, 0, owned=True)
    print("ok actual PNG used the visible run, kept key order, discarded a held path on switching, and fell back on text", flush=True)


def lifecycle(soda, tap, group, control, url, operator, token, root, env):
    tab, targets, projects = group
    left, _ = order(control, tab)
    set_focus(url, operator, left)
    for failure in ("logout", "cut", "run"):
        cookie = login(url, token)
        with operate(soda, tap, tab, cookie, root, extra_env=env) as (terminal, attrs, baseline, first):
            painted(tap, terminal, left, targets, projects, first, baseline)
            expected = read(projects[left])
            with selection(env, "image/png", IMAGE):
                gate = upload(tap, terminal, left, CONTROL_V + b"DROP")
                try:
                    if failure == "logout":
                        assert fixture.http(url, "POST", "/api/v1/logout", cookie=cookie)[0] == 200
                    elif failure == "cut":
                        tap.disconnect_viewer()
                    else:
                        stop(url, operator, control, (left, targets[left]))
                        assert fixture.http(url, "POST", f"/api/v1/panes/{left}/start", cookie=operator)[0] == 200
                    restored(terminal, baseline, attrs, 0 if failure == "run" else 1, owned=True)
                finally:
                    gate.release.set()
            assert not requests(tap, first) and read(projects[left]) == expected
    print("ok logout, disconnect and a replaced run discarded delayed image paths and restored the original TTY", flush=True)


def fragmented_switch(soda, tap, group, control, url, operator, token, root, env):
    tab, targets, projects = group
    left, right = order(control, tab)
    set_focus(url, operator, left)
    with operate(soda, tap, tab, login(url, token), root, extra_env=env) as (terminal, attrs, baseline, first):
        painted(tap, terminal, left, targets, projects, first, baseline)
        previous = {pane: read(project) for pane, project in projects.items()}
        with selection(env, "image/png", IMAGE):
            gate = upload(tap, terminal, left)
            try:
                pid = int((root / "viewer.pid").read_text())
                fd = os.open(f"/proc/{pid}/fd/0", os.O_RDONLY | os.O_NOCTTY)
                try:
                    # The viewer reads 256 bytes at a time. Leave the final Tab in a later read.
                    os.write(terminal.fd, b"x" * 255 + b"\x02")
                    observe_for(terminal, 0.12)
                    fixture.until(lambda: struct.unpack("i", fcntl.ioctl(fd, termios.FIONREAD, bytes(4)))[0] == 0)
                finally:
                    os.close(fd)
                gate.release.set()
                assert gate.sent.wait(3)
                observe_for(terminal, 0.18)
                assert not requests(tap, first), "image path was sent before the split switch key finished"
                offset = len(terminal.data)
                os.write(terminal.fd, b"\t")
                focused(terminal, right, projects, offset)
            finally:
                gate.release.set()
        assert not requests(tap, first)
        assert previous == {pane: read(project) for pane, project in projects.items()}
        os.write(terminal.fd, QUIT)
        restored(terminal, baseline, attrs, 0, owned=True)
    print("ok an available HTTP image waited for a split selection key and its path was discarded", flush=True)


def helper_reaped(soda, tap, group, control, url, operator, token, root, env):
    tab, targets, projects = group
    left, right = order(control, tab)
    set_focus(url, operator, left)
    helper = "wl-paste" if "WAYLAND_DISPLAY" in env else "xclip"
    _, marker = slow_helper(root, helper)
    options = {"PATH": f"{root / 'bin'}:{env.get('PATH', '/usr/bin:/bin')}"}
    with operate(soda, tap, tab, login(url, token), root, extra_env={**env, **options}) as (
            terminal, attrs, baseline, first):
        painted(tap, terminal, left, targets, projects, first, baseline)
        before = {pane: read(project) for pane, project in projects.items()}
        for key in (NEXT, QUIT):
            os.write(terminal.fd, CONTROL_V)
            fixture.until(lambda: marker.exists() and marker.stat().st_size > 0)
            process = Path(f"/proc/{marker.read_text()}")
            assert process.is_dir()
            offset = len(terminal.data)
            os.write(terminal.fd, key)
            if key == NEXT:
                focused(terminal, right, projects, offset)
            else:
                restored(terminal, baseline, attrs, 0, owned=True)
            assert not process.exists(), "clipboard process survived selection or exit"
            marker.unlink()
        assert not requests(tap, first)
        assert before == {pane: read(project) for pane, project in projects.items()}
    print("ok selecting another pane and quitting both reaped the actual pending clipboard helper", flush=True)


def main(soda, backend):
    fixture.binary = soda
    with tempfile.TemporaryDirectory(prefix="soda-native-tab-clipboard-") as directory, ExitStack() as stack:
        root = Path(directory)
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        env = stack.enter_context(wayland(root) if backend == "Wayland" else x11(root))
        if backend == "Wayland":
            env, unexpected_x11 = trap_x11(root, env)
            env.pop("DISPLAY", None)
        _, url, token = stack.enter_context(fixture.server(root / "state", {"PATH": "/usr/bin:/bin",
            "HOME": directory, "TMPDIR": directory, "LANG": "C.UTF-8"}, root))
        operator = login(url, token)
        control = WebSocket(url, query_session(operator))
        stack.callback(control.socket.close)
        tap = stack.enter_context(reconnect_tap(url))
        tap.idle_timeout = 25
        group = make_tab(root, url, operator, control, program, 2)
        image_and_switch(soda, tap, group, control, url, operator, token, root, env)
        fragmented_switch(soda, tap, group, control, url, operator, token, root, env)
        helper_reaped(soda, tap, group, control, url, operator, token, root, env)
        lifecycle(soda, tap, group, control, url, operator, token, root, env)
        if backend == "Wayland":
            assert not unexpected_x11.exists(), "Wayland tried the X11 helper"
        print(f"ok Linux {backend} multipane clipboard", flush=True)


if __name__ == "__main__":
    soda = str(Path(sys.argv[1]).resolve(strict=True))
    namespaces = [os.readlink(f"/proc/self/ns/{name}") for name in ("mnt", "net")]
    if sys.argv[2:] == ["--wayland"]:
        main(soda, "Wayland")
    elif len(sys.argv) == 5 and sys.argv[2] == "--isolated":
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[3:], strict=True))
        main(soda, "X11")
    else:
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net",
                        sys.executable, str(Path(__file__).resolve()), soda, "--isolated", *namespaces], check=True)
