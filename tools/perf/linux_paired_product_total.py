#!/usr/bin/env python3
"""Paired WSL2 formal performance runner for T11.02.wsl-full.

Supports three scenarios using existing sample_linux.py and protocol.py:
  - desktop-standby : AC4 (targetGroup=native-desktop, paneCount=0, webviewOpen=false, 3 reps x 2 sides)
  - idle            : AC2 (targetGroup=product-total, panes 1/9/32, 3 reps x 2 sides = 18 trials)
  - load            : AC3 (targetGroup=product-total, panes 1/9/32, 1MiB @ 64KiB/s + TUI & browser drain)
"""
from __future__ import annotations

import argparse
from contextlib import ExitStack, contextmanager
from hashlib import sha256
import fcntl
import http.client
import json
import os
from pathlib import Path
import pty
import re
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
import urllib.parse

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tools/perf"))
sys.path.insert(0, str(REPO / "scripts"))

from linux_paired_idle import SIDES, canonical_hash, host_metadata, observations  # noqa: E402
from linux_tab_idle import artifact_digest, schedule_errors, summarize, utc_now  # noqa: E402
from native_ws import WebSocket  # noqa: E402
from node_reference_artifact import identify  # noqa: E402
from protocol import validate  # noqa: E402
from sample_linux import collect  # noqa: E402
import smoke_machine_ssh as ssh_smoke  # noqa: E402
from smoke_terminal_tab import edit as edit_workspace  # noqa: E402

EXT_MARKER = "soda-perf-ext.mjs"
PANE_FIXTURE_MARKER = "soda-perf-pane-fixture.py"
REQUIRED_ROLES = {
    "native-desktop": {"desktop"},
    "product-total": {"server", "tui", "extension-node", "web-browser", "desktop"},
}


def read_proc_info(pid: int) -> tuple[int, int, str, str] | None:
    """Return (ppid, starttime, comm, cmdline) for pid, or None if gone/zombie."""
    base = Path(f"/proc/{pid}")
    try:
        stat = (base / "stat").read_text()
        rp = stat.rfind(")")
        comm = stat[stat.find("(") + 1 : rp]
        fields = stat[rp + 2 :].split()
        if fields[0] == "Z":
            return None
        ppid = int(fields[1])
        starttime = int(fields[19])
        cmdline = (base / "cmdline").read_bytes().replace(b"\x00", b" ").decode("utf-8", errors="replace").strip()
        return ppid, starttime, comm, cmdline
    except OSError:
        return None


def snapshot_proc_table() -> dict[int, tuple[int, int, str, str]]:
    table: dict[int, tuple[int, int, str, str]] = {}
    for entry in Path("/proc").iterdir():
        if not entry.name.isdigit():
            continue
        pid = int(entry.name)
        info = read_proc_info(pid)
        if info is not None:
            table[pid] = info
    return table


def descendants_from_table(table: dict[int, tuple[int, int, str, str]], root_pid: int) -> list[int]:
    children: dict[int, list[int]] = {}
    for pid, (ppid, _, _, _) in table.items():
        children.setdefault(ppid, []).append(pid)
    out: list[int] = []
    seen = {root_pid}
    stack = [root_pid]
    while stack:
        p = stack.pop(0)
        if p in table:
            out.append(p)
        for c in children.get(p, []):
            if c not in seen:
                seen.add(c)
                stack.append(c)
    return out


def classify_process_group(
    roots: dict[str, int],
    *,
    target_group: str,
    table: dict[int, tuple[int, int, str, str]] | None = None,
) -> tuple[dict[int, tuple[int, str]], list[str]]:
    """Classify all processes under roots into protocol.py roles.

    Returns:
      - mapping pid -> (starttime, role)
      - list of error messages (empty when valid: all required roles present, no unclassified server children)
    """
    if table is None:
        table = snapshot_proc_table()
    errors: list[str] = []
    assigned: dict[int, tuple[int, str]] = {}

    for root_role in ("desktop", "web-browser", "tui"):
        rpid = roots.get(root_role)
        if rpid is None:
            continue
        if rpid not in table:
            errors.append(f"root {root_role} pid {rpid} not alive")
            continue
        for pid in descendants_from_table(table, rpid):
            _, st, _, _ = table[pid]
            assigned[pid] = (st, root_role)

    spid = roots.get("server")
    if spid is not None:
        if spid not in table:
            errors.append(f"root server pid {spid} not alive")
        else:
            for pid in descendants_from_table(table, spid):
                if pid in assigned:
                    continue
                _, st, comm, cmdline = table[pid]
                if pid == spid:
                    assigned[pid] = (st, "server")
                elif EXT_MARKER in cmdline:
                    assigned[pid] = (st, "extension-node")
                elif "worker.py" in cmdline or "resident.py" in cmdline:
                    assigned[pid] = (st, "voice-python")
                elif PANE_FIXTURE_MARKER in cmdline or comm in ("sh", "dash", "bash"):
                    # Synthetic blocking pane shell is the test fixture workload, not a measured product daemon.
                    continue
                elif "pty-helper" in cmdline or comm == "pty-helper":
                    assigned[pid] = (st, "pty-helper")
                else:
                    errors.append(f"unclassified child under server: pid={pid} comm={comm} cmdline={cmdline[:120]}")

    present_roles = {role for _, role in assigned.values()}
    missing = REQUIRED_ROLES[target_group] - present_roles
    if missing:
        errors.append(f"missing required roles: {sorted(missing)}")
    return assigned, errors


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def write_synthetic_extension(root: Path, node_bin: str) -> tuple[Path, Path]:
    ext_script = root / EXT_MARKER
    ready_file = root / "ext-ready.pid"
    ext_script.write_text(
        f"import {{ writeFileSync }} from 'node:fs';\n"
        f"writeFileSync({json.dumps(str(ready_file))}, String(process.pid));\n"
        f"process.stdin.on('end', () => process.exit(0));\n"
        f"process.stdin.resume();\n",
        encoding="utf-8",
    )
    ext_script.chmod(0o700)
    return ext_script, ready_file


def write_pane_fixture(root: Path, trigger_path: Path, receipt_path: Path) -> Path:
    script = root / PANE_FIXTURE_MARKER
    script.write_text(
        f"""#!/usr/bin/python3
import json, os, pathlib, sys, time

trigger = pathlib.Path({str(trigger_path)!r})
receipt = pathlib.Path({str(receipt_path)!r})
is_pane0 = os.path.basename(os.getcwd()) in ("work", "pane-00", "pane-01")
sys.stdout.write("PANE_READY\\r\\n")
sys.stdout.flush()
fired = False
while True:
    if not fired and trigger.is_file():
        fired = True
        try:
            spec = json.loads(trigger.read_text(encoding="utf-8"))
            if spec.get("cwd") == os.getcwd() or spec.get("any"):
                corpus = pathlib.Path(spec["corpus"]).read_bytes()
                rate = int(spec["rate"])
                marker = spec["marker"]
                t0 = time.monotonic()
                t0_ns = time.monotonic_ns()
                sent = 0
                chunk = 4096
                while sent < len(corpus):
                    part = corpus[sent : sent + chunk]
                    os.write(1, part)
                    sent += len(part)
                    target = t0 + (sent / rate)
                    rem = target - time.monotonic()
                    if rem > 0:
                        time.sleep(rem)
                os.write(1, f"\\r\\n\\x1b[2J\\x1b[H{{marker}}\\r\\n".encode("utf-8"))
                t1_ns = time.monotonic_ns()
                receipt.write_text(json.dumps({{"inputStartNs": t0_ns, "inputEndNs": t1_ns, "bytes": sent}}), encoding="utf-8")
        except Exception as exc:
            receipt.write_text(json.dumps({{"error": str(exc)}}), encoding="utf-8")
    time.sleep(0.05)
""",
        encoding="utf-8",
    )
    script.chmod(0o755)
    return script


def wait_http_200(url: str, timeout: float = 25.0) -> bytes:
    parsed = urllib.parse.urlparse(url)
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            conn = http.client.HTTPConnection(parsed.hostname or "127.0.0.1", parsed.port or 80, timeout=3)
            conn.request("GET", parsed.path or "/")
            resp = conn.getresponse()
            body = resp.read()
            conn.close()
            if resp.status == 200:
                return body
        except OSError:
            pass
        time.sleep(0.2)
    raise TimeoutError(f"timed out waiting for HTTP 200 from {url}")


def terminate_tree(proc: subprocess.Popen, timeout: float = 5.0) -> None:
    if proc.poll() is not None:
        return
    try:
        table = snapshot_proc_table()
        pids = descendants_from_table(table, proc.pid)
    except Exception:  # noqa: BLE001
        pids = [proc.pid]
    try:
        proc.terminate()
    except OSError:
        pass
    try:
        proc.wait(timeout=timeout)
    except subprocess.TimeoutExpired:
        for p in pids:
            try:
                os.kill(p, signal.SIGKILL)
            except OSError:
                pass
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            pass


@contextmanager
def launch_desktop_standby(side: str, args, root: Path):
    env = {
        "HOME": str(root / "home"),
        "XDG_CONFIG_HOME": str(root / "cfg"),
        "XDG_STATE_HOME": str(root / "xdg-state"),
        "XDG_CACHE_HOME": str(root / "cache"),
        "TMPDIR": str(root),
        "PATH": "/usr/bin:/bin",
        "LANG": "C.UTF-8",
        "DISPLAY": ":0",
        "GDK_BACKEND": "x11",
    }
    for sub in ("home", "cfg", "xdg-state", "cache"):
        (root / sub).mkdir(parents=True, exist_ok=True)
    if side == "candidate":
        cmd = [str(args.assistant_bin), "portrait"]
    else:
        electron = args.node_source / "packages/desktop-assistant/node_modules/electron/dist/electron"
        app_dir = args.node_source / "packages/desktop-assistant"
        cmd = [str(electron), "--no-sandbox", str(app_dir)]
    proc = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(4.0)
        if proc.poll() is not None:
            raise RuntimeError(f"{side} desktop exited early ({proc.returncode})")
        yield {"desktop": proc.pid}
    finally:
        terminate_tree(proc)


@contextmanager
def launch_product_total(side: str, panes: int, args, root: Path, settings: dict):
    """Launch full product (server, TUI, extension-node, voice-python, web-browser, desktop)."""
    with ExitStack() as stack:
        state_dir = root / "state"
        work_dir = root / "work"
        state_dir.mkdir(mode=0o700)
        work_dir.mkdir(mode=0o700)
        for sub in ("home", "cfg", "xdg-state", "cache"):
            (root / sub).mkdir(mode=0o700)

        node_bin = str(args.node_bin.resolve(strict=True))
        ext_script, ext_ready = write_synthetic_extension(root, node_bin)
        load_trigger = root / "load-trigger.json"
        load_receipt = root / "load-receipt.json"
        pane_script = write_pane_fixture(root, load_trigger, load_receipt)

        voice_root = Path(os.environ["HOME"]) / ".local/share/sodashitsu/voice-core"
        voice_python = "/usr/bin/python3"
        voice_python_path = str(voice_root / "python")
        voice_runtime_dir = str(voice_root / "runtime")
        voice_data_dir = root / "voice-data"
        voice_data_dir.mkdir(mode=0o700)

        base_env = {
            "HOME": str(root / "home"),
            "XDG_CONFIG_HOME": str(root / "cfg"),
            "XDG_STATE_HOME": str(root / "xdg-state"),
            "XDG_CACHE_HOME": str(root / "cache"),
            "TMPDIR": str(root),
            "PATH": f"{Path(node_bin).parent}:/usr/bin:/bin",
            "SHELL": str(pane_script),
            "LANG": "C.UTF-8",
            "TERM": "xterm-256color",
            "DISPLAY": ":0",
            "GDK_BACKEND": "x11",
        }

        if side == "candidate":
            ext_cfg = {
                "schema_version": 1,
                "extensions": [
                    {
                        "id": "perf-ext",
                        "execution": {
                            "kind": "javascript",
                            "script": str(ext_script),
                            "args": [],
                            "node": node_bin,
                        },
                    }
                ],
            }
            ext_path = state_dir / "extensions.json"
            ext_path.write_text(json.dumps(ext_cfg) + "\n", encoding="utf-8")
            ext_path.chmod(0o600)

            # D1: Rust voice speakers one-shot before warmup
            vr = subprocess.run(
                [
                    str(args.soda_bin),
                    "voice",
                    "speakers",
                    "--python",
                    voice_python,
                    "--python-path",
                    voice_python_path,
                    "--assets-dir",
                    str(REPO / "crates/server/assets/voice-core"),
                    "--runtime-dir",
                    voice_runtime_dir,
                    "--data-dir",
                    str(voice_data_dir),
                    "--core-version",
                    "0.17.1",
                ],
                env=base_env,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                timeout=30,
                check=True,
            )
            speakers = json.loads(vr.stdout)
            assert isinstance(speakers, list) and len(speakers) > 0, "empty Rust voice speakers"

            ssh_smoke.binary = str(args.soda_bin)
            srv, url, token = stack.enter_context(ssh_smoke.server(state_dir, base_env, work_dir))
            server_pid = srv.pid
            code, hdrs, _ = ssh_smoke.http(url, "POST", "/api/v1/login", {"token": token})
            assert code == 200
            cookie = hdrs["set-cookie"].split(";")[0]
            session = cookie.split("=", 1)[1]

            # Create panes in Tab 1 using the exact same binary-tree split as node_reference_layout.mjs
            c, _, w = ssh_smoke.http(
                url, "POST", "/api/v1/workspaces", {"cwd": str(work_dir), "shell": str(pane_script)}, cookie
            )
            assert c == 201, (c, w)
            ws_id = w["workspace_id"]
            first_tab_id = w["tab_id"]
            pane_ids: list[str] = [w["pane_id"]]
            extra_pane_dirs = root / "rust-panes"
            extra_pane_dirs.mkdir(mode=0o700)

            def split_rust(pane: str, remaining: int, direction: str) -> None:
                if remaining == 1:
                    return
                first_count = remaining // 2
                folder = extra_pane_dirs / f"p{panes:02d}{len(pane_ids):02d}"
                folder.mkdir(mode=0o700)
                res = edit_workspace(
                    url,
                    cookie,
                    {
                        "op": "split_pane",
                        "pane_id": pane,
                        "direction": direction,
                        "ratio": first_count / remaining,
                        "cwd": str(folder),
                        "shell": str(pane_script),
                    },
                )
                partner = res["pane_id"]
                pane_ids.append(partner)
                opposite = "down" if direction == "right" else "right"
                split_rust(pane, first_count, opposite)
                split_rust(partner, remaining - first_count, opposite)

            split_rust(pane_ids[0], panes, "right")
            run_ids: list[str] = []
            for pid in pane_ids:
                c2, _, pst = ssh_smoke.http(url, "GET", f"/api/v1/panes/{pid}/status", cookie=cookie)
                assert c2 == 200 and pst["status"] == "running"
                run_ids.append(pst["run_id"])

            # Launch Rust TUI in a real outer PTY (132x43, controlling tty)
            master_fd, slave_fd = pty.openpty()
            stack.callback(os.close, master_fd)
            winsz = struct.pack("HHHH", settings["rows"], settings["columns"], 0, 0)
            fcntl.ioctl(slave_fd, termios.TIOCSWINSZ, winsz)
            tui_env = dict(base_env, SODA_SESSION=session)

            def setup_ctty():
                os.setsid()
                fcntl.ioctl(slave_fd, termios.TIOCSCTTY, 0)

            tui_proc = subprocess.Popen(
                [str(args.soda_bin), "tui", "--input", "--url", url, "--tab", first_tab_id],
                stdin=slave_fd,
                stdout=slave_fd,
                stderr=slave_fd,
                env=tui_env,
                preexec_fn=setup_ctty,
            )
            os.close(slave_fd)
            stack.callback(terminate_tree, tui_proc)
            tui_pid = tui_proc.pid
            # Keep outer PTY drained in background thread so TUI never blocks on stdout
            stop_drain = threading.Event()
            tui_buf = bytearray()
            tui_lock = threading.Lock()

            def drain_outer():
                while not stop_drain.is_set():
                    r, _, _ = select.select([master_fd], [], [], 0.1)
                    if r:
                        try:
                            data = os.read(master_fd, 65536)
                            if not data:
                                break
                            with tui_lock:
                                tui_buf.extend(data)
                                if len(tui_buf) > 512 * 1024:
                                    del tui_buf[: len(tui_buf) - 256 * 1024]
                        except OSError:
                            break

            t_drain = threading.Thread(target=drain_outer, daemon=True)
            t_drain.start()
            stack.callback(lambda: (stop_drain.set(), t_drain.join(timeout=2)))

            # Keep size-controller WS connected and resize all panes to 132x43 via HTTP
            size_ws = WebSocket(url, session)

            def safe_close_ws():
                try:
                    size_ws.close()
                except Exception:  # noqa: BLE001
                    pass

            stack.callback(safe_close_ws)
            geom = {"cols": settings["columns"], "rows": settings["rows"], "pixel_width": 0, "pixel_height": 0}
            for pid, rid in zip(pane_ids, run_ids):
                hdr = {"Soda-Connection-Id": size_ws.connection, "Soda-Run-Id": rid}
                rc, _, _ = ssh_smoke.http(url, "POST", f"/api/v1/panes/{pid}/resize", geom, cookie, extra_headers=hdr)
                assert rc == 200, (rc, pid)

            # Wait for synthetic extension to start
            deadline = time.monotonic() + 20.0
            while time.monotonic() < deadline and not ext_ready.is_file():
                time.sleep(0.2)
            assert ext_ready.is_file(), "Rust extension-node did not start"

            desktop_roots = stack.enter_context(launch_desktop_standby("candidate", args, root / "desktop"))
        else:
            # Node 176b2025 reference server + TUI + extension + resident voice-core + desktop Electron
            voice_port = free_port()
            ext_cfg = {"extensions": [{"id": "perf-ext", "command": f'"{node_bin}" "{ext_script}"'}]}
            ext_path = state_dir / "extensions.json"
            ext_path.write_text(json.dumps(ext_cfg) + "\n", encoding="utf-8")
            ext_path.chmod(0o600)

            voice_cfg = {
                "enabled": True,
                "transport": "http",
                "port": voice_port,
                "python": voice_python,
                "pythonPath": voice_python_path,
                "runtimeDir": voice_runtime_dir,
                "dataDir": str(voice_data_dir),
                "threads": 2,
                "accelerationMode": "CPU",
            }
            vpath = state_dir / "voice-core.json"
            vpath.write_text(json.dumps(voice_cfg) + "\n", encoding="utf-8")
            vpath.chmod(0o600)

            srv_port = free_port()
            node_entry = args.node_source / "packages/server/dist/main.js"
            srv_log = root / "node-server.log"
            srv_fh = srv_log.open("wb")
            stack.callback(srv_fh.close)
            srv_proc = subprocess.Popen(
                [node_bin, str(node_entry), "serve", "--state-dir", str(state_dir), "--port", str(srv_port), "--host", "127.0.0.1"],
                env=base_env,
                cwd=str(work_dir),
                stdout=srv_fh,
                stderr=subprocess.STDOUT,
            )
            stack.callback(terminate_tree, srv_proc)
            server_pid = srv_proc.pid

            url = f"http://127.0.0.1:{srv_port}"
            deadline = time.monotonic() + 25.0
            token = None
            while time.monotonic() < deadline:
                if srv_proc.poll() is not None:
                    raise RuntimeError(f"Node server exited early: {srv_log.read_text(errors='replace')[-500:]}")
                m = re.search(rb"#token=([A-Za-z0-9_-]+)", srv_log.read_bytes())
                if m:
                    token = m.group(1).decode()
                    break
                time.sleep(0.2)
            assert token, "Node server token not observed"

            # Wait for Node resident voice-core HTTP worker /speakers
            sp_body = wait_http_200(f"http://127.0.0.1:{voice_port}/speakers", timeout=30.0)
            assert len(json.loads(sp_body)) > 0, "empty Node voice speakers"

            # Wait for Node extension-node
            deadline = time.monotonic() + 20.0
            while time.monotonic() < deadline and not ext_ready.is_file():
                time.sleep(0.2)
            assert ext_ready.is_file(), "Node extension-node did not start"

            # Create panes via Node layout helper (same as linux_node_idle.py)
            owner = REPO / "tools/perf/node_reference_layout.mjs"
            pane_dirs = root / "node-panes"
            pane_dirs.mkdir()
            for idx in range(panes):
                (pane_dirs / f"pane-{idx:02d}").mkdir()
            setup = subprocess.Popen(
                [
                    node_bin,
                    str(owner),
                    str(args.node_source),
                    url,
                    str(pane_dirs),
                    str(panes),
                    str(settings["columns"]),
                    str(settings["rows"]),
                    str(settings["scrollback"]),
                    "25",
                ],
                env=base_env,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
            )
            stack.callback(terminate_tree, setup)
            setup.stdin.write((token + "\n").encode())
            setup.stdin.flush()
            r, _, _ = select.select([setup.stdout], [], [], 25)
            assert r and setup.stdout.readline() == b"layout-ready\n", "Node layout helper failed"

            # Launch Node TUI in outer PTY (132x43, controlling tty, no 'tui' subcommand)
            master_fd, slave_fd = pty.openpty()
            stack.callback(os.close, master_fd)
            winsz = struct.pack("HHHH", settings["rows"], settings["columns"], 0, 0)
            fcntl.ioctl(slave_fd, termios.TIOCSWINSZ, winsz)

            def setup_ctty_node():
                os.setsid()
                fcntl.ioctl(slave_fd, termios.TIOCSCTTY, 0)

            tui_proc = subprocess.Popen(
                [node_bin, str(node_entry), "--state-dir", str(state_dir)],
                stdin=slave_fd,
                stdout=slave_fd,
                stderr=slave_fd,
                env=base_env,
                cwd=str(work_dir),
                preexec_fn=setup_ctty_node,
            )
            os.close(slave_fd)
            stack.callback(terminate_tree, tui_proc)
            tui_pid = tui_proc.pid

            stop_drain = threading.Event()
            tui_buf = bytearray()
            tui_lock = threading.Lock()

            def drain_outer_node():
                while not stop_drain.is_set():
                    r2, _, _ = select.select([master_fd], [], [], 0.1)
                    if r2:
                        try:
                            data = os.read(master_fd, 65536)
                            if not data:
                                break
                            with tui_lock:
                                tui_buf.extend(data)
                                if len(tui_buf) > 512 * 1024:
                                    del tui_buf[: len(tui_buf) - 256 * 1024]
                        except OSError:
                            break

            t_drain = threading.Thread(target=drain_outer_node, daemon=True)
            t_drain.start()
            stack.callback(lambda: (stop_drain.set(), t_drain.join(timeout=2)))
            # Dismiss Node TUI's initial onboarding dialog so pane 1 actually renders (same as linux_node_idle.py)
            deadline_ui = time.monotonic() + 12.0
            while time.monotonic() < deadline_ui:
                with tui_lock:
                    if "はじめる".encode("utf-8") in tui_buf:
                        break
                time.sleep(0.1)
            os.write(master_fd, b"\r")
            time.sleep(0.6)
            os.write(master_fd, b"\x1b")
            time.sleep(0.6)
            pane_ids = []
            run_ids = []
            size_ws = None

            desktop_roots = stack.enter_context(launch_desktop_standby("reference", args, root / "desktop"))

        # Launch fixed headless Chromium Vue client (identical for both sides; unset DISPLAY/WAYLAND_DISPLAY for Playwright)
        browser_env = dict(
            base_env,
            SODA_URL=url,
            SODA_TOKEN=token,
            SODA_CHROMIUM_BIN=str(args.chromium_bin),
        )
        browser_env.pop("DISPLAY", None)
        browser_env.pop("WAYLAND_DISPLAY", None)
        browser_proc = subprocess.Popen(
            [node_bin, str(REPO / "tools/perf/browser_vue_client.mjs")],
            env=browser_env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        stack.callback(terminate_tree, browser_proc)
        r_br, _, _ = select.select([browser_proc.stdout], [], [], 35)
        if not r_br:
            raise RuntimeError("headless Chromium Vue client did not become ready")
        ready_line = browser_proc.stdout.readline().strip()
        if ready_line != "ready":
            err_tail = (browser_proc.stderr.read() if browser_proc.stderr else "")[-400:]
            raise RuntimeError(f"unexpected browser ready line: {ready_line!r} stderr={err_tail!r}")
        # Locate the actual Chromium root PID spawned by Playwright under browser_proc
        ptable = snapshot_proc_table()
        chrome_pids = [
            p for p in descendants_from_table(ptable, browser_proc.pid)
            if p != browser_proc.pid and "chrome" in ptable[p][2] and "--type=" not in ptable[p][3]
        ]
        if not chrome_pids:
            raise RuntimeError("Chromium browser root PID not found under Playwright driver")
        browser_pid = chrome_pids[0]

        roots = {
            "server": server_pid,
            "tui": tui_pid,
            "web-browser": browser_pid,
            "desktop": desktop_roots["desktop"],
        }
        yield {
            "roots": roots,
            "url": url,
            "token": token,
            "pane_ids": pane_ids,
            "run_ids": run_ids,
            "size_ws": size_ws,
            "browser_proc": browser_proc,
            "tui_buf": tui_buf,
            "tui_lock": tui_lock,
            "master_fd": master_fd,
            "load_trigger": load_trigger,
            "load_receipt": load_receipt,
            "pane0_cwd": str(work_dir),
        }


def run_load_on_context(ctx: dict, side: str, corpus_path: Path, corpus_len: int, marker: str, pids: list[int], index: int) -> dict:
    """Replay 1 MiB corpus at 64 KiB/s from pane 1's own PTY stdout while collecting 1s samples until TUI & browser drain."""
    t_base_ns = time.monotonic_ns()
    drained_at_ms = 0.0
    feed_err: list[str] = []

    def waiter():
        nonlocal drained_at_ms
        try:
            # Arm browser marker watch BEFORE triggering replay so we never miss the frame
            bp = ctx["browser_proc"]
            bp.stdin.write(f"wait-marker {marker}\n")
            bp.stdin.flush()

            tmp_trig = ctx["load_trigger"].with_suffix(".tmp")
            tmp_trig.write_text(
                json.dumps({"corpus": str(corpus_path), "rate": 65536, "marker": marker, "cwd": ctx["pane0_cwd"]}),
                encoding="utf-8",
            )
            os.replace(tmp_trig, ctx["load_trigger"])

            # Wait for pane 1 receipt
            deadline = time.monotonic() + 25.0
            while time.monotonic() < deadline and not ctx["load_receipt"].is_file():
                time.sleep(0.05)
            if not ctx["load_receipt"].is_file():
                feed_err.append("pane 1 replay receipt not written")
                return

            # Wait for browser marker receipt
            r, _, _ = select.select([bp.stdout], [], [], 25)
            line = bp.stdout.readline().strip() if r else ""
            if line != "marker-ok":
                feed_err.append(f"browser drain failed: {line!r}")

            # Wait for TUI outer PTY drain (strip ANSI CSI sequences so cursor moves do not split marker)
            deadline = time.monotonic() + 15.0
            found_tui = False
            ansi_csi = re.compile(rb"\x1b\[[0-9;?]*[A-Za-z]")
            tail_dbg = ""
            while time.monotonic() < deadline:
                with ctx["tui_lock"]:
                    plain = ansi_csi.sub(b"", bytes(ctx["tui_buf"]))
                    if marker.encode() in plain:
                        found_tui = True
                        break
                    tail_dbg = plain[-120:].decode("utf-8", errors="replace")
                time.sleep(0.05)
            if not found_tui:
                feed_err.append(f"TUI drain marker not observed (tail={tail_dbg!r})")
            drained_at_ms = (time.monotonic_ns() - t_base_ns) / 1_000_000.0
        except Exception as exc:  # noqa: BLE001
            feed_err.append(f"waiter {type(exc).__name__}: {exc}")

    th = threading.Thread(target=waiter, daemon=True)
    th.start()
    fragment = collect(pids, count=19, warmup=0, index=index)
    th.join(timeout=20)
    trial = fragment["trial"]
    input_start_ms = 0.0
    input_end_ms = 0.0
    if ctx["load_receipt"].is_file():
        rec = json.loads(ctx["load_receipt"].read_text(encoding="utf-8"))
        if "error" in rec:
            feed_err.append(f"pane replay error: {rec['error']}")
        else:
            input_start_ms = max(0.0, (rec["inputStartNs"] - t_base_ns) / 1_000_000.0)
            input_end_ms = max(input_start_ms, (rec["inputEndNs"] - t_base_ns) / 1_000_000.0)
    if drained_at_ms > 0:
        kept = [s for s in trial["samples"] if s["elapsedMs"] <= drained_at_ms + 1000.0]
        if not kept or kept[-1]["elapsedMs"] < drained_at_ms:
            kept = trial["samples"]
        trial["samples"] = kept
    trial["inputBytes"] = corpus_len
    trial["bytesPerSecond"] = 65536
    trial["drained"] = len(feed_err) == 0 and drained_at_ms >= input_end_ms > 0
    trial["inputStartMs"] = round(input_start_ms, 3)
    trial["inputEndMs"] = round(input_end_ms, 3)
    trial["drainedAtMs"] = round(drained_at_ms, 3)
    if feed_err:
        trial["failure"] = "; ".join(feed_err)
    elif not trial["drained"]:
        trial["failure"] = f"load did not drain cleanly (inputEndMs={input_end_ms:.1f}, drainedAtMs={drained_at_ms:.1f})"
    return fragment


def build_manifest(trials, side, panes, scenario, target_group, conditions, conditions_hash, metadata):
    records = []
    for entry in trials:
        if entry["implementation"] != side or entry["panes"] != panes:
            continue
        trial = dict(entry.get("collector", {}).get("trial", {}))
        trial.update(index=entry["round"] - 1, failure=entry["failure"], noise=trial.get("noise", []))
        records.append(trial)
    record = {
        "schemaVersion": 1,
        "protocolId": conditions["protocolId"],
        "protocolSha256": conditions_hash,
        "implementation": side,
        "synthetic": False,
        "scenario": "idle" if scenario == "desktop-standby" else scenario,
        "targetGroup": target_group,
        "paneCount": panes,
        "columns": conditions["columns"],
        "rows": conditions["rows"],
        "scrollback": conditions["scrollback"],
        "metadata": metadata,
        "trials": records,
    }
    if target_group == "native-desktop":
        record["webviewOpen"] = False
    if scenario == "load":
        record["corpusSha256"] = conditions["corpus"]["sha256"]
    return record


def compare_group(trials, panes, scenario, target_group, budgets):
    ref, cand = [
        summarize(panes, [t for t in trials if t["implementation"] == side])
        for side in SIDES
    ]
    pss_ratio = cand["pssBytes"]["median"] / ref["pssBytes"]["median"]
    if target_group == "native-desktop":
        pss_limit = budgets["desktopPssRatio"]
        cpu_limit = max(ref["meanCpuPercent"] * budgets["idleCpuRatio"], budgets["idleCpuFloorPercent"])
    else:
        pss_limit = budgets["productTotalRatio"]
        cpu_limit = ref["meanCpuPercent"] * budgets["productTotalRatio"]
    return {
        "panes": panes,
        "reference": ref,
        "candidate": cand,
        "pssRatio": pss_ratio,
        "pssBudgetRatio": pss_limit,
        "meetsPssBudget": pss_ratio <= pss_limit,
        "cpuLimitPercent": cpu_limit,
        "meetsCpuBudget": cand["meanCpuPercent"] <= cpu_limit,
    }


def run(args) -> dict:
    conditions = json.loads((REPO / "fixtures/perf/conditions.json").read_text(encoding="utf-8"))
    conditions_hash = sha256((json.dumps(conditions, ensure_ascii=False, indent=2) + "\n").encode()).hexdigest()
    corpus_path = REPO / "fixtures/perf/ansi-load.bin"
    corpus = corpus_path.read_bytes()
    assert sha256(corpus).hexdigest() == conditions["corpus"]["sha256"]

    target_group = "native-desktop" if args.scenario == "desktop-standby" else "product-total"
    if args.scenario == "desktop-standby":
        panes_list = [0]
    elif args.panes:
        panes_list = [int(x) for x in args.panes.split(",")]
    else:
        panes_list = [1] if args.quick else conditions["panes"]

    reps = 1 if args.quick else conditions["idle"]["repetitions"]
    warmup = 3 if args.quick else conditions["idle"]["warmupSeconds"]
    sample_count = 3 if args.quick else conditions["idle"]["sampleSeconds"]

    node_prov = identify(args.node_archive, args.node_source, args.node_bin.resolve(strict=True))
    node_art_sha = sha256(json.dumps(node_prov, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
    rust_art_sha = artifact_digest(args.assistant_bin if target_group == "native-desktop" else args.soda_bin)

    trials = []
    for rep_idx, panes, side in observations(panes_list, reps):
        entry = {
            "implementation": side,
            "panes": panes,
            "round": rep_idx + 1,
            "startedAt": utc_now(),
            "failure": None,
        }
        try:
            with tempfile.TemporaryDirectory(prefix=f"soda-pt-{side}-{panes}-") as td:
                root = Path(td)
                os.chmod(root, 0o700)
                if args.scenario == "desktop-standby":
                    with launch_desktop_standby(side, args, root) as roots:
                        before, errs = classify_process_group(roots, target_group=target_group)
                        if errs:
                            entry["failure"] = "; ".join(errs)
                        else:
                            pids = sorted(before.keys())
                            entry["roles"] = {str(p): role for p, (_, role) in before.items()}
                            frag = collect(pids, count=sample_count, warmup=warmup, index=rep_idx)
                            after, errs2 = classify_process_group(roots, target_group=target_group)
                            entry["collector"] = frag
                            if frag["trial"]["failure"] is not None:
                                entry["failure"] = frag["trial"]["failure"]
                            elif errs2 or before != after:
                                entry["failure"] = f"PID/role set changed during trial: errs={errs2}"
                else:
                    with launch_product_total(side, panes, args, root, conditions) as ctx:
                        roots = ctx["roots"]
                        before, errs = classify_process_group(roots, target_group=target_group)
                        if errs:
                            entry["failure"] = "; ".join(errs)
                        else:
                            pids = sorted(before.keys())
                            entry["roles"] = {str(p): role for p, (_, role) in before.items()}
                            if args.scenario == "idle":
                                frag = collect(pids, count=sample_count, warmup=warmup, index=rep_idx)
                            else:
                                marker = f"LOADEND_{panes}_{rep_idx}"
                                frag = run_load_on_context(ctx, side, corpus_path, len(corpus), marker, pids, rep_idx)
                            after, errs2 = classify_process_group(roots, target_group=target_group)
                            entry["collector"] = frag
                            if frag["trial"]["failure"] is not None:
                                entry["failure"] = frag["trial"]["failure"]
                            elif errs2 or before != after:
                                entry["failure"] = f"PID/role set changed during trial: errs={errs2}"
                            elif args.scenario == "idle":
                                sched = schedule_errors(frag["trial"], conditions["idle"]["schedulingToleranceMs"])
                                frag["trial"]["noise"].extend(sched)
                                if sched:
                                    entry["failure"] = "sampling schedule exceeded tolerance"
        except Exception as exc:  # noqa: BLE001
            import traceback
            tb_last = traceback.extract_tb(exc.__traceback__)[-1]
            entry["failure"] = f"{type(exc).__name__} ({tb_last.filename.split('/')[-1]}:{tb_last.lineno}): {exc}"
        entry["finishedAt"] = utc_now()
        trials.append(entry)
        print(
            f"[{args.scenario}] side={side} panes={panes} round={rep_idx + 1}/{reps} failure={entry['failure']}",
            flush=True,
        )

    features = {
        "scenario": args.scenario,
        "targetGroup": target_group,
        "display": "WSLg XWayland DISPLAY=:0 GDK_BACKEND=x11",
        "extensionFixture": EXT_MARKER,
        "voiceCore": "VOICEVOX CORE 0.17.1 (D1: Node resident HTTP worker, Rust on-demand speakers)",
        "browser": str(args.chromium_bin),
    }
    base_meta = host_metadata(args, conditions, features)
    manifests = {}
    validations = {}
    comparisons = []
    for panes in panes_list:
        for side in SIDES:
            side_roles = sorted(
                {
                    role
                    for t in trials
                    if t["implementation"] == side and t["panes"] == panes
                    for role in (t.get("roles") or {}).values()
                }
            ) or sorted(REQUIRED_ROLES[target_group])
            meta = {
                **base_meta,
                "sourceCommit": node_prov["sourceCommit"] if side == "reference" else args.commit,
                "artifactSha256": node_art_sha if side == "reference" else rust_art_sha,
                "runtime": f"Node.js {node_prov['node']['version']}" if side == "reference" else args.rustc_version,
                "featureSetSha256": canonical_hash(features),
                "processRoles": side_roles,
                "platform": "linux",
                "memoryMetric": "pss",
                "memoryUnit": "bytes",
                "cpuUnit": "one-core-percent",
            }
            m = build_manifest(trials, side, panes, args.scenario, target_group, conditions, conditions_hash, meta)
            key = f"{side}-p{panes}"
            manifests[key] = m
            if not args.quick:
                validations[key] = validate(m, conditions)
        if all(t["failure"] is None for t in trials if t["panes"] == panes):
            comparisons.append(compare_group(trials, panes, args.scenario, target_group, conditions["budgets"]))

    output = {
        "generatedAt": utc_now(),
        "scenario": args.scenario,
        "targetGroup": target_group,
        "quick": args.quick,
        "trials": trials,
        "manifests": manifests,
        "validations": validations,
        "comparisons": comparisons,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(output, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return output


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scenario", choices=("desktop-standby", "idle", "load"), required=True)
    parser.add_argument("--panes", default="")
    parser.add_argument("--soda-bin", type=Path, default=REPO / "target/release/soda")
    parser.add_argument("--assistant-bin", type=Path, default=REPO / "target/release/soda-desktop-assistant")
    parser.add_argument("--node-bin", type=Path, required=True)
    parser.add_argument("--node-archive", type=Path, required=True)
    parser.add_argument("--node-source", type=Path, required=True)
    parser.add_argument("--chromium-bin", type=Path, required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--rustc-version", default="rustc 1.100.0")
    parser.add_argument("--power-mode", default="Balanced")
    parser.add_argument("--cpu-affinity", default="unpinned")
    parser.add_argument("--quick", action="store_true")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    out = run(args)
    failed = [t for t in out["trials"] if t["failure"] is not None]
    print(json.dumps({"scenario": args.scenario, "total": len(out["trials"]), "failed": len(failed), "comparisons": out["comparisons"]}, ensure_ascii=False))
    if failed:
        sys.exit(1)


if __name__ == "__main__":
    main()
