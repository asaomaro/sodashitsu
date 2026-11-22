"""Drive real Fcitx5/Mozc keys through VTE, the Rust TUI and an isolated pane."""
from contextlib import ExitStack
import os
from pathlib import Path
import subprocess
import tempfile

import desktop_accessibility as gui
from native_ws import WebSocket
from smoke_desktop_webview import physical_type
from smoke_desktop_webview_ime import ime, remote, run_isolated_ime
import smoke_machine_ssh as fixture
from smoke_terminal_clipboard import terminate, x11
from smoke_terminal_input import INNER, MARKER, create_pane, payload, requests
from smoke_terminal_viewer import login, management_tap, query_session

WINDOW = "Sodashitsu TUI VTE"
JAPANESE = "日本"


def monitor_ime(root, stack):
    log = root / "ime-events"
    with log.open("wb") as destination:
        monitor = subprocess.Popen([
            "stdbuf", "-oL", "dbus-monitor", "--session",
            "type='method_call',interface='org.fcitx.Fcitx.InputContext1',member='FocusIn'",
            "type='signal',interface='org.fcitx.Fcitx.InputContext1',member='UpdateFormattedPreedit'",
        ], stdout=destination, stderr=destination, stdin=subprocess.DEVNULL)
    stack.callback(terminate, monitor)

    def log_text():
        assert monitor.poll() is None
        return log.read_text(errors="replace")

    fixture.until(lambda: "member=NameAcquired" in log_text())
    return log_text


def drive_vte(soda, root, tap, cookie, target, received, ime_events):
    import gi
    gi.require_version("Gtk", "3.0")
    gi.require_version("Vte", "2.91")
    from gi.repository import GLib, Gtk, Vte

    assert Gtk.init_check()[0]
    gui.WINDOW = WINDOW
    window = Gtk.Window(title=WINDOW, default_width=720, default_height=420)
    terminal = Vte.Terminal()
    commits, exits = [], []
    terminal.connect("commit", lambda _terminal, text, _length: commits.append(text))
    terminal.connect("child-exited", lambda _terminal, status: exits.append(os.waitstatus_to_exitcode(status)))
    window.add(terminal)
    window.show_all()
    terminal.grab_focus()
    args = [str(soda), "tui", "--input", "--url", tap.url, "--pane", target[0]]
    environment = [f"SODA_SESSION={query_session(cookie)}", "TERM=xterm-256color", "LANG=C.UTF-8"]
    terminal.spawn_async(Vte.PtyFlags.DEFAULT, str(root), args, environment, GLib.SpawnFlags.DEFAULT,
                         None, None, -1, None, None, None)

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
            command.get("method") == "pane_ack" and
            (command["params"]["pane_id"], command["params"]["run_id"]) == target
            for command in tap.commands
        )

    try:
        wait_for(painted)
        before = len(tap.commands)
        first_commit = len(commits)
        physical_type("a", None)
        wait_for(lambda: received.read_bytes() == b"a")
        assert commits[first_commit:] == ["a"], commits
        print(f"ok GTK VTE {Vte.get_major_version()}.{Vte.get_minor_version()}.{Vte.get_micro_version()} "
              "painted the selected run and forwarded a physical key", flush=True)

        wait_for(lambda: "member=FocusIn" in ime_events())
        assert remote("-s", "mozc").returncode == 0
        assert remote("-o").returncode == 0
        try:
            wait_for(lambda: remote("-n").stdout.strip() == "mozc" and remote().stdout.strip() == "2")
        except AssertionError as error:
            raise AssertionError((remote("-n").stdout, remote().stdout, ime_events(),
                                  (root / "fcitx.log").read_text()[-5000:])) from error
        physical_type("nihon ", None)
        wait_for(lambda: 'string "日本"' in ime_events())
        assert commits[first_commit:] == ["a"] and received.read_bytes() == b"a", commits
        assert [payload(item) for item in requests(tap, before)] == [b"a"]

        physical_type("\n", None)
        expected = f"a{JAPANESE}".encode()
        wait_for(lambda: received.read_bytes() == expected)
        assert commits[first_commit:] == ["a", JAPANESE], commits
        assert remote().stdout.strip() == "2"
        print("ok real Fcitx5/Mozc preedit sent no terminal input and Enter committed 日本 once to the same run", flush=True)

        assert remote("-c").returncode == 0
        physical_type("z", None)
        expected += b"z"
        wait_for(lambda: received.read_bytes() == expected)
        assert commits[first_commit:] == ["a", JAPANESE, "z"], commits
        forwarded = requests(tap, before)
        assert b"".join(payload(item) for item in forwarded) == expected
        assert all((item["params"]["pane_id"], item["params"]["run_id"]) == target for item in forwarded)
        terminal.feed_child(b"\x02q")
        wait_for(lambda: exits == [0])
        return expected
    finally:
        window.destroy()


def main(soda):
    fixture.binary = str(soda)
    with tempfile.TemporaryDirectory(prefix="soda-tui-ime-") as directory, ExitStack() as stack:
        root = Path(directory)
        display_root, project = root / "display", root / "project"
        display_root.mkdir(mode=0o700)
        project.mkdir(mode=0o700)
        os.environ.update(stack.enter_context(x11(display_root)))
        os.environ["GDK_BACKEND"] = "x11"
        subprocess.run(["dbus-update-activation-environment", "DISPLAY", "XAUTHORITY", "GDK_BACKEND"],
                       check=True, timeout=4)
        stack.enter_context(ime(root))
        ime_events = monitor_ime(root, stack)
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
        expected = drive_vte(soda, root, tap, cookie, target, received, ime_events)

        connection = WebSocket(url, query_session(operator))
        stack.callback(connection.socket.close)
        connection.subscribe(*target)
        connection.input(*target, b"POST")
        fixture.until(lambda: received.read_bytes() == expected + b"POST")
        print("ok ordinary keys continued after IME, and the same pane stayed live after the VTE child exited", flush=True)


if __name__ == "__main__":
    run_isolated_ime(main, 1)
