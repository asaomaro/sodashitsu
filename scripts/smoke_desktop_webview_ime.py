"""Verify real Japanese IME composition in the distributed GTK WebView."""
import base64
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from urllib.parse import parse_qs, urlsplit

import desktop_accessibility as gui
from smoke_agent_conversation import login
from smoke_desktop_webview import (
    ENTRY, TERMINAL, TOKEN, WINDOW, close, observe_vue, physical_type, trace_browser, visible_terminal_line, window,
)
from smoke_desktop_webview_clipboard import clipboard_probe, files, paste_image, reads, received
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import IMAGES, selection, terminate, x11
from smoke_terminal_input import INNER, create_pane, payload, requests

PROFILE = """[Groups/0]
Name=Default
Default Layout=us
DefaultIM=mozc
[Groups/0/Items/0]
Name=keyboard-us
Layout=
[Groups/0/Items/1]
Name=mozc
Layout=
[GroupOrder]
0=Default
"""

OBSERVE = '''let sequence = 0;
for (const name of ['compositionstart', 'compositionupdate', 'compositionend']) {
  document.addEventListener(name, event => {
    const target = event.target;
    if (event.isTrusted && target instanceof Element && target.classList.contains('xterm-helper-textarea')) {
      fetch('/ime-event?' + new URLSearchParams({name, text: event.data, sequence: ++sequence}));
    }
  }, true);
}
fetch('/ime-ready');'''.encode()


def remote(*args):
    return subprocess.run(["fcitx5-remote", *args], stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL, text=True, timeout=2)


@contextmanager
def ime(root):
    config = Path(os.environ["XDG_CONFIG_HOME"]) / "fcitx5"
    config.mkdir(mode=0o700)
    (config / "profile").write_text(PROFILE)
    (config / "config").write_text("[Behavior]\nPreeditEnabledByDefault=True\n")
    os.environ.update({"GTK_IM_MODULE": "fcitx", "XMODIFIERS": "@im=fcitx"})
    log = root / "fcitx.log"
    with log.open("wb") as log_file:
        child = subprocess.Popen(["fcitx5", "-D", "--disable", "wayland,waylandim,notifications"],
                                 stdout=log_file, stderr=log_file, stdin=subprocess.DEVNULL)
    try:
        def ready():
            assert child.poll() is None, log.read_text()
            return remote("--check").returncode == 0

        fixture.until(ready)
        assert remote("-c").returncode == 0
        yield
    finally:
        terminate(child)


def events(arrivals):
    observed = []
    for path in arrivals:
        if path.startswith(b"/ime-event?"):
            params = parse_qs(urlsplit(path.decode()).query, keep_blank_values=True)
            observed.append((int(params["sequence"][0]), params["name"][0], params["text"][0]))
    return [(name, text) for _, name, text in sorted(observed)]


def type_with_ime(screen, child, display, root, project, state, tap, arrivals, target):
    surface = screen.observe(child.pid, ENTRY, TERMINAL)
    offset = len(tap.commands)
    physical_type("a", surface[TERMINAL], click=True)
    fixture.until(lambda: received(project) == b"a")
    assert remote("-s", "mozc").returncode == 0
    assert remote("-o").returncode == 0
    assert remote("-n").stdout.strip() == "mozc" and remote().stdout.strip() == "2"
    physical_type("nihon ", None)
    try:
        fixture.until(lambda: any(name == "compositionupdate" and text for name, text in events(arrivals)))
    except AssertionError as error:
        raise AssertionError((events(arrivals), received(project))) from error
    assert any(name == "compositionstart" for name, _ in events(arrivals))
    assert received(project) == b"a"
    assert [payload(item) for item in requests(tap, offset)] == [b"a"]
    upload_route = f"POST /api/v1/panes/{target[0]}/clipboard-image ".encode()

    def uploads():
        return [line for line in tap.http_requests if line.startswith(upload_route)]

    image = base64.b64decode(IMAGES["png"])
    with selection(display, "image/png", image):
        paste_image(screen, child)
        assert not reads(root) and not files(state)
        assert not uploads()
        assert received(project) == b"a"
        assert not any(name == "compositionend" for name, _ in events(arrivals))
        physical_type("\n", None)
        fixture.until(lambda: ("compositionend", "日本") in events(arrivals))
        expected = "a日本".encode()
        fixture.until(lambda: received(project) == expected)
        assert remote("-n").stdout.strip() == "mozc" and remote().stdout.strip() == "2"
        paste_image(screen, child)
        fixture.until(lambda: len(files(state)) == 1)
    path, = files(state)
    assert path.read_bytes() == image
    expected += os.fsencode(path)
    fixture.until(lambda: received(project) == expected)
    assert reads(root) == ["TARGETS", "image/png"]
    assert len(uploads()) == 1
    assert remote("-c").returncode == 0
    physical_type("z", None)
    expected += b"z"
    fixture.until(lambda: received(project) == expected)
    observed = requests(tap, offset)
    assert b"".join(payload(item) for item in observed) == expected
    assert all((item["params"]["pane_id"], item["params"]["run_id"]) == target for item in observed)
    assert [text for name, text in events(arrivals) if name == "compositionend"] == ["日本"]
    print("ok real Fcitx5/Mozc preedit sent no PTY data and explicit commit sent 日本 once to the same run", flush=True)
    print("ok the native image command was inactive during composition and afterwards pasted the exact PNG path", flush=True)


def main(soda, desktop):
    fixture.binary = str(soda)
    gui.WINDOW = WINDOW
    with tempfile.TemporaryDirectory(prefix="soda-webview-ime-") as directory, ExitStack() as stack:
        root = Path(directory)
        display_root, project = root / "display", root / "project"
        display_root.mkdir(mode=0o700)
        project.mkdir(mode=0o700)
        display = stack.enter_context(x11(display_root))
        for variable in ("SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY", "WSL_INTEROP", "WSL_DISTRO_NAME", "WAYLAND_DISPLAY",
                         "FCITX_DBUS_ADDRESS"):
            os.environ.pop(variable, None)
        os.environ.update({"DISPLAY": display["DISPLAY"], "XAUTHORITY": display["XAUTHORITY"],
            "GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0", "PATH": clipboard_probe(root), "TMPDIR": str(root)})
        stack.enter_context(ime(root))
        screen = gui.Screen()
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        state = root / "state"
        env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(state, env, project))
        target = create_pane(url, login(url, token), project, program)
        observe, arrivals = observe_vue(url, OBSERVE, (b"/ime-ready", b"/ime-event?"))
        tap = stack.enter_context(trace_browser(url, local_http=observe, capture_requests=True))
        with window(desktop, tap.url) as child:
            form = screen.observe(child.pid, WINDOW, TOKEN, "ログイン")
            physical_type(token + "\n", form[TOKEN])
            visible_terminal_line(screen, child, "INPUT_READY")
            fixture.until(lambda: b"/ime-ready" in arrivals)
            type_with_ime(screen, child, display, root, project, state, tap, arrivals, target)
            close(screen, child)


def run_isolated_ime(check, binary_count):
    arguments = sys.argv[1:]
    paths = [Path(value).resolve(strict=True) for value in arguments[:binary_count]]
    assert len(paths) == binary_count
    flags = arguments[binary_count:]
    namespaces = [os.readlink(f"/proc/self/ns/{kind}") for kind in ("mnt", "net", "pid")]
    if len(flags) == 4 and flags[0] == "--isolated":
        assert os.getuid() != 0, "the IME fixture must run as a non-root user"
        assert all(own != parent for own, parent in zip(namespaces, flags[1:], strict=True))
        check(*paths)
    else:
        assert not flags
        with tempfile.TemporaryDirectory(prefix="soda-ime-session-") as session:
            bus_env = dict(os.environ)
            for variable in ("DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS",
                             "XDG_CONFIG_DIRS", "XDG_DATA_DIRS", "SODA_SESSION"):
                bus_env.pop(variable, None)
            for name, field in (("home", "HOME"), ("runtime", "XDG_RUNTIME_DIR"), ("config", "XDG_CONFIG_HOME"),
                                ("data", "XDG_DATA_HOME"), ("state", "XDG_STATE_HOME"), ("cache", "XDG_CACHE_HOME")):
                path = Path(session) / name
                path.mkdir(mode=0o700)
                bus_env[field] = str(path)
            bus_env["DBUS_SYSTEM_BUS_ADDRESS"] = f"unix:path={session}/no-system-bus"
            subprocess.run(["unshare", "--user", "--map-current-user", "--keep-caps", "--mount", "--propagation", "private",
                            "--net", "--pid", "--fork", "--kill-child", "--mount-proc",
                            "dbus-run-session", "--", sys.executable, str(Path(sys.argv[0]).resolve()),
                            *(str(path) for path in paths), "--isolated", *namespaces], env=bus_env, check=True)


if __name__ == "__main__":
    run_isolated_ime(main, 2)
