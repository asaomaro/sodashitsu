"""Drive `soda-desktop-assistant screenshot` on real headless Sway (Wayland) via XDG Desktop Portal + real `grim`."""
from contextlib import ExitStack
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

import desktop_accessibility as gui
from smoke_desktop_screenshot import (
    CAPTURED,
    DIALOG,
    EXISTS,
    PREVIEW,
    SAVED,
    WINDOW,
    click,
    descendants,
    showing,
)
from smoke_terminal_clipboard import terminate
from smoke_terminal_wayland_input import headless_sway

WAYLAND_READY = "「取得」を押すと Wayland ポータルで権限と対象を選びます。"
WAYLAND_DENIED = "Wayland ポータルでの画面取得が許可されませんでした。"
WAYLAND_CANCELLED = "Wayland ポータルでの取得を取り消しました。"

PORTAL_SERVER_SCRIPT = r"""
import os, subprocess, sys
from pathlib import Path
import gi
gi.require_version("Gio", "2.0")
gi.require_version("GLib", "2.0")
from gi.repository import Gio, GLib

OUT_DIR = Path(sys.argv[1])
GRIM_BIN = sys.argv[2]
READY_FILE = Path(sys.argv[3])

INTROSPECTION_XML = '''
<node>
  <interface name="org.freedesktop.portal.Screenshot">
    <method name="Screenshot">
      <arg type="s" name="parent_window" direction="in"/>
      <arg type="a{sv}" name="options" direction="in"/>
      <arg type="o" name="handle" direction="out"/>
    </method>
  </interface>
</node>
'''

call_count = 0

def on_method_call(connection, sender, object_path, interface_name, method_name, parameters, invocation):
    global call_count
    if method_name != "Screenshot":
        invocation.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", method_name)
        return
    call_count += 1
    _parent, options = parameters.unpack()
    token = options.get("handle_token", f"t{call_count}")
    sanitized = sender.lstrip(":").replace(".", "_")
    req_path = f"/org/freedesktop/portal/desktop/request/{sanitized}/{token}"
    invocation.return_value(GLib.Variant("(o)", (req_path,)))

    seq = call_count
    def emit_response():
        if seq == 1:
            # Denied
            connection.emit_signal(
                sender, req_path, "org.freedesktop.portal.Request", "Response",
                GLib.Variant("(ua{sv})", (2, {})),
            )
        elif seq == 2:
            # Cancelled
            connection.emit_signal(
                sender, req_path, "org.freedesktop.portal.Request", "Response",
                GLib.Variant("(ua{sv})", (1, {})),
            )
        else:
            # Real Wayland pixel capture using grim against live headless Sway
            png_path = OUT_DIR / f"portal-grim-{seq}.png"
            subprocess.run([GRIM_BIN, str(png_path)], check=True, timeout=10)
            assert png_path.is_file() and png_path.stat().st_size > 0
            connection.emit_signal(
                sender, req_path, "org.freedesktop.portal.Request", "Response",
                GLib.Variant("(ua{sv})", (0, {"uri": GLib.Variant("s", f"file://{png_path}")})),
            )
        return False

    GLib.timeout_add(120, emit_response)

def on_bus_acquired(connection, _name):
    node_info = Gio.DBusNodeInfo.new_for_xml(INTROSPECTION_XML)
    connection.register_object(
        "/org/freedesktop/portal/desktop",
        node_info.interfaces[0],
        on_method_call,
        None,
        None,
    )

def on_name_acquired(_connection, _name):
    READY_FILE.write_text("ready\n", encoding="utf-8")

Gio.bus_own_name(
    Gio.BusType.SESSION,
    "org.freedesktop.portal.Desktop",
    Gio.BusNameOwnerFlags.REPLACE | Gio.BusNameOwnerFlags.ALLOW_REPLACEMENT,
    on_bus_acquired,
    on_name_acquired,
    None,
)
GLib.MainLoop().run()
"""


def ensure_isolated_dbus():
    if os.environ.get("SODA_WAYLAND_SHOT_ISOLATED") == "1":
        return
    env = dict(os.environ, SODA_WAYLAND_SHOT_ISOLATED="1")
    for key in ("DISPLAY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS"):
        env.pop(key, None)
    res = subprocess.run(["dbus-run-session", "--", sys.executable, *sys.argv], env=env)
    raise SystemExit(res.returncode)


def sensitive(screen, child, name) -> bool:
    item = screen.tree(child.pid).get(name)
    return item is not None and item.get_state_set().contains(screen.atspi.StateType.SENSITIVE)


def choose_wayland_path(screen, child, path: Path):
    click(screen, child, "PNGを保存…", (PREVIEW,))

    def find_dialog():
        desktop = screen.atspi.get_desktop(0)
        for i in range(desktop.get_child_count()):
            app = desktop.get_child_at_index(i)
            if not app or app.get_process_id() != child.pid:
                continue
            for j in range(app.get_child_count()):
                w = app.get_child_at_index(j)
                if w and w.get_name() == DIALOG and w.get_role() in (
                    screen.atspi.Role.FILE_CHOOSER,
                    screen.atspi.Role.DIALOG,
                ):
                    return w
        return None

    dialog = None
    def ready():
        nonlocal dialog
        dialog = find_dialog()
        if not dialog:
            return False
        names = {item.get_name() for item in descendants(dialog)}
        return "保存" in names and "取消" in names

    gui.until(ready)
    entries = [
        item for item in descendants(dialog)
        if item.get_state_set().contains(screen.atspi.StateType.SHOWING)
        and item.get_editable_text_iface()
    ]
    assert len(entries) == 1, [(item.get_name(), item.get_role_name()) for item in entries]
    assert entries[0].get_editable_text_iface().set_text_contents(str(path))
    save_btn = next(
        item for item in descendants(dialog)
        if item.get_name() == "保存" and item.get_n_actions() > 0
    )
    assert save_btn.do_action(0)
    gui.until(lambda: find_dialog() is None)


def main(assistant_bin: Path):
    import gi
    gi.require_version("GdkPixbuf", "2.0")
    from gi.repository import GdkPixbuf

    gui.WINDOW = WINDOW
    with tempfile.TemporaryDirectory(prefix="soda-wayland-shot-") as directory, ExitStack() as stack:
        root = Path(directory)
        wl_env = stack.enter_context(headless_sway(root))
        grim_bin = shutil.which("grim", path=wl_env["PATH"])
        assert grim_bin, f"grim not found in {wl_env['PATH']}"

        portal_dir = root / "portal"
        portal_dir.mkdir(mode=0o700)
        portal_script = root / "portal_server.py"
        portal_script.write_text(PORTAL_SERVER_SCRIPT, encoding="utf-8")
        portal_ready = root / "portal.ready"
        portal_log = root / "portal.log"
        portal_env = dict(wl_env, DBUS_SESSION_BUS_ADDRESS=os.environ["DBUS_SESSION_BUS_ADDRESS"])
        with portal_log.open("wb") as log_file:
            portal_proc = subprocess.Popen(
                [sys.executable, str(portal_script), str(portal_dir), grim_bin, str(portal_ready)],
                env=portal_env,
                stdout=log_file,
                stderr=log_file,
                stdin=subprocess.DEVNULL,
            )
        stack.callback(terminate, portal_proc)
        gui.until(lambda: portal_ready.is_file() and portal_proc.poll() is None)

        app_env = dict(
            wl_env,
            DBUS_SESSION_BUS_ADDRESS=os.environ["DBUS_SESSION_BUS_ADDRESS"],
            GDK_BACKEND="wayland",
            GTK_USE_PORTAL="0",
            GIO_USE_VFS="local",
            GIO_USE_VOLUME_MONITOR="unix",
            GTK_A11Y="atspi",
            NO_AT_BRIDGE="0",
            HOME=str(root),
            LANG="C.UTF-8",
        )
        app_env.pop("DISPLAY", None)
        app_log = root / "app.log"
        with app_log.open("wb") as log_file:
            child = subprocess.Popen(
                [str(assistant_bin), "screenshot"],
                env=app_env,
                stdout=log_file,
                stderr=log_file,
                stdin=subprocess.DEVNULL,
            )
        stack.callback(terminate, child)

        screen = gui.Screen()
        # 0. Initial Wayland portal state
        screen.observe(child.pid, WINDOW, WAYLAND_READY, "取得")
        assert sensitive(screen, child, "取得")
        assert not sensitive(screen, child, "一覧を更新")
        assert not sensitive(screen, child, "破棄")
        assert not sensitive(screen, child, "PNGを保存…")
        assert not showing(screen, child, PREVIEW)
        print("ok Wayland screenshot window opened on GdkWaylandDisplay with portal entry ready", flush=True)

        # 1. Permission denied (response=2)
        click(screen, child, "取得")
        screen.observe(child.pid, WINDOW, WAYLAND_DENIED, "取得")
        assert not showing(screen, child, PREVIEW)
        assert not sensitive(screen, child, "PNGを保存…")
        assert sensitive(screen, child, "取得")
        print("ok Wayland portal permission denied handled cleanly without enabling save", flush=True)

        # 2. User cancelled (response=1)
        click(screen, child, "取得")
        screen.observe(child.pid, WINDOW, WAYLAND_CANCELLED, "取得")
        assert not showing(screen, child, PREVIEW)
        assert not sensitive(screen, child, "PNGを保存…")
        assert sensitive(screen, child, "取得")
        print("ok Wayland portal user cancel handled cleanly without enabling save", flush=True)

        # 3. Real grim pixel capture -> preview -> discard
        click(screen, child, "取得")
        frame = screen.observe(child.pid, WINDOW, CAPTURED, PREVIEW)
        assert showing(screen, child, PREVIEW)
        assert sensitive(screen, child, "破棄") and sensitive(screen, child, "PNGを保存…")
        click(screen, child, "破棄")
        screen.observe(child.pid, WINDOW, WAYLAND_READY, "取得")
        assert not showing(screen, child, PREVIEW)
        assert not sensitive(screen, child, "PNGを保存…")
        print("ok real Sway+grim Wayland capture previewed and discarded cleanly", flush=True)

        # 4. Re-capture -> CreateOnly collision rejection -> Save to new path
        click(screen, child, "取得")
        screen.observe(child.pid, WINDOW, CAPTURED, PREVIEW)

        existing = root / "existing.png"
        sentinel = b"existing-wayland-sentinel"
        existing.write_bytes(sentinel)
        choose_wayland_path(screen, child, existing)
        screen.observe(child.pid, WINDOW, EXISTS)
        assert existing.read_bytes() == sentinel, "existing file was overwritten!"
        print("ok CreateOnly rejected existing destination without overwriting sentinel bytes", flush=True)

        saved = root / "wayland-saved.png"
        choose_wayland_path(screen, child, saved)
        screen.observe(child.pid, WINDOW, SAVED)
        assert saved.is_file() and 0 < saved.stat().st_size <= 8 * 1024 * 1024
        pixbuf = GdkPixbuf.Pixbuf.new_from_file(str(saved))
        assert (pixbuf.get_width(), pixbuf.get_height()) == (1280, 720), (
            pixbuf.get_width(), pixbuf.get_height()
        )
        print("ok real Sway+grim 1280x720 Wayland screenshot saved via CreateOnly and PNG verified", flush=True)

        # 5. Clean window close -> exit 0
        click(screen, child, "閉じる")
        gui.until(lambda: child.poll() is not None)
        assert child.returncode == 0, (child.returncode, app_log.read_text(errors="replace")[-2000:])
        print("ok Wayland screenshot window closed cleanly with exit 0", flush=True)


if __name__ == "__main__":
    ensure_isolated_dbus()
    if len(sys.argv) != 2:
        raise SystemExit(f"usage: {sys.argv[0]} <path-to-soda-desktop-assistant>")
    main(Path(sys.argv[1]).resolve())
