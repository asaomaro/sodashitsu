"""Drive real IBus/Mozc keys through GTK VTE, `soda tui`, and an isolated pane, verifying preedit isolation and termios restoration."""
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile
import time

import desktop_accessibility as gui
from native_ws import WebSocket
from smoke_desktop_webview import physical_type
from smoke_desktop_webview_ime import run_isolated_ime
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import terminate, x11
from smoke_terminal_input import INNER, MARKER, create_pane, payload, requests
from smoke_terminal_viewer import login, management_tap, query_session

WINDOW = "Sodashitsu TUI VTE IBus"
JAPANESE = "日本"
XVFB_FALLBACK_BIN = "/tmp/rs5250-native-xvfb/root/usr/bin"
XVFB_FALLBACK_LIB = "/tmp/rs5250-native-xvfb/root/usr/lib/x86_64-linux-gnu"


def ensure_xvfb_on_path():
    if shutil.which("Xvfb"):
        return
    if Path(XVFB_FALLBACK_BIN, "Xvfb").is_file():
        os.environ["PATH"] = f"{XVFB_FALLBACK_BIN}:{os.environ.get('PATH', '')}"
        prev_ld = os.environ.get("LD_LIBRARY_PATH", "")
        os.environ["LD_LIBRARY_PATH"] = f"{XVFB_FALLBACK_LIB}:{prev_ld}" if prev_ld else XVFB_FALLBACK_LIB


def run_in_isolated_dbus():
    if os.environ.get("SODA_IBUS_ISOLATED") == "1":
        return False
    env = dict(os.environ, SODA_IBUS_ISOLATED="1")
    for key in ("IBUS_ADDRESS", "GTK_IM_MODULE", "QT_IM_MODULE", "XMODIFIERS", "DBUS_SESSION_BUS_ADDRESS"):
        env.pop(key, None)
    result = subprocess.run(
        ["dbus-run-session", "--", sys.executable, *sys.argv],
        env=env,
    )
    raise SystemExit(result.returncode)


@contextmanager
def ibus_daemon(root: Path):
    home = root / "ibus-home"
    mozc_cfg = home / ".config/mozc"
    mozc_cfg.mkdir(parents=True, mode=0o700, exist_ok=True)
    (mozc_cfg / "ibus_config.textproto").write_text(
        'engines {\n  name : "mozc-jp"\n  longname : "Mozc"\n  layout : "default"\n}\nactive_on_launch: true\n',
        encoding="utf-8",
    )
    log_path = root / "ibus.log"
    env = dict(
        os.environ,
        HOME=str(home),
        XDG_CONFIG_HOME=str(home / ".config"),
        XDG_CACHE_HOME=str(home / ".cache"),
        XDG_DATA_HOME=str(home / ".local/share"),
        GTK_IM_MODULE="ibus",
        XMODIFIERS="@im=ibus",
    )
    os.environ["HOME"] = str(home)
    os.environ["XDG_CONFIG_HOME"] = str(home / ".config")
    os.environ["XDG_CACHE_HOME"] = str(home / ".cache")
    os.environ["XDG_DATA_HOME"] = str(home / ".local/share")
    os.environ["GTK_IM_MODULE"] = "ibus"
    os.environ["XMODIFIERS"] = "@im=ibus"
    with log_path.open("wb") as log_file:
        proc = subprocess.Popen(
            ["ibus-daemon", "--xim", "--replace", "--cache=none", "--panel=disable", "--verbose"],
            env=env,
            stdout=log_file,
            stderr=log_file,
            stdin=subprocess.DEVNULL,
        )
    try:
        def ready():
            assert proc.poll() is None, log_path.read_text(errors="replace")[-3000:]
            res = subprocess.run(["ibus", "list-engine"], env=env, capture_output=True, text=True, timeout=5)
            return res.returncode == 0 and "mozc-jp" in res.stdout

        fixture.until(ready)
        yield env
    finally:
        subprocess.run(["ibus", "exit"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5)
        terminate(proc)


def drive_vte_ibus(soda: Path, root: Path, tap, cookie, target, received: Path, ibus_env: dict):
    import gi
    gi.require_version("Gtk", "3.0")
    gi.require_version("Vte", "2.91")
    from gi.repository import GLib, Gtk, Vte

    assert Gtk.init_check()[0]
    gui.WINDOW = WINDOW
    window = Gtk.Window(title=WINDOW, default_width=720, default_height=420)
    terminal = Vte.Terminal()
    commits, exits = [], []
    terminal.connect("commit", lambda _t, text, _len: commits.append(text))
    terminal.connect("child-exited", lambda _t, status: exits.append(os.waitstatus_to_exitcode(status)))
    window.add(terminal)
    window.show_all()
    terminal.grab_focus()

    stty_before = root / "stty_before"
    stty_after = root / "stty_after"
    wrapper = root / "run_tui.sh"
    wrapper.write_text(
        "#!/bin/sh\n"
        f"stty -g > {shlex.quote(str(stty_before))}\n"
        f"{shlex.quote(str(soda))} tui --input --url {shlex.quote(tap.url)} --pane {shlex.quote(target[0])}\n"
        "rc=$?\n"
        f"stty -g > {shlex.quote(str(stty_after))}\n"
        "exit $rc\n",
        encoding="utf-8",
    )
    wrapper.chmod(0o700)

    environment = [
        f"SODA_SESSION={query_session(cookie)}",
        "TERM=xterm-256color",
        "LANG=C.UTF-8",
        "GTK_IM_MODULE=ibus",
        "XMODIFIERS=@im=ibus",
        f"HOME={ibus_env['HOME']}",
        f"XDG_CONFIG_HOME={ibus_env['XDG_CONFIG_HOME']}",
        f"XDG_CACHE_HOME={ibus_env['XDG_CACHE_HOME']}",
        f"DBUS_SESSION_BUS_ADDRESS={os.environ['DBUS_SESSION_BUS_ADDRESS']}",
        f"DISPLAY={os.environ['DISPLAY']}",
        f"XAUTHORITY={os.environ['XAUTHORITY']}",
    ]
    terminal.spawn_async(
        Vte.PtyFlags.DEFAULT,
        str(root),
        [str(wrapper)],
        environment,
        GLib.SpawnFlags.DEFAULT,
        None,
        None,
        -1,
        None,
        None,
        None,
    )

    def wait_for(condition):
        def with_gtk():
            while Gtk.events_pending():
                Gtk.main_iteration_do(False)
            return condition()
        fixture.until(with_gtk)

    def painted():
        text = terminal.get_text_format(Vte.Format.TEXT) or ""
        assert not exits, (exits, text)
        return MARKER in text and " / input" in text and any(
            command.get("method") == "pane_ack"
            and (command["params"]["pane_id"], command["params"]["run_id"]) == target
            for command in tap.commands
        )

    try:
        wait_for(painted)
        before = len(tap.commands)
        first_commit = len(commits)
        subprocess.run(["ibus", "engine", "xkb:us::eng"], env=ibus_env, timeout=5)
        wait_for(lambda: subprocess.run(["ibus", "engine"], env=ibus_env, capture_output=True, text=True, timeout=5).stdout.strip() == "xkb:us::eng")

        physical_type("a", None)
        wait_for(lambda: received.read_bytes() == b"a")
        assert commits[first_commit:] == ["a"], commits

        subprocess.run(["ibus", "engine", "mozc-jp"], env=ibus_env, timeout=5)
        wait_for(lambda: subprocess.run(["ibus", "engine"], env=ibus_env, capture_output=True, text=True, timeout=5).stdout.strip() == "mozc-jp")
        # Give GTK IM context a moment to sync engine state
        for _ in range(5):
            while Gtk.events_pending():
                Gtk.main_iteration_do(False)
            time.sleep(0.05)

        physical_type("nihon ", None)
        # Pump GTK events and verify preedit does NOT leak bytes to PTY
        deadline = time.monotonic() + 0.8
        while time.monotonic() < deadline:
            while Gtk.events_pending():
                Gtk.main_iteration_do(False)
            time.sleep(0.05)
        assert commits[first_commit:] == ["a"], f"preedit leaked commit: {commits[first_commit:]}"
        assert received.read_bytes() == b"a", f"preedit leaked PTY bytes: {received.read_bytes()!r}"
        assert [payload(item) for item in requests(tap, before)] == [b"a"]

        physical_type("\n", None)
        expected = f"a{JAPANESE}".encode()
        wait_for(lambda: received.read_bytes() == expected)
        assert commits[first_commit:] == ["a", JAPANESE], commits
        print("ok real IBus/Mozc preedit sent no terminal input and Enter committed 日本 once to the same run", flush=True)

        subprocess.run(["ibus", "engine", "xkb:us::eng"], env=ibus_env, timeout=5)
        wait_for(lambda: subprocess.run(["ibus", "engine"], env=ibus_env, capture_output=True, text=True, timeout=5).stdout.strip() == "xkb:us::eng")
        physical_type("z", None)
        expected += b"z"
        wait_for(lambda: received.read_bytes() == expected)
        assert commits[first_commit:] == ["a", JAPANESE, "z"], commits

        forwarded = requests(tap, before)
        assert b"".join(payload(item) for item in forwarded) == expected
        assert all((item["params"]["pane_id"], item["params"]["run_id"]) == target for item in forwarded)

        terminal.feed_child(b"\x02q")
        wait_for(lambda: exits == [0])
        assert stty_before.is_file() and stty_after.is_file()
        assert stty_before.read_text().strip() == stty_after.read_text().strip(), (
            stty_before.read_text(), stty_after.read_text()
        )
        print("ok IBus/Mozc VTE exit restored exact termios state (stty -g match)", flush=True)
        return expected
    finally:
        window.destroy()


def main(soda: Path):
    ensure_xvfb_on_path()
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix="soda-tui-ibus-") as directory, ExitStack() as stack:
        root = Path(directory)
        display_root, project = root / "display", root / "project"
        display_root.mkdir(mode=0o700)
        project.mkdir(mode=0o700)
        os.environ.update(stack.enter_context(x11(display_root)))
        os.environ["GDK_BACKEND"] = "x11"
        subprocess.run(
            ["dbus-update-activation-environment", "DISPLAY", "XAUTHORITY", "GDK_BACKEND"],
            check=True,
            timeout=5,
        )
        ibus_env = stack.enter_context(ibus_daemon(root))
        program = root / "inner"
        program.write_text(INNER)
        program.chmod(0o700)
        environment = {"PATH": "/usr/bin:/bin", "HOME": str(root), "TMPDIR": str(root), "LANG": "C.UTF-8"}
        _, url, token = stack.enter_context(fixture.server(root / "state", environment, project))
        operator = login(url, token)
        target = create_pane(url, operator, project, program)
        cookie = login(url, token)
        received = project / "received"
        fixture.until(received.is_file)
        tap = stack.enter_context(management_tap(url))
        tap.idle_timeout = 25
        expected = drive_vte_ibus(soda, root, tap, cookie, target, received, ibus_env)

        connection = WebSocket(url, query_session(operator))
        stack.callback(connection.socket.close)
        connection.subscribe(*target)
        connection.input(*target, b"POST")
        fixture.until(lambda: received.read_bytes() == expected + b"POST")
        print("ok IBus/Mozc smoke passed: same pane stayed live after VTE exit", flush=True)


if __name__ == "__main__":
    ensure_xvfb_on_path()
    run_isolated_ime(main, 1)
