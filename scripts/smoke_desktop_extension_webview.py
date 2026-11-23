"""Observe real extensions through authenticated Linux WebKit, in isolated X11."""
from contextlib import ExitStack, contextmanager
import json
import os
from pathlib import Path
import secrets
import select
import shutil
import subprocess
import sys
import tempfile
import uuid

import desktop_accessibility as gui
import smoke_machine_ssh as fixture
from smoke_agent_conversation import login
from smoke_agent_extra_detection import with_socket
from smoke_desktop_webview import ENTRY, TOKEN, WINDOW, close, physical_type, trace_browser, window
from smoke_terminal_clipboard import terminate
from smoke_web_preview_registration import pane

COUNT = "SDK app count "
BUTTON = "増やす"
TITLE = "SDK desktop"


class Operator:
    def __init__(self, url, cookie, socket):
        self.url = url
        self.cookie = cookie
        self.headers = {"Soda-Connection-Id": socket.connection}

    def call(self, method, resource, body=None, status=200):
        code, _, reply = fixture.http(self.url, method, "/api/v1/" + resource,
            body, self.cookie, self.headers)
        assert code == status, (resource, code, reply)
        return reply

    def extension(self, extension_id):
        rows = self.call("GET", "extensions")["extensions"]
        return next((row for row in rows if row["id"] == extension_id), None)

    def change(self, family, fields):
        identifier = str(uuid.uuid4())
        self.call("POST", family + "/change", {"operation_id": identifier, **fields}, status=202 if family == "apps" else 200)

        def result():
            value = self.call("POST", family + "/operation", {"operation_id": identifier})
            if value["status"] in ("queued", "running"):
                return False
            assert value["status"] == "succeeded", (family, value)
            return value

        fixture.until(result)
        return result()

    def app(self, workspace, change):
        catalogue = self.call("POST", "apps/catalog", {"workspace_id": workspace})
        return self.change("apps", {"expected_revision": catalogue["source_revision"], "change": change})


def prepare_project(project, execution, extension_id, environment):
    project.mkdir(mode=0o700)
    subprocess.run(["git", "init", "--quiet", str(project)], env=environment, check=True, timeout=5)
    declarations = project / ".soda"
    declarations.mkdir(mode=0o700)
    registry = declarations / "extensions.json"
    registry.write_text(json.dumps({"schema_version": 1, "extensions": [{
        "id": extension_id, "execution": execution,
        "main_view": {"title": TITLE, "display": "sdk-app", "mobile_display": None,
                      "terminal_display": None, "requires_project": True},
    }]}) + "\n")
    registry.chmod(0o600)


def connect(screen, child, token):
    form = screen.observe(child.pid, WINDOW, TOKEN, "ログイン")
    physical_type(token + "\n", form[TOKEN])
    screen.observe(child.pid, ENTRY, "ログアウト", absent=(TOKEN,))


def accessible_nodes(node, depth):
    if node is not None:
        yield node
        if depth:
            for index in range(min(node.get_child_count(), 24)):
                yield from accessible_nodes(node.get_child_at_index(index), depth - 1)


def content_text(node, depth):
    from gi.repository import Atspi
    text = []
    for child in accessible_nodes(node, depth):
        interface = child.get_text_iface()
        if interface:
            text.append(Atspi.Text.get_text(interface, 0, -1))
    return text


def preapproval_catalog(screen, child, operator, workspace, key):
    frame = screen.observe(child.pid, "アプリ/ビュー")
    assert frame["アプリ/ビュー"].do_action(0)
    frame = screen.observe(child.pid, "候補を更新", absent=("アプリを開く: " + TITLE, BUTTON))
    catalogue = operator.call("POST", "apps/catalog", {"workspace_id": workspace})
    assert all(entry["selection"]["extension_key"] != key for entry in catalogue["candidates"])
    dialog = frame["候補を更新"]
    for _ in range(8):
        if dialog.get_role_name() == "dialog":
            break
        dialog = dialog.get_parent()
    else:
        raise AssertionError("app manager was not an accessible dialog")
    controls = [node for node in accessible_nodes(dialog, 6) if node.get_name() == "閉じる"]
    assert len(controls) == 1 and controls[0].do_action(0)
    screen.observe(child.pid, "ログアウト", absent=("候補を更新",))


def positive(screen, child, count):
    expected = COUNT + str(count)
    frame = screen.observe(child.pid, BUTTON)
    observed = []

    def visible():
        nonlocal frame, observed
        frame = screen.tree(child.pid)
        button = frame.get(BUTTON)
        if not button:
            return False
        parent = button.get_parent()
        observed = []
        for _ in range(4):
            if parent is None:
                break
            observed = content_text(parent, 4)
            if any(expected in (line.strip() for line in text.splitlines()) for text in observed if text):
                return True
            parent = parent.get_parent()
        return False

    try:
        gui.until(visible)
    except AssertionError as error:
        raise AssertionError(f"expected visual counter {expected!r}, observed {observed!r}") from error
    return frame


def open_app(screen, child):
    tab = "タブ 2 0端末・1アプリ"
    frame = screen.observe(child.pid, tab)
    assert frame[tab].do_action(0), "WebKit did not activate its app tab"
    screen.observe(child.pid, TITLE)


def experiment(desktop, screen, root, execution, name):
    with ExitStack() as stack:
        root.mkdir(mode=0o700)
        home = root / "home"
        home.mkdir(mode=0o700)
        project = root / "project"
        environment = {"PATH": "/usr/bin:/bin", "HOME": str(home), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        extension_id = "desktop-" + name
        prepare_project(project, execution, extension_id, environment)
        _, url, token = stack.enter_context(fixture.server(root / "state", environment, home))
        _, terminal = pane(stack, url, token, project)
        workspace = terminal["workspace_id"]
        cookie = login(url, token)
        socket = with_socket(url, cookie)
        stack.callback(socket.socket.close)
        operator = Operator(url, cookie, socket)
        operator.app(workspace, {"kind": "set_project", "workspace_id": workspace,
                                "project_dir": str(project)})
        operator.call("POST", "extensions/reload")
        try:
            fixture.until(lambda: operator.extension(extension_id))
        except AssertionError as error:
            raise AssertionError(operator.call("GET", "extensions")) from error
        row = operator.extension(extension_id)
        assert row["decision"] == "pending" and row["run_id"] is None, row
        observer = stack.enter_context(trace_browser(url))

        observer.idle_timeout = 35
        with window(desktop, observer.url) as child:
            screen.observe(child.pid, WINDOW, "ログイントークン", "ログイン", absent=(BUTTON,))
            connect(screen, child, token)
            preapproval_catalog(screen, child, operator, workspace, row["key"])
            operator.change("extensions", {"key":row["key"], "digest":row["digest"],
                                          "change":{"kind":"approve"}})
            fixture.until(lambda: (operator.extension(extension_id) or {}).get("run_id") is not None)
            row = operator.extension(extension_id)
            catalogue = operator.call("POST", "apps/catalog", {"workspace_id": workspace})
            candidate = next(entry for entry in catalogue["candidates"]
                             if entry["selection"]["extension_key"] == row["key"])
            assert candidate["main"]["available"], candidate
            operator.app(workspace, {"kind":"create", "workspace_id":workspace,
                                    "selection":candidate["selection"]})
            open_app(screen, child)
            positive(screen, child, 0)
            close(screen, child)
        assert observer.browser_sockets[0].wait(3)
        print(f"PASS {name} extension: approved real panel displayed by the authenticated WebKit window", flush=True)


@contextmanager
def private_display(root):
    # Retain the real host UID. A user namespace that maps only this UID
    # makes the root-owned ancestors of the project appear foreign.
    binary = os.environ.get("SODA_TEST_XVFB") or shutil.which("Xvfb")
    assert binary, "Xvfb is required (or set SODA_TEST_XVFB)"
    display = ":" + str(150 + secrets.randbelow(2000))
    auth = root / "auth"
    auth.touch(mode=0o600)
    subprocess.run(["xauth", "-f", str(auth), "add", display, "MIT-MAGIC-COOKIE-1",
                    secrets.token_hex(16)], check=True, timeout=5)
    read, write = os.pipe()
    try:
        with (root / "xvfb.log").open("wb") as log:
            server = subprocess.Popen([binary, display, "-auth", str(auth), "-nolisten", "tcp",
                "-displayfd", str(write)], pass_fds=(write,), stdout=log, stderr=log)
    finally:
        os.close(write)
    try:
        with os.fdopen(read) as ready:
            assert select.select([ready], [], [], 5)[0] and ready.readline().strip() == display[1:], (
                root / "xvfb.log").read_text()
        yield {"DISPLAY": display, "XAUTHORITY": str(auth)}
    finally:
        terminate(server)


def main(soda, desktop, native, node, javascript):
    fixture.binary = str(soda)
    gui.WINDOW = WINDOW
    with tempfile.TemporaryDirectory(prefix="soda-desktop-extension-smoke-") as directory, ExitStack() as stack:
        root = Path(directory)
        display_dir = root / "display"
        display_dir.mkdir(mode=0o700)
        display = stack.enter_context(private_display(display_dir))
        os.environ.update(display)
        os.environ.update({"GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"})
        screen = gui.Screen()
        examples = {
            "rust": {"kind":"native", "program":str(native), "args":[]},
            "node": {"kind":"javascript", "node":str(node), "script":str(javascript), "args":[]},
        }
        for name, execution in examples.items():
            experiment(desktop, screen, root / name, execution, name)


if __name__ == "__main__":
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:6]]
    if len(sys.argv) == 7 and sys.argv[6] == "--private-display":
        assert os.environ.get("DBUS_SESSION_BUS_ADDRESS"), "private desktop bus required"
        main(*paths)
    else:
        assert len(sys.argv) == 6
        subprocess.run(["dbus-run-session", "--", sys.executable, str(Path(__file__).resolve()),
                        *(str(path) for path in paths), "--private-display"], check=True)
