"""Observe a dedicated GTK agent window against actual Rust HTTP, WS and PTYs."""
import base64
from contextlib import ExitStack
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
from urllib.request import urlopen
from uuid import uuid4

import desktop_accessibility as gui
from smoke_agent_conversation import login
from smoke_agent_extra_detection import pane_status, with_socket
from smoke_desktop_webview import (
    ENTRY, TERMINAL, TOKEN, WINDOW, close, fixture_http, no_living_process, physical_type,
    trace_browser, visible_terminal_line, window,
)
from smoke_desktop_webview_clipboard import clipboard_probe, held_image, release
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import IMAGES, selection, x11
from smoke_terminal_cycle import stop
from smoke_terminal_input import INNER, payload, requests

AGENT_WINDOW = "エージェント端末 WebView"
PASTE = "画像を貼り付け"
EXPIRED_RUN = "指定された端末の実行は終了したか、別の実行に切り替わりました。"
UNRELATED = ("＋ 新規作成", "右に分割", "ファイル", "接続先 · このPC", "ログアウト")


def start_pane(url, operator, project, program):
    status, _, result = fixture.http(url, "POST", "/api/v1/workspaces",
                                     {"cwd": str(project), "shell": str(program)}, operator)
    assert status == 201, result
    pane = result["pane_id"]
    run = pane_status(url, operator, pane)["run_id"]
    return result["workspace_id"], pane, run


def arguments(target):
    flags = ("--workspace", "--pane", "--run")
    return [item for pair in zip(flags, target, strict=True) for item in pair]


def sign_in(screen, child, token):
    visible = screen.observe(child.pid, gui.WINDOW, TOKEN, "ログイン", absent=(ENTRY,))
    physical_type(token + "\n", visible[TOKEN])


def raw(project):
    path = project / "received"
    return path.read_bytes() if path.exists() else b""


def sent_to(tap, offset, target, data):
    traffic = requests(tap, offset)
    assert b"".join(payload(item) for item in traffic) == data
    assert all((item["params"]["pane_id"], item["params"]["run_id"]) == target[1:] for item in traffic)


def input_from_api(socket, target, data):
    result = socket.input(*target[1:], data)
    assert result["accepted_bytes"] == len(data)


def enter_target(screen, child, token, marker):
    sign_in(screen, child, token)
    visible_terminal_line(screen, child, marker)
    return screen.observe(child.pid, ENTRY, TERMINAL, absent=UNRELATED)


def observe_alert(screen, child, message):
    observed = []

    def contents(node):
        accessible = node.get_text_iface()
        if accessible is not None:
            body = screen.atspi.Text.get_text(accessible, 0, -1)
            if body:
                yield body
        for index in range(node.get_child_count()):
            descendant = node.get_child_at_index(index)
            if descendant is not None:
                yield from contents(descendant)

    def found():
        root = screen.tree(child.pid).get(gui.WINDOW)
        if root is None:
            return False
        observed[:] = contents(root)
        return any(message in text for text in observed)

    try:
        fixture.until(found)
    except AssertionError as error:
        raise AssertionError((message, observed)) from error
    screen.observe(child.pid, gui.WINDOW, absent=(ENTRY, TERMINAL, *UNRELATED))


def current_run(desktop, screen, tap, token, target, project, other, state, root, display, observer):
    gui.WINDOW = AGENT_WINDOW
    with window(desktop, tap.url, arguments(target)) as child:
        screen.observe(child.pid, AGENT_WINDOW, TOKEN, absent=(ENTRY, TERMINAL))
        assert not tap.browser_sockets and not tap.commands
        surface = enter_target(screen, child, token, "AGENT_B_READY")
        assert "AGENT_A_READY" not in screen.tree(child.pid)
        calls = [command["params"] for command in tap.commands if command.get("method") == "pane_subscribe"]
        assert calls == [{"pane_id": target[1], "run_id": target[2], "inline_images": True}], calls
        start = len(tap.commands)
        physical_type("agent\n", surface[TERMINAL], click=True)
        expected = b"agent\r"
        fixture.until(lambda: raw(project) == expected)
        image = base64.b64decode(IMAGES["png"])
        with selection(display, "image/png", image):
            action = screen.observe(child.pid, PASTE)[PASTE]
            physical_type("", action, click=True)
            saved = state / "clipboard-images"
            fixture.until(lambda: len(list(saved.glob("soda-image-*.png"))) == 1)
        path, = saved.glob("soda-image-*.png")
        assert path.read_bytes() == image
        expected += os.fsencode(path)
        fixture.until(lambda: raw(project) == expected)
        assert raw(other) == b""
        sent_to(tap, start, target, expected)
        assert len(tap.browser_sockets) == 1
        with held_image(root, display, screen, child) as (_, process):
            close(screen, child)
            assert no_living_process(process), "closing the dedicated window retained its clipboard helper"
        assert tap.browser_sockets[0].wait(3), "agent window retained its management socket"
        assert list(saved.glob("soda-image-*.png")) == [path]
        sent_to(tap, start, target, expected)
    input_from_api(observer, target, b"outside")
    fixture.until(lambda: raw(project) == expected + b"outside")
    assert raw(other) == b""
    print("ok the dedicated window painted and sent keys and an image only to the requested real run, then released WebKit and WS", flush=True)


def invalid_launches(desktop, screen, tap, token, target, wrong_workspace, projects):
    before = [raw(project) for project in projects]
    groups = (
        ((wrong_workspace, target[1], target[2]), "指定された端末はこのワークスペースにありません。"),
        ((target[0], target[1], str(uuid4())), EXPIRED_RUN),
    )
    for invalid, message in groups:
        start = len(tap.commands)
        with window(desktop, tap.url, arguments(invalid)) as child:
            sign_in(screen, child, token)
            observe_alert(screen, child, message)
            physical_type("unrelated\n", None)
            assert not [item for item in tap.commands[start:] if item.get("method") == "pane_subscribe"]
            assert not requests(tap, start)
            close(screen, child)
        assert [raw(project) for project in projects] == before
    print("ok authenticated wrong-workspace and stale-run windows neither subscribed nor sent keys", flush=True)


def replaced_connection(desktop, screen, tap, token, target, project, url, state, root, display):
    before = raw(project)
    files = set((state / "clipboard-images").glob("soda-image-*"))
    with window(desktop, tap.url, arguments(target)) as child:
        surface = enter_target(screen, child, token, "AGENT_B_READY")
        physical_type("", surface[TERMINAL], click=True)
        start = len(tap.commands)
        count = len(tap.browser_sockets)
        with held_image(root, display, screen, child) as active:
            tap.browser_connections[-1].shutdown(socket.SHUT_RDWR)
            fixture.until(lambda: tap.browser_sockets[count - 1].is_set() and len(tap.browser_sockets) == count + 1)
            fixture.until(lambda: any(item.get("method") == "pane_ack" and
                          item["params"]["run_id"] == target[2] for item in tap.commands[start:]))
            release(active)
        surface = screen.observe(child.pid, ENTRY, TERMINAL, absent=UNRELATED)
        physical_type("renew", surface[TERMINAL], click=True)
        before += b"renew"
        fixture.until(lambda: raw(project) == before)

        count = len(tap.browser_sockets)
        with held_image(root, display, screen, child) as active:
            candidate = tap.browser_sessions[-1]
            status, _, result = fixture.http(url, "POST", "/api/v1/logout", cookie=candidate)
            assert status == 200 and result == {"authenticated": False}
            assert tap.browser_sockets[count - 1].wait(1), "the revoked browser session kept its management socket"
            screen.observe(child.pid, TOKEN, absent=(ENTRY, TERMINAL))
            release(active)
        surface = enter_target(screen, child, token, "AGENT_B_READY")
        physical_type("again", surface[TERMINAL], click=True)
        fixture.until(lambda: raw(project) == before + b"again")
        sent_to(tap, start, target, b"renewagain")
        assert set((state / "clipboard-images").glob("soda-image-*")) == files
        close(screen, child)
    print("ok the dedicated window recovered the same run after a socket cut and real session revocation without replaying old clipboard data", flush=True)


def replaced_run(desktop, screen, tap, token, target, project, url, state, root, display, operator, observer):
    before = raw(project)
    files = set((state / "clipboard-images").glob("soda-image-*"))
    with window(desktop, tap.url, arguments(target)) as child:
        surface = enter_target(screen, child, token, "AGENT_B_READY")
        physical_type("", surface[TERMINAL], click=True)
        start = len(tap.commands)
        with held_image(root, display, screen, child) as active:
            stop(url, operator, observer, target[1:])
            observe_alert(screen, child, EXPIRED_RUN)
            status, _, result = fixture.http(url, "POST", f"/api/v1/panes/{target[1]}/start", cookie=operator)
            assert status == 200, result
            fresh = pane_status(url, operator, target[1])["run_id"]
            assert fresh and fresh != target[2]
            release(active)
        physical_type("discard\n", None)
        observe_alert(screen, child, EXPIRED_RUN)
        assert not requests(tap, start)
        assert not [item for item in tap.commands[start:] if item.get("method") == "pane_subscribe"]
        assert raw(project) == before
        assert set((state / "clipboard-images").glob("soda-image-*")) == files
        close(screen, child)
    print("ok an open dedicated window stayed invalid after its run stopped and a new run replaced it", flush=True)
    return (*target[:2], fresh)


def run_changed_before_subscribe(desktop, screen, tap, token, target, url, operator, observer):
    status_gate = tap.hold_status(target[1])
    start = len(tap.commands)
    with window(desktop, tap.url, arguments(target)) as child:
        sign_in(screen, child, token)
        try:
            assert status_gate.held.wait(4) and status_gate.response.startswith(b"HTTP/1.1 200")
            assert not [item for item in tap.commands[start:] if item.get("method") == "pane_subscribe"]
            stop(url, operator, observer, target[1:])
            status, _, result = fixture.http(url, "POST", f"/api/v1/panes/{target[1]}/start", cookie=operator)
            assert status == 200, result
            new_run = pane_status(url, operator, target[1])["run_id"]
            assert new_run and new_run != target[2]
        finally:
            status_gate.release.set()
        observe_alert(screen, child, EXPIRED_RUN)
        subscribed = [item["params"] for item in tap.commands[start:] if item.get("method") == "pane_subscribe"]
        assert subscribed == [{"pane_id": target[1], "run_id": target[2], "inline_images": True}], subscribed
        assert not requests(tap, start)
        close(screen, child)
    print("ok a real run change between status receipt and subscription directly invalidated the dedicated window", flush=True)


def same_origin_navigation(desktop, screen, target, other):
    fragment = f"soda-native-agent={other[0]}&amp;pane={other[1]}&amp;run={other[2]}"
    page = f'''<!doctype html><html><body><h1 id="state">Owned document</h1>
<a href="/?replaced#{fragment}" onclick="document.getElementById('state').textContent='Retarget activated'">Retarget</a>
<a href="/?ordinary" onclick="document.getElementById('state').textContent='Ordinary activated'">Ordinary</a>
<button onclick="location.reload()">Reload</button></body></html>'''

    def respond(path):
        return 200, {}, page if path == "/" else "<h1>Unowned document</h1>"

    with fixture_http(respond) as (url, visited), window(desktop, url, arguments(target)) as child:
        for title in ("Retarget", "Ordinary"):
            control = screen.observe(child.pid, title)[title]
            physical_type("", control, click=True)
            unexpected = [path for path in visited if path in ("/?replaced", "/?ordinary")]
            assert not unexpected, ("dedicated browser requested an unowned document", unexpected)
            screen.observe(child.pid, f"{title} activated", "Reload")
        reload = screen.observe(child.pid, "Reload")["Reload"]
        physical_type("", reload, click=True)
        fixture.until(lambda: visited.count("/") == 2)
        screen.observe(child.pid, "Owned document", "Retarget", "Ordinary", absent=("Unowned document",))
        assert not any(path in ("/?replaced", "/?ordinary") for path in visited)
        close(screen, child)
    print("ok the native dedicated window blocked same-origin retarget and ordinary pages while permitting reload of its owned document", flush=True)


def ordinary_launch(desktop, screen, tap, token):
    gui.WINDOW = WINDOW
    with window(desktop, tap.url) as child:
        sign_in(screen, child, token)
        screen.observe(child.pid, ENTRY, "ログアウト", "＋ 新規作成")
        close(screen, child)
    print("ok normal WebView launch still opened the ordinary workspace UI", flush=True)


def main(soda, desktop):
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix="soda-native-agent-webview-") as directory, ExitStack() as stack:
        root = Path(directory)
        display_root = root / "display"
        display_root.mkdir(mode=0o700)
        display = stack.enter_context(x11(display_root))
        for variable in ("SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY", "WSL_INTEROP", "WSL_DISTRO_NAME", "WAYLAND_DISPLAY"):
            os.environ.pop(variable, None)
        os.environ.update({**display, "GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0", "PATH": clipboard_probe(root)})
        screen = gui.Screen()
        projects = [root / f"project-{name}" for name in "ab"]
        for project in projects:
            project.mkdir(mode=0o700)
        first_program = root / "first-inner"
        second_program = root / "second-inner"
        for name, program in zip("AB", (first_program, second_program), strict=True):
            program.write_text(INNER.replace("INPUT_READY", f"AGENT_{name}_READY"))
            program.chmod(0o700)
        state = root / "state"
        env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        server, url, token = stack.enter_context(fixture.server(state, env, projects[0]))
        operator = login(url, token)
        first, second = [start_pane(url, operator, project, program)
                         for project, program in zip(projects, (first_program, second_program), strict=True)]
        observer = with_socket(url, operator)
        stack.callback(observer.socket.close)
        with urlopen(url + "/assets/app.js", timeout=3) as frontend:
            assert b"soda-native-agent" in frontend.read(), "missing dedicated Vue route from the distributed binary"
        tap = stack.enter_context(trace_browser(url, track_sessions=True))
        current_run(desktop, screen, tap, token, second, projects[1], projects[0], state, root, display, observer)
        invalid_launches(desktop, screen, tap, token, second, first[0], projects)
        replaced_connection(desktop, screen, tap, token, second, projects[1], url, state, root, display)
        current = replaced_run(desktop, screen, tap, token, second, projects[1], url, state, root, display, operator, observer)
        run_changed_before_subscribe(desktop, screen, tap, token, current, url, operator, observer)
        same_origin_navigation(desktop, screen, current, first)
        ordinary_launch(desktop, screen, tap, token)
        assert server.poll() is None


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
