#!/usr/bin/env python3
"""Real Windows 11 native `soda-tui.exe` smoke verification (T9.02.windows).

Verifies:
1. CLI & auth exit boundaries (0 / 2 / 3) on Windows 11 `soda-tui.exe` (PE MZ + SHA-256).
2. Normal terminal attach, paint, and UTF-8 Japanese + shell input through a controllable
   loopback TCP proxy into an isolated `soda serve` bash PTY.
3. Forced TCP disconnect -> `"Reconnecting"` screen -> automatic same-`run_id` reconnect
   preserving the shell environment variable (`WIN_TUI_GUARD=alive_tui`).
4. Clean detach via `Ctrl+B q` (`0x02 0x71`) -> exit 0 while server PTY keeps running with
   the same `run_id`.
"""

import argparse
import json
import os
from pathlib import Path
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
from urllib.parse import urlparse

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

from smoke_windows_cli import assert_single_line_json, start_soda, stop_soda
from smoke_windows_desktop_webview import http_json, run_cmd_echo, sha256_file, wslpath


class TcpDisconnectProxy:
    """Loopback TCP forwarder that can forcefully drop all active connections on demand."""

    def __init__(self, target_host: str, target_port: int):
        self.target_host = target_host
        self.target_port = target_port
        self._lock = threading.Lock()
        self._active: list[tuple[socket.socket, socket.socket]] = []
        self._stop = threading.Event()
        self.accepted_count = 0
        self._server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self._server.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self._server.bind(("127.0.0.1", 0))
        self.port = self._server.getsockname()[1]
        self._server.listen(16)
        self._server.settimeout(0.2)
        self._thread = threading.Thread(target=self._accept_loop, daemon=True)
        self._thread.start()

    def _accept_loop(self) -> None:
        while not self._stop.is_set():
            try:
                client, _ = self._server.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            try:
                upstream = socket.create_connection((self.target_host, self.target_port), timeout=5.0)
            except OSError:
                client.close()
                continue
            client.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            upstream.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            pair = (client, upstream)
            with self._lock:
                self.accepted_count += 1
                self._active.append(pair)
            threading.Thread(target=self._pipe_client_to_upstream, args=(client, upstream, pair), daemon=True).start()
            threading.Thread(target=self._pipe, args=(upstream, client, pair), daemon=True).start()

    def _pipe_client_to_upstream(
        self, src: socket.socket, dst: socket.socket, pair: tuple[socket.socket, socket.socket]
    ) -> None:
        # Rewrite loopback Host/Origin port in the initial HTTP/WebSocket handshake header
        # so soda serve's same-origin loopback check accepts traffic forwarded via this proxy.
        from_host = f"127.0.0.1:{self.port}".encode("ascii")
        to_host = f"{self.target_host}:{self.target_port}".encode("ascii")
        buf = bytearray()
        header_done = False
        try:
            while not header_done:
                data = src.recv(16384)
                if not data:
                    return
                buf.extend(data)
                idx = buf.find(b"\r\n\r\n")
                if idx != -1:
                    head = bytes(buf[: idx + 4]).replace(from_host, to_host)
                    tail = bytes(buf[idx + 4 :])
                    dst.sendall(head + tail)
                    header_done = True
                elif len(buf) > 65536:
                    dst.sendall(bytes(buf))
                    header_done = True
            while True:
                data = src.recv(16384)
                if not data:
                    break
                dst.sendall(data)
        except OSError:
            pass
        finally:
            self._close_pair(pair)

    def _close_pair(self, pair: tuple[socket.socket, socket.socket]) -> None:
        for s in pair:
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            try:
                s.close()
            except OSError:
                pass
        with self._lock:
            if pair in self._active:
                self._active.remove(pair)

    def _pipe(self, src: socket.socket, dst: socket.socket, pair: tuple[socket.socket, socket.socket]) -> None:
        try:
            while True:
                data = src.recv(16384)
                if not data:
                    break
                dst.sendall(data)
        except OSError:
            pass
        finally:
            self._close_pair(pair)

    def drop_all(self) -> int:
        with self._lock:
            pairs = list(self._active)
            self._active.clear()
        linger = struct.pack("ii", 1, 0)
        for client, upstream in pairs:
            for s in (client, upstream):
                try:
                    s.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, linger)
                except OSError:
                    pass
                try:
                    s.shutdown(socket.SHUT_RDWR)
                except OSError:
                    pass
                try:
                    s.close()
                except OSError:
                    pass
        return len(pairs)

    def close(self) -> None:
        self._stop.set()
        self.drop_all()
        try:
            self._server.close()
        except OSError:
            pass
        self._thread.join(timeout=2.0)


def win_env(secret_env: dict[str, str] | None = None) -> dict[str, str]:
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith("SODA_") and k != "WSLENV"
    }
    if secret_env:
        wslenv_keys = []
        for k, v in secret_env.items():
            env[k] = v
            wslenv_keys.append(f"{k}/w")
        env["WSLENV"] = ":".join(wslenv_keys)
    return env


def run_tui_once(exe_wsl: Path, args: list[str], secret_env: dict[str, str] | None = None):
    return subprocess.run(
        [str(exe_wsl), *args],
        env=win_env(secret_env),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=20,
    )


def run_linux_sodactl(sodactl_bin: Path, args: list[str], secret_env: dict[str, str] | None = None):
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith("SODA_") and k not in ("DISPLAY", "WAYLAND_DISPLAY")
    }
    if secret_env:
        env.update(secret_env)
    return subprocess.run(
        [str(sodactl_bin), *args],
        env=env,
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=20,
    )


def wait_for_condition(pred, timeout: float, message: str, interval: float = 0.1):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        val = pred()
        if val:
            return val
        time.sleep(interval)
    raise AssertionError(message)


def main() -> None:
    parser = argparse.ArgumentParser(description="Real Windows 11 soda-tui.exe smoke test (T9.02.windows)")
    parser.add_argument("--soda", default=str(REPO_ROOT / "target" / "release" / "soda"))
    parser.add_argument("--sodactl", default=str(REPO_ROOT / "target" / "release" / "sodactl"))
    parser.add_argument("--exe", default="", help="Path to Windows soda-tui.exe (WSL path)")
    args = parser.parse_args()

    os.umask(0o077)
    win_temp_win = run_cmd_echo("TEMP")
    win_temp_wsl = Path(wslpath(win_temp_win, to_windows=False))
    exe_wsl = Path(args.exe) if args.exe else (win_temp_wsl / "soda-win-target" / "release" / "soda-tui.exe")
    exe_wsl = exe_wsl.resolve(strict=True)
    header = exe_wsl.read_bytes()[:2]
    assert header == b"MZ", f"expected PE MZ header for {exe_wsl}, got {header!r}"
    exe_sha = sha256_file(exe_wsl)

    soda_bin = Path(args.soda).resolve(strict=True)
    sodactl_bin = Path(args.sodactl).resolve(strict=True)

    soda_proc = None
    proxy = None
    tui_proc = None
    try:
        with tempfile.TemporaryDirectory(prefix="soda-win-tui-smoke-") as tmp:
            root = Path(tmp)
            os.chmod(root, 0o700)
            state_dir = root / "state"
            home_dir = root / "home"
            work_dir = root / "work"
            for d in (state_dir, home_dir, work_dir):
                d.mkdir(mode=0o700)

            soda_proc, url, token = start_soda(soda_bin, state_dir, home_dir)
            r_login = run_linux_sodactl(sodactl_bin, ["login", "--url", url], {"SODA_TOKEN": token})
            assert r_login.returncode == 0 and not r_login.stderr.strip(), r_login
            session = r_login.stdout.strip()
            assert len(session) == 43, session

            r_ws = run_linux_sodactl(
                sodactl_bin,
                ["workspace", "create", "--cwd", str(work_dir), "--shell", "/bin/bash", "--url", url],
                {"SODA_SESSION": session},
            )
            assert r_ws.returncode == 0, r_ws
            ws_obj = assert_single_line_json(r_ws.stdout, "workspace create")
            pane_id = ws_obj["pane_id"]

            code_st, st_init, _ = http_json(
                f"{url}/api/v1/panes/{pane_id}/status",
                headers={"Cookie": f"soda_rust_session={session}"},
            )
            assert code_st == 200 and st_init.get("status") == "running" and st_init.get("run_id"), st_init
            initial_run_id = st_init["run_id"]

            parsed = urlparse(url)
            assert parsed.hostname and parsed.port, url
            proxy = TcpDisconnectProxy(parsed.hostname, parsed.port)
            proxy_url = f"http://127.0.0.1:{proxy.port}"

            # 1. CLI & auth boundaries
            r_help = run_tui_once(exe_wsl, ["--help"])
            assert r_help.returncode == 0 and "Usage: soda-tui" in r_help.stdout, r_help

            r_missing = run_tui_once(exe_wsl, [])
            assert r_missing.returncode == 2, r_missing

            r_nonloop = run_tui_once(
                exe_wsl,
                ["--url", "http://example.invalid:3000", "--pane", pane_id],
                {"SODA_SESSION": session},
            )
            assert r_nonloop.returncode == 2, r_nonloop

            r_bad_uuid = run_tui_once(
                exe_wsl,
                ["--url", proxy_url, "--pane", "not-a-uuid"],
                {"SODA_SESSION": session},
            )
            assert r_bad_uuid.returncode == 2, r_bad_uuid

            r_no_sess = run_tui_once(exe_wsl, ["--url", proxy_url, "--pane", pane_id])
            assert r_no_sess.returncode == 2, r_no_sess

            r_unauth = run_tui_once(
                exe_wsl,
                ["--url", proxy_url, "--pane", pane_id],
                {"SODA_SESSION": "A" * 43},
            )
            assert r_unauth.returncode == 3, r_unauth

            # 2. Attach live Windows soda-tui.exe through proxy
            tui_proc = subprocess.Popen(
                [
                    str(exe_wsl),
                    "--url",
                    proxy_url,
                    "--pane",
                    pane_id,
                    "--cols",
                    "120",
                    "--rows",
                    "36",
                ],
                env=win_env({"SODA_SESSION": session}),
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )
            assert tui_proc.stdin and tui_proc.stdout and tui_proc.stderr

            out_lock = threading.Lock()
            out_buf = bytearray()
            err_buf = bytearray()

            def drain(stream, target: bytearray) -> None:
                fd = stream.fileno()
                while True:
                    chunk = os.read(fd, 4096)
                    if not chunk:
                        break
                    with out_lock:
                        target.extend(chunk)

            t_out = threading.Thread(target=drain, args=(tui_proc.stdout, out_buf), daemon=True)
            t_err = threading.Thread(target=drain, args=(tui_proc.stderr, err_buf), daemon=True)
            t_out.start()
            t_err.start()

            def stdout_snapshot() -> bytes:
                with out_lock:
                    return bytes(out_buf)

            def stderr_snapshot() -> bytes:
                with out_lock:
                    return bytes(err_buf)

            wait_for_condition(
                lambda: len(stdout_snapshot()) > 0,
                15.0,
                f"soda-tui.exe produced no initial paint; rc={tui_proc.poll()}, err={stderr_snapshot()!r}",
            )
            # Small settle so initial terminal frame ack completes before first command.
            time.sleep(0.3)

            out1 = work_dir / "tui_out1.txt"
            cmd1 = f"export WIN_TUI_GUARD=alive_tui; printf 'WIN_TUI_日本語確認\\n' > {out1}\n"
            tui_proc.stdin.write(cmd1.encode("utf-8"))
            tui_proc.stdin.flush()

            wait_for_condition(
                lambda: out1.exists() and out1.read_text(encoding="utf-8") == "WIN_TUI_日本語確認\n",
                15.0,
                f"out1 did not receive UTF-8 Japanese output; rc={tui_proc.poll()}, err={stderr_snapshot()!r}",
            )
            out1_text = out1.read_text(encoding="utf-8").strip()

            # 3. Force TCP disconnect -> observe Reconnecting -> automatic same-run_id reconnect
            pre_len = len(stdout_snapshot())
            pre_conns = proxy.accepted_count
            dropped = proxy.drop_all()
            assert dropped >= 1, f"expected >=1 active proxy connection to drop, got {dropped}"

            wait_for_condition(
                lambda: b"Reconnecting" in stdout_snapshot()[pre_len:],
                10.0,
                f"Reconnecting banner not observed after TCP drop; rc={tui_proc.poll()}, err={stderr_snapshot()!r}",
            )
            reconn_pos = stdout_snapshot().find(b"Reconnecting", pre_len)
            wait_for_condition(
                lambda: proxy.accepted_count > pre_conns and len(stdout_snapshot()) > reconn_pos + 64,
                15.0,
                f"soda-tui.exe did not reconnect after TCP drop; conns={proxy.accepted_count}, rc={tui_proc.poll()}, err={stderr_snapshot()!r}",
            )
            time.sleep(0.3)

            out2 = work_dir / "tui_out2.txt"
            cmd2 = f"printf 'WIN_TUI_RECONN:%s\\n' \"$WIN_TUI_GUARD\" > {out2}\n"
            tui_proc.stdin.write(cmd2.encode("utf-8"))
            tui_proc.stdin.flush()

            wait_for_condition(
                lambda: out2.exists() and out2.read_text(encoding="utf-8") == "WIN_TUI_RECONN:alive_tui\n",
                15.0,
                f"out2 did not confirm same-run_id env preservation; rc={tui_proc.poll()}, err={stderr_snapshot()!r}",
            )
            out2_text = out2.read_text(encoding="utf-8").strip()

            # 4. Clean detach with Ctrl+B q (0x02 0x71)
            tui_proc.stdin.write(b"\x02q")
            tui_proc.stdin.flush()
            detach_rc = tui_proc.wait(timeout=15)
            t_out.join(timeout=2.0)
            t_err.join(timeout=2.0)
            assert detach_rc == 0, f"expected exit 0 on Ctrl+B q detach, got {detach_rc}; err={stderr_snapshot()!r}"

            code_after, st_after, _ = http_json(
                f"{url}/api/v1/panes/{pane_id}/status",
                headers={"Cookie": f"soda_rust_session={session}"},
            )
            assert code_after == 200 and st_after.get("status") == "running" and st_after.get("run_id") == initial_run_id, st_after

            summary = {
                "ok": True,
                "exe_path": str(exe_wsl),
                "exe_sha256": exe_sha,
                "pe_header": header.decode("ascii"),
                "boundary_rcs": {
                    "help": r_help.returncode,
                    "missing_args": r_missing.returncode,
                    "non_loopback": r_nonloop.returncode,
                    "invalid_uuid": r_bad_uuid.returncode,
                    "missing_session": r_no_sess.returncode,
                    "invalid_session": r_unauth.returncode,
                },
                "out1": out1_text,
                "dropped_connections": dropped,
                "reconnect_banner_seen": True,
                "accepted_connections": proxy.accepted_count,
                "out2": out2_text,
                "detach_rc": detach_rc,
                "run_id_preserved": st_after["run_id"] == initial_run_id,
            }
            print(json.dumps(summary, ensure_ascii=False, indent=2))
    finally:
        if tui_proc is not None and tui_proc.poll() is None:
            tui_proc.kill()
            tui_proc.wait(timeout=5)
        if proxy is not None:
            proxy.close()
        if soda_proc is not None:
            stop_soda(soda_proc)


if __name__ == "__main__":
    main()
