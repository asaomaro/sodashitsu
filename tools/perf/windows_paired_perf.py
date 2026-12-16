#!/usr/bin/env python3
"""Paired Windows 11 performance harness for T11.02.windows.

Scenarios:
  - desktop-standby: Windows native `soda-desktop-assistant-win.exe portrait`
    vs Node 176b2025 Electron 45 Windows (`@sodashitsu/desktop-assistant`),
    measuring Private Bytes (<= 0.50x) and Working Set (<= 0.60x) + CPU
    (<= max(0.80x, 0.5%)), generating 4 protocol.py-valid manifests.
  - tui-client: Windows native `soda-tui.exe` vs Node 176b2025 `@sodashitsu/tui`
    (`runTui`), connected to isolated WSL2 servers at 1/9/32 panes (132x43,
    scrollback 5000), measuring Windows TUI client Private Bytes (<= 0.70x),
    Working Set, and CPU (<= max(0.80x, 0.5%)).

Note (2026-12-16 user decision):
  Windows `server-tui` comparison is recorded as "比較不成立" because Rust
  `soda serve` runs on Linux/WSL2 only.
"""

from __future__ import annotations

import argparse
from contextlib import ExitStack, contextmanager
from datetime import datetime, timezone
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import secrets
import select
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import time
import urllib.request

PERF_DIR = Path(__file__).resolve().parent
REPO_ROOT = PERF_DIR.parent.parent
SCRIPTS_DIR = REPO_ROOT / "scripts"
sys.path.insert(0, str(PERF_DIR))
sys.path.insert(0, str(SCRIPTS_DIR))

import protocol
from linux_paired_idle import observations
from linux_paired_product_total import (
    free_port,
    terminate_tree,
    wait_http_200,
    write_pane_fixture,
)
from node_reference_artifact import identify
import smoke_machine_ssh as ssh_smoke
import smoke_terminal_tab as rust_tab

SIDES = ("reference", "candidate")
WIN_PYTHON_DEFAULT = Path("/mnt/c/Python314/python.exe")

# Inline native Windows Python runner: launches target process on Windows with
# isolated APPDATA/LOCALAPPDATA/USERPROFILE, obtains the real Windows PID,
# invokes sample_windows.py on its process tree, and terminates cleanly.
WIN_TRIAL_RUNNER = r"""
import ctypes, json, os, subprocess, sys, time
from pathlib import Path

spec = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
out_path = Path(spec["outPath"])
collector = spec["collectorPath"]
cmd = spec["cmd"]
cwd = spec.get("cwd") or None
env = dict(os.environ)
for k, v in spec.get("env", {}).items():
    env[k] = v

creationflags = 0x00000200  # CREATE_NEW_PROCESS_GROUP
stdin_arg = subprocess.PIPE if spec.get("usePipes") else subprocess.DEVNULL
stdout_arg = subprocess.PIPE if spec.get("usePipes") else subprocess.DEVNULL
stderr_arg = subprocess.PIPE if spec.get("usePipes") else subprocess.DEVNULL

proc = subprocess.Popen(
    cmd,
    cwd=cwd,
    env=env,
    stdin=stdin_arg,
    stdout=stdout_arg,
    stderr=stderr_arg,
    creationflags=creationflags,
)
win_pid = proc.pid

# Drain stdout/stderr in background if piped so target never blocks on pipe buffer
import threading
out_chunks = []
err_chunks = []
if spec.get("usePipes"):
    def _drain(stream, bucket):
        try:
            while True:
                data = stream.read(4096)
                if not data:
                    break
                if len(bucket) < 64:
                    bucket.append(data)
        except Exception:
            pass
    threading.Thread(target=_drain, args=(proc.stdout, out_chunks), daemon=True).start()
    threading.Thread(target=_drain, args=(proc.stderr, err_chunks), daemon=True).start()

try:
    settle = float(spec.get("settleSeconds", 4.0))
    deadline = time.monotonic() + settle
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            err_tail = b"".join(err_chunks).decode("utf-8", "replace")[-400:]
            raise RuntimeError(f"target exited early with rc={proc.returncode} stderr={err_tail!r}")
        time.sleep(0.2)

    if spec.get("waitWindowTitle"):
        user32 = ctypes.WinDLL("user32", use_last_error=True)
        user32.FindWindowW.argtypes = [ctypes.c_void_p, ctypes.c_wchar_p]
        user32.FindWindowW.restype = ctypes.c_void_p
        user32.IsWindowVisible.argtypes = [ctypes.c_void_p]
        user32.IsWindowVisible.restype = ctypes.c_bool
        title = spec["waitWindowTitle"]
        w_deadline = time.monotonic() + 15.0
        found = False
        while time.monotonic() < w_deadline:
            hwnd = user32.FindWindowW(None, title)
            if hwnd and user32.IsWindowVisible(hwnd):
                found = True
                break
            if proc.poll() is not None:
                raise RuntimeError(f"target exited before window visible rc={proc.returncode}")
            time.sleep(0.15)
        if not found:
            raise RuntimeError(f"window not visible: {title}")

    col_cmd = [
        sys.executable,
        collector,
        "--pid", str(win_pid),
        "--tree",
        "--warmup", str(spec["warmupSeconds"]),
        "--count", str(spec["count"]),
        "--interval-ms", str(spec["intervalMs"]),
        "--index", str(spec["index"]),
        "--out", str(out_path),
    ]
    res = subprocess.run(col_cmd, capture_output=True, text=True)
    if res.returncode != 0 and not out_path.exists():
        raise RuntimeError(f"collector failed rc={res.returncode}: {res.stderr[-400:]}")
finally:
    if spec.get("waitWindowTitle") and proc.poll() is None:
        try:
            user32 = ctypes.WinDLL("user32", use_last_error=True)
            user32.FindWindowW.argtypes = [ctypes.c_void_p, ctypes.c_wchar_p]
            user32.FindWindowW.restype = ctypes.c_void_p
            user32.PostMessageW.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_size_t, ctypes.c_ssize_t]
            hwnd = user32.FindWindowW(None, spec["waitWindowTitle"])
            if hwnd:
                user32.PostMessageW(hwnd, 0x0010, 0, 0)
                proc.wait(timeout=5.0)
        except Exception:
            pass
    if proc.poll() is None:
        subprocess.run(
            ["taskkill", "/PID", str(win_pid), "/T", "/F"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        try:
            proc.wait(timeout=5.0)
        except Exception:
            pass
"""

NODE_WIN_TUI_WRAPPER = r"""
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const nodeSource = process.env.SODA_WIN_NODE_SOURCE;
const baseUrl = process.env.SODA_URL;
const token = process.env.SODA_TOKEN;
const stateDir = process.env.SODA_TUI_STATE_DIR;
const cols = Number(process.env.SODA_COLS || '132');
const rows = Number(process.env.SODA_ROWS || '43');

const tuiMod = await import(pathToFileURL(path.join(nodeSource, 'packages', 'tui', 'dist', 'index.js')).href);

async function login() {
  const res = await fetch(`${baseUrl}/api/login`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', origin: baseUrl },
    body: JSON.stringify({ token }),
  });
  if (!res.ok && res.status !== 204) throw new Error(`login failed: ${res.status}`);
  const sc = res.headers.get('set-cookie') || '';
  const cookie = sc.split(';')[0];
  if (!cookie) throw new Error('missing set-cookie');
  return cookie;
}

const inputHandlers = new Set();
const resizeHandlers = new Set();
const signalHandlers = new Set();
const fatalHandlers = new Set();
const exitHandlers = new Set();
let buf = '';
let dismissed = false;

const io = {
  isTTY: true,
  size: () => ({ cols, rows }),
  setRawMode: () => {},
  write(data) {
    buf += data;
    if (buf.length > 65536) buf = buf.slice(-32768);
    if (!dismissed && (buf.includes('Enter') || buf.includes('Esc') || buf.length > 512)) {
      dismissed = true;
      setTimeout(() => {
        for (const h of inputHandlers) h(new Uint8Array([0x0d]));
        setTimeout(() => {
          for (const h of inputHandlers) h(new Uint8Array([0x1b]));
        }, 400);
      }, 400);
    }
  },
  onInput(cb) { inputHandlers.add(cb); return () => inputHandlers.delete(cb); },
  onResize(cb) { resizeHandlers.add(cb); return () => resizeHandlers.delete(cb); },
  onSignal(cb) { signalHandlers.add(cb); return () => signalHandlers.delete(cb); },
  onFatal(cb) { fatalHandlers.add(cb); return () => fatalHandlers.delete(cb); },
  onExit(cb) { exitHandlers.add(cb); return () => exitHandlers.delete(cb); },
  writeError(t) { process.stderr.write(t); },
  env: process.env,
  platform: 'win32',
};

const code = await tuiMod.runTui(
  {
    baseUrl,
    origin: baseUrl,
    login,
    isServerAlive: async () => true,
    stateDir,
  },
  io,
);
process.exit(code);
"""


def utc_now() -> str:
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")


def sha256_file(path: Path) -> str:
    h = sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def wsl_to_win(path: Path) -> str:
    return subprocess.check_output(["wslpath", "-w", str(path)], text=True).strip()


def win_power_mode() -> str:
    try:
        out = subprocess.check_output(
            ["timeout", "-k", "3", "10", "cmd.exe", "/c", "powercfg /getactivescheme"],
            stdin=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            text=True,
        )
        for line in out.splitlines():
            if "381b4222-f694-41f0-9685-ff5bb260df2e" in line:
                return "Balanced (381b4222-f694-41f0-9685-ff5bb260df2e)"
        return out.strip().splitlines()[-1] if out.strip() else "unknown"
    except Exception:
        return "unknown"


def win_hardware_and_os() -> tuple[str, str]:
    try:
        out = subprocess.check_output(
            [
                str(WIN_PYTHON_DEFAULT),
                "-c",
                "import platform, os, json; print(json.dumps({'os': platform.platform(), 'cpu': platform.processor(), 'cores': os.cpu_count()}))",
            ],
            stdin=subprocess.DEVNULL,
            text=True,
            timeout=15,
        ).strip()
        info = json.loads(out)
        return f"{info['cpu']} ({info['cores']} logical cores)", info["os"]
    except Exception:
        return "Windows x86_64", "Windows 11"


def schedule_errors(trial: dict, tolerance_ms: int = 500) -> list[str]:
    errs: list[str] = []
    last = 0.0
    for idx, sample in enumerate(trial.get("samples", [])):
        el = float(sample["elapsedMs"])
        if abs((el - last) - 1000.0) > tolerance_ms:
            errs.append(f"sample {idx} interval drift: {el - last:.1f}ms")
        if abs(el - (idx + 1) * 1000.0) > tolerance_ms:
            errs.append(f"sample {idx} phase drift: {el - (idx + 1) * 1000.0:.1f}ms")
        last = el
    return errs


def run_windows_trial(
    win_python: Path,
    win_temp_wsl: Path,
    spec: dict,
    timeout_s: float,
) -> dict:
    with tempfile.TemporaryDirectory(prefix="soda-wintrial-", dir=str(win_temp_wsl)) as td:
        td_path = Path(td)
        runner_path = td_path / "runner.py"
        spec_path = td_path / "spec.json"
        out_path = td_path / "result.json"
        iso_home = td_path / "home"
        iso_local = td_path / "localappdata"
        iso_roam = td_path / "appdata"
        for d in (iso_home, iso_local, iso_roam):
            d.mkdir(parents=True, exist_ok=True)

        full_spec = dict(spec)
        full_spec["collectorPath"] = wsl_to_win(PERF_DIR / "sample_windows.py")
        full_spec["outPath"] = wsl_to_win(out_path)
        env = dict(full_spec.get("env") or {})
        env.setdefault("USERPROFILE", wsl_to_win(iso_home))
        env.setdefault("LOCALAPPDATA", wsl_to_win(iso_local))
        env.setdefault("APPDATA", wsl_to_win(iso_roam))
        full_spec["env"] = env

        if full_spec.get("addUserDataDir"):
            full_spec["cmd"] = [
                full_spec["cmd"][0],
                f"--user-data-dir={wsl_to_win(iso_roam)}",
                *full_spec["cmd"][1:],
            ]
        runner_path.write_text(WIN_TRIAL_RUNNER, encoding="utf-8")
        spec_path.write_text(json.dumps(full_spec, indent=2), encoding="utf-8")

        res = subprocess.run(
            [str(win_python), wsl_to_win(runner_path), wsl_to_win(spec_path)],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=timeout_s,
        )
        if not out_path.exists():
            raise RuntimeError(f"Windows runner produced no output (rc={res.returncode}): {res.stderr[-500:]}")
        return json.loads(out_path.read_text(encoding="utf-8"))


@contextmanager
def launch_wsl_server(side: str, panes: int, args, root: Path, settings: dict):
    """Launch isolated WSL2 server (Rust or Node) with 1/9/32 panes for Windows TUI client."""
    with ExitStack() as stack:
        state_dir = root / "state"
        work_dir = root / "work"
        state_dir.mkdir(mode=0o700)
        work_dir.mkdir(mode=0o700)
        for sub in ("home", "cfg", "xdg-state", "cache"):
            (root / sub).mkdir(mode=0o700)

        pane_script = write_pane_fixture(root, root / "unused-trigger.json", root / "unused-receipt.json")
        base_env = {
            "HOME": str(root / "home"),
            "XDG_CONFIG_HOME": str(root / "cfg"),
            "XDG_STATE_HOME": str(root / "xdg-state"),
            "XDG_CACHE_HOME": str(root / "cache"),
            "TMPDIR": str(root),
            "PATH": f"{args.wsl_node_bin.parent}:/usr/bin:/bin",
            "SHELL": str(pane_script),
            "LANG": "C.UTF-8",
            "TERM": "xterm-256color",
        }

        if side == "candidate":
            ssh_smoke.binary = str(args.wsl_soda_bin)
            _, url, token = stack.enter_context(ssh_smoke.server(state_dir, base_env, work_dir))
            code, hdrs, _ = ssh_smoke.http(url, "POST", "/api/v1/login", {"token": token})
            assert code == 200, f"Rust login failed: {code}"
            cookie = hdrs["set-cookie"].split(";")[0]
            session = cookie.split("=", 1)[1]
            c, _, w = ssh_smoke.http(
                url, "POST", "/api/v1/workspaces", {"cwd": str(work_dir), "shell": str(pane_script)}, cookie
            )
            assert c == 201, (c, w)
            pane_ids: list[str] = [w["pane_id"]]
            extra_pane_dirs = root / "rust-panes"
            extra_pane_dirs.mkdir(mode=0o700)

            def split_rust(pane: str, remaining: int, direction: str) -> None:
                if remaining <= 1:
                    return
                first_count = remaining // 2
                folder = extra_pane_dirs / f"p{panes:02d}{len(pane_ids):02d}"
                folder.mkdir(mode=0o700)
                res = rust_tab.edit(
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
            yield {"url": url, "session": session, "token": token, "pane0": pane_ids[0]}
        else:
            srv_port = free_port()
            node_entry = args.wsl_node_source / "packages/server/dist/main.js"
            srv_log = root / "node-server.log"
            log_fh = stack.enter_context(srv_log.open("wb"))
            srv_proc = subprocess.Popen(
                [
                    str(args.wsl_node_bin),
                    str(node_entry),
                    "serve",
                    "--state-dir", str(state_dir),
                    "--host", "127.0.0.1",
                    "--port", str(srv_port),
                ],
                env=base_env,
                cwd=str(work_dir),
                stdout=log_fh,
                stderr=subprocess.STDOUT,
            )
            stack.callback(terminate_tree, srv_proc)
            token = ""
            deadline = time.monotonic() + 25.0
            while time.monotonic() < deadline:
                if srv_proc.poll() is not None:
                    raise RuntimeError(f"Node server exited early: {srv_log.read_text(errors='replace')[-400:]}")
                m = re.search(rb"#token=([A-Za-z0-9_-]+)", srv_log.read_bytes())
                if m:
                    token = m.group(1).decode()
                    break
                time.sleep(0.2)
            assert token, "Node server token not observed"
            url = f"http://127.0.0.1:{srv_port}"
            wait_http_200(url + "/", timeout=20.0)

            pane_dirs = root / "node-panes"
            pane_dirs.mkdir()
            for idx in range(panes):
                (pane_dirs / f"pane-{idx:02d}").mkdir()
            layout_script = PERF_DIR / "node_reference_layout.mjs"
            setup = subprocess.Popen(
                [
                    str(args.wsl_node_bin),
                    str(layout_script),
                    str(args.wsl_node_source),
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
                stderr=subprocess.PIPE,
            )
            stack.callback(terminate_tree, setup)
            assert setup.stdin and setup.stdout
            setup.stdin.write((token + "\n").encode())
            setup.stdin.flush()
            r, _, _ = select.select([setup.stdout], [], [], 25)
            line = setup.stdout.readline() if r else b""
            if line != b"layout-ready\n":
                err = (setup.stderr.read() if setup.stderr else b"").decode("utf-8", "replace")
                raise RuntimeError(f"Node layout helper failed: line={line!r} err={err[-400:]}")
            yield {"url": url, "session": "", "token": token, "pane0": ""}


def build_desktop_manifest(
    trials: list[dict],
    side: str,
    metric_name: str,
    conditions: dict,
    conditions_hash: str,
    metadata: dict,
) -> dict:
    """Build a protocol.py-valid native-desktop manifest for private-bytes or working-set."""
    key = "privateBytes" if metric_name == "private-bytes" else "workingSetBytes"
    out_trials = []
    for t in trials:
        col = t["collector"]["trial"]
        samples = [
            {
                "elapsedMs": s["elapsedMs"],
                "memoryBytes": s[key],
                "cpuPercent": s["cpuPercent"],
            }
            for s in col["samples"]
        ]
        out_trials.append(
            {
                "index": col["index"],
                "warmupSeconds": col["warmupSeconds"],
                "sampleIntervalMs": col["sampleIntervalMs"],
                "failure": t["failure"] or col["failure"],
                "noise": list(col.get("noise", [])),
                "samples": samples,
            }
        )
    return {
        "schemaVersion": 1,
        "protocolId": conditions["protocolId"],
        "protocolSha256": conditions_hash,
        "implementation": side,
        "synthetic": False,
        "scenario": "idle",
        "targetGroup": "native-desktop",
        "paneCount": 0,
        "columns": conditions["columns"],
        "rows": conditions["rows"],
        "scrollback": conditions["scrollback"],
        "webviewOpen": False,
        "metadata": {**metadata, "memoryMetric": metric_name},
        "trials": out_trials,
    }


def summarize_side(trials: list[dict]) -> dict:
    priv, ws, cpu = [], [], []
    ok_count = 0
    for t in trials:
        if t["failure"] is not None:
            continue
        ok_count += 1
        for s in t["collector"]["trial"]["samples"]:
            priv.append(s["privateBytes"])
            ws.append(s["workingSetBytes"])
            cpu.append(s["cpuPercent"])
    return {
        "successfulTrials": ok_count,
        "samples": len(priv),
        "privateBytes": {
            "minimum": min(priv),
            "median": statistics.median(priv),
            "maximum": max(priv),
        } if priv else None,
        "workingSetBytes": {
            "minimum": min(ws),
            "median": statistics.median(ws),
            "maximum": max(ws),
        } if ws else None,
        "meanCpuPercent": statistics.fmean(cpu) if cpu else None,
    }


def compare_desktop(trials: list[dict], budgets: dict) -> dict:
    ref = summarize_side([t for t in trials if t["implementation"] == "reference"])
    cand = summarize_side([t for t in trials if t["implementation"] == "candidate"])
    priv_ratio = cand["privateBytes"]["median"] / ref["privateBytes"]["median"]
    ws_ratio = cand["workingSetBytes"]["median"] / ref["workingSetBytes"]["median"]
    cpu_limit = max(ref["meanCpuPercent"] * budgets["idleCpuRatio"], budgets["idleCpuFloorPercent"])
    return {
        "panes": 0,
        "reference": ref,
        "candidate": cand,
        "privateBytesRatio": priv_ratio,
        "privateBytesBudgetRatio": budgets["desktopPrivateRatio"],
        "meetsPrivateBytesBudget": priv_ratio <= budgets["desktopPrivateRatio"],
        "workingSetRatio": ws_ratio,
        "workingSetBudgetRatio": budgets["desktopWorkingSetRatio"],
        "meetsWorkingSetBudget": ws_ratio <= budgets["desktopWorkingSetRatio"],
        "cpuLimitPercent": cpu_limit,
        "meetsCpuBudget": cand["meanCpuPercent"] <= cpu_limit,
    }


def compare_tui(trials: list[dict], panes: int, budgets: dict) -> dict:
    ref = summarize_side([t for t in trials if t["implementation"] == "reference" and t["panes"] == panes])
    cand = summarize_side([t for t in trials if t["implementation"] == "candidate" and t["panes"] == panes])
    priv_ratio = cand["privateBytes"]["median"] / ref["privateBytes"]["median"]
    ws_ratio = cand["workingSetBytes"]["median"] / ref["workingSetBytes"]["median"]
    cpu_limit = max(ref["meanCpuPercent"] * budgets["idleCpuRatio"], budgets["idleCpuFloorPercent"])
    return {
        "panes": panes,
        "equivalenceNote": "identical single-pane render" if panes == 1 else "server hosts N panes; Rust soda-tui.exe attaches single pane while Node TUI renders full tab",
        "reference": ref,
        "candidate": cand,
        "privateBytesRatio": priv_ratio,
        "privateBytesBudgetRatio": budgets["serverTuiMemoryRatio"],
        "meetsPrivateBytesBudget": priv_ratio <= budgets["serverTuiMemoryRatio"],
        "workingSetRatio": ws_ratio,
        "cpuLimitPercent": cpu_limit,
        "meetsCpuBudget": cand["meanCpuPercent"] <= cpu_limit,
    }


def run(args) -> dict:
    conditions = protocol.protocol()
    conditions_hash = protocol.digest((json.dumps(conditions, ensure_ascii=False, indent=2) + "\n").encode())
    budgets = conditions["budgets"]
    reps = 1 if args.quick else conditions["idle"]["repetitions"]
    warmup = 3 if args.quick else conditions["idle"]["warmupSeconds"]
    count = 5 if args.quick else conditions["idle"]["sampleSeconds"]
    panes_list = [0] if args.scenario == "desktop-standby" else [int(x) for x in args.panes.split(",")]

    hw, os_name = win_hardware_and_os()
    power = win_power_mode()
    win_temp_wsl = Path(args.win_temp_wsl)
    win_temp_wsl.mkdir(parents=True, exist_ok=True)

    rust_bin = args.win_assistant_bin if args.scenario == "desktop-standby" else args.win_tui_bin
    rust_sha = sha256_file(rust_bin)
    node_prov = identify(args.node_archive, args.wsl_node_source, args.wsl_node_bin.resolve(strict=True))
    node_art_sha = sha256(json.dumps(node_prov, sort_keys=True, separators=(",", ":")).encode()).hexdigest()

    win_electron_exe = args.win_node_source / "packages/desktop-assistant/node_modules/electron/dist/electron.exe"
    win_node_exe = args.win_node_exe
    win_tui_wrapper = win_temp_wsl / "soda-win-tui-wrapper.mjs"
    if args.scenario == "tui-client":
        win_tui_wrapper.write_text(NODE_WIN_TUI_WRAPPER, encoding="utf-8")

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
            if args.scenario == "desktop-standby":
                if side == "candidate":
                    spec = {
                        "cmd": [wsl_to_win(args.win_assistant_bin), "portrait"],
                        "waitWindowTitle": "操舵室の立ち絵",
                        "settleSeconds": 3.0,
                        "warmupSeconds": warmup,
                        "count": count,
                        "intervalMs": 1000,
                        "index": rep_idx,
                    }
                else:
                    spec = {
                        "cmd": [
                            wsl_to_win(win_electron_exe),
                            wsl_to_win(args.win_node_source / "packages/desktop-assistant"),
                        ],
                        "addUserDataDir": True,
                        "settleSeconds": 4.0,
                        "warmupSeconds": warmup,
                        "count": count,
                        "intervalMs": 1000,
                        "index": rep_idx,
                    }
                col = run_windows_trial(args.win_python, win_temp_wsl, spec, timeout_s=warmup + count + 90)
                entry["collector"] = col
                if col["trial"]["failure"] is not None:
                    entry["failure"] = col["trial"]["failure"]
                else:
                    sched = schedule_errors(col["trial"], conditions["idle"]["schedulingToleranceMs"])
                    col["trial"]["noise"].extend(sched)
                    if sched:
                        entry["failure"] = "sampling schedule exceeded tolerance"
            else:
                with tempfile.TemporaryDirectory(prefix=f"soda-wintui-srv-{side}-{panes}-") as srv_td:
                    with launch_wsl_server(side, panes, args, Path(srv_td), conditions) as srv:
                        if side == "candidate":
                            spec = {
                                "cmd": [
                                    wsl_to_win(args.win_tui_bin),
                                    "--url", srv["url"],
                                    "--pane", srv["pane0"],
                                    "--cols", str(conditions["columns"]),
                                    "--rows", str(conditions["rows"]),
                                ],
                                "env": {"SODA_SESSION": srv["session"]},
                                "usePipes": True,
                                "settleSeconds": 3.0,
                                "warmupSeconds": warmup,
                                "count": count,
                                "intervalMs": 1000,
                                "index": rep_idx,
                            }
                        else:
                            tui_state = win_temp_wsl / f"node-tui-state-{rep_idx}-{panes}"
                            tui_state.mkdir(parents=True, exist_ok=True)
                            spec = {
                                "cmd": [wsl_to_win(win_node_exe), wsl_to_win(win_tui_wrapper)],
                                "env": {
                                    "SODA_WIN_NODE_SOURCE": wsl_to_win(args.win_node_source),
                                    "SODA_URL": srv["url"],
                                    "SODA_TOKEN": srv["token"],
                                    "SODA_TUI_STATE_DIR": wsl_to_win(tui_state),
                                    "SODA_COLS": str(conditions["columns"]),
                                    "SODA_ROWS": str(conditions["rows"]),
                                },
                                "usePipes": True,
                                "settleSeconds": 4.0,
                                "warmupSeconds": warmup,
                                "count": count,
                                "intervalMs": 1000,
                                "index": rep_idx,
                            }
                        col = run_windows_trial(args.win_python, win_temp_wsl, spec, timeout_s=warmup + count + 90)
                        entry["collector"] = col
                        if col["trial"]["failure"] is not None:
                            entry["failure"] = col["trial"]["failure"]
                        else:
                            sched = schedule_errors(col["trial"], conditions["idle"]["schedulingToleranceMs"])
                            col["trial"]["noise"].extend(sched)
                            if sched:
                                entry["failure"] = "sampling schedule exceeded tolerance"
        except Exception as exc:  # noqa: BLE001
            entry["failure"] = f"{type(exc).__name__}: {exc}"
        entry["finishedAt"] = utc_now()
        trials.append(entry)
        print(
            f"[win-{args.scenario}] side={side} panes={panes} round={rep_idx + 1}/{reps} failure={entry['failure']}",
            flush=True,
        )

    manifests = {}
    validations = {}
    comparisons = []
    if args.scenario == "desktop-standby":
        features = {
            "scenario": "desktop-standby",
            "platform": "windows",
            "rustCmd": "soda-desktop-assistant-win.exe portrait (isolated LOCALAPPDATA/APPDATA/USERPROFILE)",
            "nodeCmd": "electron.exe packages/desktop-assistant (default flags, isolated APPDATA/LOCALAPPDATA/USERPROFILE)",
        }
        feat_sha = protocol.digest(json.dumps(features, sort_keys=True, separators=(",", ":")).encode())
        for side in SIDES:
            side_trials = [t for t in trials if t["implementation"] == side]
            meta = {
                "sourceCommit": node_prov["sourceCommit"] if side == "reference" else args.commit,
                "artifactSha256": node_art_sha if side == "reference" else rust_sha,
                "featureSetSha256": feat_sha,
                "hardware": hw,
                "os": os_name,
                "runtime": "Node.js v26.13.1 + Electron 45 (Windows)" if side == "reference" else args.rustc_version,
                "powerMode": power,
                "platform": "windows",
                "memoryUnit": "bytes",
                "cpuUnit": "one-core-percent",
                "processRoles": ["desktop"],
                "effectiveSettings": features,
            }
            for metric in ("private-bytes", "working-set"):
                m = build_desktop_manifest(side_trials, side, metric, conditions, conditions_hash, meta)
                mkey = f"{side}-{metric}"
                manifests[mkey] = m
                if not args.quick:
                    validations[mkey] = protocol.validate(m, conditions)
        if all(t["failure"] is None for t in trials):
            comparisons.append(compare_desktop(trials, budgets))
    else:
        for panes in panes_list:
            pt = [t for t in trials if t["panes"] == panes]
            if all(t["failure"] is None for t in pt):
                comparisons.append(compare_tui(trials, panes, budgets))

    return {
        "generatedAt": utc_now(),
        "platform": "windows",
        "scenario": args.scenario,
        "quick": args.quick,
        "powerMode": power,
        "hardware": hw,
        "os": os_name,
        "serverTuiComparison": {
            "status": "比較不成立",
            "reason": "Rust soda serve is Linux/WSL2-only; no Windows native server exists for same-condition Windows server-tui comparison (2026-12-16 user decision).",
        },
        "artifacts": {
            "rustCommit": args.commit,
            "rustWinBinary": str(rust_bin),
            "rustWinBinarySha256": rust_sha,
            "wslSodaSha256": sha256_file(args.wsl_soda_bin) if args.wsl_soda_bin.exists() else None,
            "nodeSourceCommit": node_prov["sourceCommit"],
            "nodeWinExe": str(win_node_exe),
            "nodeWinElectronSha256": sha256_file(win_electron_exe) if win_electron_exe.exists() else None,
        },
        "trials": trials,
        "manifests": manifests,
        "validations": validations,
        "comparisons": comparisons,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Paired Windows 11 performance harness (T11.02.windows)")
    ap.add_argument("--scenario", choices=["desktop-standby", "tui-client"], required=True)
    ap.add_argument("--panes", default="1,9,32")
    ap.add_argument("--commit", required=True)
    ap.add_argument("--rustc-version", default="rustc 1.100.0 (0ef1bc386 2026-11-09)")
    ap.add_argument("--win-python", type=Path, default=WIN_PYTHON_DEFAULT)
    ap.add_argument("--win-temp-wsl", type=Path, default=Path("/mnt/c/Users/makku/AppData/Local/Temp"))
    ap.add_argument("--win-assistant-bin", type=Path, default=Path("/mnt/c/Users/makku/AppData/Local/Temp/soda-win-target/release/soda-desktop-assistant-win.exe"))
    ap.add_argument("--win-tui-bin", type=Path, default=Path("/mnt/c/Users/makku/AppData/Local/Temp/soda-win-target/release/soda-tui.exe"))
    ap.add_argument("--win-node-exe", type=Path, default=Path("/mnt/c/Users/makku/AppData/Local/Temp/soda-win-node-26.13.1/node-v26.13.1-win-x64/node.exe"))
    ap.add_argument("--win-node-source", type=Path, default=Path("/mnt/c/Users/makku/AppData/Local/Temp/soda-win-node-ref/source"))
    ap.add_argument("--wsl-soda-bin", type=Path, default=REPO_ROOT / "target/release/soda")
    ap.add_argument("--wsl-node-bin", type=Path, default=Path(shutil.which("node") or "/usr/bin/node"))
    ap.add_argument("--wsl-node-source", type=Path, default=Path("/tmp/soda-node-reference-full/source"))
    ap.add_argument("--node-archive", type=Path, default=Path("/tmp/soda-node-reference-full/reference-source.tar"))
    ap.add_argument("--quick", action="store_true")
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()

    result = run(args)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    failed = sum(1 for t in result["trials"] if t["failure"] is not None)
    print(json.dumps({"scenario": args.scenario, "total": len(result["trials"]), "failed": failed, "comparisons": result["comparisons"]}))
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
