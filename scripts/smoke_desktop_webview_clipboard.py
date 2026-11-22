"""Observe native WebView image paste through a private X11 selection and real PTYs."""
import base64
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import time
from urllib.request import urlopen
import zlib

import desktop_accessibility as gui
from smoke_agent_conversation import login
from smoke_agent_extra_detection import pane_status, with_socket
from smoke_desktop_webview import (
    ENTRY, TERMINAL, TOKEN, WINDOW, close, fixture_http, no_living_process, physical_type,
    trace_browser, visible_terminal_line, window,
)
import smoke_machine_ssh as fixture
from smoke_terminal_cycle import split, stop
from smoke_terminal_clipboard import IMAGES, MAX_IMAGE_BYTES, selection, x11
from smoke_terminal_input import BEGIN_PASTE, END_PASTE, INNER, create_pane, payload, requests

PASTE = "画像を貼り付け"


def observe_result_events(url):
    with urlopen(url, timeout=3) as response:
        csp = response.headers["Content-Security-Policy"].encode()
        index = response.read().replace(b"</head>", b'<script src="/clipboard-observer.js"></script></head>', 1)
    script = b'''document.addEventListener('soda-native-clipboard-result', event => {
  if (event.detail.data) fetch('/clipboard-observed');
});
fetch('/clipboard-observer-ready');'''
    arrivals = []

    def serve(start):
        if start.startswith(b"GET / HTTP/"):
            content = index
            headers = b"Content-Type: text/html; charset=utf-8\r\nContent-Security-Policy: " + csp + b"\r\n"
        elif start.startswith(b"GET /clipboard-observer.js HTTP/"):
            content = script
            headers = b"Content-Type: application/javascript\r\n"
        elif start.startswith((b"GET /clipboard-observed HTTP/", b"GET /clipboard-observer-ready HTTP/")):
            arrivals.append(start.split()[1])
            content = headers = b""
        else:
            return None
        return (b"HTTP/1.1 200 OK\r\nConnection: close\r\nCache-Control: no-store\r\n" + headers
                + f"Content-Length: {len(content)}\r\n\r\n".encode() + content)

    return serve, arrivals


def clipboard_probe(root):
    tools = root / "tools"
    tools.mkdir()
    helper = tools / "xclip"
    helper.write_text('''#!/usr/bin/python3
import os
from pathlib import Path
import sys
import time

root = Path(__file__).parent.parent
assert 'SODA_SESSION' not in os.environ
target = sys.argv[sys.argv.index('-target') + 1]
with (root / 'clipboard-reads').open('a') as record:
    print(target, file=record)
if target.startswith('image/') and (root / 'hold-image').exists():
    pid = os.getpid()
    fields = Path(f'/proc/{pid}/stat').read_text().rsplit(') ', 1)[1].split()
    (root / 'image-reader').write_text(f'{pid} {fields[19]}')
    while (root / 'hold-image').exists():
        time.sleep(0.01)
os.execv('/usr/bin/xclip', ['/usr/bin/xclip', *sys.argv[1:]])
''')
    helper.chmod(0o700)
    return f"{tools}:/usr/bin:/bin"


def connect(screen, child, token, marker):
    form = screen.observe(child.pid, WINDOW, TOKEN, "ログイン", PASTE)
    physical_type(token + "\n", form[TOKEN])
    screen.observe(child.pid, ENTRY, "ログアウト", absent=(TOKEN,))
    visible_terminal_line(screen, child, marker)


def focus_terminal(screen, child):
    physical_type("", screen.observe(child.pid, TERMINAL)[TERMINAL], click=True)


def paste_image(screen, child):
    physical_type("", screen.observe(child.pid, PASTE)[PASTE], click=True)


def received(project):
    path = project / "received"
    return path.read_bytes() if path.exists() else b""


def files(state):
    return {path for path in (state / "clipboard-images").glob("soda-image-*")}


def reads(root):
    path = root / "clipboard-reads"
    return path.read_text().splitlines() if path.exists() else []


def key(screen, child, text):
    physical_type(text, screen.observe(child.pid, ENTRY)[ENTRY])


def maximum_png():
    png = base64.b64decode(IMAGES["png"])
    title = b"Sodashitsu\0"
    text_bytes = MAX_IMAGE_BYTES - len(png) - 12
    chunk = b"tEXt" + title + b"x" * (text_bytes - len(title))
    return png[:-12] + struct.pack(">I", text_bytes) + chunk + struct.pack(">I", zlib.crc32(chunk)) + png[-12:]


def positive_images(screen, child, display, state, project, tap, target):
    focus_terminal(screen, child)
    key(screen, child, "a")
    fixture.until(lambda: received(project) == b"a")
    previous = b"a"
    images = [(kind, base64.b64decode(encoded)) for kind, encoded in IMAGES.items()]
    boundary = maximum_png()
    assert len(boundary) == MAX_IMAGE_BYTES
    images.append(("png", boundary))
    bracketed = False
    for kind, image in images:
        before = files(state)
        start = len(tap.commands)
        with selection(display, f"image/{kind}", image):
            paste_image(screen, child)
            fixture.until(lambda: len(files(state) - before) == 1)
        path, = files(state) - before
        assert path.read_bytes() == image
        assert path.suffix == (".jpg" if kind == "jpeg" else "." + kind), path
        data = os.fsencode(path)
        if bracketed:
            data = BEGIN_PASTE + data + END_PASTE
        previous += data
        fixture.until(lambda: received(project) == previous)
        transfer, = requests(tap, start)
        assert (transfer["params"]["pane_id"], transfer["params"]["run_id"]) == target
        assert payload(transfer) == data
        if kind == "gif":
            (project / "application-mode").touch()
            visible_terminal_line(screen, child, "INPUT_APPLICATION")
            bracketed = True
    key(screen, child, "z")
    fixture.until(lambda: received(project) == previous + b"z")
    print("ok WebKit saved all four X11 image formats and the exact 16 MiB limit byte-for-byte, with paths and normal keys in the same real PTY", flush=True)


def invalid_images(screen, child, display, root, state, project, tap):
    current = received(project)
    existing = files(state)
    start = len(tap.commands)
    png = base64.b64decode(IMAGES["png"])
    with selection(display, "image/png", png):
        button = screen.observe(child.pid, "ログアウト")["ログアウト"]
        physical_type("", button)
        assert button.get_state_set().contains(screen.atspi.StateType.FOCUSED)
        before = reads(root)
        paste_image(screen, child)
        assert reads(root) == before, "a native read started without terminal focus"
    focus_terminal(screen, child)
    for mime, content, targets in (
        ("UTF8_STRING", b"only text", ["TARGETS"]),
        ("image/png", b"not a PNG", ["TARGETS", "image/png"]),
        ("image/png", png + bytes(MAX_IMAGE_BYTES + 1 - len(png)), ["TARGETS", "image/png"]),
    ):
        before = len(reads(root))
        with selection(display, mime, content):
            paste_image(screen, child)
            try:
                fixture.until(lambda: reads(root)[before:] == targets, timeout=1)
            except AssertionError as error:
                raise AssertionError((mime, len(content), reads(root)[before:], targets)) from error
            key(screen, child, "n")
            current += b"n"
            fixture.until(lambda: received(project) == current)
        assert reads(root)[before:] == targets
        assert files(state) == existing
    assert [payload(item) for item in requests(tap, start)] == [b"n"] * 3
    print("ok no native read without terminal focus and no file, path or fallback key for text-only, invalid or oversized data", flush=True)


@contextmanager
def held_image(root, display, screen, child):
    marker = root / "image-reader"
    marker.unlink(missing_ok=True)
    gate = root / "hold-image"
    gate.touch()
    try:
        with selection(display, "image/png", base64.b64decode(IMAGES["png"])):
            paste_image(screen, child)
            fixture.until(lambda: marker.exists() and len(marker.read_text().split()) == 2, timeout=1)
            pid, started = marker.read_text().split()
            process = {pid: ("xclip", started)}
            assert not no_living_process(process), "the clipboard read did not overlap the operation"
            yield gate, process
            fixture.until(lambda: no_living_process(process), timeout=3)
    finally:
        gate.unlink(missing_ok=True)


def select_pane(screen, child, target):
    label = f"端末 {target[0][:8]} を選択"
    button = screen.observe(child.pid, label)[label]
    physical_type("", button, click=True)
    flags = screen.atspi.StateType
    try:
        fixture.until(lambda: set(button.get_state_set().get_states()).intersection({flags.CHECKED, flags.PRESSED}),
                      timeout=1)
    except AssertionError as error:
        raise AssertionError((label, button.get_state_set().get_states())) from error


def release(active):
    gate, process = active
    assert not no_living_process(process), "the helper expired before the identity changed"
    gate.unlink()


def stale_pty_images(screen, child, display, root, state, projects, tap, url, operator, target, other, arrivals):
    existing = files(state)
    baseline = [received(project) for project in projects]
    received_events = list(arrivals)
    start = len(tap.commands)
    first, second = projects
    visible_terminal_line(screen, child, "OTHER_READY")
    select_pane(screen, child, target)
    with held_image(root, display, screen, child) as active:
        select_pane(screen, child, other)
        release(active)
    physical_type("b", None)
    fixture.until(lambda: received(second) == baseline[1] + b"b")
    baseline[1] += b"b"

    socket = with_socket(url, operator)
    fresh_run = None
    try:
        with held_image(root, display, screen, child) as active:
            stop(url, operator, socket, other)
            start_button = screen.observe(child.pid, "起動")["起動"]
            fixture.until(lambda: start_button.get_state_set().contains(screen.atspi.StateType.SENSITIVE), timeout=1)
            assert start_button.do_action(0)

            def new_run():
                nonlocal fresh_run
                current = pane_status(url, operator, other[0])
                if current["status"] == "running" and current["run_id"] != other[1]:
                    fresh_run = current["run_id"]
                return fresh_run

            fixture.until(new_run, timeout=1)
            fixture.until(lambda: any(item.get("method") == "pane_ack" and
                          item["params"]["run_id"] == fresh_run for item in tap.commands[start:]), timeout=1)
            release(active)
    finally:
        socket.socket.close()
    select_pane(screen, child, other)
    physical_type("r", None)
    fixture.until(lambda: received(second) == baseline[1] + b"r")
    baseline[1] += b"r"

    before = len(tap.browser_sockets)
    with held_image(root, display, screen, child) as active:
        reconnect = screen.observe(child.pid, "再接続")["再接続"]
        assert reconnect.do_action(0)
        fixture.until(lambda: len(tap.browser_sockets) == before + 1 and tap.browser_sockets[before - 1].is_set(), timeout=1)
        release(active)
    screen.observe(child.pid, "ログアウト", "OTHER_READY")
    select_pane(screen, child, other)
    physical_type("w", None)
    fixture.until(lambda: received(second) == baseline[1] + b"w")
    baseline[1] += b"w"

    with held_image(root, display, screen, child) as active:
        logout = screen.observe(child.pid, "ログアウト")["ログアウト"]
        physical_type("", logout, click=True)
        screen.observe(child.pid, TOKEN, absent=(ENTRY,))
        release(active)
    assert [received(first), received(second)] == baseline
    assert files(state) == existing
    assert arrivals == received_events, "the actual Vue document observed stale native image bytes"
    observed = requests(tap, start)
    assert [payload(item) for item in observed] == [b"b", b"r", b"w"]
    assert [item["params"]["run_id"] for item in observed] == [other[1], fresh_run, fresh_run]
    print("ok real Vue received no stale result bytes on pane selection, a freshly painted run, socket replacement or logout", flush=True)


def document_generation(desktop, screen, root, display):
    # A real same-origin navigation replaces the document without closing GTK.
    # Both documents accept native starts and independently record actual result delivery.
    page = '''<!doctype html><html><body>
<h1>{title}</h1><input aria-label="Clipboard receiver" autofocus>
<a href="/?fresh">Replace document</a><script>
document.addEventListener('soda-native-clipboard-start', event => {{
  document[Symbol.for('soda-native-clipboard-transfer')] = event.detail;
  event.preventDefault();
}});
document.addEventListener('soda-native-clipboard-result', event => {{
  fetch('/received?' + location.search.slice(1) + '&valid=' + Boolean(event.detail.data));
}});
</script></body></html>'''

    def respond(path):
        title = "New document" if path == "/?fresh" else "Old document"
        return 200, {}, page.format(title=title)

    with fixture_http(respond) as (url, visited), window(desktop, url) as child:
        old = screen.observe(child.pid, "Old document", "Clipboard receiver", "Replace document")
        physical_type("", old["Clipboard receiver"], click=True)
        with held_image(root, display, screen, child) as active:
            physical_type("", old["Replace document"], click=True)
            screen.observe(child.pid, "New document", absent=("Old document",))
            release(active)
        new = screen.observe(child.pid, "Clipboard receiver")
        physical_type("", new["Clipboard receiver"], click=True)
        with selection(display, "image/png", base64.b64decode(IMAGES["png"])):
            paste_image(screen, child)
            fixture.until(lambda: "/received?fresh&valid=true" in visited)
        assert [path for path in visited if path.startswith("/received?")] == ["/received?fresh&valid=true"]
        with held_image(root, display, screen, child) as (_, process):
            before = time.monotonic()
            close(screen, child)
            assert no_living_process(process), "closing the window abandoned a live X11 helper"
            assert time.monotonic() - before < 1.5, "closure waited for the held read deadline"
        assert [path for path in visited if path.startswith("/received?")] == ["/received?fresh&valid=true"]
    print("ok delayed bytes cannot enter a replacement document, and closing GTK cancels and reaps a blocked X11 helper", flush=True)


def main(soda, desktop):
    gui.WINDOW = WINDOW
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix="soda-native-webview-paste-") as directory, ExitStack() as stack:
        root = Path(directory)
        display_root = root / "display"
        display_root.mkdir(mode=0o700)
        display = stack.enter_context(x11(display_root))
        for variable in ("SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY", "WSL_INTEROP", "WSL_DISTRO_NAME", "WAYLAND_DISPLAY"):
            os.environ.pop(variable, None)
        os.environ.update(display)
        os.environ.update({"GDK_BACKEND": "x11", "WAYLAND_DISPLAY": "unused-test-wayland",
                           "NO_AT_BRIDGE": "0", "PATH": clipboard_probe(root)})
        screen = gui.Screen()
        project, second = root / "project-a", root / "project-b"
        for directory in (project, second):
            directory.mkdir(mode=0o700)
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        other_program = root / "other-inner"
        other_program.write_text(INNER.replace("INPUT_READY", "OTHER_READY"))
        other_program.chmod(0o700)
        state = root / "state"
        env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(state, env, project))
        operator = login(url, token)
        target = create_pane(url, operator, project, program)
        observe, arrivals = observe_result_events(url)
        tap = stack.enter_context(trace_browser(url, local_http=observe))
        with urlopen(url + "/assets/app.js", timeout=3) as frontend:
            assert b"soda-native-clipboard-start" in frontend.read(), "server does not embed the Vue receiver"
        with window(desktop, tap.url) as child:
            paste_image(screen, child)
            assert not (root / "clipboard-reads").exists()
            connect(screen, child, token, "INPUT_READY")
            fixture.until(lambda: b"/clipboard-observer-ready" in arrivals)
            assert not reads(root), "the page loaded the native clipboard before an explicit paste"
            positive_images(screen, child, display, state, project, tap, target)
            fixture.until(lambda: arrivals.count(b"/clipboard-observed") == 5)
            invalid_images(screen, child, display, root, state, project, tap)
            fixture.until(lambda: arrivals.count(b"/clipboard-observed") == 6)
            other = split(url, operator, target[0], second, other_program)
            stale_pty_images(screen, child, display, root, state, (project, second), tap, url, operator, target, other, arrivals)
            close(screen, child)
        document_generation(desktop, screen, root, display)


if __name__ == "__main__":
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:3]]
    namespaces = [os.readlink(f"/proc/self/ns/{kind}") for kind in ("mnt", "net")]
    if len(sys.argv) == 6 and sys.argv[3] == "--isolated":
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[4:], strict=True))
        main(*paths)
    else:
        assert len(sys.argv) == 3
        subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private",
                        "--net", "dbus-run-session", "--", sys.executable, str(Path(__file__).resolve()),
                        *(str(path) for path in paths), "--isolated", *namespaces], check=True)
