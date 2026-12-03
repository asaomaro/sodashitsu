"""Observe native GTK settings and exact ordinary management destinations."""
from contextlib import ExitStack, contextmanager
import fcntl
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import desktop_accessibility as gui
from smoke_agent_conversation import login
from smoke_desktop_conversation import WAITING, WINDOW as CONVERSATION
from smoke_desktop_notices import EMPTY, WINDOW as NOTICES
from smoke_desktop_webview import processes_of, trace_browser
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import x11
from smoke_web_preview_registration import pane

SETTINGS = "操舵室の設定"
ENTRY = "接続先URL"
SAVED = "保存しました。"
SAVING = "保存中"
BAD_ADDRESS = "このPCの数値ループバックURLとポートを入力してください。"
CONFLICT = "別の窓で設定が変わりました。再読込みしてください。"
BAD_FILE = "設定ファイルの形式を読み取れませんでした。再読込みしてください。"
WRITE_FAILED = "設定を読み書きできませんでした。"


@contextmanager
def window(binary, env, args, cookie=None):
    settings = dict(env)
    if cookie is not None:
        settings["SODA_SESSION"] = cookie.split("=", 1)[1]
    with subprocess.Popen([binary, *args], env=settings, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
        try:
            yield process
        finally:
            if process.poll() is None:
                process.terminate()
                process.wait(timeout=4)


def choose(screen, child, title, action):
    gui.WINDOW = title
    button = screen.observe(child.pid, title, action)[action]
    assert button.get_n_actions() and button.do_action(0)


def read_entry(screen, child, expected):
    gui.WINDOW = SETTINGS

    def field():
        entry = screen.tree(child.pid).get(ENTRY)
        if entry is None or not entry.get_state_set().contains(screen.atspi.StateType.SENSITIVE):
            return False
        return screen.atspi.Text.get_text(entry.get_text_iface(), 0, -1) == expected

    fixture.until(field)


def enter(screen, child, value):
    gui.WINDOW = SETTINGS
    entry = screen.observe(child.pid, ENTRY)[ENTRY]
    assert entry.get_editable_text_iface().set_text_contents(value)


def close(screen, child, title):
    gui.WINDOW = title
    screen.close(child)


def expect_document(path, origin):
    assert json.loads(path.read_text()) == {"schema": 1, "server_origin": origin,
        "portrait": {"character": "captain-female", "size": 192, "reduced_motion": False},
        "voice": {"profile": None, "speaker": None, "enabled": False, "muted": False}}
    assert path.stat().st_mode & 0o777 == 0o600


def save(screen, child, entered, expected, path):
    enter(screen, child, entered)
    choose(screen, child, SETTINGS, "保存")
    screen.observe(child.pid, SAVED)
    read_entry(screen, child, expected)
    expect_document(path, expected)


def args_for_conversation(target):
    return ["conversation", "--workspace", target["workspace_id"],
            "--pane", target["pane_id"], "--run", target["run_id"]]


def choose_connection(screen, desktop, env, config, tap_a, tap_b, target_a, target_b, cookie_a, cookie_b):
    with window(desktop, env, ["settings"]) as local, window(desktop, env, ["settings"]) as peer:
        read_entry(screen, local, "")
        read_entry(screen, peer, "")
        enter(screen, local, "http://localhost:4400")
        choose(screen, local, SETTINGS, "保存")
        screen.observe(local.pid, BAD_ADDRESS)
        assert not config.exists()

        save(screen, local, "http://[::1]:4400/", "http://[::1]:4400", config)
        save(screen, local, tap_a.url + "/", tap_a.url, config)
        assert not processes_of(local.pid) and not tap_a.browser_sockets and not tap_b.browser_sockets
        choose(screen, peer, SETTINGS, "再読込み")
        read_entry(screen, peer, tap_a.url)

        notice_args = ["notices", "--workspace", target_a["workspace_id"]]
        with window(desktop, env, notice_args, cookie_a) as notices:
            gui.WINDOW = NOTICES
            screen.observe(notices.pid, EMPTY)
            assert len(tap_a.browser_sockets) == 1 and not tap_b.browser_sockets
            save(screen, local, tap_b.url, tap_b.url, config)

            enter(screen, peer, "http://127.0.0.1:1")
            choose(screen, peer, SETTINGS, "保存")
            screen.observe(peer.pid, CONFLICT)
            expect_document(config, tap_b.url)
            choose(screen, peer, SETTINGS, "再読込み")
            choose(screen, peer, "再読込み", "破棄して再読込み")
            read_entry(screen, peer, tap_b.url)

            with window(desktop, env, args_for_conversation(target_b), cookie_b) as viewer:
                gui.WINDOW = CONVERSATION
                screen.observe(viewer.pid, WAITING)
                assert len(tap_b.browser_sockets) == 1 and not tap_a.browser_sockets[0].is_set()
                assert tap_b.commands[-1]["params"]["workspace_id"] == target_b["workspace_id"]
                close(screen, viewer, CONVERSATION)

            explicit = [*args_for_conversation(target_a), "--url", tap_a.url]
            with window(desktop, env, explicit, cookie_a) as viewer:
                gui.WINDOW = CONVERSATION
                screen.observe(viewer.pid, WAITING)
                assert len(tap_a.browser_sockets) == 2 and len(tap_b.browser_sockets) == 1
                assert tap_a.commands[-1]["params"]["workspace_id"] == target_a["workspace_id"]
                close(screen, viewer, CONVERSATION)
            gui.WINDOW = NOTICES
            screen.observe(notices.pid, EMPTY)
            assert not tap_a.browser_sockets[0].is_set()
            close(screen, notices, NOTICES)
        close(screen, local, SETTINGS)
        close(screen, peer, SETTINGS)
    print("ok GTK saved and reloaded IPv4 and IPv6 addresses, rejected a stale save, and selected two real management destinations", flush=True)


@contextmanager
def held_lock(config):
    lock = config.with_suffix(".json.lock")
    descriptor = os.open(lock, os.O_RDWR | os.O_CREAT | os.O_EXCL, 0o600)
    try:
        fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield
    finally:
        lock.unlink()
        os.close(descriptor)


def x11_has_settings_window():
    windows = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True, timeout=1)
    for line in windows.splitlines():
        if f'"{SETTINGS}"' not in line:
            continue
        window_id = line.strip().split()[0]
        details = subprocess.check_output(["xwininfo", "-id", window_id], text=True, timeout=1)
        if "Map State: IsViewable" in details:
            return True
    return False


def close_during_save(screen, desktop, env, config, original, requested):
    with window(desktop, env, ["settings"]) as child:
        read_entry(screen, child, original)
        assert x11_has_settings_window()
        with held_lock(config):
            enter(screen, child, requested)
            choose(screen, child, SETTINGS, "保存")
            screen.observe(child.pid, SAVING)
            choose(screen, child, SETTINGS, "閉じる")
            fixture.until(lambda: not x11_has_settings_window(), timeout=1)
            assert child.poll() is None, "closing the settings skipped an accepted save"
            expect_document(config, original)
        stdout, stderr = child.communicate(timeout=5)
        assert child.returncode == 0 and not stdout and not stderr, (child.returncode, stdout, stderr)
    expect_document(config, requested)
    with window(desktop, env, ["settings"]) as restored:
        read_entry(screen, restored, requested)
        close(screen, restored, SETTINGS)
    print("ok closing GTK waited for the accepted write, and restart restored the committed address", flush=True)


def failed_save(screen, desktop, env, config, original, requested):
    with window(desktop, env, ["settings"]) as child:
        read_entry(screen, child, original)
        with held_lock(config):
            enter(screen, child, requested)
            choose(screen, child, SETTINGS, "保存")
            screen.observe(child.pid, SAVING)
            screen.observe(child.pid, WRITE_FAILED)
            expect_document(config, original)
        save(screen, child, requested, requested, config)
        close(screen, child, SETTINGS)
    print("ok a timed-out save kept the old document intact and the same window could retry", flush=True)


def failed_save_after_close(screen, desktop, env, config, original, requested):
    with window(desktop, env, ["settings"]) as child:
        read_entry(screen, child, original)
        with held_lock(config):
            enter(screen, child, requested)
            choose(screen, child, SETTINGS, "保存")
            screen.observe(child.pid, SAVING)
            choose(screen, child, SETTINGS, "閉じる")
            fixture.until(lambda: not x11_has_settings_window(), timeout=1)
            stdout, stderr = child.communicate(timeout=5)
            assert child.returncode == 1 and not stdout and stderr.decode().strip() == WRITE_FAILED, (
                child.returncode, stdout, stderr
            )
            expect_document(config, original)
    print("ok a save that failed after closing GTK reported the error and kept the old document", flush=True)


def invalid_file(screen, desktop, env, config, tap_a, target, cookie):
    invalid = b'{"schema":99,"server_origin":"http://127.0.0.1:4400"}\n'
    config.write_bytes(invalid)
    with window(desktop, env, ["settings"]) as local:
        gui.WINDOW = SETTINGS
        frame = screen.observe(local.pid, BAD_FILE, "保存")
        assert not frame["保存"].get_state_set().contains(screen.atspi.StateType.SENSITIVE)
        close(screen, local, SETTINGS)
    before = len(tap_a.browser_sockets)
    implicit = args_for_conversation(target)
    auth = dict(env, SODA_SESSION=cookie.split("=", 1)[1])
    result = subprocess.run([desktop, *implicit], env=auth, capture_output=True, timeout=5)
    assert result.returncode == 2 and b"could not read desktop settings" in result.stderr
    result = subprocess.run([desktop, *implicit, "--url", "http://localhost:4400"],
                            env=auth, capture_output=True, timeout=5)
    assert result.returncode == 2 and b"expected a numeric HTTP loopback address" in result.stderr
    assert len(tap_a.browser_sockets) == before
    with window(desktop, env, [*implicit, "--url", tap_a.url], cookie) as viewer:
        gui.WINDOW = CONVERSATION
        screen.observe(viewer.pid, WAITING)
        assert len(tap_a.browser_sockets) == before + 1
        assert tap_a.commands[-1]["params"]["run_id"] == target["run_id"]
        close(screen, viewer, CONVERSATION)
    assert config.read_bytes() == invalid and cookie.split("=", 1)[1].encode() not in invalid
    print("ok invalid settings stayed untouched and an explicit endpoint worked independently", flush=True)


def main(soda, desktop):
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix="soda-desktop-settings-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        source_a, source_b, display = [root / name for name in ("a", "b", "display")]
        for path in (source_a, source_b, display):
            path.mkdir(mode=0o700)
        xdisplay = stack.enter_context(x11(display))
        os.environ.update(xdisplay)
        os.environ.update({"GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"})
        screen = gui.Screen()
        env = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        xdg = root / "configuration"
        config = xdg / "sodashitsu/desktop.json"
        gui_env = {**env, **xdisplay, "XDG_CONFIG_HOME": str(xdg),
                   "DBUS_SESSION_BUS_ADDRESS": os.environ["DBUS_SESSION_BUS_ADDRESS"],
                   "GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"}
        records = []
        for index, project in enumerate((source_a, source_b)):
            _, url, token = stack.enter_context(fixture.server(root / f"state-{index}", env, project))
            _, target = pane(stack, url, token, project)
            tap = stack.enter_context(trace_browser(url))
            tap.idle_timeout = 25
            records.append((tap, target, login(url, token)))
        (tap_a, target_a, cookie_a), (tap_b, target_b, cookie_b) = records
        choose_connection(screen, desktop, gui_env, config, tap_a, tap_b, target_a, target_b, cookie_a, cookie_b)
        saved_data = config.read_bytes()
        assert all(cookie.split("=", 1)[1].encode() not in saved_data for cookie in (cookie_a, cookie_b))
        close_during_save(screen, desktop, gui_env, config, tap_b.url, tap_a.url)
        failed_save(screen, desktop, gui_env, config, tap_a.url, tap_b.url)
        failed_save_after_close(screen, desktop, gui_env, config, tap_b.url, tap_a.url)
        invalid_file(screen, desktop, gui_env, config, tap_a, target_a, cookie_a)


if __name__ == "__main__":
    paths = [Path(value).resolve(strict=True) for value in sys.argv[1:3]]
    namespaces = [os.readlink(f"/proc/self/ns/{kind}") for kind in ("mnt", "net", "pid")]
    if len(sys.argv) == 7 and sys.argv[3] == "--isolated":
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[4:], strict=True))
        main(*paths)
    else:
        assert len(sys.argv) == 3
        with tempfile.TemporaryDirectory(prefix="soda-settings-gtk-session-") as session:
            env = dict(os.environ)
            for variable in ("DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS"):
                env.pop(variable, None)
            for variable in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME",
                             "XDG_RUNTIME_DIR"):
                path = Path(session) / variable
                path.mkdir(mode=0o700)
                env[variable] = str(path)
            env["DBUS_SYSTEM_BUS_ADDRESS"] = f"unix:path={session}/no-system-bus"
            subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net",
                            "--pid", "--fork", "--kill-child", "--mount-proc", "dbus-run-session", "--",
                            sys.executable, str(Path(__file__).resolve()), *(str(path) for path in paths),
                            "--isolated", *namespaces], env=env, check=True)
