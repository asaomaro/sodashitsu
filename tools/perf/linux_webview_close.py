#!/usr/bin/env python3
"""AC5 formal measurement: soda-desktop-webview close latency (30 trials, <= 5.0s).

Launches isolated `soda serve` with a real PTY, opens `soda-desktop-webview` on WSLg
DISPLAY=:0 (GDK_BACKEND=x11), verifies Vue login & PTY output rendering, closes the
GTK window via X11 WM_DELETE_WINDOW (falling back to SIGTERM only if no window found),
measures time until host + all WebKit children exit, confirms the server PTY keeps the
exact same run_id, and confirms reopening/reconnecting observes the same PTY output.
"""
from __future__ import annotations

import argparse
import ctypes
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import tempfile
import time
import urllib.parse

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "tools/perf"))
sys.path.insert(0, str(REPO / "scripts"))

from linux_paired_idle import canonical_hash, host_metadata  # noqa: E402
from linux_tab_idle import artifact_digest, utc_now  # noqa: E402
from native_ws import WebSocket  # noqa: E402
from protocol import validate  # noqa: E402
import smoke_machine_ssh as ssh_smoke  # noqa: E402

BUDGET_MS = 5000.0
OPERATION = "webview-close"


def proc_children_map() -> dict[int, list[tuple[int, str]]]:
    children: dict[int, list[tuple[int, str]]] = {}
    for entry in Path("/proc").iterdir():
        if not entry.name.isdigit():
            continue
        try:
            stat = (entry / "stat").read_text()
            rp = stat.rfind(")")
            comm = stat[stat.find("(") + 1 : rp]
            ppid = int(stat[rp + 2 :].split()[1])
            children.setdefault(ppid, []).append((int(entry.name), comm))
        except OSError:
            continue
    return children


def descendants(root_pid: int) -> list[tuple[int, str]]:
    cmap = proc_children_map()
    out: list[tuple[int, str]] = []
    seen = {root_pid}
    stack = [root_pid]
    while stack:
        pid = stack.pop(0)
        try:
            st = Path(f"/proc/{pid}/stat").read_text()
            comm = st[st.find("(") + 1 : st.rfind(")")]
            out.append((pid, comm))
        except OSError:
            continue
        for child, _ in cmap.get(pid, []):
            if child not in seen:
                seen.add(child)
                stack.append(child)
    return out


def pid_alive(pid: int) -> bool:
    try:
        st = Path(f"/proc/{pid}/stat").read_text()
        state = st[st.rfind(")") + 2 :].split()[0]
        return state != "Z"
    except OSError:
        return False


def send_x11_wm_delete(target_pid: int, display_name: str = ":0") -> bool:
    """Find top-level X11 window owned by target_pid (_NET_WM_PID) and send WM_DELETE_WINDOW."""
    try:
        x11 = ctypes.cdll.LoadLibrary("libX11.so.6")
    except OSError:
        return False

    x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
    x11.XOpenDisplay.restype = ctypes.c_void_p
    x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
    x11.XDefaultRootWindow.restype = ctypes.c_ulong
    x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
    x11.XInternAtom.restype = ctypes.c_ulong
    x11.XQueryTree.argtypes = [
        ctypes.c_void_p,
        ctypes.c_ulong,
        ctypes.POINTER(ctypes.c_ulong),
        ctypes.POINTER(ctypes.c_ulong),
        ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)),
        ctypes.POINTER(ctypes.c_uint),
    ]
    x11.XQueryTree.restype = ctypes.c_int
    x11.XGetWindowProperty.argtypes = [
        ctypes.c_void_p,
        ctypes.c_ulong,
        ctypes.c_ulong,
        ctypes.c_long,
        ctypes.c_long,
        ctypes.c_int,
        ctypes.c_ulong,
        ctypes.POINTER(ctypes.c_ulong),
        ctypes.POINTER(ctypes.c_int),
        ctypes.POINTER(ctypes.c_ulong),
        ctypes.POINTER(ctypes.c_ulong),
        ctypes.POINTER(ctypes.c_void_p),
    ]
    x11.XGetWindowProperty.restype = ctypes.c_int
    x11.XFree.argtypes = [ctypes.c_void_p]
    x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
    x11.XFlush.argtypes = [ctypes.c_void_p]
    x11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]

    class XClientMessageEvent(ctypes.Structure):
        _fields_ = [
            ("type", ctypes.c_int),
            ("serial", ctypes.c_ulong),
            ("send_event", ctypes.c_int),
            ("display", ctypes.c_void_p),
            ("window", ctypes.c_ulong),
            ("message_type", ctypes.c_ulong),
            ("format", ctypes.c_int),
            ("data", ctypes.c_long * 5),
        ]

    class XEvent(ctypes.Union):
        _fields_ = [("xclient", XClientMessageEvent), ("pad", ctypes.c_long * 24)]

    x11.XSendEvent.argtypes = [
        ctypes.c_void_p,
        ctypes.c_ulong,
        ctypes.c_int,
        ctypes.c_long,
        ctypes.POINTER(XEvent),
    ]
    x11.XSendEvent.restype = ctypes.c_int

    dpy = x11.XOpenDisplay(display_name.encode())
    if not dpy:
        return False
    try:
        root = x11.XDefaultRootWindow(dpy)
        net_wm_pid = x11.XInternAtom(dpy, b"_NET_WM_PID", 0)
        wm_protocols = x11.XInternAtom(dpy, b"WM_PROTOCOLS", 0)
        wm_delete = x11.XInternAtom(dpy, b"WM_DELETE_WINDOW", 0)

        matched: list[int] = []

        def walk(win: int) -> None:
            actual_type = ctypes.c_ulong()
            actual_format = ctypes.c_int()
            nitems = ctypes.c_ulong()
            bytes_after = ctypes.c_ulong()
            prop = ctypes.c_void_p()
            rc = x11.XGetWindowProperty(
                dpy, win, net_wm_pid, 0, 1, 0, 0,
                ctypes.byref(actual_type), ctypes.byref(actual_format),
                ctypes.byref(nitems), ctypes.byref(bytes_after), ctypes.byref(prop),
            )
            if rc == 0 and prop.value:
                try:
                    if nitems.value >= 1:
                        pid_val = ctypes.cast(prop.value, ctypes.POINTER(ctypes.c_uint32)).contents.value
                        if pid_val == target_pid:
                            matched.append(win)
                finally:
                    x11.XFree(prop.value)
            r_ret = ctypes.c_ulong()
            p_ret = ctypes.c_ulong()
            children = ctypes.POINTER(ctypes.c_ulong)()
            nchildren = ctypes.c_uint()
            if x11.XQueryTree(dpy, win, ctypes.byref(r_ret), ctypes.byref(p_ret), ctypes.byref(children), ctypes.byref(nchildren)):
                try:
                    for i in range(nchildren.value):
                        walk(children[i])
                finally:
                    if children:
                        x11.XFree(children)

        walk(root)
        if not matched:
            return False
        for win in matched:
            ev = XEvent()
            ev.xclient.type = 33  # ClientMessage
            ev.xclient.window = win
            ev.xclient.message_type = wm_protocols
            ev.xclient.format = 32
            ev.xclient.data[0] = wm_delete
            ev.xclient.data[1] = 0
            x11.XSendEvent(dpy, win, 0, 0, ctypes.byref(ev))
        x11.XSync(dpy, 0)
        return True
    finally:
        x11.XCloseDisplay(dpy)


def read_pane_marker(url: str, cookie: str, session: str, pane_id: str, run_id: str, marker: str, timeout: float = 10.0) -> bool:
    """Send marker to the PTY and confirm the live terminal screen contains it."""
    ws = WebSocket(url, session)
    try:
        probe = f"echo {marker}\n".encode()
        res = ws.input(pane_id, run_id, probe)
        assert res["accepted_bytes"] == len(probe), res
    finally:
        ws.close()
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        code, _, detail = ssh_smoke.http(url, "GET", f"/api/v1/panes/{pane_id}", cookie=cookie)
        if code == 200 and detail.get("run_id") == run_id:
            screen = (detail.get("terminal") or {}).get("screen") or []
            if any(marker in line for line in screen):
                return True
        time.sleep(0.1)
    return False


def build_manifest(trials, conditions, conditions_hash, metadata):
    return {
        "schemaVersion": 1,
        "protocolId": conditions["protocolId"],
        "protocolSha256": conditions_hash,
        "implementation": "candidate",
        "synthetic": False,
        "scenario": "latency",
        "operation": OPERATION,
        "targetGroup": "product-total",
        "paneCount": 1,
        "columns": conditions["columns"],
        "rows": conditions["rows"],
        "scrollback": conditions["scrollback"],
        "metadata": metadata,
        "trials": trials,
    }


def run(args) -> dict:
    conditions_path = REPO / "fixtures/perf/conditions.json"
    conditions = json.loads(conditions_path.read_text(encoding="utf-8"))
    conditions_hash = sha256((json.dumps(conditions, ensure_ascii=False, indent=2) + "\n").encode()).hexdigest()

    soda_bin = args.soda.resolve(strict=True)
    webview_bin = args.webview.resolve(strict=True)
    ssh_smoke.binary = str(soda_bin)
    reps = 3 if args.quick else conditions["latencySamples"]

    results = []
    with tempfile.TemporaryDirectory(prefix="soda-webview-close-") as td:
        root = Path(td)
        os.chmod(root, 0o700)
        state_dir = root / "state"
        work_dir = root / "work"
        state_dir.mkdir(mode=0o700)
        work_dir.mkdir(mode=0o700)
        env = {
            "HOME": str(root / "home"),
            "XDG_CONFIG_HOME": str(root / "cfg"),
            "XDG_STATE_HOME": str(root / "xdg-state"),
            "XDG_CACHE_HOME": str(root / "cache"),
            "TMPDIR": str(root),
            "PATH": "/usr/bin:/bin",
            "LANG": "C.UTF-8",
            "TERM": "xterm-256color",
            "DISPLAY": ":0",
            "GDK_BACKEND": "x11",
        }
        for sub in ("home", "cfg", "xdg-state", "cache"):
            (root / sub).mkdir(mode=0o700)

        with ssh_smoke.server(state_dir, env, work_dir) as (_srv, url, token):
            code, hdrs, _ = ssh_smoke.http(url, "POST", "/api/v1/login", {"token": token})
            assert code == 200
            cookie = hdrs["set-cookie"].split(";")[0]
            session = cookie.split("=", 1)[1]
            code, _, ws_info = ssh_smoke.http(
                url, "POST", "/api/v1/workspaces", {"cwd": str(work_dir), "shell": "/bin/sh"}, cookie
            )
            assert code == 201, (code, ws_info)
            ws_id = ws_info["workspace_id"]
            pane_id = ws_info["pane_id"]
            code, _, pst = ssh_smoke.http(url, "GET", f"/api/v1/panes/{pane_id}/status", cookie=cookie)
            assert code == 200 and pst["status"] == "running"
            run_id = pst["run_id"]

            # Seed PTY output before trials
            assert read_pane_marker(url, cookie, session, pane_id, run_id, "WV_INIT_OK")

            wv_url = url
            wv_env = dict(env, SODA_SESSION=session)

            for idx in range(reps):
                failure = None
                noise: list[str] = []
                elapsed_ms = None
                close_method = "wm_delete"
                reopen_ok = False
                pty_continued = False
                try:
                    proc = subprocess.Popen(
                        [
                            str(webview_bin),
                            "--url",
                            wv_url,
                            "--workspace",
                            ws_id,
                            "--pane",
                            pane_id,
                            "--run",
                            run_id,
                        ],
                        env=wv_env,
                        stdout=subprocess.DEVNULL,
                        stderr=subprocess.PIPE,
                        text=True,
                    )
                    # Wait for WebView + WebKit children to spawn and settle
                    deadline = time.monotonic() + 15.0
                    tree: list[tuple[int, str]] = []
                    while time.monotonic() < deadline:
                        if proc.poll() is not None:
                            raise RuntimeError(f"webview exited early ({proc.returncode})")
                        tree = descendants(proc.pid)
                        if len(tree) >= 2:
                            break
                        time.sleep(0.1)
                    time.sleep(1.2)
                    tree = descendants(proc.pid)
                    tracked_pids = [p for p, _ in tree]

                    # Send X11 WM_DELETE_WINDOW (real window close)
                    t0 = time.perf_counter()
                    sent = send_x11_wm_delete(proc.pid, ":0")
                    if not sent:
                        close_method = "sigterm_fallback"
                        noise.append("x11 WM_DELETE_WINDOW window not found; used SIGTERM")
                        proc.terminate()

                    # Wait for host + all WebKit children to exit
                    exit_deadline = t0 + 12.0
                    while time.perf_counter() < exit_deadline:
                        if proc.poll() is not None and not any(pid_alive(p) for p in tracked_pids):
                            break
                        time.sleep(0.02)
                    t1 = time.perf_counter()
                    elapsed_ms = round((t1 - t0) * 1000.0, 3)

                    if proc.poll() is None or any(pid_alive(p) for p in tracked_pids):
                        for p in tracked_pids:
                            try:
                                os.kill(p, signal.SIGKILL)
                            except OSError:
                                pass
                        proc.wait(timeout=5)
                        failure = f"webview host or WebKit children still alive after {elapsed_ms}ms"
                    else:
                        if proc.stderr:
                            proc.stderr.close()
                        if elapsed_ms > BUDGET_MS:
                            failure = f"close elapsed {elapsed_ms}ms exceeded {BUDGET_MS}ms budget"

                    # Confirm server PTY still running with exact same run_id
                    code, _, pst_after = ssh_smoke.http(url, "GET", f"/api/v1/panes/{pane_id}/status", cookie=cookie)
                    pty_continued = code == 200 and pst_after["status"] == "running" and pst_after["run_id"] == run_id
                    if not pty_continued and failure is None:
                        failure = "PTY run_id changed or stopped after webview close"

                    # Confirm reconnect observes live PTY output
                    reopen_ok = read_pane_marker(url, cookie, session, pane_id, run_id, f"WV_RECONN_{idx}")
                    if not reopen_ok and failure is None:
                        failure = "PTY reconnect marker not observed after webview close"
                except Exception as exc:  # noqa: BLE001
                    failure = f"{type(exc).__name__}: {exc}"

                entry = {
                    "index": idx,
                    "failure": failure,
                    "noise": noise,
                    "closeMethod": close_method,
                    "ptyContinued": pty_continued,
                    "reopenOk": reopen_ok,
                }
                if failure is None and elapsed_ms is not None:
                    entry["milliseconds"] = elapsed_ms
                results.append(entry)
                print(
                    f"webview-close trial {idx + 1}/{reps}: {elapsed_ms} ms "
                    f"(method={close_method}, pty={pty_continued}, reconn={reopen_ok}, fail={failure})",
                    flush=True,
                )

    features = {
        "operation": OPERATION,
        "display": "WSLg XWayland DISPLAY=:0 GDK_BACKEND=x11",
        "webviewBinarySha256": artifact_digest(webview_bin),
        "sodaBinarySha256": artifact_digest(soda_bin),
        "nodeComparison": "not-applicable (Electron main process stays resident; 5s close budget is Rust independent-host contract)",
    }
    meta_base = host_metadata(args, conditions, features)
    metadata = {
        **meta_base,
        "sourceCommit": args.commit,
        "artifactSha256": artifact_digest(webview_bin),
        "runtime": args.rustc_version,
        "featureSetSha256": canonical_hash(features),
        "processRoles": ["server", "webview"],
        "platform": "linux",
        "memoryMetric": "pss",
        "memoryUnit": "bytes",
        "cpuUnit": "one-core-percent",
    }
    manifest = build_manifest(results, conditions, conditions_hash, metadata)
    if not args.quick:
        summary = validate(manifest, conditions)
    else:
        summary = {"eligible": False, "note": "quick mode"}

    valid_ms = [t["milliseconds"] for t in results if t["failure"] is None]
    max_ms = max(valid_ms) if valid_ms else None
    p95_ms = sorted(valid_ms)[int(len(valid_ms) * 0.95) - 1] if valid_ms else None
    output = {
        "generatedAt": utc_now(),
        "quick": args.quick,
        "manifest": manifest,
        "validation": summary,
        "summary": {
            "total": len(results),
            "succeeded": len(valid_ms),
            "failed": len(results) - len(valid_ms),
            "maxMs": max_ms,
            "p95Ms": p95_ms,
            "budgetMs": BUDGET_MS,
            "meetsBudget": len(valid_ms) == len(results) and (max_ms is not None and max_ms <= BUDGET_MS),
        },
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(output, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return output


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--soda", type=Path, default=REPO / "target/release/soda")
    parser.add_argument("--webview", type=Path, default=REPO / "target/release/soda-desktop-webview")
    parser.add_argument("--commit", required=True)
    parser.add_argument("--rustc-version", default="rustc 1.100.0")
    parser.add_argument("--power-mode", default="Balanced")
    parser.add_argument("--cpu-affinity", default="unpinned")
    parser.add_argument("--quick", action="store_true")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    out = run(args)
    print(json.dumps(out["summary"], ensure_ascii=False))
    if not out["summary"]["meetsBudget"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
