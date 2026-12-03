"""Exercise a real GTK reminder against an isolated native server and X11."""
from contextlib import ExitStack, contextmanager
from datetime import datetime, timedelta, timezone
import ctypes as c
import http.client
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from urllib.parse import urlsplit

import desktop_accessibility as gui
from smoke_agent_conversation import login
from smoke_desktop_connection_settings import window
from smoke_desktop_webview import physical_type
import smoke_machine_ssh as fixture
from smoke_voice_alsa_playback import alsa_env, pcm
from smoke_voice_python_worker import ASSETS, WORKER, arguments, live, validate_wav
from smoke_terminal_clipboard import x11


@contextmanager
def reminder_proxy(origin):
    """Forward actual server replies and hold one selected GET after upstream completes."""
    target = urlsplit(origin)
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_args):
            pass
        def handle_request(self):
            length = int(self.headers.get("Content-Length", "0"))
            body = self.rfile.read(length)
            with self.server.guard:
                drop = self.server.drop_operation == (self.command, self.path)
                skip = drop and self.server.skip_operation
                if drop:
                    self.server.drop_operation = None
                    self.server.operations += 1
                elif self.command == "DELETE" or self.path.endswith("/ack"):
                    self.server.operations += 1
            if skip:
                self.close_connection = True
                return
            headers = {key: value for key, value in self.headers.items() if key.lower() not in ("host", "origin", "connection")}
            headers["Host"] = target.netloc
            headers["Origin"] = origin
            headers["Connection"] = "close"
            conn = http.client.HTTPConnection(target.hostname, target.port, timeout=5)
            try:
                conn.request(self.command, self.path, body=body, headers=headers)
                response = conn.getresponse()
                payload = response.read()
                status = response.status
                if drop:
                    self.close_connection = True
                    return
                with self.server.guard:
                    if self.command == "GET":
                        self.server.gets += 1
                        hold = self.server.arm
                        self.server.arm = False
                        if self.server.drop_get or self.server.drop_all_get:
                            self.server.drop_get = False
                            self.close_connection = True
                            return
                    else:
                        hold = False
                        if self.path.endswith("/ack"):
                            self.server.acks += 1
                        if self.path.endswith("/reservations") and self.command == "POST":
                            self.server.creates += 1
                            if self.server.drop_create:
                                self.server.drop_create = False
                                self.server.arm = True
                                self.close_connection = True
                                return
                if hold:
                    self.server.held.set()
                    assert self.server.release.wait(4)
                    self.server.released.set()
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)
            finally:
                conn.close()
        do_GET = handle_request
        do_POST = handle_request
        do_DELETE = handle_request
    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as proxy:
        proxy.guard = threading.Lock()
        proxy.gets = proxy.acks = proxy.creates = 0
        proxy.arm = False
        proxy.drop_create = False
        proxy.drop_get = False
        proxy.drop_all_get = False
        proxy.drop_operation = None
        proxy.skip_operation = False
        proxy.operations = 0
        proxy.held = threading.Event()
        proxy.release = threading.Event()
        proxy.released = threading.Event()
        thread = threading.Thread(target=proxy.serve_forever, daemon=True)
        thread.start()
        proxy.url = f"http://127.0.0.1:{proxy.server_port}"
        try:
            yield proxy
        finally:
            proxy.release.set()
            proxy.shutdown()
            thread.join(timeout=5)


def click(screen, child, title, name):
    gui.WINDOW = title
    node = screen.observe(child.pid, name)[name]
    assert node.get_n_actions() and node.do_action(0), name


def enter(screen, child, name, text):
    gui.WINDOW = "新しい予約"
    node = screen.observe(child.pid, name)[name]
    assert node.get_editable_text_iface().set_text_contents(text)


def press_key(symbol):
    x11 = c.CDLL("libX11.so.6")
    xtst = c.CDLL("libXtst.so.6")
    x11.XOpenDisplay.argtypes = [c.c_char_p]
    x11.XOpenDisplay.restype = c.c_void_p
    x11.XCloseDisplay.argtypes = [c.c_void_p]
    x11.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
    x11.XKeysymToKeycode.restype = c.c_ubyte
    x11.XSync.argtypes = [c.c_void_p, c.c_int]
    xtst.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
    display = x11.XOpenDisplay(None)
    assert display
    try:
        code = x11.XKeysymToKeycode(display, symbol)
        assert code
        assert xtst.XTestFakeKeyEvent(display, code, 1, 0)
        assert xtst.XTestFakeKeyEvent(display, code, 0, 0)
        x11.XSync(display, 0)
    finally:
        x11.XCloseDisplay(display)


def press_shift_tab():
    x11 = c.CDLL("libX11.so.6")
    xtst = c.CDLL("libXtst.so.6")
    x11.XOpenDisplay.argtypes = [c.c_char_p]
    x11.XOpenDisplay.restype = c.c_void_p
    x11.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
    x11.XKeysymToKeycode.restype = c.c_ubyte
    x11.XSync.argtypes = [c.c_void_p, c.c_int]
    x11.XCloseDisplay.argtypes = [c.c_void_p]
    xtst.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
    display = x11.XOpenDisplay(None)
    assert display
    try:
        shift = x11.XKeysymToKeycode(display, 0xffe1)
        tab = x11.XKeysymToKeycode(display, 0xff09)
        assert shift and tab
        for key, down in ((shift, 1), (tab, 1), (tab, 0), (shift, 0)):
            assert xtst.XTestFakeKeyEvent(display, key, down, 0)
        x11.XSync(display, 0)
    finally:
        x11.XCloseDisplay(display)


def activate_window(title, pid):
    listing = ""
    matches = []
    def mapped():
        nonlocal listing, matches
        listing = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
        matches = []
        for line in listing.splitlines():
            if f'"{title}"' not in line:
                continue
            match = re.match(r"\s*(0x[0-9a-fA-F]+)\s", line)
            if not match:
                continue
            window = match.group(1)
            try:
                props = subprocess.check_output(["xprop", "-id", window, "_NET_WM_PID"], text=True, stderr=subprocess.DEVNULL)
                details = subprocess.check_output(["xwininfo", "-id", window], text=True, stderr=subprocess.DEVNULL)
            except subprocess.CalledProcessError:
                continue
            owner = re.search(r"_NET_WM_PID\(CARDINAL\)\s*=\s*(\d+)", props)
            if owner and int(owner.group(1)) == pid and "Map State: IsViewable" in details:
                matches.append(window)
        return len(matches) == 1
    try:
        fixture.until(mapped)
    except AssertionError as error:
        raise AssertionError(f"expected one X11 window for {title!r} pid={pid}, found {matches!r}; listing:\n{listing}") from error
    x11 = c.CDLL("libX11.so.6")
    x11.XOpenDisplay.argtypes = [c.c_char_p]
    x11.XOpenDisplay.restype = c.c_void_p
    x11.XCloseDisplay.argtypes = [c.c_void_p]
    x11.XSetInputFocus.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_ulong]
    x11.XSync.argtypes = [c.c_void_p, c.c_int]
    display = x11.XOpenDisplay(None)
    assert display
    try:
        assert x11.XSetInputFocus(display, int(matches[0], 16), 1, 0)
        x11.XSync(display, 0)
    finally:
        x11.XCloseDisplay(display)


def node_state(screen, child, name, state, expected=True):
    try:
        node = screen.tree(child.pid).get(name)
        return node is not None and bool(node.get_state_set().contains(state)) == expected
    except (RuntimeError, AttributeError):
        return False


def wait_sensitive(screen, child, name, expected=True, timeout=8):
    try:
        fixture.until(lambda: node_state(screen, child, name, screen.atspi.StateType.SENSITIVE, expected), timeout=timeout)
    except AssertionError as error:
        tree = screen.tree(child.pid)
        node = tree.get(name)
        try:
            states = str(node.get_state_set().get_states()) if node else "missing"
        except (RuntimeError, AttributeError):
            states = "disposed"
        raise AssertionError(f"{name!r} {'disabled' if expected else 'enabled'} or missing; states={states}; tree={list(tree)!r}") from error


def node_text(screen, child, name, expected):
    try:
        node = screen.tree(child.pid).get(name)
        return node is not None and screen.atspi.Text.get_text(node.get_text_iface(), 0, -1) == expected
    except (RuntimeError, AttributeError):
        return False


def any_focused(screen, child, names):
    try:
        tree = screen.tree(child.pid)
        return any((node := tree.get(name)) is not None and node.get_state_set().contains(screen.atspi.StateType.FOCUSED) for name in names)
    except (RuntimeError, AttributeError):
        return False


def tree_states(tree):
    states = {}
    for name, node in tree.items():
        try:
            states[name] = str(node.get_state_set().get_states())
        except (RuntimeError, AttributeError):
            states[name] = "disposed"
    return states


def wait_focus(screen, child, name):
    try:
        fixture.until(lambda: any_focused(screen, child, (name,)))
    except AssertionError as error:
        tree = screen.tree(child.pid)
        raise AssertionError(f"expected focus on {name!r}; states={tree_states(tree)!r}") from error


def has_body(screen, child, expected, title="GTK reminder test"):
    def descendants(node):
        yield node
        for index in range(node.get_child_count()):
            yield from descendants(node.get_child_at_index(index))

    try:
        root = screen.tree(child.pid).get(title)
        if root is None:
            return False
        for node in descendants(root):
            if node.get_role() == screen.atspi.Role.TEXT:
                text = node.get_text_iface()
                if screen.atspi.Text.get_text(text, 0, -1) == expected:
                    return True
    except (RuntimeError, AttributeError):
        return False
    return False


def exercise_unknown(screen, desktop, root, env, url, cookie, proxy):
    """Observe both possible server effects for lost ACK and DELETE replies."""
    for kind in ("ack", "remove"):
        for present in (True, False):
            local = dict(env, XDG_CONFIG_HOME=str(root / f"unknown-{kind}-{present}"))
            with window(desktop, local, ["reminders", "--url", proxy.url], cookie) as child:
                gui.WINDOW = "リマインダー"
                wait_sensitive(screen, child, "新しい予約")
                device = json.loads((Path(local["XDG_CONFIG_HOME"]) / "sodashitsu/desktop-device.json").read_text())["device_id"]
                id = str(uuid.uuid4())
                base = f"/api/v1/desktop-reminders/{device}"
                due = int(time.time() * 1000) + (1400 if kind == "ack" else 60000)
                title = f"unknown {kind} {present}"
                status, _, _ = fixture.http(url, "POST", base + "/reservations", {"id": id, "due_at_ms": due, "title": title, "body": "actual unknown body"}, cookie, None)
                assert status == 201
                if kind == "ack":
                    fixture.until(lambda: any(row["id"] == id for row in fixture.http(url, "GET", base, cookie=cookie)[2]["inbox"]), timeout=8)
                click(screen, child, "リマインダー", "更新")
                gui.WINDOW = "リマインダー"
                button = "本文を開く" if kind == "ack" else "削除"
                screen.observe(child.pid, button)
                if kind == "ack":
                    click(screen, child, "リマインダー", button)
                    dialog = title
                    gui.WINDOW = dialog
                    fixture.until(lambda: has_body(screen, child, "actual unknown body", title))
                    activate_window(dialog, child.pid)
                    action, method, path = "確認済みにする", "POST", f"{base}/inbox/{id}/ack"
                else:
                    click(screen, child, "リマインダー", button)
                    dialog = "予約を削除"
                    activate_window(dialog, child.pid)
                    action, method, path = "削除", "DELETE", f"{base}/reservations/{id}"
                with proxy.guard:
                    before = proxy.operations
                    proxy.drop_operation = (method, path)
                    proxy.skip_operation = present
                click(screen, child, dialog, action)
                gui.WINDOW = dialog
                message = "結果不明です。対象は現在一覧にあります。" if present else "結果不明です。対象は現在一覧にありません。"
                try:
                    screen.observe(child.pid, message)
                except AssertionError:
                    # Older clients do not expose reconciliation. Close the
                    # dialog and assert the actual ability to continue below.
                    dismiss = "閉じる" if kind == "ack" else "キャンセル"
                    click(screen, child, dialog, dismiss)
                else:
                    if kind == "ack":
                        gui.WINDOW = "リマインダー"
                        wait_sensitive(screen, child, "削除", expected=False)
                    click(screen, child, dialog, "結果不明のまま一覧に戻る")
                gui.WINDOW = "リマインダー"
                wait_sensitive(screen, child, "新しい予約")
                if kind == "ack":
                    wait_sensitive(screen, child, "削除")
                status, _, current = fixture.http(url, "GET", base, cookie=cookie)
                rows = current["inbox"] if kind == "ack" else current["reservations"]
                assert status == 200 and any(row["id"] == id for row in rows) == present
                with proxy.guard:
                    assert proxy.operations == before + 1, "uncertain change was replayed"
                # A new explicit operation is accepted in the same window.
                click(screen, child, "リマインダー", "新しい予約")
                when = datetime.now(timezone.utc) + timedelta(minutes=5)
                enter(screen, child, "日付", when.strftime("%Y-%m-%d"))
                enter(screen, child, "時刻", when.strftime("%H:%M:%S"))
                enter(screen, child, "見出し", "new explicit action")
                enter(screen, child, "本文", "after unknown")
                click(screen, child, "新しい予約", "保存")
                gui.WINDOW = "新しい予約"
                fixture.until(lambda: not screen.tree(child.pid))
                fixture.until(lambda: any(row["title"] == "new explicit action" for row in fixture.http(url, "GET", base, cookie=cookie)[2]["reservations"]))
                gui.WINDOW = "リマインダー"
                screen.close(child)


def exercise_auth_unknown(screen, desktop, root, env, url, cookie, proxy):
    """A pending uncertain ACK must not keep its body visible after logout."""
    local = dict(env, XDG_CONFIG_HOME=str(root / "auth-unknown"))
    with window(desktop, local, ["reminders", "--url", proxy.url], cookie) as child:
        gui.WINDOW = "リマインダー"
        wait_sensitive(screen, child, "新しい予約")
        device = json.loads((Path(local["XDG_CONFIG_HOME"]) / "sodashitsu/desktop-device.json").read_text())["device_id"]
        item = str(uuid.uuid4())
        base = f"/api/v1/desktop-reminders/{device}"
        title = "auth unknown reminder"
        status, _, _ = fixture.http(url, "POST", base + "/reservations", {"id": item, "due_at_ms": int(time.time() * 1000) + 1400, "title": title, "body": "private pending body"}, cookie)
        assert status == 201
        fixture.until(lambda: any(row["id"] == item for row in fixture.http(url, "GET", base, cookie=cookie)[2]["inbox"]), timeout=8)
        click(screen, child, "リマインダー", "更新")
        click(screen, child, "リマインダー", "本文を開く")
        gui.WINDOW = title
        fixture.until(lambda: has_body(screen, child, "private pending body", title))
        activate_window(title, child.pid)
        with proxy.guard:
            before = proxy.operations
            proxy.drop_operation = ("POST", f"{base}/inbox/{item}/ack")
            proxy.skip_operation = True
        click(screen, child, title, "確認済みにする")
        gui.WINDOW = title
        screen.observe(child.pid, "結果不明です。対象は現在一覧にあります。")
        assert has_body(screen, child, "private pending body", title)
        status, _, _ = fixture.http(url, "POST", "/api/v1/logout", cookie=cookie)
        assert status == 200
        click(screen, child, title, "更新")
        gui.WINDOW = "リマインダー"
        screen.observe(child.pid, "認証が失効しました。ログインして窓を開き直してください。")
        gui.WINDOW = title
        try:
            fixture.until(lambda: not screen.tree(child.pid))
        except AssertionError as error:
            assert not has_body(screen, child, "private pending body", title), "old body remains visible after logout"
            raise AssertionError("old dialog remains visible after logout") from error
        with proxy.guard:
            assert proxy.operations == before + 1, "uncertain ACK was replayed"
        gui.WINDOW = "リマインダー"
        screen.close(child)


def exercise_confirmed_actions(screen, desktop, root, env, url, cookie):
    """Exercise ordinary deletion, dismissal and focus after acknowledgement."""
    local = dict(env, XDG_CONFIG_HOME=str(root / "confirmed-actions"))
    with window(desktop, local, ["reminders", "--url", url], cookie) as child:
        gui.WINDOW = "リマインダー"
        wait_sensitive(screen, child, "新しい予約")
        device = json.loads((Path(local["XDG_CONFIG_HOME"]) / "sodashitsu/desktop-device.json").read_text())["device_id"]
        base = f"/api/v1/desktop-reminders/{device}"
        def create(title, delay):
            item = str(uuid.uuid4())
            status, _, _ = fixture.http(url, "POST", base + "/reservations", {"id": item,
                "due_at_ms": int(time.time() * 1000) + delay, "title": title, "body": title + " 本文"}, cookie)
            assert status == 201
            return item
        def row_button(title, button):
            gui.WINDOW = "リマインダー"
            tree = screen.tree(child.pid)
            for name, label in tree.items():
                if not name or title not in name or name == button:
                    continue
                parent = label.get_parent()
                candidate = next((node for node in (parent.get_child_at_index(i) for i in range(parent.get_child_count()))
                                  if node and node.get_name() == button), None)
                if candidate is not None:
                    return candidate
            return None
        def activate_row(title, button):
            fixture.until(lambda: row_button(title, button) is not None)
            node = row_button(title, button)
            assert node.do_action(0)
        pending_due = int(time.time() * 1000) + 8000
        pending = str(uuid.uuid4())
        status, _, _ = fixture.http(url, "POST", base + "/reservations", {"id": pending,
            "due_at_ms": pending_due, "title": "期限前削除", "body": "期限前削除 本文"}, cookie)
        assert status == 201
        click(screen, child, "リマインダー", "更新")
        activate_row("期限前削除", "削除")
        click(screen, child, "予約を削除", "削除")
        fixture.until(lambda: all(r["id"] != pending for r in fixture.http(url, "GET", base, cookie=cookie)[2]["reservations"]))
        assert int(time.time() * 1000) < pending_due, "deletion finished after its deadline"
        time.sleep(max(0, (pending_due - int(time.time() * 1000)) / 1000) + 1.2)
        state = fixture.http(url, "GET", base, cookie=cookie)[2]
        assert all(row["id"] != pending for row in state["inbox"])
        click(screen, child, "リマインダー", "更新")
        fixture.until(lambda: row_button("期限前削除", "本文を開く") is None)
        delivered = create("到着後削除", 1400)
        fixture.until(lambda: delivered in [r["id"] for r in fixture.http(url, "GET", base, cookie=cookie)[2]["inbox"]], timeout=12)
        click(screen, child, "リマインダー", "更新")
        activate_row("到着後削除", "削除")
        click(screen, child, "予約を削除", "削除")
        fixture.until(lambda: all(r["id"] != delivered for r in fixture.http(url, "GET", base, cookie=cookie)[2]["reservations"]))
        assert delivered in [r["id"] for r in fixture.http(url, "GET", base, cookie=cookie)[2]["inbox"]]
        activate_row("到着後削除", "本文を開く")
        gui.WINDOW = "到着後削除"
        fixture.until(lambda: has_body(screen, child, "到着後削除 本文", "到着後削除"))
        activate_window("到着後削除", child.pid)
        press_shift_tab()
        fixture.until(lambda: any_focused(screen, child, ("確認済みにする", "閉じる")))
        press_key(0xff1b)  # Escape closes the body without acknowledging it.
        fixture.until(lambda: not screen.tree(child.pid))
        assert delivered in [r["id"] for r in fixture.http(url, "GET", base, cookie=cookie)[2]["inbox"]]
        later = create("次の本文", 1400)
        fixture.until(lambda: later in [r["id"] for r in fixture.http(url, "GET", base, cookie=cookie)[2]["inbox"]], timeout=12)
        click(screen, child, "リマインダー", "更新")
        activate_row("到着後削除", "本文を開く")
        click(screen, child, "到着後削除", "確認済みにする")
        gui.WINDOW = "到着後削除"
        fixture.until(lambda: not screen.tree(child.pid))
        activate_window("リマインダー", child.pid)
        fixture.until(lambda: (node := row_button("次の本文", "本文を開く")) is not None and
                      node.get_state_set().contains(screen.atspi.StateType.FOCUSED))
        screen.close(child)
    print("ok GTK confirmed deletion, retained body, Escape and next-row focus", flush=True)


def exercise_voice(screen, desktop, root, env, url, cookie):
    """Use real CORE and an isolated ALSA file/null sink, never the speakers."""
    installed = Path(os.environ.get("SODA_TEST_VOICE_HOME", Path.home() / ".local/share/sodashitsu/voice-core"))
    python = os.environ.get("SODA_TEST_VOICE_PYTHON", "/usr/bin/python3")
    aplay = Path(os.environ.get("SODA_TEST_APLAY", "/usr/bin/aplay")).resolve(strict=True)
    audio_root = root / "voice"
    audio_root.mkdir()
    audio_env = alsa_env(audio_root, str(aplay))
    profile = audio_root / "profile.json"
    profile.write_text(json.dumps({"schema": 1, "python": python, "python_path": str(installed / "python"),
        "assets_dir": str(ASSETS), "runtime_dir": str(installed / "runtime"), "data_dir": str(audio_root / "data"),
        "core_version": "0.17.1", "speaker": 8, "device": "capture"}))
    local = {**env, "XDG_CONFIG_HOME": str(root / "voice-device"), "PATH": audio_env["PATH"],
             "ALSA_CONFIG_PATH": audio_env["ALSA_CONFIG_PATH"]}
    capture = audio_root / "capture.pcm"
    text = "お知らせです。2件の新着があります。音声有効二。本文です。"
    command = arguments(str(Path(desktop).with_name("soda")), ASSETS, installed / "runtime",
                        audio_root / "expected-data", "-", installed / "python")
    command[command.index("--text") + 1] = text
    expected_wav = subprocess.run(command, env=env, capture_output=True, timeout=45)
    assert expected_wav.returncode == 0, expected_wav.stderr
    validate_wav(expected_wav.stdout)
    expected_pcm = pcm(expected_wav.stdout)
    with window(desktop, local, ["reminders", "--url", url, "--voice-profile", str(profile)], cookie) as child:
        gui.WINDOW = "リマインダー"
        wait_sensitive(screen, child, "新しい予約")
        device = json.loads((root / "voice-device/sodashitsu/desktop-device.json").read_text())["device_id"]
        base = f"/api/v1/desktop-reminders/{device}"
        def reservation(title, due=None, item=None):
            item = item or str(uuid.uuid4())
            status, _, _ = fixture.http(url, "POST", base + "/reservations", {"id": item,
                "due_at_ms": due or int(time.time() * 1000) + 1500, "title": title, "body": "本文です。"}, cookie)
            assert status == 201
            return item
        first = reservation("音声無効")
        fixture.until(lambda: first in [r["id"] for r in fixture.http(url, "GET", base, cookie=cookie)[2]["inbox"]], timeout=15)
        click(screen, child, "リマインダー", "更新")
        fixture.until(lambda: "本文を開く" in screen.tree(child.pid), timeout=10)
        assert not capture.exists(), "voice played while disabled"
        click(screen, child, "リマインダー", "音声で知らせる")
        due = int(time.time() * 1000) + 3500
        first_batch = reservation("音声有効一", due, "00000000-0000-4000-8000-000000000001")
        second = reservation("音声有効二", due, "00000000-0000-4000-8000-000000000002")
        assert int(time.time() * 1000) < due
        fixture.until(lambda: {first_batch, second}.issubset({r["id"] for r in fixture.http(url, "GET", base, cookie=cookie)[2]["inbox"]}), timeout=15)
        click(screen, child, "リマインダー", "更新")
        fixture.until(lambda: capture.exists() and capture.stat().st_size > 0, timeout=45)
        gui.WINDOW = "リマインダー"
        screen.observe(child.pid, "音声の再生が終わりました。")
        actual = capture.read_bytes()
        assert actual.startswith(expected_pcm), (len(actual), len(expected_pcm))
        padding = actual[len(expected_pcm):]
        assert len(padding) < 6000 and not any(padding)
        before = (capture.stat().st_mtime_ns, hashlib.sha256(actual).digest())
        click(screen, child, "リマインダー", "更新")
        time.sleep(0.5)
        assert (capture.stat().st_mtime_ns, hashlib.sha256(capture.read_bytes()).digest()) == before, "duplicate refresh replayed voice"
        click(screen, child, "リマインダー", "ミュート")
        third = reservation("ミュート中")
        fixture.until(lambda: third in [r["id"] for r in fixture.http(url, "GET", base, cookie=cookie)[2]["inbox"]], timeout=15)
        click(screen, child, "リマインダー", "更新")
        screen.observe(child.pid, "音声はミュート中です。")
        time.sleep(0.5)
        assert (capture.stat().st_mtime_ns, hashlib.sha256(capture.read_bytes()).digest()) == before, "muted arrival played"
        screen.close(child)
    bad = audio_root / "invalid.json"
    bad.write_text('{bad')
    with window(desktop, local, ["reminders", "--url", url, "--voice-profile", str(bad)], cookie) as child:
        gui.WINDOW = "リマインダー"
        screen.observe(child.pid, "音声設定が不正です。")
        wait_sensitive(screen, child, "新しい予約")
        gui.WINDOW = "リマインダー"
        tree = screen.observe(child.pid, "音声無効")
        row = tree["音声無効"].get_parent()
        button = next(row.get_child_at_index(i) for i in range(row.get_child_count()) if row.get_child_at_index(i).get_name() == "本文を開く")
        assert button.do_action(0)
        gui.WINDOW = "音声無効"
        fixture.until(lambda: has_body(screen, child, "本文です。", "音声無効"))
        click(screen, child, "音声無効", "確認済みにする")
        gui.WINDOW = "音声無効"
        fixture.until(lambda: not screen.tree(child.pid))
        gui.WINDOW = "リマインダー"
        screen.close(child)
    print("ok GTK voice initial off and real CORE ALSA file/null playback", flush=True)


def exercise_voice_cancellation(screen, desktop, root, env, url, token, proxy):
    """A blocked fake player exposes ownership independently of the PCM test."""
    voice_root = root / "voice-blocked"
    voice_root.mkdir()
    assets = voice_root / "assets"
    assets.mkdir()
    (assets / "resident.py").write_bytes(WORKER.read_bytes())
    data = voice_root / "data"
    data.mkdir()
    (data / "mode").write_text("blocked-output")
    binaries = voice_root / "bin"
    binaries.mkdir()
    pids_file = voice_root / "player-pids"
    player = binaries / "aplay"
    player.write_text(f"""#!/usr/bin/python3
import os, subprocess, sys
from pathlib import Path
assert sys.stdin.buffer.read(1) == b'R'
child = subprocess.Popen(['/bin/sleep', '60'])
Path({str(pids_file)!r}).write_text(f'{{os.getpid()}} {{child.pid}}')
child.wait()
""")
    player.chmod(0o700)
    profile = voice_root / "profile.json"
    profile.write_text(json.dumps({"schema": 1, "python": "/usr/bin/python3", "assets_dir": str(assets),
        "runtime_dir": str(voice_root), "data_dir": str(data), "core_version": "0.17.1", "speaker": 8,
        "device": "capture"}))
    local = {**env, "XDG_CONFIG_HOME": str(voice_root / "config"), "PATH": str(binaries),
             "SODA_TEST_PRIVATE_SENTINEL": "private-reminder-fixture"}
    participants = {}
    cookie = login(url, token)
    with window(desktop, local, ["reminders", "--url", proxy.url, "--voice-profile", str(profile)], cookie) as child:
        gui.WINDOW = "リマインダー"
        wait_sensitive(screen, child, "新しい予約")
        device = json.loads((voice_root / "config/sodashitsu/desktop-device.json").read_text())["device_id"]
        base = f"/api/v1/desktop-reminders/{device}"
        click(screen, child, "リマインダー", "音声で知らせる")
        def start_playback(label):
            pids_file.unlink(missing_ok=True)
            item = str(uuid.uuid4())
            status, _, _ = fixture.http(url, "POST", base + "/reservations", {"id": item,
                "due_at_ms": int(time.time() * 1000) + 1400, "title": label, "body": "音声本文"}, cookie)
            assert status == 201
            fixture.until(lambda: item in [row["id"] for row in fixture.http(url, "GET", base, cookie=cookie)[2]["inbox"]], timeout=12)
            click(screen, child, "リマインダー", "更新")
            fixture.until(lambda: pids_file.exists() and len(pids_file.read_text().split()) == 2, timeout=25)
            pids = [int(pid) for pid in pids_file.read_text().split()]
            status_lines = Path(f"/proc/{pids[0]}/status").read_text().splitlines()
            cli = int(next(line.split()[1] for line in status_lines if line.startswith("PPid:")))
            command = Path(f"/proc/{cli}/cmdline").read_bytes().split(b"\0")
            assert command[1:3] == [b"voice", b"speak"], "player parent is not soda voice speak"
            keys = {entry.split(b"=", 1)[0] for entry in Path(f"/proc/{cli}/environ").read_bytes().split(b"\0")}
            assert b"SODA_SESSION" not in keys and b"SODA_TEST_PRIVATE_SENTINEL" not in keys, "credentials reached voice CLI"
            worker, inference = (int(pid) for pid in (data / "pids").read_text().split())
            assert not Path(f"/proc/{worker}").exists() and not live(inference), "Python worker still active at playback"
            participants[tuple(pids)] = (cli, worker, inference)
            return pids
        def reaped(pids):
            cli, worker, inference = participants[tuple(pids)]
            fixture.until(lambda: not Path(f"/proc/{cli}").exists()
                and not Path(f"/proc/{pids[0]}").exists()
                and not live(pids[1]) and not Path(f"/proc/{worker}").exists()
                and not live(inference), timeout=12)
        pids = start_playback("停止の試験")
        click(screen, child, "リマインダー", "更新")
        time.sleep(0.5)
        assert [int(pid) for pid in pids_file.read_text().split()] == pids, "unchanged refresh restarted voice"
        click(screen, child, "リマインダー", "音声を停止")
        reaped(pids)
        pids = start_playback("ミュートの試験")
        click(screen, child, "リマインダー", "ミュート")
        reaped(pids)
        click(screen, child, "リマインダー", "ミュート")
        pids = start_playback("切断の試験")
        with proxy.guard:
            proxy.drop_all_get = True
        click(screen, child, "リマインダー", "更新")
        reaped(pids)
        pids_file.unlink(missing_ok=True)
        offline = str(uuid.uuid4())
        status, _, _ = fixture.http(url, "POST", base + "/reservations", {"id": offline,
            "due_at_ms": int(time.time() * 1000) + 1400, "title": "再接続の基準", "body": "過去の本文"}, cookie)
        assert status == 201
        fixture.until(lambda: offline in [row["id"] for row in fixture.http(url, "GET", base, cookie=cookie)[2]["inbox"]], timeout=12)
        with proxy.guard:
            proxy.drop_all_get = False
        click(screen, child, "リマインダー", "更新")
        wait_sensitive(screen, child, "新しい予約", timeout=12)
        screen.observe(child.pid, "再接続の基準")
        time.sleep(0.5)
        assert not pids_file.exists(), "reconnect replayed an existing arrival"
        pids = start_playback("認証失効の試験")
        status, _, _ = fixture.http(url, "POST", "/api/v1/logout", cookie=cookie)
        assert status == 200
        click(screen, child, "リマインダー", "更新")
        reaped(pids)
        gui.WINDOW = "リマインダー"
        screen.close(child)
    cookie = login(url, token)
    with window(desktop, local, ["reminders", "--url", proxy.url, "--voice-profile", str(profile)], cookie) as child:
        gui.WINDOW = "リマインダー"
        wait_sensitive(screen, child, "新しい予約")
        click(screen, child, "リマインダー", "音声で知らせる")
        pids = start_playback("窓閉鎖の試験")
        screen.close(child)
        reaped(pids)
    for sig in (signal.SIGINT, signal.SIGTERM):
        with window(desktop, local, ["reminders", "--url", proxy.url, "--voice-profile", str(profile)], cookie) as child:
            gui.WINDOW = "リマインダー"
            wait_sensitive(screen, child, "新しい予約")
            click(screen, child, "リマインダー", "音声で知らせる")
            pids = start_playback(f"シグナル {sig.name}")
            child.send_signal(sig)
            out, err = child.communicate(timeout=15)
            assert child.returncode == 0 and not out and not err, (child.returncode, out, err)
            reaped(pids)
    print("ok GTK stop, mute, disconnect, logout, close and signals reap blocked player descendants", flush=True)
    return cookie


def main(soda, desktop):
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix="soda-reminders-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        project = root / "project"
        display = root / "display"
        project.mkdir(mode=0o700)
        display.mkdir(mode=0o700)
        xdisplay = stack.enter_context(x11(display))
        os.environ.update(xdisplay)
        os.environ.update({"GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"})
        screen = gui.Screen()
        env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8", "TZ": "UTC"}
        server_process, url, token = stack.enter_context(fixture.server(root / "state", env, project))
        cookie = login(url, token)
        proxy = stack.enter_context(reminder_proxy(url))
        def environment(name):
            config = root / name
            return {**env, **xdisplay, "XDG_CONFIG_HOME": str(config), "DBUS_SESSION_BUS_ADDRESS": os.environ["DBUS_SESSION_BUS_ADDRESS"], "GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"}
        a, b = environment("device-a"), environment("device-b")
        if os.environ.get("SODA_REMINDER_VOICE_CANCEL_ONLY"):
            exercise_voice_cancellation(screen, desktop, root, a, url, token, proxy)
            return
        if os.environ.get("SODA_REMINDER_AUTH_UNKNOWN_ONLY"):
            exercise_auth_unknown(screen, desktop, root, a, url, cookie, proxy)
            print("ok unknown ACK closes private body on logout without replay", flush=True)
            return
        if os.environ.get("SODA_REMINDER_UNKNOWN_ONLY"):
            exercise_unknown(screen, desktop, root, a, url, cookie, proxy)
            print("ok unknown ACK and DELETE reconciliation without replay", flush=True)
            return
        if not os.environ.get("SODA_REMINDER_RACE_ONLY"):
            with proxy.guard:
                proxy.acks = 0
                proxy.creates = 0
                proxy.arm = True
        with window(desktop, a, ["reminders", "--url", proxy.url], cookie) as first, window(desktop, b, ["reminders", "--url", url], cookie) as second:
            gui.WINDOW = "リマインダー"
            screen.observe(first.pid, "接続中", "新しい予約")
            screen.observe(second.pid, "接続中", "新しい予約")
            if not os.environ.get("SODA_REMINDER_RACE_ONLY"):
                assert proxy.held.wait(4), "initial snapshot was not held"
                create = screen.tree(first.pid)["新しい予約"]
                assert not create.get_state_set().contains(screen.atspi.StateType.SENSITIVE)
                proxy.release.set()
                assert proxy.released.wait(4), "initial GET did not observe release"
                proxy.held.clear()
                proxy.release.clear()
                proxy.released.clear()
            wait_sensitive(screen, first, "新しい予約")
            first_id = json.loads((root / "device-a/sodashitsu/desktop-device.json").read_text())["device_id"]
            second_id = json.loads((root / "device-b/sodashitsu/desktop-device.json").read_text())["device_id"]
            assert first_id != second_id
            # Closing an unsubmitted form and rejecting an impossible date do
            # not create a server-side reservation.
            gui.WINDOW = "リマインダー"
            physical_type("\n", screen.observe(first.pid, "新しい予約")["新しい予約"])
            gui.WINDOW = "新しい予約"
            date = screen.observe(first.pid, "日付")["日付"]
            activate_window("新しい予約", first.pid)  # Do not assign focus to a child.
            wait_focus(screen, first, "日付")
            physical_type("2027-02-30", date)
            press_key(0xff09)  # Tab from date to time.
            wait_focus(screen, first, "時刻")
            enter(screen, first, "時刻", "12:00")
            enter(screen, first, "見出し", "cancelled")
            enter(screen, first, "本文", "must not be saved")
            click(screen, first, "新しい予約", "保存")
            gui.WINDOW = "新しい予約"
            screen.observe(first.pid, "存在しない日時です。")
            if not os.environ.get("SODA_REMINDER_RACE_ONLY"):
                with proxy.guard:
                    proxy.drop_get = True
                click(screen, first, "新しい予約", "更新")
                fixture.until(lambda: not screen.tree(first.pid))
                with window(desktop, a, ["settings"]) as background:
                    gui.WINDOW = "操舵室の設定"
                    field = screen.observe(background.pid, "接続先URL")["接続先URL"]
                    physical_type("abc", field)
                    gui.WINDOW = "リマインダー"
                    wait_sensitive(screen, first, "入力を再開", timeout=12)
                    gui.WINDOW = "操舵室の設定"
                    assert any_focused(screen, background, ("接続先URL",)), "reconnection stole focus"
                    press_key(ord("z"))
                    fixture.until(lambda: node_text(screen, background, "接続先URL", "abcz"))
                    screen.close(background)
                click(screen, first, "リマインダー", "入力を再開")
                gui.WINDOW = "新しい予約"
                field = screen.observe(first.pid, "見出し")["見出し"]
                assert screen.atspi.Text.get_text(field.get_text_iface(), 0, -1) == "cancelled"
            click(screen, first, "新しい予約", "キャンセル")
            gui.WINDOW = "リマインダー"
            wait_sensitive(screen, first, "新しい予約")
            status, _, snapshot = fixture.http(url, "GET", f"/api/v1/desktop-reminders/{first_id}", cookie=cookie)
            assert status == 200 and not snapshot["reservations"] and not snapshot["inbox"]
            click(screen, first, "リマインダー", "新しい予約")
            when = datetime.now(timezone.utc) + timedelta(seconds=15)
            enter(screen, first, "日付", when.strftime("%Y-%m-%d"))
            enter(screen, first, "時刻", when.strftime("%H:%M:%S"))
            gui.WINDOW = "新しい予約"
            physical_type("GTK reminder test", screen.observe(first.pid, "見出し")["見出し"])
            physical_type("GTK reminder body", screen.observe(first.pid, "本文")["本文"])
            physical_type("\n", screen.observe(first.pid, "保存")["保存"])
            with window(desktop, a, ["settings"]) as background:
                gui.WINDOW = "操舵室の設定"
                field = screen.observe(background.pid, "接続先URL")["接続先URL"]
                physical_type("abc", field)
                gui.WINDOW = "リマインダー"
                fixture.until(lambda: "本文を開く" in screen.tree(first.pid), timeout=30)
                gui.WINDOW = "操舵室の設定"
                wait_focus(screen, background, "接続先URL")
                press_key(ord("z"))
                fixture.until(lambda: node_text(screen, background, "接続先URL", "abcz"))
                screen.close(background)
            gui.WINDOW = "リマインダー"
            screen.observe(second.pid, "新しい予約", absent=("本文を開く",))
            # A later unchanged snapshot leaves the row callback with an older
            # watch version in the initial implementation. Hold the following
            # GET while ACK is enqueued, so an old create result cannot stand
            # in for the ACK's own result.
            with proxy.guard:
                previous_gets = proxy.gets
            fixture.until(lambda: proxy.gets > previous_gets, timeout=8)
            with proxy.guard:
                proxy.arm = True
            click(screen, first, "リマインダー", "本文を開く")
            gui.WINDOW = "GTK reminder test"
            screen.observe(first.pid, "確認済みにする")
            activate_window("GTK reminder test", first.pid)
            fixture.until(lambda: has_body(screen, first, "GTK reminder body"))
            assert proxy.held.wait(8), "the selected refresh was not held"
            click(screen, first, "GTK reminder test", "確認済みにする")
            time.sleep(0.3)
            assert "確認済みにする" in screen.tree(first.pid), "ACK dialog closed before its request was processed"
            with proxy.guard:
                assert proxy.acks == 0, "ACK passed the held GET"
            proxy.release.set()
            fixture.until(lambda: not screen.tree(first.pid))
            gui.WINDOW = "リマインダー"
            screen.observe(first.pid, "新しい予約", absent=("本文を開く",))
            if not os.environ.get("SODA_REMINDER_RACE_ONLY"):
                activate_window("リマインダー", first.pid)
                try:
                    fixture.until(lambda: any_focused(screen, first, ("保存しました。", "接続中")))
                except AssertionError as error:
                    tree = screen.tree(first.pid)
                    states = tree_states(tree)
                    raise AssertionError(f"focus did not return to the list entrance; states={states!r}") from error
            fixture.until(lambda: proxy.acks == 1)
            if not os.environ.get("SODA_REMINDER_RACE_ONLY"):
                proxy.held.clear()
                proxy.release.clear()
                with proxy.guard:
                    proxy.drop_create = True
                    before_creates = proxy.creates
                click(screen, first, "リマインダー", "新しい予約")
                when = datetime.now(timezone.utc) + timedelta(seconds=30)
                offline_due = when
                enter(screen, first, "日付", when.strftime("%Y-%m-%d"))
                enter(screen, first, "時刻", when.strftime("%H:%M:%S"))
                enter(screen, first, "見出し", "lost response")
                enter(screen, first, "本文", "retained after uncertain response")
                click(screen, first, "新しい予約", "保存")
                gui.WINDOW = "新しい予約"
                screen.observe(first.pid, "結果不明です。現在の状態を読み直しています。")
                assert proxy.held.wait(4), "the reconciliation GET was not held"
                proxy.release.set()
                fixture.until(lambda: not screen.tree(first.pid))
                gui.WINDOW = "リマインダー"
                screen.observe(first.pid, "新しい予約")
                fixture.until(lambda: proxy.creates == before_creates + 1)
                status, _, snapshot = fixture.http(url, "GET", f"/api/v1/desktop-reminders/{first_id}", cookie=cookie)
                assert status == 200 and len([r for r in snapshot["reservations"] if r["title"] == "lost response"]) == 1
            for child in (first, second):
                gui.WINDOW = "リマインダー"
                screen.close(child)
        if not os.environ.get("SODA_REMINDER_RACE_ONLY"):
            with window(desktop, a, ["reminders", "--url", url], cookie) as restarted:
                gui.WINDOW = "リマインダー"
                screen.observe(restarted.pid, "接続中", "新しい予約", absent=("本文を開く",))
                wait_sensitive(screen, restarted, "新しい予約")
                assert json.loads((root / "device-a/sodashitsu/desktop-device.json").read_text())["device_id"] == first_id
                click(screen, restarted, "リマインダー", "新しい予約")
                enter(screen, restarted, "見出し", "unsubmitted private text")
                status, _, _ = fixture.http(url, "POST", "/api/v1/logout", cookie=cookie)
                assert status == 200
                gui.WINDOW = "リマインダー"
                screen.observe(restarted.pid, "認証が失効しました。ログインして窓を開き直してください。")
                gui.WINDOW = "新しい予約"
                fixture.until(lambda: not screen.tree(restarted.pid))
                gui.WINDOW = "リマインダー"
                screen.close(restarted)
            server_process.terminate()
            assert server_process.wait(timeout=15) == 0
            delay = (offline_due - datetime.now(timezone.utc)).total_seconds()
            assert delay > 0, "server must stop before the offline reservation is due"
            time.sleep(delay + 1)
            _, restarted_url, _ = stack.enter_context(fixture.server(root / "state", env, project))
            new_cookie = login(restarted_url, token)
            with window(desktop, a, ["reminders", "--url", restarted_url], new_cookie) as offline:
                gui.WINDOW = "リマインダー"
                fixture.until(lambda: "本文を開く" in screen.tree(offline.pid), timeout=20)
                click(screen, offline, "リマインダー", "本文を開く")
                gui.WINDOW = "lost response"
                screen.observe(offline.pid, "確認済みにする")
                fixture.until(lambda: has_body(screen, offline, "retained after uncertain response", "lost response"))
                click(screen, offline, "lost response", "確認済みにする")
                fixture.until(lambda: not screen.tree(offline.pid))
                gui.WINDOW = "リマインダー"
                screen.observe(offline.pid, "新しい予約", absent=("本文を開く",))
                screen.close(offline)
            exercise_confirmed_actions(screen, desktop, root, a, restarted_url, new_cookie)
            exercise_voice(screen, desktop, root, a, restarted_url, new_cookie)
            restarted_proxy = stack.enter_context(reminder_proxy(restarted_url))
            exercise_voice_cancellation(screen, desktop, root, a, restarted_url, token, restarted_proxy)
        print("ok GTK reminder creation, delivery, acknowledgement and installation isolation", flush=True)


if __name__ == "__main__":
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:3]]
    namespaces = [os.readlink(f"/proc/self/ns/{kind}") for kind in ("mnt", "net", "pid")]
    if len(sys.argv) == 7 and sys.argv[3] == "--isolated":
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[4:], strict=True))
        main(*paths)
    else:
        assert len(sys.argv) == 3
        with tempfile.TemporaryDirectory(prefix="soda-reminders-session-") as session:
            env = dict(os.environ)
            for key in ("DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS"):
                env.pop(key, None)
            for key in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR"):
                path = Path(session) / key
                path.mkdir(mode=0o700)
                env[key] = str(path)
            env["DBUS_SYSTEM_BUS_ADDRESS"] = f"unix:path={session}/no-system-bus"
            subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net", "--pid", "--fork", "--kill-child", "--mount-proc", "dbus-run-session", "--", sys.executable, str(Path(__file__).resolve()), *(str(path) for path in paths), "--isolated", *namespaces], env=env, check=True)
