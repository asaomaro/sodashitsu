"""Drive the native screenshot window on an isolated X11 root or headless Sway."""
from contextlib import contextmanager
import ctypes
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

import desktop_accessibility as gui
from smoke_terminal_clipboard import terminate, wayland, x11

WINDOW = "操舵室のスクリーンショット"
DIALOG = "スクリーンショットの保存"
PREVIEW = "取得画像のプレビュー"
READY = "モニターを選んで取得してください。"
CAPTURED = "スクリーンショットを取得しました。"
SAVED = "PNGを保存しました。"
EXISTS = "同じ名前のファイルが既にあります。"
DENIED = "選んだ場所にPNGを保存できませんでした。"
UNSUPPORTED = "スクリーンショットの取得はX11で利用できます。"
EXPIRED = "モニターの選択が失効しました。一覧を更新してください。"
EMPTY = "取得できるモニターがありません。"
BACKGROUND = (40, 87, 131)
PATCH = (178, 63, 91)
RIGHT_PATCH = (93, 137, 58)

DUMMY_CONFIG = """
Section "ServerFlags"
    Option "AutoAddDevices" "false"
    Option "AutoEnableDevices" "false"
EndSection
Section "Device"
    Identifier "CaptureFixture"
    Driver "dummy"
    VideoRam 256000
EndSection
Section "Monitor"
    Identifier "Virtual"
    HorizSync 20.0-100.0
    VertRefresh 40.0-80.0
    Modeline "640x480_60" 25.18 640 656 752 800 480 490 492 525 -HSync -VSync
EndSection
Section "Screen"
    Identifier "VirtualScreen"
    Device "CaptureFixture"
    Monitor "Virtual"
    DefaultDepth 24
    SubSection "Display"
        Depth 24
        Viewport 0 0
        Virtual 1280 480
        Modes "640x480_60"
    EndSubSection
EndSection
"""

# The library is loaded only into the isolated smoke process. It holds the real
# create-only publication so acceptance and a racing writer can be observed.
GATE_SOURCE = """
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

int mkdirat(int fd, const char *path, mode_t mode) {
    int (*next)(int, const char *, mode_t) = dlsym(RTLD_NEXT, "mkdirat");
    if (getenv("SODA_SMOKE_DENY") && strncmp(path, ".soda-tmp-", 10) == 0) {
        errno = EACCES;
        return -1;
    }
    return next(fd, path, mode);
}

static void hold(void) {
    int signal = open(getenv("SODA_SMOKE_READY"), O_WRONLY | O_CREAT | O_EXCL, 0600);
    if (signal < 0) _exit(91);
    close(signal);
    for (int step = 0; step < 750; ++step) {
        if (access(getenv("SODA_SMOKE_RELEASE"), F_OK) == 0) return;
        usleep(10000);
    }
    _exit(92);
}

int renameat2(int from, const char *old, int to, const char *name, unsigned flags) {
    int (*next)(int, const char *, int, const char *, unsigned) =
        dlsym(RTLD_NEXT, "renameat2");
    if (strcmp(name, "held.png") == 0) {
        if (flags != RENAME_NOREPLACE) _exit(90);
        hold();
    }
    return next(from, old, to, name, flags);
}

void gdk_x11_display_grab(void *display) {
    void (*next)(void *) = dlsym(RTLD_NEXT, "gdk_x11_display_grab");
    const char *armed = getenv("SODA_SMOKE_CAPTURE_GATE");
    if (armed && unlink(armed) == 0) hold();
    next(display);
}

static void *empty_display;

void *gdk_display_open(const char *name) {
    void *(*next)(const char *) = dlsym(RTLD_NEXT, "gdk_display_open");
    void *display = next(name);
    if (getenv("SODA_SMOKE_EMPTY")) empty_display = display;
    return display;
}

int gdk_display_get_n_monitors(void *display) {
    int (*next)(void *) = dlsym(RTLD_NEXT, "gdk_display_get_n_monitors");
    return display == empty_display ? 0 : next(display);
}

void *gdk_pixbuf_get_from_surface(void *surface, int x, int y, int width, int height) {
    void *(*next)(void *, int, int, int, int) = dlsym(RTLD_NEXT, "gdk_pixbuf_get_from_surface");
    const char *log = getenv("SODA_SMOKE_READS");
    if (log) {
        int fd = open(log, O_WRONLY | O_CREAT | O_APPEND, 0600);
        if (fd < 0 || write(fd, "+", 1) != 1) _exit(93);
        close(fd);
    }
    return next(surface, x, y, width, height);
}
"""


@contextmanager
def window(binary, env, **extra):
    with subprocess.Popen([binary, "screenshot"], env={**env, **extra},
                          cwd=env["HOME"],
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as child:
        try:
            yield child
        finally:
            if child.poll() is None:
                terminate(child)


def click(screen, child, name, wait_for=()):
    frame = screen.observe(child.pid, name, *wait_for)
    button = frame[name]
    assert button.get_state_set().contains(screen.atspi.StateType.SENSITIVE), name
    assert button.get_n_actions() > 0 and button.do_action(0), name


def showing(screen, child, name):
    item = screen.tree(child.pid).get(name)
    return item is not None and item.get_state_set().contains(screen.atspi.StateType.SHOWING)


def observe_dialog(screen, child):
    gui.WINDOW = DIALOG
    try:
        return screen.observe(child.pid, DIALOG, "保存", "取消")
    finally:
        gui.WINDOW = WINDOW


def descendants(item):
    yield item
    for index in range(item.get_child_count()):
        child = item.get_child_at_index(index)
        if child is not None:
            yield from descendants(child)


def choose_path(screen, child, path):
    click(screen, child, "PNGを保存…", (PREVIEW,))
    frame = observe_dialog(screen, child)
    if path is not None:
        entries = [item for item in descendants(frame[DIALOG])
                   if item.get_state_set().contains(screen.atspi.StateType.SHOWING)
                   and item.get_editable_text_iface()]
        assert len(entries) == 1, [(item.get_name(), item.get_role_name()) for item in entries]
        assert entries[0].get_editable_text_iface().set_text_contents(str(path))
    gui.WINDOW = DIALOG
    try:
        click(screen, child, "保存" if path is not None else "取消")
        gui.until(lambda: not showing(screen, child, gui.WINDOW))
    finally:
        gui.WINDOW = WINDOW


def root_pixel(image, x, y):
    channels = image.get_n_channels()
    start = y * image.get_rowstride() + x * channels
    return tuple(image.get_pixels()[start:start + 3])


def paint_root(display, *, right_patch=False):
    x11 = ctypes.CDLL("libX11.so.6")
    spec = {
        "XOpenDisplay": (ctypes.c_void_p, [ctypes.c_char_p]),
        "XDefaultRootWindow": (ctypes.c_ulong, [ctypes.c_void_p]),
        "XCreateGC": (ctypes.c_void_p, [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_void_p]),
        "XSetWindowBackground": (ctypes.c_int, [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong]),
        "XClearWindow": (ctypes.c_int, [ctypes.c_void_p, ctypes.c_ulong]),
        "XSetForeground": (ctypes.c_int, [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_ulong]),
        "XFillRectangle": (ctypes.c_int, [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_void_p, ctypes.c_int,
                                         ctypes.c_int, ctypes.c_uint, ctypes.c_uint]),
        "XFreeGC": (ctypes.c_int, [ctypes.c_void_p, ctypes.c_void_p]),
        "XSync": (ctypes.c_int, [ctypes.c_void_p, ctypes.c_int]),
        "XCloseDisplay": (ctypes.c_int, [ctypes.c_void_p]),
    }
    for name, (result, arguments) in spec.items():
        function = getattr(x11, name)
        function.restype, function.argtypes = result, arguments
    connection = x11.XOpenDisplay(display["DISPLAY"].encode())
    assert connection
    root = x11.XDefaultRootWindow(connection)
    gc = x11.XCreateGC(connection, root, 0, None)
    assert gc
    x11.XSetWindowBackground(connection, root, int.from_bytes(BACKGROUND, "big"))
    x11.XClearWindow(connection, root)
    x11.XSetForeground(connection, gc, int.from_bytes(PATCH, "big"))
    x11.XFillRectangle(connection, root, gc, 10, 10, 128, 128)
    if right_patch:
        x11.XSetForeground(connection, gc, int.from_bytes(RIGHT_PATCH, "big"))
        x11.XFillRectangle(connection, root, gc, 650, 10, 128, 128)
    x11.XSync(connection, 0)
    x11.XFreeGC(connection, gc)
    x11.XCloseDisplay(connection)


def capture(screen, child, Gdk):
    paint_root(os.environ)
    frame = screen.observe(child.pid, WINDOW, READY, "取得")
    assert not showing(screen, child, PREVIEW)
    bounds = frame["取得"].get_component_iface().get_extents(screen.atspi.CoordType.SCREEN)
    root = Gdk.get_default_root_window()
    x, y = bounds.x + 5, bounds.y + 5

    def drawing():
        pixbuf = Gdk.pixbuf_get_from_window(root, x, y, 1, 1)
        return pixbuf and root_pixel(pixbuf, 0, 0) != BACKGROUND

    gui.until(drawing)
    click(screen, child, "取得")
    frame = screen.observe(child.pid, CAPTURED, PREVIEW)
    bounds = frame[PREVIEW].get_component_iface().get_extents(screen.atspi.CoordType.SCREEN)
    assert 0 < bounds.width <= 640 and 0 < bounds.height <= 360, (bounds.width, bounds.height)

    def preview_painted():
        image = Gdk.pixbuf_get_from_window(root, bounds.x + bounds.width // 2,
                                           bounds.y + bounds.height // 2, 1, 1)
        return image and root_pixel(image, 0, 0) == BACKGROUND

    gui.until(preview_painted)
    return x, y


def verified_png(path, GdkPixbuf, dims, own_window_point):
    pixbuf = GdkPixbuf.Pixbuf.new_from_file(str(path))
    actual = pixbuf.get_width(), pixbuf.get_height()
    assert actual == dims, (actual, dims)
    assert 0 < path.stat().st_size <= 8 * 1024 * 1024
    assert root_pixel(pixbuf, 20, 20) == PATCH
    assert root_pixel(pixbuf, *own_window_point) == BACKGROUND
    assert root_pixel(pixbuf, dims[0] - 1, dims[1] - 1) == BACKGROUND


def observe_empty(directory):
    assert not list(directory.iterdir()), list(directory.iterdir())


def gate_library(root):
    library = root / "gate.so"
    subprocess.run(["cc", "-shared", "-fPIC", "-o", str(library), "-x", "c", "-", "-ldl"],
                   input=GATE_SOURCE.encode(), check=True, timeout=10)
    return str(library)


def x11_cases(binary, root, display):
    env = {**os.environ, **display, "GDK_BACKEND": "x11", "GDK_SCALE": "1", "NO_AT_BRIDGE": "0"}
    os.environ.update(env)
    import gi
    gi.require_version("Gdk", "3.0")
    gi.require_version("GdkPixbuf", "2.0")
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gdk, GdkPixbuf, Gtk

    output = root / "output"
    output.mkdir(mode=0o700)
    output.chmod(0o770)
    assert Gtk.init_check()[0]
    paint_root(display)
    screen = gui.Screen()
    gui.WINDOW = WINDOW
    root_window = Gdk.get_default_root_window()
    dims = root_window.get_width(), root_window.get_height()
    assert dims == (1281, 1025), dims

    with window(binary, env) as child:
        screen.observe(child.pid, READY)
        click(screen, child, "一覧を更新")
        screen.close(child)
    observe_empty(output)

    with window(binary, env) as child:
        point = capture(screen, child, Gdk)
        choose_path(screen, child, None)
        screen.observe(child.pid, PREVIEW)
        observe_empty(output)
        path = output / "picked.png"
        choose_path(screen, child, path)
        screen.observe(child.pid, SAVED)
        verified_png(path, GdkPixbuf, dims, point)
        assert {entry.name for entry in output.iterdir()} == {"picked.png"}
        click(screen, child, "破棄")
        screen.observe(child.pid, READY)
        assert not showing(screen, child, PREVIEW)
        screen.close(child)
        path.unlink()
    observe_empty(output)
    print("ok visible X11 root and preview pixels, own window absent, cancelled save untouched", flush=True)

    # GDK monitor coordinates are logical under scale=2, but exports remain physical.
    paint_root(display)
    with window(binary, {**env, "GDK_SCALE": "2"}) as child:
        click(screen, child, "取得", (READY,))
        screen.observe(child.pid, CAPTURED, PREVIEW)
        path = output / "scale2.png"
        choose_path(screen, child, path)
        screen.observe(child.pid, SAVED)
        verified_png(path, GdkPixbuf, dims, (dims[0] // 2, dims[1] // 2))
        screen.close(child)
        path.unlink()
    print("ok X11 GDK_SCALE=2 exports all 1281 × 1025 physical pixels, including the last corner", flush=True)

    shim = gate_library(root)
    ready, release = root / "rename-ready", root / "rename-release"
    guarded = dict(LD_PRELOAD=str(shim), SODA_SMOKE_READY=str(ready), SODA_SMOKE_RELEASE=str(release))
    held = output / "held.png"
    with window(binary, env, **guarded) as child:
        capture(screen, child, Gdk)
        choose_path(screen, child, held)
        gui.until(ready.exists)
        assert not held.exists()
        held.write_bytes(b"racing writer")
        release.touch()
        screen.observe(child.pid, EXISTS, PREVIEW)
        assert held.read_bytes() == b"racing writer"
        screen.close(child)
    for path in (held, ready, release):
        path.unlink()
    observe_empty(output)

    with window(binary, env, LD_PRELOAD=str(shim), SODA_SMOKE_DENY="1") as child:
        capture(screen, child, Gdk)
        choose_path(screen, child, output / "denied.png")
        screen.observe(child.pid, DENIED, PREVIEW)
        observe_empty(output)
        screen.close(child)

    with window(binary, env, **guarded) as child:
        point = capture(screen, child, Gdk)
        choose_path(screen, child, held)
        gui.until(ready.exists)
        click(screen, child, "閉じる")
        gui.until(lambda: not showing(screen, child, gui.WINDOW))
        assert child.poll() is None and not held.exists()
        release.touch()
        stdout, stderr = child.communicate(timeout=5)
        assert child.returncode == 0 and not stdout and not stderr, (child.returncode, stdout, stderr)
        verified_png(held, GdkPixbuf, dims, point)
        assert {entry.name for entry in output.iterdir()} == {"held.png"}
    print("ok create-only competing publication, denied staging, and close waits for confirmed PNG", flush=True)

    with window(binary, env) as child:
        screen.observe(child.pid, READY)
        time.sleep(30.1)
        click(screen, child, "取得")
        screen.observe(child.pid, EXPIRED)
        assert not showing(screen, child, PREVIEW)
        screen.close(child)
    print("ok expired selection never paints a preview", flush=True)


def x11_multi_case(binary, root, display):
    env = {**os.environ, **display, "GDK_BACKEND": "x11", "GDK_SCALE": "1", "NO_AT_BRIDGE": "0"}
    os.environ.update(env)
    import gi
    gi.require_version("Gdk", "3.0")
    gi.require_version("GdkPixbuf", "2.0")
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gdk, GdkPixbuf, Gtk

    assert Gtk.init_check()[0]
    view = Gdk.Display.get_default()

    def randr(*args):
        subprocess.run(["xrandr", *args], env=env, check=True, timeout=5)

    randr("--addmode", "DUMMY1", "640x480_60")
    randr("--addmode", "DUMMY2", "640x480_60")
    randr("--output", "DUMMY1", "--mode", "640x480_60", "--right-of", "DUMMY0")
    active = subprocess.check_output(["xrandr", "--listactivemonitors"], env=env, text=True, timeout=5)
    assert "640+0  DUMMY1" in active, active
    view = Gdk.Display.open(view.get_name())
    monitors = [(view.get_monitor(i).get_model(), view.get_monitor(i).get_geometry().x)
                for i in range(view.get_n_monitors())]
    assert sorted(x for _, x in monitors) == [0, 640], monitors
    paint_root(display, right_patch=True)
    screen = gui.Screen()
    gui.WINDOW = WINDOW
    shim = gate_library(root)
    reads, armed, ready, release = (root / name for name in ("reads", "armed", "ready", "release"))
    guarded = dict(LD_PRELOAD=shim, SODA_SMOKE_READS=str(reads), SODA_SMOKE_CAPTURE_GATE=str(armed),
                   SODA_SMOKE_READY=str(ready), SODA_SMOKE_RELEASE=str(release))

    with window(binary, env, **guarded, SODA_SMOKE_EMPTY="1") as child:
        frame = screen.observe(child.pid, EMPTY, "取得", "一覧を更新")
        assert not frame["取得"].get_state_set().contains(screen.atspi.StateType.SENSITIVE)
        click(screen, child, "一覧を更新")
        screen.observe(child.pid, EMPTY)
        screen.close(child)
        assert not reads.exists()

    def select_right(child):
        first = f"1 · {monitors[0][0]} · 640 × 480"
        right = next(index for index, (_, x) in enumerate(monitors) if x == 640)
        frame = screen.observe(child.pid, WINDOW, READY, first)
        combo = next(item for item in descendants(frame[WINDOW]) if item.get_role() == screen.atspi.Role.COMBO_BOX)
        assert right != 0, monitors
        assert combo.get_selection_iface().select_child(right)
        gui.until(lambda: combo.get_name() == f"{right + 1} · {monitors[right][0]} · 640 × 480")

    with window(binary, env, **guarded) as child:
        click(screen, child, "一覧を更新", (READY,))
        select_right(child)
        assert not reads.exists()
        click(screen, child, "取得")
        screen.observe(child.pid, CAPTURED, PREVIEW)
        assert reads.read_bytes() == b"+"
        path = root / "selected.png"
        choose_path(screen, child, path)
        screen.observe(child.pid, SAVED)
        image = GdkPixbuf.Pixbuf.new_from_file(str(path))
        assert (image.get_width(), image.get_height()) == (640, 480)
        assert root_pixel(image, 20, 20) == RIGHT_PATCH
        assert root_pixel(image, 20, 20) != PATCH
        screen.close(child)
    reads.unlink()

    with window(binary, env, **guarded) as child:
        select_right(child)
        armed.touch()
        click(screen, child, "取得")
        gui.until(ready.exists)
        assert not reads.exists()
        randr("--output", "DUMMY1", "--off", "--output", "DUMMY2", "--mode", "640x480_60",
              "--right-of", "DUMMY0")
        active = subprocess.check_output(["xrandr", "--listactivemonitors"], env=env, text=True, timeout=5)
        assert "DUMMY1" not in active and "640+0  DUMMY2" in active, active
        release.touch()
        screen.observe(child.pid, EXPIRED)
        assert not showing(screen, child, PREVIEW) and not reads.exists()
        screen.close(child)
    print("ok empty and refresh read zero; second X11 output read once; same-position replacement read zero",
          flush=True)


def wayland_case(binary, root):
    with wayland(root, "1000x800") as display:
        env = {**os.environ, **display, "GDK_BACKEND": "wayland", "NO_AT_BRIDGE": "0"}
        os.environ.update(env)
        gui.WINDOW = WINDOW
        screen = gui.Screen()
        with window(binary, env) as child:
            frame = screen.observe(child.pid, UNSUPPORTED, "取得", "一覧を更新", "PNGを保存…")
            for name in ("取得", "一覧を更新", "PNGを保存…"):
                assert not frame[name].get_state_set().contains(screen.atspi.StateType.SENSITIVE)
            assert not showing(screen, child, PREVIEW)
            screen.close(child)
        print("ok real Wayland compositor yields an explicit reason and disables capture", flush=True)


def isolated(binary, backend):
    with tempfile.TemporaryDirectory(prefix="soda-native-screenshot-") as directory:
        root = Path(directory)
        if backend == "wayland":
            wayland_case(binary, root)
        elif backend == "x11-multi":
            config = root / "xorg.conf"
            config.write_text(DUMMY_CONFIG)
            modules = os.environ.get("SODA_TEST_XORG_DUMMY_MODULES")
            default = "/usr/lib/xorg/modules"
            module_path = f"{modules},{default}" if modules else default
            xorg = os.environ.get("SODA_TEST_XORG", "/usr/lib/xorg/Xorg")
            args = ("-config", str(config), "-logfile", str(root / "Xorg.log"), "-modulepath", module_path,
                    "-novtswitch", "-sharevts", "-noreset")
            with x11(root, executable=xorg, server_args=args) as display:
                x11_multi_case(binary, root, display)
        else:
            with x11(root, screen="1281x1025x24") as display:
                x11_cases(binary, root, display)


if __name__ == "__main__":
    binary = Path(sys.argv[1]).resolve(strict=True)
    backend = sys.argv[2] if len(sys.argv) > 2 else "x11"
    assert backend in ("x11", "x11-multi", "wayland")
    namespaces = [os.readlink(f"/proc/self/ns/{kind}") for kind in ("mnt", "net", "pid")]
    if len(sys.argv) == 7 and sys.argv[3] == "--isolated":
        assert all(own != parent for own, parent in zip(namespaces, sys.argv[4:], strict=True))
        isolated(binary, backend)
    else:
        with tempfile.TemporaryDirectory(prefix="soda-screenshot-gtk-session-") as session:
            env = dict(os.environ)
            for variable in ("DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS",
                             "SODA_SESSION", "LD_PRELOAD"):
                env.pop(variable, None)
            for variable in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME",
                             "XDG_RUNTIME_DIR"):
                path = Path(session) / variable
                path.mkdir(mode=0o700)
                env[variable] = str(path)
            env["DBUS_SYSTEM_BUS_ADDRESS"] = f"unix:path={session}/no-system-bus"
            env["GIO_USE_VFS"] = "local"
            env["GIO_USE_VOLUME_MONITOR"] = "unix"
            user = ["--map-current-user", "--keep-caps"] if backend == "wayland" else ["--map-root-user"]
            subprocess.run(["unshare", "--user", *user, "--mount", "--propagation", "private", "--net",
                            "--pid", "--fork", "--kill-child", "--mount-proc", "dbus-run-session", "--",
                            sys.executable, str(Path(__file__).resolve()), str(binary), backend, "--isolated",
                            *namespaces], env=env, check=True)
