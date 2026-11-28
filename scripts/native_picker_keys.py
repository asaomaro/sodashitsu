import ctypes as c
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path
browser_pid, action = int(sys.argv[1]), sys.argv[2]
x, xt = c.CDLL("libX11.so.6"), c.CDLL("libXtst.so.6")
x.XOpenDisplay.argtypes = [c.c_char_p]
x.XOpenDisplay.restype = c.c_void_p
d = x.XOpenDisplay(os.environ.get("DISPLAY", ":0").encode())
if not d:
    raise RuntimeError("no test display")
x.XGetInputFocus.argtypes = [c.c_void_p, c.POINTER(c.c_ulong), c.POINTER(c.c_int)]
x.XQueryTree.argtypes = [c.c_void_p, c.c_ulong, c.POINTER(c.c_ulong), c.POINTER(c.c_ulong), c.POINTER(c.POINTER(c.c_ulong)), c.POINTER(c.c_uint)]
x.XFree.argtypes = [c.c_void_p]
x.XKeysymToKeycode.argtypes = [c.c_void_p, c.c_ulong]
x.XKeysymToKeycode.restype = c.c_uint
x.XFlush.argtypes = [c.c_void_p]
x.XSync.argtypes = [c.c_void_p,c.c_int]
xt.XTestFakeKeyEvent.argtypes = [c.c_void_p, c.c_uint, c.c_int, c.c_ulong]
focus, revert = c.c_ulong(), c.c_int()
x.XGetInputFocus(d, c.byref(focus), c.byref(revert))
window, found = focus.value, None
for _ in range(16):
    if window in (0, 1):
        break
    props = subprocess.run(["xprop", "-id", hex(window), "_NET_WM_PID", "_NET_WM_NAME", "WM_NAME"], capture_output=True, text=True, check=True).stdout
    pid = re.search(r"_NET_WM_PID\(CARDINAL\) = (\d+)", props)
    if pid:
        owner = ancestor = int(pid.group(1))
        for _ in range(20):
            if ancestor == browser_pid:
                found = {"window": hex(window), "pid": owner, "properties": props.strip()}
                break
            status = Path(f"/proc/{ancestor}/status").read_text()
            ancestor = int(re.search(r"^PPid:\s+(\d+)", status, re.M).group(1))
            if ancestor <= 1:
                break
        if found:
            break
        raise RuntimeError(f"focused window is not owned by isolated browser: {owner}")
    root, parent, children, count = c.c_ulong(), c.c_ulong(), c.POINTER(c.c_ulong)(), c.c_uint()
    x.XQueryTree(d, window, c.byref(root), c.byref(parent), c.byref(children), c.byref(count))
    if children:
        x.XFree(children)
    if parent.value == window:
        break
    window = parent.value
if not found:
    raise RuntimeError("could not verify isolated browser owns focused window")
if action not in ("inspect", "capture") and not re.search(r'WM_NAME\(.*\) = "Open Files?"', found["properties"]):
    raise RuntimeError("focused owned window is not the native file chooser")
def key(symbol, down):
    code = x.XKeysymToKeycode(d, symbol)
    if not code:
        raise RuntimeError("unmapped test key")
    xt.XTestFakeKeyEvent(d, code, int(down), 0)
    x.XFlush(d)
def press(symbol):
    key(symbol, True)
    key(symbol, False)
    x.XSync(d,False)
    time.sleep(0.005)
if action == "escape":
    press(0xFF1B)
elif action == "path":
    key(0xFFE3, True)
    press(ord("l"))
    key(0xFFE3, False)
    x.XSync(d,False)
    time.sleep(0.1)
    for ch in sys.argv[3]:
        if not (ch.isascii() and (ch.isalpha() or ch.isdigit() or ch in "/.-_")):
            raise RuntimeError("probe path must use unshifted ASCII")
        shifted=ch.isupper() or ch=="_"
        if shifted:
            key(0xFFE1,True)
        press(ord("-" if ch=="_" else ch.lower()))
        if shifted:
            key(0xFFE1,False)
            x.XSync(d,False)
elif action == "capture":
    from PIL import Image
    class XImage(c.Structure):
        _fields_ = [(name, c.c_int) for name in ("width", "height", "xoffset", "format")] + [
            ("data", c.c_void_p)] + [(name, c.c_int) for name in ("byte_order", "bitmap_unit", "bitmap_bit_order", "bitmap_pad", "depth", "bytes_per_line", "bits_per_pixel")] + [
            ("red_mask", c.c_ulong), ("green_mask", c.c_ulong), ("blue_mask", c.c_ulong)]
    x.XGetGeometry.argtypes = [c.c_void_p,c.c_ulong,c.POINTER(c.c_ulong),c.POINTER(c.c_int),c.POINTER(c.c_int),c.POINTER(c.c_uint),c.POINTER(c.c_uint),c.POINTER(c.c_uint),c.POINTER(c.c_uint)]
    root, left, top, width, height, border, depth = c.c_ulong(),c.c_int(),c.c_int(),c.c_uint(),c.c_uint(),c.c_uint(),c.c_uint()
    x.XGetGeometry(d,window,c.byref(root),c.byref(left),c.byref(top),c.byref(width),c.byref(height),c.byref(border),c.byref(depth))
    x.XGetImage.argtypes=[c.c_void_p,c.c_ulong,c.c_int,c.c_int,c.c_uint,c.c_uint,c.c_ulong,c.c_int]
    x.XGetImage.restype=c.POINTER(XImage)
    image=x.XGetImage(d,window,0,0,width.value,height.value,c.c_ulong(-1).value,2)
    if not image or image.contents.bits_per_pixel != 32 or image.contents.byte_order != 0:
        raise RuntimeError("unsupported test image")
    data=image.contents
    Image.frombytes("RGB",(data.width,data.height),c.string_at(data.data,data.bytes_per_line*data.height),"raw","BGRX",data.bytes_per_line,1).save(sys.argv[3])
    x.XDestroyImage.argtypes=[c.POINTER(XImage)]
    x.XDestroyImage(image)
elif action == "return":
    press(0xFF0D)
elif action == "accept":
    key(0xFFE9,True)
    press(ord("o"))
    key(0xFFE9,False)
    x.XSync(d,False)
elif action != "inspect":
    raise RuntimeError("unknown probe action")
print(json.dumps(found))
