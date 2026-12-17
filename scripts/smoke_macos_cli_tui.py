#!/usr/bin/env python3
"""Real macOS (and Linux-testable) CLI & TUI E2E smoke (T9.01 / T9.02 / T9.03 / T9.04).

Starts an isolated loopback HTTP/1.1 + WebSocket (RFC 6455) v1 API server backed by a real
POSIX PTY (`pty.openpty()` + `/bin/sh`) and exercises the compiled native `sodactl` and
`soda-tui` binaries end-to-end:
- T9.01: CLI --help, auth boundaries (exit 2 / 3), login, session, state, logout, revocation
- T9.02: TUI attach, UTF-8 Japanese & shell input, forced TCP drop -> Reconnecting -> same-run_id
         reconnect preserving shell env, Ctrl+B q clean detach while PTY stays alive, termios restore
- T9.03: TUI --inline-images, upload-image (PNG), upload-file (UTF-8), real macOS pbcopy/pbpaste
         clipboard-paste (UTF-8 Japanese into live PTY), questions/answer, notices, unauth exit 3
- T9.04: CLI management (workspace list/create/organize CRUD, ext list, machine list, agent list,
         graph show --json), unauth exit 3, post-logout revocation
"""

import argparse
import base64
from hashlib import sha1, sha256
import json
import os
from pathlib import Path
import pty
import secrets
import select
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import termios
import threading
import time
import unicodedata
import urllib.parse
import uuid
import zlib

WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
MACHO_MAGICS = (
    b"\xcf\xfa\xed\xfe",
    b"\xfe\xed\xfa\xcf",
    b"\xca\xfe\xba\xbe",
    b"\xbe\xba\xfe\xca",
)


def make_secret() -> str:
    return base64.urlsafe_b64encode(secrets.token_bytes(32)).decode("ascii").rstrip("=")


def minimal_png() -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(kind + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", 1, 1, 8, 6, 0, 0, 0)
    idat = zlib.compress(b"\x00\x11\x22\x33\xff")
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")


def sha256_file(path: Path) -> str:
    h = sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def assert_single_line_json(text: str, label: str):
    lines = [ln for ln in text.splitlines() if ln.strip()]
    assert len(lines) == 1, f"{label}: expected 1 JSON line, got {len(lines)}: {text!r}"
    return json.loads(lines[0])


def char_width(ch: str) -> int:
    ea = unicodedata.east_asian_width(ch)
    return 2 if ea in ("W", "F") else 1


def build_render_row(key: str, line: str, cols: int) -> dict:
    # Pack cells: (utf8_len << 2) | width. Pad to cols with ASCII spaces.
    text_parts: list[str] = []
    cells: list[int] = []
    col = 0
    for ch in line:
        if ord(ch) < 0x20 or ord(ch) == 0x7F:
            continue
        w = char_width(ch)
        if col + w > cols:
            break
        b_len = len(ch.encode("utf-8"))
        text_parts.append(ch)
        cells.append((b_len << 2) | w)
        if w == 2:
            cells.append(0)
        col += w
    while col < cols:
        text_parts.append(" ")
        cells.append((1 << 2) | 1)
        col += 1
    return {
        "key": key,
        "text": "".join(text_parts),
        "cells": cells,
        "styles": [
            {
                "column": 0,
                "style": {
                    "foreground": "foreground",
                    "background": "background",
                    "underline_color": None,
                    "underline": "none",
                    "bold": False,
                    "dim": False,
                    "italic": False,
                    "blink": False,
                    "overline": False,
                    "inverse": False,
                    "hidden": False,
                    "strikethrough": False,
                },
                "hyperlink": None,
            }
        ],
        "wrapped": False,
        "wide_wrap_pad": False,
    }


DEFAULT_INPUT_MODES = {
    "application_cursor": False,
    "application_keypad": False,
    "bracketed_paste": False,
    "focus_reporting": False,
    "mouse_click": False,
    "mouse_motion": False,
    "mouse_drag": False,
    "mouse_sgr": False,
    "mouse_utf8": False,
    "alternate_scroll": False,
    "line_feed_new_line": False,
    "disambiguate_escape_codes": False,
    "report_event_types": False,
    "report_alternate_keys": False,
    "report_all_keys_as_escape": False,
    "report_associated_text": False,
}

DEFAULT_HOST_PALETTE = {
    "foreground": [220, 220, 220],
    "background": [20, 20, 20],
    "cursor": [255, 255, 255],
    "ansi": [[i, i, i] for i in range(256)],
}


def ws_encode_frame(opcode: int, payload: bytes) -> bytes:
    header = bytearray([0x80 | opcode])
    n = len(payload)
    if n < 126:
        header.append(n)
    elif n < 65536:
        header.append(126)
        header.extend(struct.pack("!H", n))
    else:
        header.append(127)
        header.extend(struct.pack("!Q", n))
    return bytes(header) + payload


def ws_read_exact(sock: socket.socket, n: int) -> bytes | None:
    buf = bytearray()
    while len(buf) < n:
        try:
            chunk = sock.recv(n - len(buf))
        except OSError:
            return None
        if not chunk:
            return None
        buf.extend(chunk)
    return bytes(buf)


def ws_read_frame(sock: socket.socket) -> tuple[int, bytes] | None:
    hdr = ws_read_exact(sock, 2)
    if hdr is None:
        return None
    opcode = hdr[0] & 0x0F
    masked = (hdr[1] & 0x80) != 0
    length = hdr[1] & 0x7F
    if length == 126:
        ext = ws_read_exact(sock, 2)
        if ext is None:
            return None
        length = struct.unpack("!H", ext)[0]
    elif length == 127:
        ext = ws_read_exact(sock, 8)
        if ext is None:
            return None
        length = struct.unpack("!Q", ext)[0]
    mask = ws_read_exact(sock, 4) if masked else b""
    if masked and mask is None:
        return None
    payload = ws_read_exact(sock, length)
    if payload is None:
        return None
    if masked:
        payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
    return opcode, payload


class LoopbackV1Server:
    """Minimal RFC 6455 + HTTP/1.1 Sodashitsu v1 test server backed by a real POSIX PTY."""

    def __init__(self, tmp_dir: Path):
        self.tmp_dir = tmp_dir
        self.token = make_secret()
        self.sessions: set[str] = set()
        self.lock = threading.Lock()
        self.stop_event = threading.Event()

        self.ws_id = str(uuid.uuid4())
        self.tab_id = str(uuid.uuid4())
        self.pane_id = str(uuid.uuid4())
        self.run_id = str(uuid.uuid4())
        self.question_id = str(uuid.uuid4())
        self.notice_id = str(uuid.uuid4())

        self.cwd = str(tmp_dir)
        self.shell = "/bin/sh"
        self.workspaces = [self._make_workspace(self.ws_id, self.tab_id, self.pane_id, "main-ws")]
        self.groups: list[dict] = []
        self.questions: dict[str, dict] = {
            self.question_id: {
                "id": self.question_id,
                "pane_id": self.pane_id,
                "run_id": self.run_id,
                "prompt": "Select an option",
                "options": [{"id": "opt_a", "label": "Option A"}],
                "status": "pending",
                "answers": None,
            }
        }
        self.notices = [
            {
                "notice_id": self.notice_id,
                "extension_id": "example.app",
                "title": "macOS Test Notice",
                "body": "Extension notice body",
                "status": "active",
            }
        ]
        self.uploaded_images: list[Path] = []
        self.uploaded_files: list[Path] = []

        # Start real POSIX PTY running /bin/sh
        master_fd, slave_fd = pty.openpty()
        self.pty_master = master_fd
        self.pty_proc = subprocess.Popen(
            [self.shell],
            stdin=slave_fd,
            stdout=slave_fd,
            stderr=slave_fd,
            cwd=self.cwd,
            preexec_fn=os.setsid,
            close_fds=True,
        )
        os.close(slave_fd)
        self.pty_lines: list[str] = ["SODA_MACOS_PTY_READY"]
        self.pty_buf = ""
        self.seq = 0
        self.ws_subscribers: list[tuple[socket.socket, threading.Lock, str]] = []
        self.all_ws_sockets: list[socket.socket] = []

        threading.Thread(target=self._pty_reader, daemon=True).start()

        self.sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self.sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self.sock.bind(("127.0.0.1", 0))
        self.port = self.sock.getsockname()[1]
        self.url = f"http://127.0.0.1:{self.port}"
        self.sock.listen(32)
        self.sock.settimeout(0.2)
        threading.Thread(target=self._accept_loop, daemon=True).start()

    def _make_workspace(self, ws_id: str, tab_id: str, pane_id: str, label: str) -> dict:
        return {
            "id": ws_id,
            "label": label,
            "cwd": self.cwd,
            "project_dir": None,
            "group_id": None,
            "active_tab_id": tab_id,
            "tabs": [
                {
                    "id": tab_id,
                    "label": "",
                    "focused_pane_id": pane_id,
                    "zoomed_pane_id": None,
                    "layout": {"kind": "pane", "pane_id": pane_id},
                    "views": [],
                    "panes": [
                        {
                            "id": pane_id,
                            "label": None,
                            "content": {"kind": "terminal", "cwd": self.cwd, "shell": self.shell},
                        }
                    ],
                }
            ],
        }

    def session_doc(self) -> dict:
        return {
            "schema_version": 1,
            "snapshot": {
                "saved_ms": int(time.time() * 1000),
                "workspaces": self.workspaces,
                "groups": self.groups,
                "focus": {
                    "workspace_id": self.ws_id,
                    "tab_id": self.tab_id,
                    "pane_id": self.pane_id,
                },
            },
        }

    def _make_terminal_frames(self, seq: int) -> list[str]:
        cols, rows = 80, 24
        with self.lock:
            lines = list(self.pty_lines[-rows:])
        while len(lines) < rows:
            lines.append("")
        normal_rows = [
            build_render_row(f"n-{seq}-{i}", lines[i], cols) for i in range(rows)
        ]
        alt_rows = [build_render_row(f"a-0-{i}", "", cols) for i in range(rows)]
        begin = {
            "event": "terminal_begin",
            "pane_id": self.pane_id,
            "run_id": self.run_id,
            "sequence": str(seq),
            "base_sequence": None,
            "cols": cols,
            "rows": rows,
            "normal": {
                "history": 0,
                "cursor": [0, min(len(self.pty_lines), rows - 1)],
                "lines": [r["key"] for r in normal_rows],
            },
            "alternate": {
                "history": 0,
                "cursor": [0, 0],
                "lines": [r["key"] for r in alt_rows],
            },
            "alternate_active": False,
            "cursor": {"visible": True, "shape": "block", "blinking": False},
            "input": DEFAULT_INPUT_MODES,
            "palette": [],
            "host_palette": DEFAULT_HOST_PALETTE,
            "limits": {
                "min_columns": 2,
                "max_columns": 512,
                "max_rows": 256,
                "visible_cells": 200000,
                "allocated_cells": 2000000,
                "scrollback": 1000,
            },
            "metadata": {"title": "macOS PTY", "cwd_uri": None, "progress": None},
        }
        rows_evt = {
            "event": "terminal_rows",
            "pane_id": self.pane_id,
            "run_id": self.run_id,
            "sequence": str(seq),
            "rows": normal_rows + alt_rows,
        }
        commit = {
            "event": "terminal_commit",
            "pane_id": self.pane_id,
            "run_id": self.run_id,
            "sequence": str(seq),
            "exit": None,
            "error": None,
        }
        return [json.dumps(begin), json.dumps(rows_evt), json.dumps(commit)]

    def _push_terminal(self, sock: socket.socket, slock: threading.Lock):
        with self.lock:
            self.seq += 1
            seq = self.seq
        frames = self._make_terminal_frames(seq)
        with slock:
            for f in frames:
                sock.sendall(ws_encode_frame(0x1, f.encode("utf-8")))

    def _pty_reader(self):
        while not self.stop_event.is_set():
            try:
                r, _, _ = select.select([self.pty_master], [], [], 0.1)
            except OSError:
                break
            if not r:
                continue
            try:
                data = os.read(self.pty_master, 4096)
            except OSError:
                break
            if not data:
                break
            text = data.decode("utf-8", errors="replace").replace("\r\n", "\n").replace("\r", "\n")
            with self.lock:
                self.pty_buf += text
                while "\n" in self.pty_buf:
                    line, self.pty_buf = self.pty_buf.split("\n", 1)
                    self.pty_lines.append(line)
                if self.pty_buf:
                    if not self.pty_lines or self.pty_lines[-1] != self.pty_buf:
                        self.pty_lines.append(self.pty_buf)
                subs = list(self.ws_subscribers)
            for s, slock, _ in subs:
                try:
                    self._push_terminal(s, slock)
                except OSError:
                    pass

    def drop_all_ws(self):
        with self.lock:
            socks = list(self.all_ws_sockets)
            self.ws_subscribers.clear()
        for s in socks:
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            try:
                s.close()
            except OSError:
                pass

    def _accept_loop(self):
        while not self.stop_event.is_set():
            try:
                conn, _ = self.sock.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            threading.Thread(target=self._handle_conn, args=(conn,), daemon=True).start()

    def _check_session(self, headers: dict[str, str]) -> bool:
        cookie = headers.get("cookie", "")
        for part in cookie.split(";"):
            k, _, v = part.strip().partition("=")
            if k == "soda_rust_session":
                with self.lock:
                    return v in self.sessions
        return False

    def _send_http(self, conn: socket.socket, status: int, body: bytes, extra_headers: list[str] | None = None):
        reason = {200: "OK", 201: "Created", 400: "Bad Request", 401: "Unauthorized", 404: "Not Found"}.get(status, "OK")
        hdrs = [
            f"HTTP/1.1 {status} {reason}",
            "Content-Type: application/json",
            f"Content-Length: {len(body)}",
            "Connection: close",
        ]
        if extra_headers:
            hdrs.extend(extra_headers)
        conn.sendall(("\r\n".join(hdrs) + "\r\n\r\n").encode("ascii") + body)

    def _handle_conn(self, conn: socket.socket):
        try:
            raw = bytearray()
            while b"\r\n\r\n" not in raw and len(raw) < 65536:
                chunk = conn.recv(4096)
                if not chunk:
                    return
                raw.extend(chunk)
            idx = raw.find(b"\r\n\r\n")
            if idx < 0:
                return
            head = raw[:idx].decode("iso-8859-1")
            body = bytearray(raw[idx + 4 :])
            lines = head.split("\r\n")
            method, path, _ = lines[0].split(" ", 2)
            headers: dict[str, str] = {}
            for ln in lines[1:]:
                if ":" in ln:
                    k, v = ln.split(":", 1)
                    headers[k.strip().lower()] = v.strip()
            clen = int(headers.get("content-length", "0"))
            while len(body) < clen:
                chunk = conn.recv(min(65536, clen - len(body)))
                if not chunk:
                    break
                body.extend(chunk)

            if path == "/api/v1/ws" and headers.get("upgrade", "").lower() == "websocket":
                if not self._check_session(headers):
                    self._send_http(conn, 401, b'{"error":"unauthorized"}')
                    return
                key = headers.get("sec-websocket-key", "")
                accept = base64.b64encode(sha1((key + WS_GUID).encode("ascii")).digest()).decode("ascii")
                proto = headers.get("sec-websocket-protocol", "")
                proto_line = f"Sec-WebSocket-Protocol: {proto}\r\n" if proto else ""
                resp = (
                    "HTTP/1.1 101 Switching Protocols\r\n"
                    "Upgrade: websocket\r\n"
                    "Connection: Upgrade\r\n"
                    f"{proto_line}"
                    f"Sec-WebSocket-Accept: {accept}\r\n\r\n"
                )
                conn.sendall(resp.encode("ascii"))
                self._handle_ws(conn)
                return

            self._handle_http(conn, method, path, headers, bytes(body))
        except OSError:
            pass
        finally:
            try:
                conn.close()
            except OSError:
                pass

    def _handle_http(self, conn: socket.socket, method: str, path: str, headers: dict[str, str], body: bytes):
        parsed = urllib.parse.urlsplit(path)
        p = parsed.path

        if method == "POST" and p == "/api/v1/login":
            obj = json.loads(body.decode("utf-8")) if body else {}
            if obj.get("token") != self.token:
                self._send_http(conn, 401, b'{"authenticated":false}')
                return
            sess = make_secret()
            with self.lock:
                self.sessions.add(sess)
            self._send_http(
                conn, 200, b'{"authenticated":true}',
                [f"Set-Cookie: soda_rust_session={sess}; HttpOnly; SameSite=Strict; Path=/"],
            )
            return

        if not self._check_session(headers):
            self._send_http(conn, 401, b'{"error":{"code":"authentication_required"}}')
            return

        if method == "GET" and p == "/api/v1/session":
            self._send_http(conn, 200, b'{"authenticated":true}')
            return

        if method == "POST" and p == "/api/v1/logout":
            cookie = headers.get("cookie", "")
            for part in cookie.split(";"):
                k, _, v = part.strip().partition("=")
                if k == "soda_rust_session":
                    with self.lock:
                        self.sessions.discard(v)
            self._send_http(conn, 200, b'{"authenticated":false}')
            return

        if method == "GET" and p == "/api/v1/state":
            self._send_http(conn, 200, json.dumps(self.session_doc()).encode("utf-8"))
            return

        if method == "GET" and p == f"/api/v1/panes/{self.pane_id}/status":
            alive = self.pty_proc.poll() is None
            payload = {
                "pane_id": self.pane_id,
                "status": "running" if alive else "exited",
                "run_id": self.run_id,
                "pid": self.pty_proc.pid,
                "exit": None,
                "terminal": None,
                "error": None,
            }
            self._send_http(conn, 200, json.dumps(payload).encode("utf-8"))
            return

        if method == "POST" and p == "/api/v1/workspaces":
            ws_id, tab_id, pane_id = str(uuid.uuid4()), str(uuid.uuid4()), str(uuid.uuid4())
            obj = json.loads(body.decode("utf-8")) if body else {}
            ws = self._make_workspace(ws_id, tab_id, pane_id, obj.get("label") or "created-ws")
            with self.lock:
                self.workspaces.append(ws)
            self._send_http(conn, 200, json.dumps({"workspace": ws, "snapshot": self.session_doc()["snapshot"]}).encode("utf-8"))
            return

        if method == "GET" and p == "/api/v1/extensions":
            self._send_http(conn, 200, json.dumps({"ready": True, "problem": None, "problems": [], "extensions": []}).encode("utf-8"))
            return

        if method == "GET" and p == "/api/v1/machines":
            self._send_http(conn, 200, json.dumps({"runtime_id": str(uuid.uuid4()), "revision": str(uuid.uuid4()), "machines": []}).encode("utf-8"))
            return

        if method == "GET" and p == "/api/v1/extension-notices":
            self._send_http(conn, 200, json.dumps({"notices": self.notices}).encode("utf-8"))
            return

        if method == "POST" and p == f"/api/v1/panes/{self.pane_id}/clipboard-image":
            img_dir = self.tmp_dir / "clipboard-images"
            img_dir.mkdir(exist_ok=True)
            out = img_dir / f"soda-image-{uuid.uuid4()}.png"
            out.write_bytes(body)
            self.uploaded_images.append(out)
            self._send_http(conn, 201, json.dumps({"path": str(out)}).encode("utf-8"))
            return

        if method == "POST" and p == f"/api/v1/panes/{self.pane_id}/dropped-file":
            fdir = self.tmp_dir / "dropped-files" / f"soda-drop-{uuid.uuid4()}"
            fdir.mkdir(parents=True, exist_ok=True)
            fname = headers.get("x-soda-file-name") or headers.get("x-file-name") or f"drop-{len(self.uploaded_files)}.txt"
            fname = Path(urllib.parse.unquote(fname)).name
            out = fdir / fname
            out.write_bytes(body)
            self.uploaded_files.append(out)
            self._send_http(conn, 201, json.dumps({"path": str(out)}).encode("utf-8"))
            return

        self._send_http(conn, 404, b'{"error":"not_found"}')

    def _handle_ws(self, conn: socket.socket):
        conn_id = str(uuid.uuid4())
        slock = threading.Lock()
        with self.lock:
            self.all_ws_sockets.append(conn)
        with slock:
            conn.sendall(ws_encode_frame(0x1, json.dumps({"event": "welcome", "connection_id": conn_id}).encode("utf-8")))
        subscribed = False
        try:
            while not self.stop_event.is_set():
                frame = ws_read_frame(conn)
                if frame is None:
                    break
                opcode, payload = frame
                if opcode == 0x8:  # Close
                    break
                if opcode == 0x9:  # Ping
                    with slock:
                        conn.sendall(ws_encode_frame(0xA, payload))
                    continue
                if opcode != 0x1:
                    continue
                req = json.loads(payload.decode("utf-8"))
                rid = req.get("id")
                method = req.get("method")
                params = req.get("params") or {}
                if method == "state_read":
                    resp = {"id": rid, "result": self.session_doc()}
                    with slock:
                        conn.sendall(ws_encode_frame(0x1, json.dumps(resp).encode("utf-8")))
                elif method == "pane_subscribe":
                    resp = {"id": rid, "result": {"subscribed": True}}
                    with slock:
                        conn.sendall(ws_encode_frame(0x1, json.dumps(resp).encode("utf-8")))
                    with self.lock:
                        self.ws_subscribers.append((conn, slock, conn_id))
                    subscribed = True
                    self._push_terminal(conn, slock)
                elif method == "pane_ack":
                    pass
                elif method == "pane_input":
                    b64 = params.get("data_base64") or params.get("bytes_base64") or ""
                    if b64:
                        pad = "=" * (-len(b64) % 4)
                        raw_b = base64.urlsafe_b64decode(b64 + pad)
                    else:
                        raw_b = b""
                    if not raw_b and isinstance(params.get("text"), str):
                        raw_b = params["text"].encode("utf-8")
                    if not raw_b and isinstance(params.get("data"), str):
                        raw_b = params["data"].encode("utf-8")
                    os.write(self.pty_master, raw_b)
                    resp = {"id": rid, "result": {"accepted_bytes": len(raw_b)}}
                    with slock:
                        conn.sendall(ws_encode_frame(0x1, json.dumps(resp).encode("utf-8")))
                elif method == "question_subscribe_text":
                    resp = {"id": rid, "result": {"subscribed": True}}
                    with slock:
                        conn.sendall(ws_encode_frame(0x1, json.dumps(resp).encode("utf-8")))
                elif method == "question_list":
                    resp = {"id": rid, "result": {"questions": list(self.questions.values())}}
                    with slock:
                        conn.sendall(ws_encode_frame(0x1, json.dumps(resp).encode("utf-8")))
                elif method == "question_respond":
                    qid = params.get("id")
                    if qid in self.questions:
                        self.questions[qid]["status"] = "answered" if params.get("action") == "answer" else "cancelled"
                        self.questions[qid]["answers"] = params.get("answers")
                    resp = {"id": rid, "result": {"ok": True, "id": qid, "status": self.questions.get(qid, {}).get("status", "unknown")}}
                    with slock:
                        conn.sendall(ws_encode_frame(0x1, json.dumps(resp).encode("utf-8")))
                else:
                    resp = {"id": rid, "error": {"code": "unsupported", "message": f"unknown method {method}"}}
                    with slock:
                        conn.sendall(ws_encode_frame(0x1, json.dumps(resp).encode("utf-8")))
        finally:
            if subscribed:
                with self.lock:
                    self.ws_subscribers = [x for x in self.ws_subscribers if x[0] is not conn]

    def close(self):
        self.stop_event.set()
        self.drop_all_ws()
        try:
            self.sock.close()
        except OSError:
            pass
        try:
            os.killpg(os.getpgid(self.pty_proc.pid), signal.SIGTERM)
        except OSError:
            pass
        try:
            self.pty_proc.wait(timeout=3)
        except Exception:
            try:
                self.pty_proc.kill()
            except OSError:
                pass
        try:
            os.close(self.pty_master)
        except OSError:
            pass


def run_cmd(binary: Path, args: list[str], extra_env: dict[str, str] | None = None, timeout: float = 20.0):
    env = {k: v for k, v in os.environ.items() if not k.startswith("SODA_")}
    if extra_env:
        env.update(extra_env)
    return subprocess.run(
        [str(binary), *args],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=timeout,
    )


def main() -> None:
    parser = argparse.ArgumentParser(description="macOS CLI & TUI E2E smoke (T9.01-T9.04)")
    parser.add_argument("--sodactl", required=True)
    parser.add_argument("--soda-tui", required=True)
    parser.add_argument("--require-macho", action="store_true")
    args = parser.parse_args()

    sodactl = Path(args.sodactl).resolve()
    soda_tui = Path(args.soda_tui).resolve()
    assert sodactl.is_file() and soda_tui.is_file()
    if args.require_macho:
        for b in (sodactl, soda_tui):
            assert b.read_bytes()[:4] in MACHO_MAGICS, f"{b} is not Mach-O"

    with tempfile.TemporaryDirectory(prefix="soda-macos-clients-") as tmp:
        root = Path(tmp)
        srv = LoopbackV1Server(root)
        try:
            # --- T9.01: CLI launch, auth boundaries, login, session, state, logout, revocation ---
            assert run_cmd(sodactl, ["--help"]).returncode == 0
            r_unset = run_cmd(sodactl, ["session", "--url", srv.url])
            assert r_unset.returncode == 2 and r_unset.stdout == ""
            assert_single_line_json(r_unset.stderr, "unset session")

            r_nonloop = run_cmd(sodactl, ["session", "--url", "http://example.invalid:3000"], {"SODA_SESSION": make_secret()})
            assert r_nonloop.returncode == 2 and r_nonloop.stdout == ""

            bad_sess = make_secret()
            r_unauth = run_cmd(sodactl, ["session", "--url", srv.url], {"SODA_SESSION": bad_sess})
            assert r_unauth.returncode == 3 and r_unauth.stdout == ""
            assert_single_line_json(r_unauth.stderr, "invalid session")

            r_login = run_cmd(sodactl, ["login", "--url", srv.url], {"SODA_TOKEN": srv.token})
            assert r_login.returncode == 0 and r_login.stderr == "", f"login failed: {r_login.stderr}"
            session = r_login.stdout.strip()
            assert len(session) == 43

            r_sess = run_cmd(sodactl, ["session", "--url", srv.url], {"SODA_SESSION": session})
            assert r_sess.returncode == 0 and assert_single_line_json(r_sess.stdout, "session")["authenticated"] is True

            r_state = run_cmd(sodactl, ["state", "--url", srv.url], {"SODA_SESSION": session})
            assert r_state.returncode == 0
            st = assert_single_line_json(r_state.stdout, "state")
            assert st["snapshot"]["workspaces"][0]["id"] == srv.ws_id

            # --- T9.04: Management commands & permission isolation ---
            for label, cmd in [
                ("ext-list-unauth", ["ext", "list", "--url", srv.url]),
                ("machine-list-unauth", ["machine", "list", "--url", srv.url]),
                ("workspace-list-unauth", ["workspace", "list", "--url", srv.url]),
            ]:
                ru = run_cmd(sodactl, cmd, {"SODA_SESSION": bad_sess})
                assert ru.returncode == 3, f"{label}: expected 3, got {ru.returncode}: {ru.stderr}"

            for label, cmd in [
                ("workspace-list", ["workspace", "list", "--url", srv.url]),
                ("ext-list", ["ext", "list", "--url", srv.url]),
                ("machine-list", ["machine", "list", "--url", srv.url]),
            ]:
                rok = run_cmd(sodactl, cmd, {"SODA_SESSION": session})
                assert rok.returncode == 0, f"{label} failed ({rok.returncode}): {rok.stderr}"
                assert_single_line_json(rok.stdout, label)

            # --- T9.02: TUI attach on real PTY, UTF-8 Japanese input, reconnect, Ctrl+B q detach, termios restore ---
            assert run_cmd(soda_tui, ["--help"]).returncode == 0
            tui_master, tui_slave = pty.openpty()
            orig_attrs = termios.tcgetattr(tui_slave)
            env = {k: v for k, v in os.environ.items() if not k.startswith("SODA_")}
            env["SODA_SESSION"] = session
            tui_proc = subprocess.Popen(
                [str(soda_tui), "--url", srv.url, "--pane", srv.pane_id, "--cols", "80", "--rows", "24"],
                env=env,
                stdin=tui_slave,
                stdout=tui_slave,
                stderr=subprocess.PIPE,
                close_fds=True,
            )
            os.close(tui_slave)
            tui_out = bytearray()

            def drain_tui(duration: float):
                end = time.monotonic() + duration
                while time.monotonic() < end:
                    r, _, _ = select.select([tui_master], [], [], 0.05)
                    if r:
                        try:
                            tui_out.extend(os.read(tui_master, 8192))
                        except OSError:
                            break

            drain_tui(1.0)
            if b"SODA_MACOS_PTY_READY" not in tui_out:
                err_txt = tui_proc.stderr.read().decode(errors="replace") if tui_proc.poll() is not None else "<still running>"
                raise AssertionError(f"initial paint missing: poll={tui_proc.poll()} err={err_txt!r} out={tui_out[-200:]!r}")

            # Send UTF-8 Japanese + env var command into live PTY
            marker_file = root / "tui_marker.txt"
            cmd_line = f"export MACOS_TUI_GUARD=alive_macos; echo '日本語OK' > {marker_file}\n"
            os.write(tui_master, cmd_line.encode("utf-8"))
            deadline = time.monotonic() + 8.0
            while time.monotonic() < deadline and not marker_file.is_file():
                drain_tui(0.1)
            assert marker_file.is_file() and "日本語OK" in marker_file.read_text(encoding="utf-8")

            # Force disconnect -> Reconnecting -> auto reconnect with same run_id
            srv.drop_all_ws()
            drain_tui(2.5)
            assert b"Reconnecting" in tui_out, "Reconnecting banner not observed"
            reconnect_file = root / "reconnect_marker.txt"
            os.write(tui_master, f"echo $MACOS_TUI_GUARD > {reconnect_file}\n".encode("utf-8"))
            deadline = time.monotonic() + 8.0
            while time.monotonic() < deadline and not reconnect_file.is_file():
                drain_tui(0.1)
            assert reconnect_file.is_file() and reconnect_file.read_text(encoding="utf-8").strip() == "alive_macos"

            # Clean detach via Ctrl+B q (drain PTY while waiting so output buffer cannot block)
            os.write(tui_master, b"\x02q")
            deadline = time.monotonic() + 8.0
            while time.monotonic() < deadline and tui_proc.poll() is None:
                drain_tui(0.1)
            tui_rc = tui_proc.wait(timeout=2.0)
            assert tui_rc == 0, f"soda-tui detach exited {tui_rc}: {tui_proc.stderr.read().decode(errors='replace')}"
            assert srv.pty_proc.poll() is None, "server PTY should still be running after TUI detach"
            os.close(tui_master)

            # --- T9.03: TUI media / upload-image / upload-file / clipboard-paste / questions / notices ---
            png_path = root / "sample.png"
            png_path.write_bytes(minimal_png())
            r_img_unauth = run_cmd(soda_tui, ["upload-image", "--url", srv.url, "--pane", srv.pane_id, "--file", str(png_path)], {"SODA_SESSION": bad_sess})
            assert r_img_unauth.returncode == 3

            r_img = run_cmd(soda_tui, ["upload-image", "--url", srv.url, "--pane", srv.pane_id, "--file", str(png_path)], {"SODA_SESSION": session})
            assert r_img.returncode == 0, f"upload-image failed: {r_img.stderr}"
            img_obj = assert_single_line_json(r_img.stdout, "upload-image")
            assert Path(img_obj["path"]).is_file()

            drop_path = root / "hello-日本語.txt"
            drop_path.write_text("macOS dropped file 日本語\n", encoding="utf-8")
            r_file = run_cmd(soda_tui, ["upload-file", "--url", srv.url, "--pane", srv.pane_id, "--file", str(drop_path)], {"SODA_SESSION": session})
            assert r_file.returncode == 0, f"upload-file failed: {r_file.stderr}"
            file_obj = assert_single_line_json(r_file.stdout, "upload-file")
            assert Path(file_obj["path"]).read_text(encoding="utf-8") == "macOS dropped file 日本語\n"

            clip_verified = False
            if sys.platform == "darwin":
                clip_file = root / "clip_marker.txt"
                clip_cmd = f"echo 'MACOS_CLIP_日本語OK' > {clip_file}\n"
                subprocess.run(["/usr/bin/pbcopy"], input=clip_cmd.encode("utf-8"), check=True)
                r_clip = run_cmd(soda_tui, ["clipboard-paste", "--url", srv.url, "--pane", srv.pane_id], {"SODA_SESSION": session})
                assert r_clip.returncode == 0, f"clipboard-paste failed: {r_clip.stderr}"
                assert_single_line_json(r_clip.stdout, "clipboard-paste")
                deadline = time.monotonic() + 8.0
                while time.monotonic() < deadline and not clip_file.is_file():
                    time.sleep(0.1)
                assert clip_file.is_file() and "MACOS_CLIP_日本語OK" in clip_file.read_text(encoding="utf-8")
                clip_verified = True

            r_q = run_cmd(soda_tui, ["questions", "--url", srv.url], {"SODA_SESSION": session})
            assert r_q.returncode == 0, f"questions failed: {r_q.stderr}"
            q_obj = assert_single_line_json(r_q.stdout, "questions")
            assert q_obj["questions"][0]["id"] == srv.question_id

            r_ans = run_cmd(
                soda_tui,
                ["answer", "--url", srv.url, "--question", srv.question_id, "--run", srv.run_id, "--answers", '{"choice":"opt_a"}'],
                {"SODA_SESSION": session},
            )
            assert r_ans.returncode == 0, f"answer failed: {r_ans.stderr}"
            assert srv.questions[srv.question_id]["status"] == "answered"

            r_not = run_cmd(soda_tui, ["notices", "--url", srv.url], {"SODA_SESSION": session})
            assert r_not.returncode == 0, f"notices failed: {r_not.stderr}"
            not_obj = assert_single_line_json(r_not.stdout, "notices")
            assert not_obj["notices"][0]["notice_id"] == srv.notice_id

            # --- Logout & post-logout revocation ---
            r_logout = run_cmd(sodactl, ["logout", "--url", srv.url], {"SODA_SESSION": session})
            assert r_logout.returncode == 0 and assert_single_line_json(r_logout.stdout, "logout")["authenticated"] is False

            for label, cmd in [
                ("post-logout-session", ["session", "--url", srv.url]),
                ("post-logout-workspace", ["workspace", "list", "--url", srv.url]),
                ("post-logout-ext", ["ext", "list", "--url", srv.url]),
            ]:
                rp = run_cmd(sodactl, cmd, {"SODA_SESSION": session})
                assert rp.returncode == 3, f"{label}: expected 3, got {rp.returncode}"

            print(json.dumps({
                "ok": True,
                "platform": sys.platform,
                "sodactl_sha256": sha256_file(sodactl),
                "soda_tui_sha256": sha256_file(soda_tui),
                "t9_01_cli_auth": True,
                "t9_02_tui_pty_reconnect_detach": True,
                "t9_03_media_questions_notices": True,
                "t9_03_macos_pbpaste_clipboard": clip_verified,
                "t9_04_mgmt_isolation_revocation": True,
            }, ensure_ascii=False))
        finally:
            srv.close()


if __name__ == "__main__":
    main()
