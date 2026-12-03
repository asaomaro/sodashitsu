"""X11 operations and paint observations for the live portrait smoke."""
import ctypes as c
import os
from pathlib import Path
import re
import signal
import subprocess
import time

import desktop_accessibility as gui
from smoke_desktop_reminders import press_key
from smoke_desktop_webview import physical_type


def xid(pid, title):
    listing = subprocess.check_output(['xwininfo', '-root', '-tree'], text=True)
    for line in listing.splitlines():
        if f'"{title}"' not in line:
            continue
        match = re.match(r'\s*(0x[0-9a-f]+)', line)
        if not match:
            continue
        prop = subprocess.check_output(['xprop', '-id', match.group(1), '_NET_WM_PID'], text=True)
        if prop.strip().endswith(f'= {pid}'):
            return int(match.group(1), 16)
    raise AssertionError(f'window {title!r} for {pid} not found')


class X11:
    def __init__(self):
        self.x = c.CDLL('libX11.so.6')
        self.xt = c.CDLL('libXtst.so.6')
        self.x.XOpenDisplay.argtypes = [c.c_char_p]
        self.x.XOpenDisplay.restype = c.c_void_p
        self.x.XDefaultRootWindow.argtypes = [c.c_void_p]
        self.x.XDefaultRootWindow.restype = c.c_ulong
        self.x.XInternAtom.argtypes = [c.c_void_p, c.c_char_p, c.c_int]
        self.x.XInternAtom.restype = c.c_ulong
        self.x.XGetSelectionOwner.argtypes = [c.c_void_p, c.c_ulong]
        self.x.XGetSelectionOwner.restype = c.c_ulong
        self.x.XCreateSimpleWindow.argtypes = [c.c_void_p, c.c_ulong, c.c_int, c.c_int, c.c_uint, c.c_uint, c.c_uint, c.c_ulong, c.c_ulong]
        self.x.XCreateSimpleWindow.restype = c.c_ulong
        for name in ('XMapWindow', 'XUnmapWindow', 'XDestroyWindow'):
            getattr(self.x, name).argtypes = [c.c_void_p, c.c_ulong]
        self.x.XIconifyWindow.argtypes = [c.c_void_p, c.c_ulong, c.c_int]
        self.x.XSync.argtypes = [c.c_void_p, c.c_int]
        self.x.XCloseDisplay.argtypes = [c.c_void_p]
        self.x.XGetInputFocus.argtypes = [c.c_void_p, c.POINTER(c.c_ulong), c.POINTER(c.c_int)]
        self.x.XQueryTree.argtypes = [c.c_void_p, c.c_ulong, c.POINTER(c.c_ulong), c.POINTER(c.c_ulong), c.POINTER(c.POINTER(c.c_ulong)), c.POINTER(c.c_uint)]
        self.x.XFree.argtypes = [c.c_void_p]
        self.x.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
        self.x.XKeysymToKeycode.restype = c.c_ubyte
        self.xt.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
        self.xt.XTestFakeMotionEvent.argtypes = [c.c_void_p, c.c_int, c.c_int, c.c_int, c.c_ulong]
        self.xt.XTestFakeButtonEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
        self.display = self.x.XOpenDisplay(None)
        assert self.display
        self.root = self.x.XDefaultRootWindow(self.display)

    def close(self):
        self.x.XCloseDisplay(self.display)

    def sync(self):
        self.x.XSync(self.display, 0)

    def focus(self):
        window, revert = c.c_ulong(), c.c_int()
        self.x.XGetInputFocus(self.display, c.byref(window), c.byref(revert))
        return window.value

    def focus_within(self, window):
        focused = self.focus()
        for _ in range(16):
            if focused == window:
                return True
            if focused in (0, 1, self.root):
                return False
            root, parent = c.c_ulong(), c.c_ulong()
            children, count = c.POINTER(c.c_ulong)(), c.c_uint()
            assert self.x.XQueryTree(self.display, focused, c.byref(root), c.byref(parent), c.byref(children), c.byref(count))
            if children:
                self.x.XFree(children)
            if parent.value == focused:
                return False
            focused = parent.value
        raise AssertionError('X input focus ancestry exceeded limit')

    def mapped(self, window, value):
        if value:
            self.x.XMapWindow(self.display, window)
        else:
            assert self.x.XIconifyWindow(self.display, window, 0)
        self.sync()

    def active(self):
        prop = subprocess.check_output(['xprop', '-root', '_NET_ACTIVE_WINDOW'], text=True)
        match = re.search(r'window id # (0x[0-9a-f]+)', prop)
        return int(match.group(1), 16) if match else 0

    def click(self, node, screen):
        rect = node.get_component_iface().get_extents(screen.atspi.CoordType.SCREEN)
        assert rect.width > 10 and rect.height > 10
        assert self.xt.XTestFakeMotionEvent(self.display, -1, rect.x + rect.width // 2, rect.y + rect.height // 2, 0)
        assert self.xt.XTestFakeButtonEvent(self.display, 1, 1, 0)
        assert self.xt.XTestFakeButtonEvent(self.display, 1, 0, 0)
        self.sync()

    def scroll(self, node, screen):
        rect = node.get_component_iface().get_extents(screen.atspi.CoordType.SCREEN)
        assert self.xt.XTestFakeMotionEvent(self.display, -1, rect.x + rect.width // 2, rect.y + rect.height // 2, 0)
        for button in (4, 5):
            assert self.xt.XTestFakeButtonEvent(self.display, button, 1, 0)
            assert self.xt.XTestFakeButtonEvent(self.display, button, 0, 0)
        self.sync()

    def chord(self, modifier, key):
        mod = self.x.XKeysymToKeycode(self.display, modifier)
        code = self.x.XKeysymToKeycode(self.display, key)
        assert mod and code
        for value, down in ((mod, 1), (code, 1), (code, 0), (mod, 0)):
            assert self.xt.XTestFakeKeyEvent(self.display, value, down, 0)
        self.sync()

    def map_state(self, window):
        return subprocess.check_output(['xwininfo', '-id', hex(window)], text=True)

    def drag(self, node, dx, dy, screen):
        r = node.get_component_iface().get_extents(screen.atspi.CoordType.SCREEN)
        x, y = r.x + r.width // 2, r.y + r.height // 2
        assert self.xt.XTestFakeMotionEvent(self.display, -1, x, y, 0)
        assert self.xt.XTestFakeButtonEvent(self.display, 1, 1, 0)
        self.sync()
        time.sleep(.15)
        for step in range(1, 11):
            assert self.xt.XTestFakeMotionEvent(self.display, -1, x + dx * step // 10, y + dy * step // 10, 0)
            self.sync()
            time.sleep(.025)
        assert self.xt.XTestFakeButtonEvent(self.display, 1, 0, 0)
        self.sync()

    def dock(self, height):
        window = self.x.XCreateSimpleWindow(self.display, self.root, 0, 0, 1280, height, 0, 0, 0)
        self.sync()
        ident = hex(window)
        subprocess.run(['xprop', '-id', ident, '-f', '_NET_WM_WINDOW_TYPE', '32a', '-set',
                        '_NET_WM_WINDOW_TYPE', '_NET_WM_WINDOW_TYPE_DOCK'], check=True)
        subprocess.run(['xprop', '-id', ident, '-f', '_NET_WM_STRUT_PARTIAL', '32c', '-set',
                        '_NET_WM_STRUT_PARTIAL', f'0, 0, {height}, 0, 0, 0, 0, 0, 0, 1279, 0, 0'], check=True)
        self.mapped(window, True)
        return window

    def destroy(self, window):
        self.x.XDestroyWindow(self.display, window)
        self.sync()

    def owner(self, atom):
        return self.x.XGetSelectionOwner(self.display, self.x.XInternAtom(self.display, atom.encode(), 0))


def frame(screen, child):
    from gi.repository import Gdk
    node = screen.observe(child.pid, '立ち絵 女性船長')['立ち絵 女性船長']
    rect = node.get_component_iface().get_extents(screen.atspi.CoordType.SCREEN)
    assert rect.width > 10 and rect.height > 10
    pix = Gdk.pixbuf_get_from_window(Gdk.get_default_root_window(), rect.x, rect.y, rect.width, rect.height)
    assert pix
    return bytes(pix.get_pixels()), (rect.width, rect.height)



def pixel(x, y):
    from gi.repository import Gdk
    pix = Gdk.pixbuf_get_from_window(Gdk.get_default_root_window(), x, y, 1, 1)
    assert pix is not None
    return tuple(bytes(pix.get_pixels())[:3])


def keyboard_activate(screen, child, target, key=0x20):
    """Traverse only by keyboard from the already WM-selected window."""
    for _ in range(32):
        node = screen.tree(child.pid).get(target)
        if node and node.get_state_set().contains(screen.atspi.StateType.FOCUSED):
            press_key(key)
            return
        press_key(0xff09)
        time.sleep(.04)
    raise AssertionError(f'keyboard traversal did not reach {target!r}')


def changing(screen, child):
    first = frame(screen, child)
    def changed():
        current = frame(screen, child)
        return current[1] == first[1] and current[0] != first[0]
    gui.until(changed)


def still(screen, child):
    # Allow one compositor repaint after the input, then compare full image data.
    time.sleep(.4)
    first = frame(screen, child)
    time.sleep(.5)
    assert frame(screen, child) == first, 'portrait continued painting after motion was disabled'


def geometry(screen, child):
    r = screen.observe(child.pid, gui.WINDOW)[gui.WINDOW].get_component_iface().get_extents(screen.atspi.CoordType.SCREEN)
    return r.x, r.y, r.width, r.height


def focused_key(screen, child, control, key):
    node = screen.observe(child.pid, control)[control]
    physical_type('', node)
    press_key(key)


def text(screen, child, name):
    try:
        node = screen.tree(child.pid).get(name)
        return screen.atspi.Text.get_text(node.get_text_iface(), 0, -1) if node else ''
    except (RuntimeError, AttributeError):
        return ''


def settings_start(root, helper_env, executable, x):
    config = root / 'xsettings.conf'
    config.write_text('Gtk/EnableAnimations 1\n')
    child = subprocess.Popen([executable, '-c', str(config)], env=helper_env,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    gui.until(lambda: bool(x.owner('_XSETTINGS_S0')) and child.poll() is None)
    return child, config


def settings_set(child, config, enabled):
    config.write_text(f'Gtk/EnableAnimations {int(enabled)}\n')
    child.send_signal(signal.SIGHUP)
