"""Exercise the GTK Wayland image action in actual WebKit and Rust PTYs."""
from contextlib import ExitStack, contextmanager
import base64
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

import desktop_accessibility as gui
from smoke_agent_conversation import login
from smoke_desktop_agent_webview import AGENT_WINDOW, arguments, start_pane
from smoke_desktop_webview import (
    ENTRY, TERMINAL, TOKEN, WINDOW, close, no_living_process, observe_vue, processes_of, trace_browser,
    visible_terminal_line, window,
)
from smoke_desktop_webview_clipboard import PASTE, files, maximum_png, reads, received
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import IMAGES, MAX_IMAGE_BYTES, selection, wayland, x11
from smoke_terminal_input import INNER, payload, requests

PNG = base64.b64decode(IMAGES["png"])
READY = b"/clipboard-observer-ready"
DATA = b"/clipboard-observed"
EMPTY = b"/clipboard-empty"
START = b"/clipboard-start/"
OTHER = START + b"other/false"
OBSERVE = b"""document.addEventListener('soda-native-clipboard-start', event => {
  const scope = event.target instanceof Element && event.target.classList.contains('xterm-helper-textarea')
    ? 'terminal' : 'other';
  queueMicrotask(() => fetch('/clipboard-start/' + scope + '/' + (
    event.defaultPrevented && document[Symbol.for('soda-native-clipboard-transfer')] === event.detail)));
}, true);
document.addEventListener('soda-native-clipboard-result', event => {
  fetch(event.detail.data ? '/clipboard-observed' : '/clipboard-empty');
}, true);
fetch('/clipboard-observer-ready');"""


def probe(root, display):
    helper = shutil.which("wl-paste", path=display["PATH"])
    assert helper
    wrappers = root / "tools"
    wrappers.mkdir()
    script = wrappers / "wl-paste"
    script.write_text(f'''#!/usr/bin/python3
import os
from pathlib import Path
import sys
import time

root = Path(__file__).parent.parent
assert "SODA_SESSION" not in os.environ
assert "DISPLAY" not in os.environ
assert sys.argv[1:3] == ["--seat", "seat0"]
args = sys.argv[3:]
assert args == ["--list-types"] or (len(args) == 2 and args[0] == "--type")
target = args[-1]
with (root / "clipboard-reads").open("a") as trace:
    print(target, file=trace)
gate = root / "hold-image"
if target.startswith("image/") and gate.exists():
    pid = os.getpid()
    fields = Path(f"/proc/{{pid}}/stat").read_text().rsplit(") ", 1)[1].split()
    (root / "image-reader").write_text(f"{{pid}} {{fields[19]}}")
    while gate.exists():
        time.sleep(0.01)
os.execv({helper!r}, [{helper!r}, *args])
''')
    script.chmod(0o700)
    x11_probe = wrappers / "xclip"
    x11_probe.write_text(f'#!/bin/sh\n: > "{root / "wrong-backend"}"\nexit 1\n')
    x11_probe.chmod(0o700)
    return f"{wrappers}:{display['PATH']}"


def focus(button, screen):
    assert button.get_component_iface().grab_focus()
    fixture.until(lambda: button.get_state_set().contains(screen.atspi.StateType.FOCUSED))


def type_keys(*args):
    subprocess.run(["wtype", "-s", "200", *args], check=True, timeout=4)


def activate(button):
    assert button.get_n_actions() and button.do_action(0)


def connect(screen, child, token, marker):
    form = screen.observe(child.pid, gui.WINDOW, TOKEN, "ログイン", PASTE)
    assert form[PASTE].get_state_set().contains(screen.atspi.StateType.SENSITIVE), "Wayland image action disabled"
    focus(form[TOKEN], screen)
    type_keys("-d", "15", "--", token)
    entry = form[TOKEN].get_text_iface()
    if entry is not None:
        assert screen.atspi.Text.get_character_count(entry) == len(token)
    activate(form["ログイン"])
    screen.observe(child.pid, ENTRY, TERMINAL, absent=(TOKEN,))
    try:
        visible_terminal_line(screen, child, marker)
    except AssertionError as error:
        raise AssertionError(list(screen.tree(child.pid))) from error
    surface = screen.observe(child.pid, ENTRY, TERMINAL)
    focus(surface[ENTRY], screen)


def paste(screen, child):
    activate(screen.observe(child.pid, PASTE)[PASTE])


def click_and_observe(screen, child, arrivals, expected):
    offset = len(arrivals)
    paste(screen, child)
    fixture.until(lambda: any(path.startswith(START) for path in arrivals[offset:]))
    assert [path for path in arrivals[offset:] if path.startswith(START)] == [expected]


def upload_count(tap, target):
    prefix = f"POST /api/v1/panes/{target[1]}/clipboard-image ".encode()
    return sum(line.startswith(prefix) for line in tap.http_requests)


def positive(screen, child, display, state, project, tap, arrivals, target, images):
    previous = received(project)
    type_keys("--", "a")
    previous += b"a"
    fixture.until(lambda: received(project) == previous)
    for kind, image in images:
        before = files(state)
        offset = len(tap.commands)
        posts = upload_count(tap, target)
        observed = arrivals.count(DATA)
        with selection(display, f"image/{kind}", image):
            click_and_observe(screen, child, arrivals, START + b"terminal/true")
            fixture.until(lambda: len(files(state) - before) == 1, timeout=6)
            fixture.until(lambda: arrivals.count(DATA) == observed + 1)
        path, = files(state) - before
        assert path.read_bytes() == image and upload_count(tap, target) == posts + 1
        previous += os.fsencode(path)
        fixture.until(lambda: received(project) == previous)
        transfer, = requests(tap, offset)
        assert (transfer["params"]["pane_id"], transfer["params"]["run_id"]) == target[1:]
        assert payload(transfer) == os.fsencode(path)
    type_keys("--", "z")
    fixture.until(lambda: received(project) == previous + b"z")


@contextmanager
def hold(screen, child, root, display, arrivals):
    marker = root / "image-reader"
    marker.unlink(missing_ok=True)
    gate = root / "hold-image"
    gate.touch()
    try:
        with selection(display, "image/png", PNG):
            clicked = time.monotonic()
            click_and_observe(screen, child, arrivals, START + b"terminal/true")
            fixture.until(lambda: marker.exists() and len(marker.read_text().split()) == 2, timeout=1)
            pid, started = marker.read_text().split()
            yield gate, {pid: ("wl-paste", started)}, clicked
    finally:
        gate.unlink(missing_ok=True)


def denied(screen, child, display, root, project, state, tap, arrivals, target):
    before = files(state)
    posts = upload_count(tap, target)
    data = received(project)
    observed = arrivals.count(DATA)
    before_read = reads(root)
    offset = len(tap.commands)
    focus(screen.observe(child.pid, "ログアウト")["ログアウト"], screen)
    with selection(display, "image/png", PNG):
        click_and_observe(screen, child, arrivals, OTHER)
        assert reads(root) == before_read
    focus(screen.observe(child.pid, ENTRY)[ENTRY], screen)
    oversized = PNG + bytes(MAX_IMAGE_BYTES - len(PNG) + 1)
    empty = arrivals.count(EMPTY)
    with selection(display, "image/png", oversized):
        click_and_observe(screen, child, arrivals, START + b"terminal/true")
        fixture.until(lambda: reads(root)[len(before_read):] == ["--list-types", "image/png"], timeout=1)
        fixture.until(lambda: arrivals.count(EMPTY) == empty + 1)
    with hold(screen, child, root, display, arrivals) as (_, process, _):
        assert not no_living_process(process)
        fixture.until(lambda: no_living_process(process), timeout=3)
    focus(screen.observe(child.pid, "ログアウト")["ログアウト"], screen)
    observe_rejected_click(screen, child, arrivals)
    focus(screen.observe(child.pid, ENTRY)[ENTRY], screen)
    assert arrivals.count(DATA) == observed
    assert files(state) == before and upload_count(tap, target) == posts
    assert received(project) == data and not requests(tap, offset)


def expired_document(screen, child, root, display, state, tap, arrivals, target):
    before = files(state)
    observed = arrivals.count(DATA)
    posts = upload_count(tap, target)
    with hold(screen, child, root, display, arrivals) as (gate, process, _):
        activate(screen.observe(child.pid, "ログアウト")["ログアウト"])
        screen.observe(child.pid, TOKEN, absent=(ENTRY, TERMINAL))
        assert not no_living_process(process)
        gate.unlink()
        fixture.until(lambda: no_living_process(process))
    # A click after Rust has finished the previous transfer yields a new browser
    # start event, even though the current document rejects it.
    observe_rejected_click(screen, child, arrivals)
    assert arrivals.count(DATA) == observed
    assert files(state) == before and upload_count(tap, target) == posts


def observe_rejected_click(screen, child, arrivals):
    offset = len(arrivals)

    def processed():
        if any(path.startswith(START) for path in arrivals[offset:]):
            return True
        paste(screen, child)
        return False

    fixture.until(processed)
    assert [path for path in arrivals[offset:] if path.startswith(START)][0] == OTHER


def close_while_held(screen, child, process, clicked):
    helpers = processes_of(child.pid)
    assert any(name.startswith("WebKitWebProc") for name, _ in helpers.values())
    assert not no_living_process(process)
    activate(screen.observe(child.pid, "閉じる")["閉じる"])
    fixture.until(lambda: no_living_process(process), timeout=1)
    assert time.monotonic() - clicked < 1.5
    assert child.wait(timeout=6) == 0
    fixture.until(lambda: no_living_process(helpers))


def second_seat(screen, child, root, display, state, tap, arrivals, target):
    before = files(state)
    posts = upload_count(tap, target)
    observed = arrivals.count(DATA)
    empty = arrivals.count(EMPTY)
    offset = len(arrivals)
    ipc, = Path(display["XDG_RUNTIME_DIR"]).glob("sway-ipc.*.sock")
    tool_env = dict(display)
    if libraries := os.environ.get("SODA_TEST_SWAY_LIBRARIES"):
        tool_env["LD_LIBRARY_PATH"] = libraries
    with hold(screen, child, root, display, arrivals) as (gate, process, clicked):
        assert not no_living_process(process)
        subprocess.run(["swaymsg", "-s", str(ipc), "seat", "soda_second", "fallback", "false"],
                       check=True, timeout=1, env=tool_env, stdout=subprocess.DEVNULL)
        registry = subprocess.check_output(["wayland-info"], timeout=1, env=display)
        assert b"name: seat0\n" in registry and b"name: soda_second\n" in registry
        # GTK may omit a seat that has no active input devices. Release the
        # original read and observe the independent registry check rejecting it.
        gate.unlink()
        fixture.until(lambda: no_living_process(process), timeout=1)
        try:
            fixture.until(lambda: arrivals.count(EMPTY) == empty + 1, timeout=1)
        except AssertionError as error:
            raise AssertionError(("WebKit events after adding a second seat", arrivals[offset:])) from error
        assert time.monotonic() - clicked < 1.5
    previous = reads(root)
    if screen.observe(child.pid, PASTE)[PASTE].get_state_set().contains(screen.atspi.StateType.SENSITIVE):
        click_and_observe(screen, child, arrivals, START + b"terminal/true")
        fixture.until(lambda: arrivals.count(EMPTY) == empty + 2, timeout=1)
    assert reads(root) == previous and arrivals.count(DATA) == observed
    assert files(state) == before and upload_count(tap, target) == posts


def main(soda, desktop):
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix="soda-wayland-webview-") as directory, ExitStack() as stack:
        root = Path(directory)
        xdir, project = root / "x11", root / "project"
        xdir.mkdir(mode=0o700)
        project.mkdir(mode=0o700)
        xdisplay = stack.enter_context(x11(xdir))
        display = stack.enter_context(wayland(root, "1200x800"))
        for name in ("SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY", "WSL_INTEROP", "WSL_DISTRO_NAME", "WAYLAND_SOCKET"):
            os.environ.pop(name, None)
        os.environ.update({**xdisplay, **display, "GDK_BACKEND": "wayland", "NO_AT_BRIDGE": "0",
                           "PATH": probe(root, display), "TMPDIR": str(root)})
        screen = gui.Screen()
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        state = root / "state"
        env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(state, env, project))
        target = start_pane(url, login(url, token), project, program)
        observe, arrivals = observe_vue(url, OBSERVE, (READY, DATA, EMPTY, START))
        tap = stack.enter_context(trace_browser(url, local_http=observe, capture_requests=True))
        stack.enter_context(selection(xdisplay, "image/png", PNG))

        gui.WINDOW = WINDOW
        with window(desktop, tap.url) as child:
            connect(screen, child, token, "INPUT_READY")
            fixture.until(lambda: READY in arrivals)
            images = [(kind, base64.b64decode(encoded)) for kind, encoded in IMAGES.items()]
            images.append(("png", maximum_png()))
            positive(screen, child, display, state, project, tap, arrivals, target, images)
            denied(screen, child, display, root, project, state, tap, arrivals, target)
            expired_document(screen, child, root, display, state, tap, arrivals, target)
            close(screen, child)

        gui.WINDOW = AGENT_WINDOW
        with window(desktop, tap.url, arguments(target)) as child:
            connect(screen, child, token, "INPUT_READY")
            positive(screen, child, display, state, project, tap, arrivals, target, [("png", PNG)])
            with hold(screen, child, root, display, arrivals) as (_, process, clicked):
                close_while_held(screen, child, process, clicked)

        gui.WINDOW = WINDOW
        with window(desktop, tap.url) as child:
            connect(screen, child, token, "INPUT_READY")
            second_seat(screen, child, root, display, state, tap, arrivals, target)
            close(screen, child)
        assert not (root / "wrong-backend").exists()
        print("ok real Sway and WebKit: correct backend, four image formats, 16 MiB limit, same-run terminal keys and paths")
        print("ok Wayland image reads require focus; expiry, document logout and GTK closure discard or reap the reader")
        print("ok Sway seat0 was used for both reads, and adding a second seat discarded the in-flight image before its deadline")


if __name__ == "__main__":
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:3]]
    namespaces = [os.readlink(f"/proc/self/ns/{kind}") for kind in ("mnt", "net", "pid")]
    if len(sys.argv) == 7 and sys.argv[3] == "--isolated":
        assert os.getuid() != 0 and all(own != parent for own, parent in zip(namespaces, sys.argv[4:], strict=True))
        main(*paths)
    else:
        assert len(sys.argv) == 3
        with tempfile.TemporaryDirectory(prefix="soda-wayland-webview-session-") as session:
            env = dict(os.environ)
            for variable in ("DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS"):
                env.pop(variable, None)
            for variable in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME",
                             "XDG_RUNTIME_DIR"):
                path = Path(session) / variable
                path.mkdir(mode=0o700)
                env[variable] = str(path)
            env["DBUS_SYSTEM_BUS_ADDRESS"] = f"unix:path={session}/no-system-bus"
            subprocess.run(["unshare", "--user", "--map-current-user", "--keep-caps", "--mount", "--propagation",
                            "private", "--net", "--pid", "--fork", "--kill-child", "--mount-proc",
                            "dbus-run-session", "--", sys.executable, str(Path(__file__).resolve()),
                            *(str(path) for path in paths), "--isolated", *namespaces], env=env, check=True)
