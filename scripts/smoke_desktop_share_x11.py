#!/usr/bin/env python3
"""Real Linux X11 (Xvfb `:98`) desktop share E2E smoke (T8.16.{share,interact,clipboard,boundary}).

Verifies end-to-end against isolated `soda serve` (`DISPLAY=:98`, `WAYLAND_DISPLAY` unset):
1. Unauthenticated 401 boundary on GET/POST `/api/v1/desktop-settings` and `/api/v1/desktop-share`.
2. `GET /api/v1/desktop-settings` reports `nativePlatform == "linux-x11"`; `POST` enables
   `enabled`/`allowInput`/`allowClipboard` and rejects stale `expected_revision` with HTTP 409.
3. `T8.16.share`: `/api/v1/desktop-share` WS receives `ready` (`backend == "linux-x11"`) and
   valid binary JPEG frames (`[u16_be(hdr_len)][hdr_json][FFD8..FFD9]`).
4. `T8.16.interact`: `control(enabled=true)` -> real XTest pointer click + `KeyH`/`KeyI` on a
   live GTK3 X11 target window (`Gtk.Entry` covering `DISPLAY=:98`) -> `input_ack` received and
   the live X11 window records the real typed text `"hi"`.
5. `T8.16.clipboard`: `clipboard_grant(enabled=true)` -> `clipboard(write, "X11_CLIP_日本語_OK")`
   verified via `xclip -o` -> `xclip -i` sets `"HOST_TO_VIEWER_42"` -> `clipboard(read)` matches.
6. `T8.16.boundary`: `POST /api/v1/desktop-settings` with `enabled: false` disconnects the live
   WS and reaps `linux-x11-helper.py` (0 residual); re-enabling with `allowInput: false,
   allowClipboard: false` reflects `false` in `ready` and refuses `control`/`clipboard`.
7. Real Chromium (Playwright) logs into embedded Vue, verifies `DesktopSettings` and opens
   `RemoteDesktopWindow` with real frames rendered and `pageErrors == 0`.
"""

import argparse
import base64
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import secrets
import socket
import struct
import subprocess
import sys
import tempfile
import time
import urllib.parse

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

import smoke_machine_ssh as fixture
from smoke_agent_conversation import login
from smoke_desktop_extension_conversation import extract_session


class DesktopWs:
    """Minimal RFC 6455 WebSocket client for `/api/v1/desktop-share` (no initial welcome)."""

    def __init__(self, url: str, session: str, timeout: float = 8.0):
        endpoint = urllib.parse.urlsplit(url)
        self.sock = socket.create_connection((endpoint.hostname, endpoint.port), timeout=timeout)
        self.sock.settimeout(timeout)
        key = base64.b64encode(secrets.token_bytes(16)).decode("ascii")
        req = (
            f"GET /api/v1/desktop-share HTTP/1.1\r\n"
            f"Host: {endpoint.netloc}\r\n"
            f"Origin: {url}\r\n"
            f"Connection: Upgrade\r\n"
            f"Upgrade: websocket\r\n"
            f"Sec-WebSocket-Version: 13\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            f"Sec-WebSocket-Protocol: soda.v1\r\n"
            f"Cookie: soda_rust_session={session}\r\n\r\n"
        )
        self.sock.sendall(req.encode("ascii"))
        headers = b""
        while not headers.endswith(b"\r\n\r\n"):
            chunk = self.sock.recv(1)
            assert chunk, "EOF during WS upgrade"
            headers += chunk
        lines = headers.decode("utf-8").split("\r\n")
        assert lines[0].startswith("HTTP/1.1 101 "), f"WS upgrade failed: {lines[0]!r}"
        expected = base64.b64encode(
            hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
        ).decode("ascii")
        hdrs = {k.lower(): v.strip() for k, v in (l.split(":", 1) for l in lines[1:] if ":" in l)}
        assert hdrs.get("sec-websocket-accept") == expected, hdrs

    def _exact(self, n: int) -> bytes:
        buf = bytearray()
        while len(buf) < n:
            part = self.sock.recv(n - len(buf))
            if not part:
                raise EOFError("websocket closed")
            buf.extend(part)
        return bytes(buf)

    def send_json(self, obj: dict) -> None:
        payload = json.dumps(obj, separators=(",", ":")).encode("utf-8")
        mask = secrets.token_bytes(4)
        length = len(payload)
        if length < 126:
            hdr = bytes([0x81, 0x80 | length])
        elif length <= 65535:
            hdr = bytes([0x81, 0x80 | 126]) + struct.pack("!H", length)
        else:
            hdr = bytes([0x81, 0x80 | 127]) + struct.pack("!Q", length)
        masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        self.sock.sendall(hdr + mask + masked)

    def recv_frame(self) -> tuple[int, bytes]:
        while True:
            hdr = self._exact(2)
            opcode = hdr[0] & 0x0F
            length = hdr[1] & 0x7F
            if length == 126:
                length = struct.unpack("!H", self._exact(2))[0]
            elif length == 127:
                length = struct.unpack("!Q", self._exact(8))[0]
            data = self._exact(length)
            if opcode == 0x9:  # ping -> pong
                mask = secrets.token_bytes(4)
                masked = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
                self.sock.sendall(bytes([0x8A, 0x80 | len(data)]) + mask + masked)
                continue
            if opcode == 0x8:
                raise EOFError("websocket close frame")
            return opcode, data

    def recv_until(self, pred, timeout: float = 10.0):
        deadline = time.monotonic() + timeout
        seen = []
        while time.monotonic() < deadline:
            try:
                opcode, data = self.recv_frame()
            except EOFError as exc:
                raise EOFError(f"{exc}; seen={seen!r}") from exc
            if opcode == 1:
                seen.append(data.decode("utf-8", errors="replace")[:200])
            res = pred(opcode, data)
            if res is not None:
                return res
        raise AssertionError(f"timed out waiting for expected desktop WS message; seen={seen!r}")

    def close(self) -> None:
        try:
            self.sock.close()
        except OSError:
            pass


TARGET_GTK_SCRIPT = r'''
import sys
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

out_path = sys.argv[1]
win = Gtk.Window(title="X11DesktopShareTarget")
win.set_default_size(1280, 800)
win.move(0, 0)
entry = Gtk.Entry()
entry.set_hexpand(True)
entry.set_vexpand(True)

def on_changed(widget):
    with open(out_path, "w", encoding="utf-8") as f:
        f.write(widget.get_text())

entry.connect("changed", on_changed)
win.add(entry)
win.connect("destroy", Gtk.main_quit)
win.show_all()
win.present()
entry.grab_focus()
Gtk.main()
'''


def count_x11_helpers() -> int:
    res = subprocess.run(["ps", "-eo", "args"], capture_output=True, text=True, timeout=10)
    return sum(1 for line in res.stdout.splitlines() if "linux-x11-helper.py" in line)


def verify_chromium_vue(url: str, token: str) -> dict:
    script = f"""
import {{ chromium }} from '@playwright/test';
const browser = await chromium.launch({{ headless: true }});
const page = await browser.newPage({{ viewport: {{ width: 1280, height: 800 }} }});
const pageErrors = [];
page.on('pageerror', e => pageErrors.push(String(e)));
await page.goto({json.dumps(url)}, {{ waitUntil: 'domcontentloaded' }});
const tokenInput = page.locator('input[type="password"], input[placeholder*="token" i], input[name="token"]').first();
await tokenInput.waitFor({{ timeout: 15000 }});
await tokenInput.fill({json.dumps(token)});
await page.keyboard.press('Enter');
await page.waitForTimeout(1200);
// Verify /api/v1/desktop-settings works from the authenticated Vue browser origin
const settings = await page.evaluate(async () => {{
  const r = await fetch('/api/v1/desktop-settings');
  return {{ status: r.status, body: await r.json() }};
}});
if (settings.status !== 200 || settings.body.nativePlatform !== 'linux-x11') {{
  throw new Error('Unexpected desktop-settings in browser: ' + JSON.stringify(settings));
}}
// Create a workspace so ViewerTabBar is active
await page.locator('.app-shell').waitFor({{ state: 'visible', timeout: 15000 }});
await page.locator('button[data-sidebar-act="new"]').click();
const newMenuItem = page.locator('[role="menuitem"]').first();
await newMenuItem.waitFor({{ state: 'visible', timeout: 5000 }});
await newMenuItem.click();
const createDialog = page.locator('dialog[open]').first();
if (await createDialog.isVisible({{ timeout: 3000 }}).catch(() => false)) {{
  await createDialog.locator('button[type="submit"], button:has-text("作成")').first().click();
}}
await page.locator('.xterm-helper-textarea').first().waitFor({{ state: 'attached', timeout: 10000 }});

// Open Settings dialog via sidebar menu and assert DesktopSettings renders with its controls
await page.locator('button[data-sidebar-act="menu"]').click();
await page.locator('[role="menuitem"]:has-text("設定")').first().click();
const dialog = page.locator('dialog[open][aria-labelledby="settings-title"]').first();
await dialog.waitFor({{ state: 'visible', timeout: 10000 }});
const desktopHeading = dialog.locator('#settings-desktop-sharing');
await desktopHeading.waitFor({{ state: 'visible', timeout: 10000 }});
const shareCheckbox = dialog.getByLabel('画面共有を許可');
await shareCheckbox.waitFor({{ state: 'visible', timeout: 5000 }});
const desktopSettingsRendered = await desktopHeading.isVisible() && await shareCheckbox.isVisible();
if (!desktopSettingsRendered) throw new Error('DesktopSettings did not render');
await page.keyboard.press('Escape');
await dialog.waitFor({{ state: 'hidden', timeout: 5000 }}).catch(() => {{}});
await page.waitForTimeout(300);

// Open RemoteDesktopWindow via ViewerTabBar and verify Linux / X11 banner + real canvas frame
await page.locator('button[aria-label="接続ビューを追加・選択"]').click();
const desktopMenuItem = page.locator('.viewer-menu [role="menuitem"]:has-text("デスクトップ")').first();
await desktopMenuItem.waitFor({{ state: 'visible', timeout: 10000 }});
await desktopMenuItem.click();
await page.waitForTimeout(500);
const desktopTab = page.locator('button[role="tab"][aria-label="デスクトップ"]').first();
if (await desktopTab.isVisible() && (await desktopTab.getAttribute('aria-selected')) !== 'true') {{
  await desktopTab.click();
}}
const platformBanner = page.locator('[data-native-platform]');
await platformBanner.waitFor({{ state: 'attached', timeout: 20000 }});
const bannerText = (await platformBanner.textContent()) || '';
if (!bannerText.includes('Linux / X11')) {{
  throw new Error('Expected Linux / X11 platform banner, got: ' + bannerText);
}}
const desktopCanvas = page.locator('[aria-label="リモートデスクトップ"] canvas').first();
await desktopCanvas.waitFor({{ state: 'visible', timeout: 20000 }});
await page.waitForFunction(() => {{
  const c = document.querySelector('[aria-label="リモートデスクトップ"] canvas');
  return Boolean(c && c.width > 0 && c.height > 0);
}}, {{ timeout: 20000 }});
const canvasDims = await page.evaluate(() => {{
  const c = document.querySelector('[aria-label="リモートデスクトップ"] canvas');
  return c ? [c.width, c.height] : [0, 0];
}});
await browser.close();
console.log(JSON.stringify({{
  ok: true,
  pageErrors: pageErrors.length,
  nativePlatform: settings.body.nativePlatform,
  desktopSettingsRendered,
  remoteDesktopBanner: bannerText.slice(0, 40),
  canvasDims,
}}));
if (pageErrors.length > 0) process.exit(1);
"""
    env = {
        k: v
        for k, v in os.environ.items()
        if k not in ("DISPLAY", "WAYLAND_DISPLAY") and not k.startswith("SODA_")
    }
    res = subprocess.run(
        ["node", "--input-type=module", "-e", script],
        cwd=str(REPO_ROOT / "web"),
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert res.returncode == 0, f"Chromium Vue check failed: stdout={res.stdout!r} stderr={res.stderr!r}"
    return json.loads(res.stdout.strip().splitlines()[-1])


def main() -> None:
    parser = argparse.ArgumentParser(description="Real X11 desktop share E2E smoke (T8.16)")
    parser.add_argument("--soda", default=str(REPO_ROOT / "target" / "release" / "soda"))
    args = parser.parse_args()

    os.umask(0o077)
    display = os.environ.get("DISPLAY")
    assert display, "DISPLAY must be set (e.g. DISPLAY=:98)"
    fixture.binary = Path(args.soda).resolve(strict=True)

    target_proc = None
    try:
        with ExitStack() as stack:
            tmp = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="soda-desktop-x11-")))
            os.chmod(tmp, 0o700)
            home = tmp / "home"
            home.mkdir(mode=0o700)
            typed_out = tmp / "typed.txt"

            # Launch a real GTK3 X11 target window on DISPLAY=:98
            gtk_env = {
                "PATH": "/usr/bin:/bin",
                "HOME": str(home),
                "DISPLAY": display,
                "GDK_BACKEND": "x11",
                "LANG": "C.UTF-8",
            }
            target_proc = subprocess.Popen(
                ["/usr/bin/python3", "-c", TARGET_GTK_SCRIPT, str(typed_out)],
                env=gtk_env,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            time.sleep(0.8)
            assert target_proc.poll() is None, "GTK X11 target window exited prematurely"

            # Start isolated soda serve with DISPLAY=:98 and NO WAYLAND_DISPLAY
            srv_env = {
                "PATH": "/usr/bin:/bin",
                "HOME": str(home),
                "TMPDIR": str(tmp),
                "DISPLAY": display,
                "LANG": "C.UTF-8",
            }
            _, url, token = stack.enter_context(fixture.server(tmp / "state", srv_env, home))

            # 1. Unauthenticated 401 boundaries (settings GET/POST + desktop-share WS upgrade)
            c1, _, _ = fixture.http(url, "GET", "/api/v1/desktop-settings", None, None)
            assert c1 == 401, f"expected 401 on unauth GET desktop-settings, got {c1}"
            c2, _, _ = fixture.http(
                url,
                "POST",
                "/api/v1/desktop-settings",
                {"expected_revision": None, "policy": {"enabled": True, "allowInput": True, "allowClipboard": True}},
                None,
            )
            assert c2 == 401, f"expected 401 on unauth POST desktop-settings, got {c2}"
            # Unauthenticated WebSocket upgrade on /api/v1/desktop-share must be rejected with 401
            parsed = urllib.parse.urlparse(url)
            ws_unauth_sock = socket.create_connection((parsed.hostname, parsed.port), timeout=5)
            ws_unauth_sock.sendall(
                (
                    f"GET /api/v1/desktop-share HTTP/1.1\r\n"
                    f"Host: {parsed.netloc}\r\n"
                    f"Origin: {url}\r\n"
                    f"Upgrade: websocket\r\n"
                    f"Connection: Upgrade\r\n"
                    f"Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n"
                    f"Sec-WebSocket-Version: 13\r\n\r\n"
                ).encode()
            )
            unauth_head = ws_unauth_sock.recv(4096).decode("latin-1", "replace")
            ws_unauth_sock.close()
            assert unauth_head.startswith("HTTP/1.1 401 "), f"expected 401 on unauth WS /api/v1/desktop-share, got {unauth_head!r}"

            cookie = login(url, token)
            session = extract_session(cookie)

            # 2. Settings read + enable + CAS conflict
            code, _, st0 = fixture.http(url, "GET", "/api/v1/desktop-settings", None, cookie)
            assert code == 200 and st0["nativePlatform"] == "linux-x11", (code, st0)
            rev0 = st0["revision"]

            code, _, st1 = fixture.http(
                url,
                "POST",
                "/api/v1/desktop-settings",
                {
                    "expected_revision": rev0,
                    "policy": {"enabled": True, "allowInput": True, "allowClipboard": True},
                },
                cookie,
            )
            assert code == 200 and st1["policy"] == {
                "enabled": True,
                "allowInput": True,
                "allowClipboard": True,
                "allowAudio": False,
            }, (code, st1)
            rev1 = st1["revision"]

            # Stale CAS revision -> 409
            c_stale, _, _ = fixture.http(
                url,
                "POST",
                "/api/v1/desktop-settings",
                {
                    "expected_revision": rev0,
                    "policy": {"enabled": False, "allowInput": False, "allowClipboard": False},
                },
                cookie,
            )
            assert c_stale == 409, f"expected 409 on stale expected_revision, got {c_stale}"

            # 3. T8.16.share: connect WS -> ready (linux-x11) -> valid JPEG binary frame
            ws = DesktopWs(url, session)
            stack.callback(ws.close)
            ws.send_json(
                {
                    "type": "start",
                    "machineId": "local",
                    "options": {"width": 1280, "fps": 10, "quality": 75},
                }
            )
            ready = ws.recv_until(
                lambda op, d: json.loads(d) if op == 1 and json.loads(d).get("type") == "ready" else None
            )
            assert ready["backend"] == "linux-x11" and ready["allowInput"] and ready["allowClipboard"], ready

            frame_info, jpeg = ws.recv_until(
                lambda op, d: (
                    json.loads(d[2 : 2 + struct.unpack("!H", d[:2])[0]]),
                    d[2 + struct.unpack("!H", d[:2])[0] :],
                )
                if op == 2
                else None
            )
            assert jpeg[:2] == b"\xff\xd8" and jpeg[-2:] == b"\xff\xd9", "invalid JPEG markers"
            assert frame_info["seq"] == 1 and frame_info["width"] > 0 and frame_info["height"] > 0, frame_info
            ws.send_json({"type": "ack", "seq": 1})

            # 4. T8.16.interact: control(true) -> XTest click + KeyH/KeyI -> live GTK Entry receives "hi"
            ws.send_json({"type": "control", "enabled": True})
            ctl = ws.recv_until(
                lambda op, d: json.loads(d) if op == 1 and json.loads(d).get("type") == "control" else None
            )
            assert ctl["enabled"] is True, ctl

            seq = 1
            for inp in [
                {"kind": "pointer", "x": 0.5, "y": 0.5, "event": "down", "button": 0},
                {"kind": "pointer", "x": 0.5, "y": 0.5, "event": "up", "button": 0},
                {"kind": "key", "code": "KeyH", "down": True},
                {"kind": "key", "code": "KeyH", "down": False},
                {"kind": "key", "code": "KeyI", "down": True},
                {"kind": "key", "code": "KeyI", "down": False},
            ]:
                ws.send_json({"type": "input", "seq": seq, "input": inp})
                ack = ws.recv_until(
                    lambda op, d, s=seq: json.loads(d)
                    if op == 1 and json.loads(d).get("type") == "input_ack" and json.loads(d).get("seq") == s
                    else None
                )
                assert ack["seq"] == seq, ack
                seq += 1

            deadline = time.monotonic() + 5.0
            typed_text = ""
            while time.monotonic() < deadline:
                if typed_out.is_file():
                    typed_text = typed_out.read_text(encoding="utf-8")
                    if "hi" in typed_text:
                        break
                time.sleep(0.1)
            assert "hi" in typed_text, f"XTest input did not reach real X11 GTK window: {typed_text!r}"

            # 5. T8.16.clipboard: write -> xclip -o matches; xclip -i -> read matches
            ws.send_json({"type": "clipboard_grant", "enabled": True})
            cstate = ws.recv_until(
                lambda op, d: json.loads(d) if op == 1 and json.loads(d).get("type") == "clipboard_state" else None
            )
            assert cstate["enabled"] is True, cstate

            ws.send_json({"type": "clipboard", "id": 1, "operation": "write", "text": "X11_CLIP_日本語_OK"})
            wres = ws.recv_until(
                lambda op, d: json.loads(d)
                if op == 1 and json.loads(d).get("type") == "clipboard_result" and json.loads(d).get("id") == 1
                else None
            )
            assert wres["ok"] is True, wres

            xclip_out = subprocess.check_output(
                ["/usr/bin/xclip", "-selection", "clipboard", "-o"],
                env={"DISPLAY": display, "PATH": "/usr/bin:/bin"},
                text=True,
                timeout=5,
            )
            assert xclip_out == "X11_CLIP_日本語_OK", repr(xclip_out)

            # Host -> viewer clipboard read
            p_in = subprocess.Popen(
                ["/usr/bin/xclip", "-selection", "clipboard", "-i"],
                env={"DISPLAY": display, "PATH": "/usr/bin:/bin"},
                stdin=subprocess.PIPE,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            p_in.communicate(input=b"HOST_TO_VIEWER_42", timeout=5)
            assert p_in.returncode == 0

            ws.send_json({"type": "clipboard", "id": 2, "operation": "read"})
            rres = ws.recv_until(
                lambda op, d: json.loads(d)
                if op == 1 and json.loads(d).get("type") == "clipboard_result" and json.loads(d).get("id") == 2
                else None
            )
            assert rres["ok"] is True and rres.get("text") == "HOST_TO_VIEWER_42", rres

            # 6. T8.16.boundary: enabled:false -> live WS disconnects & 0 residual helper
            code, _, st2 = fixture.http(
                url,
                "POST",
                "/api/v1/desktop-settings",
                {
                    "expected_revision": rev1,
                    "policy": {"enabled": False, "allowInput": False, "allowClipboard": False},
                },
                cookie,
            )
            assert code == 200, (code, st2)
            rev2 = st2["revision"]

            disconnected = False
            try:
                ws.recv_until(lambda _op, _d: None, timeout=5.0)
            except (EOFError, OSError):
                disconnected = True
            assert disconnected, "live WS did not disconnect when enabled was set to false"
            ws.close()

            deadline = time.monotonic() + 5.0
            while time.monotonic() < deadline and count_x11_helpers() > 0:
                time.sleep(0.1)
            assert count_x11_helpers() == 0, "residual linux-x11-helper.py after disable"
            time.sleep(0.3)

            # Re-enable with allowInput=false, allowClipboard=false -> ready reflects false & refuses
            code, _, st3 = fixture.http(
                url,
                "POST",
                "/api/v1/desktop-settings",
                {
                    "expected_revision": rev2,
                    "policy": {"enabled": True, "allowInput": False, "allowClipboard": False},
                },
                cookie,
            )
            assert code == 200, (code, st3)

            ws2 = DesktopWs(url, session)
            stack.callback(ws2.close)
            ws2.send_json(
                {
                    "type": "start",
                    "machineId": "local",
                    "options": {"width": 640, "fps": 5, "quality": 60},
                }
            )
            ready2 = ws2.recv_until(
                lambda op, d: json.loads(d) if op == 1 and json.loads(d).get("type") == "ready" else None
            )
            assert ready2["allowInput"] is False and ready2["allowClipboard"] is False, ready2
            # Requesting clipboard while allowClipboard=false must fail (ok=false)
            ws2.send_json({"type": "clipboard", "id": 9, "operation": "read"})
            cres = ws2.recv_until(
                lambda op, d: json.loads(d)
                if op == 1 and json.loads(d).get("type") == "clipboard_result" and json.loads(d).get("id") == 9
                else None
            )
            assert cres["ok"] is False, cres
            # Requesting input control while allowInput=false must be rejected (enabled=false or WS close)
            ws2.send_json({"type": "control", "enabled": True})
            input_rejected = False
            try:
                ctrl_res = ws2.recv_until(
                    lambda op, d: (op, json.loads(d)) if op == 1 and json.loads(d).get("type") == "control" else ((op, None) if op == 8 else None),
                    timeout=5.0,
                )
                if ctrl_res[0] == 8 or (ctrl_res[1] is not None and ctrl_res[1].get("enabled") is False):
                    input_rejected = True
            except (EOFError, ConnectionError, OSError):
                input_rejected = True
            assert input_rejected, "expected control(enabled=true) to be rejected while allowInput=false"
            try:
                ws2.send_json({"type": "stop"})
            except Exception:
                pass
            ws2.close()
            deadline = time.monotonic() + 5.0
            while time.monotonic() < deadline and count_x11_helpers() > 0:
                time.sleep(0.1)
            assert count_x11_helpers() == 0, "residual linux-x11-helper.py after ws2 stop"
            time.sleep(0.3)

            # 7. Real Chromium Playwright Vue verification
            browser_res = verify_chromium_vue(url, token)

            print(
                json.dumps(
                    {
                        "ok": True,
                        "native_platform": "linux-x11",
                        "frame_size": [frame_info["width"], frame_info["height"]],
                        "jpeg_bytes": len(jpeg),
                        "xtest_typed": typed_text,
                        "clipboard_roundtrip": True,
                        "disable_disconnected_and_reaped": True,
                        "restricted_policy_enforced": True,
                        "browser": browser_res,
                    },
                    ensure_ascii=False,
                )
            )
    finally:
        if target_proc is not None and target_proc.poll() is None:
            target_proc.kill()
            target_proc.wait(timeout=5)


if __name__ == "__main__":
    main()
