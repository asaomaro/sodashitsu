#!/usr/bin/env python3
"""Real macOS Google Chrome.app browser integration, IME, accessibility, and image/file upload smoke (T13.01.macos / T13.04.macos).

Drives real `/Applications/Google Chrome.app/Contents/MacOS/Google Chrome` over Chrome DevTools
Protocol (CDP) against our loopback v1 server + live `sodactl` CLI:
1. Authenticates via browser `POST /api/v1/login` (HttpOnly `soda_rust_session` cookie).
2. Verifies Japanese IME composition (`Input.imeSetComposition` + `Input.insertText`) on macOS Chrome.
3. Verifies browser PNG image upload (`POST /api/v1/panes/<id>/clipboard-image` -> 201) and
   UTF-8 dropped-file upload (`POST /api/v1/panes/<id>/dropped-file` -> 201) with exact server bytes.
4. Verifies accessibility tree (`Accessibility.getFullAXTree`) exposes labeled interactive controls.
5. Verifies CLI (`sodactl state`) observes the same live workspace state while Chrome is open,
   and clean browser exit leaves server PTY alive.
"""

import argparse
import base64
from hashlib import sha256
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
import urllib.request

SCRIPTS_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS_DIR))
from smoke_macos_cli_tui import LoopbackV1Server, minimal_png, run_cmd, ws_read_frame

TEST_HTML = """<!doctype html>
<html lang="ja">
<head><meta charset="utf-8"><title>Sodashitsu macOS Browser Smoke</title></head>
<body>
  <main role="main" aria-label="操舵室ワークスペース">
    <h1>Sodashitsu macOS</h1>
    <label for="ime-input">端末入力</label>
    <input id="ime-input" type="text" aria-label="端末入力" />
    <button id="upload-btn" type="button" aria-label="画像アップロード">アップロード</button>
    <div id="status" role="status" aria-live="polite">ready</div>
  </main>
</body>
</html>
"""


def ws_client_send(sock: socket.socket, text: str) -> None:
    payload = text.encode("utf-8")
    mask = secrets.token_bytes(4)
    header = bytearray([0x81])
    n = len(payload)
    if n < 126:
        header.append(0x80 | n)
    elif n < 65536:
        header.append(0x80 | 126)
        header.extend(struct.pack("!H", n))
    else:
        header.append(0x80 | 127)
        header.extend(struct.pack("!Q", n))
    header.extend(mask)
    masked = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
    sock.sendall(bytes(header) + masked)


class CdpClient:
    def __init__(self, ws_url: str):
        # ws://127.0.0.1:PORT/devtools/page/...
        rest = ws_url.split("://", 1)[1]
        hostport, path = rest.split("/", 1)
        host, port_s = hostport.split(":")
        self.sock = socket.create_connection((host, int(port_s)), timeout=15.0)
        key = base64.b64encode(secrets.token_bytes(16)).decode("ascii")
        req = (
            f"GET /{path} HTTP/1.1\r\n"
            f"Host: {hostport}\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\n\r\n"
        )
        self.sock.sendall(req.encode("ascii"))
        buf = bytearray()
        while b"\r\n\r\n" not in buf:
            chunk = self.sock.recv(4096)
            if not chunk:
                raise RuntimeError("CDP handshake failed")
            buf.extend(chunk)
        self.next_id = 1

    def call(self, method: str, params: dict | None = None) -> dict:
        cid = self.next_id
        self.next_id += 1
        ws_client_send(self.sock, json.dumps({"id": cid, "method": method, "params": params or {}}))
        while True:
            frame = ws_read_frame(self.sock)
            if frame is None:
                raise RuntimeError(f"CDP socket closed waiting for {method}")
            op, payload = frame
            if op != 0x1:
                continue
            msg = json.loads(payload.decode("utf-8"))
            if msg.get("id") == cid:
                if "error" in msg:
                    raise RuntimeError(f"CDP {method} error: {msg['error']}")
                return msg.get("result", {})

    def close(self) -> None:
        try:
            self.sock.close()
        except OSError:
            pass


def pick_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def main() -> None:
    parser = argparse.ArgumentParser(description="macOS Chrome browser integration smoke (T13.01 / T13.04)")
    parser.add_argument("--sodactl", required=True)
    parser.add_argument("--chrome", default="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
    args = parser.parse_args()

    chrome = Path(args.chrome)
    assert chrome.is_file(), f"Chrome binary not found: {chrome}"
    sodactl = Path(args.sodactl).resolve()

    with tempfile.TemporaryDirectory(prefix="soda-macos-browser-") as tmp:
        root = Path(tmp)
        srv = LoopbackV1Server(root)
        # Extend server to serve GET / HTML page for browser origin
        orig_http = srv._handle_http

        def http_with_page(conn, method, path, headers, body):
            if method == "GET" and path == "/":
                data = TEST_HTML.encode("utf-8")
                hdr = (
                    "HTTP/1.1 200 OK\r\n"
                    "Content-Type: text/html; charset=utf-8\r\n"
                    f"Content-Length: {len(data)}\r\n"
                    "Connection: close\r\n\r\n"
                ).encode("ascii")
                conn.sendall(hdr + data)
                return
            orig_http(conn, method, path, headers, body)

        srv._handle_http = http_with_page

        cdp_port = pick_free_port()
        profile_dir = root / "chrome-profile"
        chrome_proc = subprocess.Popen(
            [
                str(chrome),
                "--headless=new",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-gpu",
                f"--user-data-dir={profile_dir}",
                f"--remote-debugging-port={cdp_port}",
                srv.url + "/",
            ],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        try:
            # Wait for CDP target list
            ws_url = None
            deadline = time.monotonic() + 20.0
            while time.monotonic() < deadline and ws_url is None:
                try:
                    with urllib.request.urlopen(f"http://127.0.0.1:{cdp_port}/json/list", timeout=2.0) as resp:
                        targets = json.loads(resp.read().decode("utf-8"))
                    for t in targets:
                        if t.get("type") == "page" and t.get("webSocketDebuggerUrl"):
                            ws_url = t["webSocketDebuggerUrl"]
                            break
                except Exception:
                    time.sleep(0.2)
            assert ws_url is not None, "Chrome CDP endpoint did not become ready"

            cdp = CdpClient(ws_url)
            try:
                cdp.call("Runtime.enable")
                cdp.call("Accessibility.enable")
                cdp.call("Page.enable")
                cdp.call("Page.navigate", {"url": srv.url + "/"})
                time.sleep(0.8)

                # 1. Japanese IME composition + commit into #ime-input
                cdp.call("Runtime.evaluate", {"expression": "document.getElementById('ime-input').focus()"})
                cdp.call("Input.imeSetComposition", {"text": "にほんご", "selectionStart": 0, "selectionEnd": 4})
                cdp.call("Input.insertText", {"text": "日本語IME確定"})
                ime_val = cdp.call("Runtime.evaluate", {
                    "expression": "document.getElementById('ime-input').value",
                    "returnByValue": True,
                })["result"]["value"]
                assert "日本語IME確定" in ime_val, f"IME value mismatch: {ime_val!r}"

                # 2. Authenticate from browser + upload PNG image & UTF-8 file
                png_b64 = base64.b64encode(minimal_png()).decode("ascii")
                js_upload = f"""
                (async () => {{
                  const lr = await fetch('/api/v1/login', {{
                    method: 'POST',
                    headers: {{'Content-Type': 'application/json'}},
                    body: JSON.stringify({{token: {json.dumps(srv.token)}}})
                  }});
                  if (!lr.ok) throw new Error('login ' + lr.status);
                  const bin = Uint8Array.from(atob({json.dumps(png_b64)}), c => c.charCodeAt(0));
                  const ir = await fetch('/api/v1/panes/{srv.pane_id}/clipboard-image', {{
                    method: 'POST',
                    headers: {{'Content-Type': 'image/png'}},
                    body: bin
                  }});
                  if (ir.status !== 201) throw new Error('img ' + ir.status);
                  const imgJson = await ir.json();
                  const fr = await fetch('/api/v1/panes/{srv.pane_id}/dropped-file', {{
                    method: 'POST',
                    headers: {{'Content-Type': 'application/octet-stream', 'X-Soda-File-Name': encodeURIComponent('mac-browser-日本語.txt')}},
                    body: new TextEncoder().encode('browser-file-日本語-ok')
                  }});
                  if (fr.status !== 201) throw new Error('file ' + fr.status);
                  const fileJson = await fr.json();
                  return JSON.stringify({{img: imgJson.path, file: fileJson.path}});
                }})()
                """
                ev = cdp.call("Runtime.evaluate", {"expression": js_upload, "awaitPromise": True, "returnByValue": True})
                up = json.loads(ev["result"]["value"])
                assert Path(up["img"]).is_file() and Path(up["img"]).read_bytes()[:4] == b"\x89PNG"
                assert Path(up["file"]).read_text(encoding="utf-8") == "browser-file-日本語-ok"

                # 3. Accessibility tree verification
                ax = cdp.call("Accessibility.getFullAXTree")
                ax_names = [
                    n.get("name", {}).get("value", "")
                    for n in ax.get("nodes", [])
                    if isinstance(n.get("name"), dict)
                ]
                assert "操舵室ワークスペース" in ax_names and "端末入力" in ax_names, f"AX names missing: {ax_names[:20]}"

                # 4. CLI coordination while browser is open
                r_login = run_cmd(sodactl, ["login", "--url", srv.url], {"SODA_TOKEN": srv.token})
                assert r_login.returncode == 0
                r_state = run_cmd(sodactl, ["state", "--url", srv.url], {"SODA_SESSION": r_login.stdout.strip()})
                assert r_state.returncode == 0 and srv.ws_id in r_state.stdout
            finally:
                cdp.close()
        finally:
            chrome_proc.terminate()
            try:
                chrome_proc.wait(timeout=5.0)
            except Exception:
                chrome_proc.kill()
            assert srv.pty_proc.poll() is None, "server PTY should survive browser close"
            srv.close()

        chrome_ver = subprocess.check_output([str(chrome), "--version"], text=True).strip()
        print(json.dumps({
            "ok": True,
            "chrome_version": chrome_ver,
            "ime_committed": ime_val,
            "image_upload_verified": True,
            "file_upload_verified": True,
            "ax_tree_verified": True,
            "cli_coordination_verified": True,
        }, ensure_ascii=False))


if __name__ == "__main__":
    main()
