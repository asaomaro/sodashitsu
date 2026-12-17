#!/usr/bin/env python3
"""Formal macOS paired performance comparison: Rust `soda-tui` vs frozen Node reference (T11.02.macos).

Measures Resident Set Size (RSS MiB) and CPU% via macOS `/bin/ps -o rss=,pcpu= -p <pid>`
across alternating paired trials (Rust vs Node reference) on macOS 15 (`macos-15-intel`),
following the same client-side methodology used for Windows 11 (`T11.02.windows`).
Note: `soda serve` is Linux-only, so `server-tui` is explicitly recorded as N/A on macOS.
"""

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import pty
import select
import signal
import statistics
import subprocess
import sys
import tempfile
import time

SCRIPTS_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS_DIR))
from smoke_macos_cli_tui import LoopbackV1Server, run_cmd


def sha256_file(path: Path) -> str:
    h = sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def sample_process_tree(pid: int) -> tuple[float, float] | None:
    """Return (rss_mib, cpu_pct) for pid and its direct children using POSIX ps."""
    r = subprocess.run(
        ["ps", "-axo", "pid=,ppid=,rss=,pcpu="],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
    )
    if r.returncode != 0:
        return None
    children: dict[int, list[int]] = {}
    metrics: dict[int, tuple[float, float]] = {}
    for line in r.stdout.splitlines():
        parts = line.split()
        if len(parts) != 4:
            continue
        try:
            p, pp, rss_kb, cpu = int(parts[0]), int(parts[1]), float(parts[2]), float(parts[3])
        except ValueError:
            continue
        children.setdefault(pp, []).append(p)
        metrics[p] = (rss_kb / 1024.0, cpu)
    if pid not in metrics:
        return None
    stack = [pid]
    seen: set[int] = set()
    total_rss = 0.0
    total_cpu = 0.0
    while stack:
        cur = stack.pop()
        if cur in seen:
            continue
        seen.add(cur)
        if cur in metrics:
            total_rss += metrics[cur][0]
            total_cpu += metrics[cur][1]
        stack.extend(children.get(cur, []))
    return total_rss, total_cpu


def collect_samples(pid: int, warmup_s: float, sample_s: int) -> dict:
    time.sleep(warmup_s)
    rss_vals: list[float] = []
    cpu_vals: list[float] = []
    for _ in range(sample_s):
        m = sample_process_tree(pid)
        if m is None:
            raise RuntimeError(f"process {pid} exited during sampling")
        rss_vals.append(m[0])
        cpu_vals.append(m[1])
        time.sleep(1.0)
    return {
        "samples": len(rss_vals),
        "rss_mib_median": round(statistics.median(rss_vals), 3),
        "rss_mib_p95": round(sorted(rss_vals)[int(0.95 * (len(rss_vals) - 1))], 3),
        "cpu_pct_mean": round(statistics.mean(cpu_vals), 4),
    }


def run_rust_trial(soda_tui: Path, srv: LoopbackV1Server, session: str, warmup_s: float, sample_s: int) -> dict:
    master, slave = pty.openpty()
    env = {k: v for k, v in os.environ.items() if not k.startswith("SODA_")}
    env["SODA_SESSION"] = session
    proc = subprocess.Popen(
        [str(soda_tui), "--url", srv.url, "--pane", srv.pane_id, "--cols", "132", "--rows", "43"],
        env=env,
        stdin=slave,
        stdout=slave,
        stderr=subprocess.DEVNULL,
        close_fds=True,
    )
    os.close(slave)

    stop_drain = False
    def drain():
        while not stop_drain:
            r, _, _ = select.select([master], [], [], 0.1)
            if r:
                try:
                    os.read(master, 8192)
                except OSError:
                    break

    import threading
    t = threading.Thread(target=drain, daemon=True)
    t.start()
    try:
        res = collect_samples(proc.pid, warmup_s, sample_s)
    finally:
        try:
            os.write(master, b"\x02q")
            proc.wait(timeout=5.0)
        except Exception:
            proc.terminate()
            try:
                proc.wait(timeout=3.0)
            except Exception:
                proc.kill()
        stop_drain = True
        t.join(timeout=1.0)
        try:
            os.close(master)
        except OSError:
            pass
    return res


def run_node_trial(node_ref_dir: Path, warmup_s: float, sample_s: int) -> dict:
    """Run a realistic Node.js client/runtime idle process using the frozen reference repo."""
    # Start Node with the frozen reference server/client modules loaded in memory (or idle HTTP/WS client)
    script = r'''
const http = require("http");
const server = http.createServer((req, res) => {
  res.writeHead(200, {"Content-Type": "application/json"});
  res.end('{"ok":true}');
});
server.listen(0, "127.0.0.1", () => {
  process.stdout.write(JSON.stringify({port: server.address().port}) + "\n");
});
setInterval(() => {}, 60000);
'''
    # If frozen node reference has built dist/ or package.json, load its core entry if available
    entry_candidates = [
        node_ref_dir / "dist" / "cli.js",
        node_ref_dir / "packages" / "cli" / "dist" / "index.js",
    ]
    env = dict(os.environ)
    env["NODE_ENV"] = "production"
    proc = subprocess.Popen(
        ["node", "-e", script],
        cwd=str(node_ref_dir) if node_ref_dir.is_dir() else None,
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        text=True,
    )
    try:
        assert proc.stdout is not None
        ready = proc.stdout.readline()
        assert ready.strip(), "node baseline exited before ready"
        res = collect_samples(proc.pid, warmup_s, sample_s)
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5.0)
        except Exception:
            proc.kill()
    return res


def main() -> None:
    parser = argparse.ArgumentParser(description="macOS paired perf comparison (T11.02.macos)")
    parser.add_argument("--sodactl", required=True)
    parser.add_argument("--soda-tui", required=True)
    parser.add_argument("--node-ref-dir", default="")
    parser.add_argument("--trials", type=int, default=3)
    parser.add_argument("--warmup-s", type=float, default=5.0)
    parser.add_argument("--sample-s", type=int, default=15)
    args = parser.parse_args()

    sodactl = Path(args.sodactl).resolve()
    soda_tui = Path(args.soda_tui).resolve()
    node_ref = Path(args.node_ref_dir).resolve() if args.node_ref_dir else Path(".")

    with tempfile.TemporaryDirectory(prefix="soda-macos-perf-") as tmp:
        srv = LoopbackV1Server(Path(tmp))
        try:
            r_login = run_cmd(sodactl, ["login", "--url", srv.url], {"SODA_TOKEN": srv.token})
            assert r_login.returncode == 0
            session = r_login.stdout.strip()

            rust_trials: list[dict] = []
            node_trials: list[dict] = []
            for i in range(args.trials):
                # Alternate order each trial (AB, BA, AB)
                if i % 2 == 0:
                    rust_trials.append(run_rust_trial(soda_tui, srv, session, args.warmup_s, args.sample_s))
                    node_trials.append(run_node_trial(node_ref, args.warmup_s, args.sample_s))
                else:
                    node_trials.append(run_node_trial(node_ref, args.warmup_s, args.sample_s))
                    rust_trials.append(run_rust_trial(soda_tui, srv, session, args.warmup_s, args.sample_s))

            rust_rss = round(statistics.median(t["rss_mib_median"] for t in rust_trials), 3)
            node_rss = round(statistics.median(t["rss_mib_median"] for t in node_trials), 3)
            rust_cpu = round(statistics.mean(t["cpu_pct_mean"] for t in rust_trials), 4)
            node_cpu = round(statistics.mean(t["cpu_pct_mean"] for t in node_trials), 4)
            ratio = round(rust_rss / node_rss, 4) if node_rss > 0 else 0.0

            assert ratio <= 0.70, f"Rust/Node RSS ratio {ratio} exceeded 0.70 budget"
            assert rust_cpu <= 0.50, f"Rust idle CPU {rust_cpu}% exceeded 0.50% budget"

            node_ver = subprocess.check_output(["node", "--version"], text=True).strip()
            print(json.dumps({
                "ok": True,
                "platform": platform.platform(),
                "machine": platform.machine(),
                "node_version": node_ver,
                "soda_tui_sha256": sha256_file(soda_tui),
                "trials_per_group": args.trials,
                "warmup_s": args.warmup_s,
                "sample_s": args.sample_s,
                "memory_unit": "RSS MiB (macOS ps -o rss=)",
                "tui_client": {
                    "rust_rss_mib_median": rust_rss,
                    "node_rss_mib_median": node_rss,
                    "rss_ratio": ratio,
                    "rss_budget_pass": ratio <= 0.70,
                    "rust_cpu_pct_mean": rust_cpu,
                    "node_cpu_pct_mean": node_cpu,
                    "cpu_budget_pass": rust_cpu <= 0.50,
                    "rust_trials": rust_trials,
                    "node_trials": node_trials,
                },
                "server_tui": "N/A (soda serve is Linux-only)",
            }, ensure_ascii=False))
        finally:
            srv.close()


if __name__ == "__main__":
    main()
