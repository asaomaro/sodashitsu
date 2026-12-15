#!/usr/bin/env python3
"""Bounded Linux X11 desktop share helper (`backend: "linux-x11"`).

Speaks the exact newline-delimited JSON stdin/stdout protocol owned by
`crates/server/src/runtime/desktop_share/{worker,helper,frame}.rs`.
Uses Gdk root-window capture + GdkPixbuf JPEG encoding, `libX11.so.6` + `libXtst.so.6`
via `ctypes` for guarded input injection, and fixed-argv `xclip` for bounded
clipboard read/write.
"""

import argparse
import base64
import ctypes
import json
import os
import re
import select
import subprocess
import sys
import time

BACKEND = "linux-x11"
MAX_JPEG_BYTES = 2 * 1024 * 1024
MAX_LINE_BYTES = 3 * 1024 * 1024
MAX_CLIPBOARD_UTF16 = 8192
MAX_CLIPBOARD_READ_BYTES = 64 * 1024
AUDIO_PCM_FRAME_BYTES = 3840  # 20ms @ 48kHz stereo S16LE
AUDIO_SOURCE_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._:-]{0,127}$")
HEARTBEAT_TIMEOUT_S = 15.0
IDLE_INTERVAL_S = 2.0
XCLIP_TIMEOUT_S = 3.0

# Key code -> X11 KeySym mapping matching crates/protocol/src/desktop_view.rs allowlist.
KEY_SYMS = {
    "Escape": 0xFF1B,
    "Minus": 0x002D,
    "Equal": 0x003D,
    "Backspace": 0xFF08,
    "Tab": 0xFF09,
    "BracketLeft": 0x005B,
    "BracketRight": 0x005D,
    "Enter": 0xFF0D,
    "ControlLeft": 0xFFE3,
    "ControlRight": 0xFFE4,
    "Semicolon": 0x003B,
    "Quote": 0x0027,
    "Backquote": 0x0060,
    "ShiftLeft": 0xFFE1,
    "ShiftRight": 0xFFE2,
    "Backslash": 0x005C,
    "Comma": 0x002C,
    "Period": 0x002E,
    "Slash": 0x002F,
    "AltLeft": 0xFFE9,
    "AltRight": 0xFFEA,
    "Space": 0x0020,
    "CapsLock": 0xFFE5,
    "Home": 0xFF50,
    "ArrowUp": 0xFF52,
    "PageUp": 0xFF55,
    "ArrowLeft": 0xFF51,
    "ArrowRight": 0xFF53,
    "End": 0xFF57,
    "ArrowDown": 0xFF54,
    "PageDown": 0xFF56,
    "Insert": 0xFF63,
    "Delete": 0xFFFF,
}
for _c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ":
    KEY_SYMS[f"Key{_c}"] = ord(_c.lower())
for _d in range(10):
    KEY_SYMS[f"Digit{_d}"] = ord(str(_d))
for _f in range(1, 13):
    KEY_SYMS[f"F{_f}"] = 0xFFBE + (_f - 1)


def emit(obj: dict) -> None:
    line = (json.dumps(obj, separators=(",", ":")) + "\n").encode("utf-8")
    if len(line) > MAX_LINE_BYTES:
        return
    sys.stdout.buffer.write(line)
    sys.stdout.buffer.flush()


def fail(code: str) -> None:
    emit({"type": "platform_failure", "backend": BACKEND, "code": code})


def utf16_len(text: str) -> int:
    return len(text.encode("utf-16-le")) // 2


class XTestInput:
    """Guarded X11 XTest pointer/keyboard injector with guaranteed release."""

    def __init__(self) -> None:
        self.x11 = ctypes.CDLL("libX11.so.6")
        self.xtst = ctypes.CDLL("libXtst.so.6")
        self.x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
        self.x11.XOpenDisplay.restype = ctypes.c_void_p
        self.x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
        self.x11.XFlush.argtypes = [ctypes.c_void_p]
        self.x11.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        self.x11.XKeysymToKeycode.restype = ctypes.c_uint
        self.xtst.XTestFakeMotionEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.xtst.XTestFakeButtonEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.xtst.XTestFakeKeyEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        self.display = self.x11.XOpenDisplay(None)
        if not self.display:
            raise RuntimeError("XOpenDisplay failed")
        self.pressed_keys: set[int] = set()
        self.pressed_buttons: set[int] = set()
        self.shift_kc = self.x11.XKeysymToKeycode(self.display, KEY_SYMS["ShiftLeft"])

    def capabilities(self) -> dict:
        return {
            "keys": sorted(KEY_SYMS.keys()),
            "text": True,
            "pointerButtons": [0, 1, 2],
            "wheel": True,
        }

    def release_all(self) -> None:
        if not self.display:
            return
        for btn in list(self.pressed_buttons):
            self.xtst.XTestFakeButtonEvent(self.display, btn, 0, 0)
        self.pressed_buttons.clear()
        for kc in list(self.pressed_keys):
            self.xtst.XTestFakeKeyEvent(self.display, kc, 0, 0)
        self.pressed_keys.clear()
        self.x11.XFlush(self.display)

    def close(self) -> None:
        self.release_all()
        if self.display:
            self.x11.XCloseDisplay(self.display)
            self.display = None

    def apply(self, inp: dict, root_w: int, root_h: int) -> None:
        kind = inp.get("kind")
        if kind == "pointer":
            x = max(0.0, min(1.0, float(inp.get("x", 0.0))))
            y = max(0.0, min(1.0, float(inp.get("y", 0.0))))
            px = int(round(x * max(1, root_w - 1)))
            py = int(round(y * max(1, root_h - 1)))
            self.xtst.XTestFakeMotionEvent(self.display, -1, px, py, 0)
            ev = inp.get("event")
            if ev in ("down", "up"):
                btn_idx = int(inp.get("button", 0))
                # Browser button 0=left->1, 1=middle->2, 2=right->3
                xbtn = {0: 1, 1: 2, 2: 3}.get(btn_idx)
                if xbtn is not None:
                    is_press = 1 if ev == "down" else 0
                    self.xtst.XTestFakeButtonEvent(self.display, xbtn, is_press, 0)
                    if is_press:
                        self.pressed_buttons.add(xbtn)
                    else:
                        self.pressed_buttons.discard(xbtn)
            self.x11.XFlush(self.display)
        elif kind == "wheel":
            delta = int(inp.get("delta", 0))
            if delta != 0:
                xbtn = 4 if delta < 0 else 5
                self.xtst.XTestFakeButtonEvent(self.display, xbtn, 1, 0)
                self.xtst.XTestFakeButtonEvent(self.display, xbtn, 0, 0)
                self.x11.XFlush(self.display)
        elif kind == "key":
            code = inp.get("code", "")
            down = bool(inp.get("down", False))
            sym = KEY_SYMS.get(code)
            if sym is not None:
                kc = self.x11.XKeysymToKeycode(self.display, sym)
                if kc:
                    self.xtst.XTestFakeKeyEvent(self.display, kc, 1 if down else 0, 0)
                    if down:
                        self.pressed_keys.add(kc)
                    else:
                        self.pressed_keys.discard(kc)
                    self.x11.XFlush(self.display)
        elif kind == "text":
            shifted_punct = {
                "!": "1", "@": "2", "#": "3", "$": "4", "%": "5",
                "^": "6", "&": "7", "*": "8", "(": "9", ")": "0",
                "_": "-", "+": "=", "{": "[", "}": "]", "|": "\\",
                ":": ";", '"': "'", "<": ",", ">": ".", "?": "/", "~": "`",
            }
            text = str(inp.get("text", ""))
            for ch in text:
                if " " <= ch <= "~":
                    if ch in shifted_punct:
                        need_shift = True
                        sym = ord(shifted_punct[ch])
                    else:
                        need_shift = ch.isupper()
                        sym = ord(ch.lower()) if need_shift else ord(ch)
                    kc = self.x11.XKeysymToKeycode(self.display, sym)
                    if kc:
                        if need_shift and self.shift_kc:
                            self.xtst.XTestFakeKeyEvent(self.display, self.shift_kc, 1, 0)
                        self.xtst.XTestFakeKeyEvent(self.display, kc, 1, 0)
                        self.xtst.XTestFakeKeyEvent(self.display, kc, 0, 0)
                        if need_shift and self.shift_kc:
                            self.xtst.XTestFakeKeyEvent(self.display, self.shift_kc, 0, 0)
            self.x11.XFlush(self.display)


def _reap_proc(proc: subprocess.Popen) -> None:
    if proc.poll() is None:
        try:
            proc.kill()
        except Exception:
            pass
    try:
        proc.wait(timeout=2.0)
    except Exception:
        pass
    if proc.stdout is not None:
        try:
            proc.stdout.close()
        except Exception:
            pass


def clipboard_read() -> str | None:
    proc = None
    try:
        proc = subprocess.Popen(
            ["/usr/bin/xclip", "-selection", "clipboard", "-o"],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        assert proc.stdout is not None
        fd = proc.stdout.fileno()
        deadline = time.monotonic() + XCLIP_TIMEOUT_S
        chunks: list[bytes] = []
        total = 0
        while True:
            remain = deadline - time.monotonic()
            if remain <= 0:
                return None
            rlist, _, _ = select.select([fd], [], [], remain)
            if not rlist:
                return None
            chunk = os.read(fd, 8192)
            if not chunk:
                break
            total += len(chunk)
            if total > MAX_CLIPBOARD_READ_BYTES:
                return None
            chunks.append(chunk)
        remain = max(0.1, deadline - time.monotonic())
        proc.wait(timeout=remain)
        if proc.returncode != 0:
            return None
        text = b"".join(chunks).decode("utf-8")
        if utf16_len(text) > MAX_CLIPBOARD_UTF16:
            return None
        return text
    except Exception:
        return None
    finally:
        if proc is not None:
            _reap_proc(proc)


def clipboard_write(text: str) -> bool:
    if utf16_len(text) > MAX_CLIPBOARD_UTF16:
        return False
    proc = None
    try:
        # Redirect stdout/stderr to DEVNULL so xclip's background selection owner
        # does not hold open pipes and block communicate().
        proc = subprocess.Popen(
            ["/usr/bin/xclip", "-selection", "clipboard", "-i"],
            stdin=subprocess.PIPE,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        proc.communicate(input=text.encode("utf-8"), timeout=XCLIP_TIMEOUT_S)
        return proc.returncode == 0
    except Exception:
        return False
    finally:
        if proc is not None:
            _reap_proc(proc)


def _start_audio_ffmpeg(source: str) -> subprocess.Popen | None:
    try:
        proc = subprocess.Popen(
            [
                "/usr/bin/ffmpeg",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "pulse",
                "-i",
                source,
                "-ac",
                "2",
                "-ar",
                "48000",
                "-f",
                "s16le",
                "-",
            ],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        assert proc.stdout is not None
        os.set_blocking(proc.stdout.fileno(), False)
        return proc
    except Exception:
        return None


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--allow-clipboard", action="store_true")
    parser.add_argument("--allow-audio", action="store_true")
    args = parser.parse_args()

    try:
        import gi

        gi.require_version("Gdk", "3.0")
        gi.require_version("GdkPixbuf", "2.0")
        from gi.repository import Gdk, GdkPixbuf
    except Exception:
        fail("dependencies")
        return

    if not os.environ.get("DISPLAY"):
        fail("unsupported")
        return

    try:
        xtest = XTestInput()
    except Exception:
        fail("unsupported")
        return

    root_win = Gdk.get_default_root_window()
    if root_win is None:
        xtest.close()
        fail("unsupported")
        return

    allow_clipboard_arg = bool(args.allow_clipboard)
    allow_audio_arg = bool(args.allow_audio)
    configured = False
    allow_input = False
    allow_clipboard = False
    allow_audio = False
    control_enabled = False
    clipboard_enabled = False
    clipboard_generation = 0
    audio_proc: subprocess.Popen | None = None
    audio_buf = bytearray()
    audio_generation = 0
    audio_seq = 0
    audio_candidates: list[str] = []
    audio_emitted_any = False
    opt_width = 1280
    opt_fps = 10
    opt_quality = 75
    frame_seq = 0
    acked_seq = 0
    last_input_seq = 0
    last_heartbeat = time.monotonic()
    last_frame_at = 0.0
    last_idle_at = time.monotonic()
    idle_counter = 0

    stdin_fd = sys.stdin.fileno()
    buf = b""

    def stop_audio(notify: bool = True) -> None:
        nonlocal audio_proc, audio_buf, audio_candidates, audio_emitted_any
        was_running = audio_proc is not None
        if audio_proc is not None:
            _reap_proc(audio_proc)
            audio_proc = None
        audio_buf.clear()
        audio_candidates = []
        audio_emitted_any = False
        if notify and allow_audio and was_running:
            emit({"type": "audio_status", "state": "stopped"})

    def launch_next_audio_candidate() -> bool:
        nonlocal audio_proc, audio_buf, audio_emitted_any
        if audio_proc is not None:
            _reap_proc(audio_proc)
            audio_proc = None
        audio_buf.clear()
        audio_emitted_any = False
        while audio_candidates:
            src = audio_candidates.pop(0)
            proc = _start_audio_ffmpeg(src)
            if proc is not None:
                audio_proc = proc
                return True
        return False

    def handle_line(raw_line: bytes) -> bool:
        nonlocal configured, allow_input, allow_clipboard, allow_audio, control_enabled
        nonlocal clipboard_enabled, clipboard_generation
        nonlocal audio_generation, audio_seq, audio_candidates
        nonlocal opt_width, opt_fps, opt_quality, acked_seq, last_input_seq, last_heartbeat

        msg = json.loads(raw_line.decode("utf-8"))
        kind = msg.get("type")
        if kind == "heartbeat":
            last_heartbeat = time.monotonic()
            return True
        if kind == "configure":
            opts = msg.get("options", {})
            opt_width = max(320, min(1920, int(opts.get("width", 1280))))
            opt_fps = max(1, min(30, int(opts.get("fps", 10))))
            opt_quality = max(20, min(90, int(opts.get("quality", 75))))
            allow_input = bool(msg.get("allowInput", False))
            allow_clipboard = bool(msg.get("allowClipboard", False)) and allow_clipboard_arg
            allow_audio = bool(msg.get("allowAudio", False)) and allow_audio_arg
            rw, rh = root_win.get_width(), root_win.get_height()
            if rw <= 0 or rh <= 0:
                fail("source_changed")
                return False
            configured = True
            emit(
                {
                    "type": "ready",
                    "title": "Linux / X11",
                    "width": rw,
                    "height": rh,
                    "backend": BACKEND,
                    "allowInput": allow_input,
                    "allowClipboard": allow_clipboard,
                    "allowAudio": allow_audio,
                    "inputCapabilities": xtest.capabilities() if allow_input else {
                        "keys": [],
                        "text": False,
                        "pointerButtons": [],
                        "wheel": False,
                    },
                    "extendedInput": True,
                }
            )
            return True
        if kind == "ack":
            seq = int(msg.get("seq", 0))
            if seq > acked_seq:
                acked_seq = seq
            return True
        if kind == "control":
            seq = int(msg.get("seq", 0))
            want = bool(msg.get("enabled", False))
            if want and allow_input:
                control_enabled = True
            else:
                control_enabled = False
                xtest.release_all()
            emit({"type": "control", "seq": seq, "enabled": control_enabled})
            return True
        if kind == "input":
            seq = int(msg.get("seq", 0))
            if control_enabled and allow_input:
                rw, rh = root_win.get_width(), root_win.get_height()
                xtest.apply(msg.get("input", {}), rw, rh)
                last_input_seq = seq
                emit({"type": "input_ack", "seq": seq})
            return True
        if kind == "clipboard_control":
            clipboard_enabled = bool(msg.get("enabled", False)) and allow_clipboard
            clipboard_generation = int(msg.get("generation", 0))
            return True
        if kind == "clipboard":
            cid = int(msg.get("id", 0))
            gen = int(msg.get("generation", 0))
            expires_at = int(msg.get("expiresAt", 0))
            op = msg.get("operation")
            now_ms = int(time.time() * 1000)
            if (
                not allow_clipboard
                or not clipboard_enabled
                or gen != clipboard_generation
                or now_ms > expires_at
            ):
                emit({"type": "clipboard_result", "id": cid, "ok": False})
                return True
            if op == "read":
                txt = clipboard_read()
                if txt is None:
                    emit({"type": "clipboard_result", "id": cid, "ok": False})
                else:
                    emit({"type": "clipboard_result", "id": cid, "ok": True, "text": txt})
            elif op == "write":
                ok = clipboard_write(str(msg.get("text", "")))
                emit({"type": "clipboard_result", "id": cid, "ok": ok})
            else:
                emit({"type": "clipboard_result", "id": cid, "ok": False})
            return True
        if kind == "audio_control":
            want = bool(msg.get("enabled", False))
            gen = int(msg.get("generation", 0))
            if not allow_audio:
                return True
            if not want:
                stop_audio(notify=False)
                emit({"type": "audio_status", "state": "stopped"})
                return True
            if gen < 1:
                emit({"type": "audio_status", "state": "unavailable"})
                return True
            stop_audio(notify=False)
            explicit_src = os.environ.get("SODA_DESKTOP_AUDIO_SOURCE")
            if explicit_src is not None:
                if not AUDIO_SOURCE_RE.fullmatch(explicit_src):
                    emit({"type": "audio_status", "state": "unavailable"})
                    return True
                audio_candidates = [explicit_src]
            else:
                audio_candidates = ["RDPSink.monitor", "default.monitor"]
            audio_generation = gen
            audio_seq = 0
            if launch_next_audio_candidate():
                emit({"type": "audio_status", "state": "running"})
            else:
                emit({"type": "audio_status", "state": "unavailable"})
            return True
        if kind == "release":
            control_enabled = False
            xtest.release_all()
            return True
        if kind == "stop":
            control_enabled = False
            xtest.release_all()
            stop_audio(notify=False)
            return False
        return True

    try:
        while True:
            now = time.monotonic()
            if configured and (now - last_heartbeat) > HEARTBEAT_TIMEOUT_S:
                break

            frame_period = 1.0 / max(1, opt_fps)
            wait_s = 0.02
            if configured and frame_seq == acked_seq:
                remain = (last_frame_at + frame_period) - now
                wait_s = max(0.005, min(0.05, remain))

            watch_fds = [stdin_fd]
            audio_fd = None
            selected_audio_proc = audio_proc
            if selected_audio_proc is not None and selected_audio_proc.stdout is not None:
                audio_fd = selected_audio_proc.stdout.fileno()
                watch_fds.append(audio_fd)

            readable, _, _ = select.select(watch_fds, [], [], wait_s)
            if stdin_fd in readable:
                chunk = os.read(stdin_fd, 65536)
                if not chunk:
                    break
                buf += chunk
                keep_running = True
                while b"\n" in buf:
                    line, buf = buf.split(b"\n", 1)
                    if line.strip():
                        if not handle_line(line):
                            keep_running = False
                            break
                if not keep_running:
                    break

            if (
                audio_fd is not None
                and audio_fd in readable
                and selected_audio_proc is not None
                and audio_proc is selected_audio_proc
            ):
                try:
                    achunk = os.read(audio_fd, 16384)
                except BlockingIOError:
                    achunk = None
                except OSError:
                    achunk = b""
                if achunk == b"":
                    # EOF: if we haven't emitted any audio yet, try fallback source
                    if not audio_emitted_any and audio_candidates:
                        if not launch_next_audio_candidate():
                            stop_audio(notify=False)
                            emit({"type": "audio_status", "state": "unavailable"})
                    else:
                        stop_audio(notify=True)
                elif achunk:
                    audio_buf.extend(achunk)
                    while len(audio_buf) >= AUDIO_PCM_FRAME_BYTES:
                        pcm = bytes(audio_buf[:AUDIO_PCM_FRAME_BYTES])
                        del audio_buf[:AUDIO_PCM_FRAME_BYTES]
                        audio_seq += 1
                        audio_emitted_any = True
                        emit(
                            {
                                "type": "audio",
                                "generation": audio_generation,
                                "seq": audio_seq,
                                "timestamp": int(time.time() * 1000),
                                "data": base64.b64encode(pcm).decode("ascii"),
                            }
                        )

            now = time.monotonic()
            if configured and frame_seq == acked_seq and (now - last_frame_at) >= frame_period:
                t0 = time.monotonic()
                rw, rh = root_win.get_width(), root_win.get_height()
                pb = Gdk.pixbuf_get_from_window(root_win, 0, 0, rw, rh)
                if pb is None:
                    if frame_seq > 0 and (now - last_idle_at) >= IDLE_INTERVAL_S:
                        idle_counter += 1
                        last_idle_at = now
                        emit(
                            {
                                "type": "platform_idle",
                                "backend": BACKEND,
                                "seq": frame_seq,
                                "counter": idle_counter,
                            }
                        )
                    continue
                t_cap = int((time.monotonic() - t0) * 1000)
                t1 = time.monotonic()
                out_w = pb.get_width()
                out_h = pb.get_height()
                if out_w > opt_width:
                    new_h = max(1, int(round(out_h * (opt_width / out_w))))
                    scaled = pb.scale_simple(opt_width, new_h, GdkPixbuf.InterpType.BILINEAR)
                    if scaled is not None:
                        pb = scaled
                        out_w = pb.get_width()
                        out_h = pb.get_height()
                ok, jpeg = pb.save_to_bufferv("jpeg", ["quality"], [str(opt_quality)])
                t_enc = int((time.monotonic() - t1) * 1000)
                if ok and 0 < len(jpeg) <= MAX_JPEG_BYTES:
                    frame_seq += 1
                    last_frame_at = time.monotonic()
                    emit(
                        {
                            "type": "frame",
                            "info": {
                                "seq": frame_seq,
                                "width": out_w,
                                "height": out_h,
                                "format": "image/jpeg",
                                "captureMs": t_cap,
                                "encodeMs": t_enc,
                                "timing": "unavailable",
                                "sourceInputSeq": last_input_seq,
                            },
                            "data": base64.b64encode(jpeg).decode("ascii"),
                        }
                    )
    finally:
        stop_audio(notify=False)
        xtest.close()


if __name__ == "__main__":
    main()
