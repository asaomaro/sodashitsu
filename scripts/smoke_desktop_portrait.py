"""Observe built-in portraits where GTK actually paints them in isolated X11."""
from contextlib import contextmanager
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import desktop_accessibility as gui
from smoke_desktop_webview import processes_of
from smoke_terminal_clipboard import terminate, x11

WINDOW = "操舵室の立ち絵"
ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "crates/desktop-assistant/assets"


@contextmanager
def window(binary, env, flags):
    with subprocess.Popen([binary, "portrait", *flags], env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        try:
            yield child
        finally:
            if child.poll() is None:
                terminate(child)


def reject_invalid(binary, environment):
    headless = {key: value for key, value in environment.items() if key not in ("DISPLAY", "XAUTHORITY")}
    cases = [
        (["--character", "plugin:example/other"], "unknown built-in portrait ID"),
        (["--size", "63"], "portrait size must be an integer from 64 to 512"),
        (["--size", "513"], "portrait size must be an integer from 64 to 512"),
        (["--size", "128.5"], "portrait size must be an integer from 64 to 512"),
        (["--character"], "Usage: soda-desktop-assistant portrait"),
        (["--size", "64", "--size", "128"], "Usage: soda-desktop-assistant portrait"),
        (["--character", "captain-robot", "--character", "captain-female"],
         "Usage: soda-desktop-assistant portrait"),
    ]
    for flags, error in cases:
        result = subprocess.run([binary, "portrait", *flags], env=headless, capture_output=True, timeout=4)
        assert result.returncode == 2 and not result.stdout and result.stderr.decode().startswith(error), (
            flags, result.returncode, result.stdout, result.stderr
        )
    print("ok unknown portraits, invalid sizes and duplicate arguments failed before GTK initialization", flush=True)


def colors(image):
    pixels = image.get_pixels()
    stride = image.get_rowstride()
    channels = image.get_n_channels()

    def at(x, y):
        offset = y * stride + x * channels
        return pixels[offset:offset + channels]

    return at


def observe_drawing(screen, child, name, filename, frame, dimensions):
    from gi.repository import Gdk, GdkPixbuf

    original = GdkPixbuf.Pixbuf.new_from_file(str(ASSETS / filename))
    expected = original.new_subpixbuf(*frame).scale_simple(*dimensions, GdkPixbuf.InterpType.BILINEAR)
    wanted = colors(expected)
    width, height = dimensions
    opaque = [(x, y, wanted(x, y)[:3])
              for x in range(1, width - 1, 3)
              for y in range(1, height - 1, 3)
              if wanted(x, y)[3] >= 250]
    assert len(opaque) >= 30 and len({sample for _, _, sample in opaque}) >= 5, filename
    node = screen.observe(child.pid, WINDOW, name)[name]
    root = Gdk.get_default_root_window()
    assert root is not None

    def painted():
        bounds = node.get_component_iface().get_extents(screen.atspi.CoordType.SCREEN)
        if (bounds.width, bounds.height) != (width, height):
            return False
        got = Gdk.pixbuf_get_from_window(root, bounds.x, bounds.y, width, height)
        if got is None:
            return False
        sample = colors(got)
        matches = sum(all(abs(actual - target) <= 7 for actual, target in zip(sample(x, y), rgb))
                      for x, y, rgb in opaque)
        return matches * 100 >= len(opaque) * 98

    gui.until(painted)
    assert not processes_of(child.pid)


def main(binary):
    with tempfile.TemporaryDirectory(prefix="soda-native-portrait-") as temporary:
        directory = Path(temporary)
        with x11(directory) as display:
            os.environ.update(display)
            os.environ.update({"GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"})
            import gi
            gi.require_version("Gtk", "3.0")
            from gi.repository import Gtk

            assert Gtk.init_check()[0]
            screen = gui.Screen()
            gui.WINDOW = WINDOW
            env = {**display, "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "TMPDIR": temporary,
                   "HOME": os.environ["HOME"], "XDG_CONFIG_HOME": os.environ["XDG_CONFIG_HOME"],
                   "XDG_DATA_HOME": os.environ["XDG_DATA_HOME"], "XDG_STATE_HOME": os.environ["XDG_STATE_HOME"],
                   "XDG_CACHE_HOME": os.environ["XDG_CACHE_HOME"], "XDG_RUNTIME_DIR": os.environ["XDG_RUNTIME_DIR"],
                   "DBUS_SESSION_BUS_ADDRESS": os.environ["DBUS_SESSION_BUS_ADDRESS"],
                   "GDK_BACKEND": "x11", "NO_AT_BRIDGE": "0"}
            reject_invalid(binary, env)
            with window(binary, env, []) as default:
                observe_drawing(screen, default, "女性船長", "captain-female.png", (133, 6, 732, 1521), (92, 192))
                with window(binary, env, ["--size", "512", "--character", "captain-male"]) as separate:
                    observe_drawing(screen, separate, "男性船長", "captain-male.png", (105, 22, 735, 1501), (251, 512))
                    screen.close(separate)
                assert default.poll() is None
                observe_drawing(screen, default, "女性船長", "captain-female.png", (133, 6, 732, 1521), (92, 192))
                screen.close(default)

            with window(binary, env, ["--character", "captain-robot", "--size", "64"]) as robot:
                observe_drawing(screen, robot, "ロボット船長", "captain-robot.png", (150, 10, 870, 1359), (41, 64))
                screen.close(robot)
            with window(binary, env, ["--character", "sodashitsu-icon", "--size", "96"]) as icon:
                observe_drawing(screen, icon, "操舵室アイコン", "sodashitsu-icon.svg", (6, 6, 244, 244), (96, 96))
                screen.close(icon)
            print("ok four original assets painted at the expected visible aspect and size in real Gtk windows", flush=True)
            print("ok closing one offline portrait left the other window drawn and able to close independently", flush=True)


if __name__ == "__main__":
    binary = Path(sys.argv[1]).resolve(strict=True)
    namespaces = [os.readlink(f"/proc/self/ns/{kind}") for kind in ("mnt", "net", "pid")]
    if len(sys.argv) == 6 and sys.argv[2] == "--isolated":
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[3:], strict=True))
        main(binary)
    else:
        assert len(sys.argv) == 2
        with tempfile.TemporaryDirectory(prefix="soda-portrait-gtk-session-") as session:
            env = dict(os.environ)
            for variable in ("DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS", "SODA_SESSION"):
                env.pop(variable, None)
            for variable in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME",
                             "XDG_RUNTIME_DIR"):
                path = Path(session) / variable
                path.mkdir(mode=0o700)
                env[variable] = str(path)
            env["DBUS_SYSTEM_BUS_ADDRESS"] = f"unix:path={session}/no-system-bus"
            subprocess.run(["unshare", "--user", "--map-root-user", "--mount", "--propagation", "private", "--net",
                            "--pid", "--fork", "--kill-child", "--mount-proc", "dbus-run-session", "--",
                            sys.executable, str(Path(__file__).resolve()), str(binary), "--isolated", *namespaces],
                           env=env, check=True)
