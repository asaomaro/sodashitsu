#!/usr/bin/env python3
"""Read-only Windows process-tree memory (Private Bytes & Working Set) and CPU collector.

Runs under native Windows Python (stdlib ctypes only; no third-party dependencies).
Does not start/stop target processes or read argv/environment/conversations.
"""

from __future__ import annotations

import argparse
import ctypes
from ctypes import wintypes
import json
import sys
import time
from pathlib import Path

PROCESS_QUERY_INFORMATION = 0x0400
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
PROCESS_VM_READ = 0x0010
TH32CS_SNAPPROCESS = 0x00000002
INVALID_HANDLE_VALUE = ctypes.c_void_p(-1).value
MAX_PATH = 260


class FILETIME(ctypes.Structure):
    _fields_ = [("dwLowDateTime", wintypes.DWORD), ("dwHighDateTime", wintypes.DWORD)]

    def to_int(self) -> int:
        return (int(self.dwHighDateTime) << 32) | int(self.dwLowDateTime)


class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [
        ("dwSize", wintypes.DWORD),
        ("cntUsage", wintypes.DWORD),
        ("th32ProcessID", wintypes.DWORD),
        ("th32DefaultHeapID", ctypes.c_size_t),
        ("th32ModuleID", wintypes.DWORD),
        ("cntThreads", wintypes.DWORD),
        ("th32ParentProcessID", wintypes.DWORD),
        ("pcPriClassBase", ctypes.c_long),
        ("dwFlags", wintypes.DWORD),
        ("szExeFile", wintypes.WCHAR * MAX_PATH),
    ]


class PROCESS_MEMORY_COUNTERS_EX(ctypes.Structure):
    _fields_ = [
        ("cb", wintypes.DWORD),
        ("PageFaultCount", wintypes.DWORD),
        ("PeakWorkingSetSize", ctypes.c_size_t),
        ("WorkingSetSize", ctypes.c_size_t),
        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
        ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
        ("PagefileUsage", ctypes.c_size_t),
        ("PeakPagefileUsage", ctypes.c_size_t),
        ("PrivateUsage", ctypes.c_size_t),
    ]


def _win32_apis():
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    psapi = ctypes.WinDLL("psapi", use_last_error=True)

    kernel32.CreateToolhelp32Snapshot.argtypes = [wintypes.DWORD, wintypes.DWORD]
    kernel32.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
    kernel32.Process32FirstW.argtypes = [wintypes.HANDLE, ctypes.POINTER(PROCESSENTRY32W)]
    kernel32.Process32FirstW.restype = wintypes.BOOL
    kernel32.Process32NextW.argtypes = [wintypes.HANDLE, ctypes.POINTER(PROCESSENTRY32W)]
    kernel32.Process32NextW.restype = wintypes.BOOL
    kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel32.OpenProcess.restype = wintypes.HANDLE
    kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel32.CloseHandle.restype = wintypes.BOOL
    kernel32.GetProcessTimes.argtypes = [
        wintypes.HANDLE,
        ctypes.POINTER(FILETIME),
        ctypes.POINTER(FILETIME),
        ctypes.POINTER(FILETIME),
        ctypes.POINTER(FILETIME),
    ]
    kernel32.GetProcessTimes.restype = wintypes.BOOL

    psapi.GetProcessMemoryInfo.argtypes = [
        wintypes.HANDLE,
        ctypes.POINTER(PROCESS_MEMORY_COUNTERS_EX),
        wintypes.DWORD,
    ]
    psapi.GetProcessMemoryInfo.restype = wintypes.BOOL
    return kernel32, psapi


def snapshot_process_parents(kernel32) -> dict[int, tuple[int, str]]:
    """Return mapping pid -> (ppid, exe_name) via Toolhelp32."""
    snap = kernel32.CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
    if snap == INVALID_HANDLE_VALUE or not snap:
        raise OSError(f"CreateToolhelp32Snapshot failed: {ctypes.get_last_error()}")
    try:
        entry = PROCESSENTRY32W()
        entry.dwSize = ctypes.sizeof(PROCESSENTRY32W)
        table: dict[int, tuple[int, str]] = {}
        ok = kernel32.Process32FirstW(snap, ctypes.byref(entry))
        while ok:
            table[int(entry.th32ProcessID)] = (int(entry.th32ParentProcessID), str(entry.szExeFile))
            ok = kernel32.Process32NextW(snap, ctypes.byref(entry))
        return table
    finally:
        kernel32.CloseHandle(snap)


def descendant_pids(table: dict[int, tuple[int, str]], roots: list[int]) -> list[int]:
    children: dict[int, list[int]] = {}
    for pid, (ppid, _) in table.items():
        children.setdefault(ppid, []).append(pid)
    seen: set[int] = set()
    stack = [r for r in roots if r in table]
    while stack:
        cur = stack.pop()
        if cur in seen:
            continue
        seen.add(cur)
        for child in children.get(cur, ()):
            if child not in seen:
                stack.append(child)
    return sorted(seen)


def read_process_stats(kernel32, psapi, pid: int) -> dict | None:
    """Read CreationTime, Kernel+User CPU (100ns), PrivateUsage, and WorkingSetSize for pid."""
    handle = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, False, pid)
    if not handle:
        handle = kernel32.OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, False, pid)
    if not handle:
        return None
    try:
        ct, et, kt, ut = FILETIME(), FILETIME(), FILETIME(), FILETIME()
        if not kernel32.GetProcessTimes(handle, ctypes.byref(ct), ctypes.byref(et), ctypes.byref(kt), ctypes.byref(ut)):
            return None
        pmc = PROCESS_MEMORY_COUNTERS_EX()
        pmc.cb = ctypes.sizeof(PROCESS_MEMORY_COUNTERS_EX)
        if not psapi.GetProcessMemoryInfo(handle, ctypes.byref(pmc), pmc.cb):
            return None
        return {
            "pid": pid,
            "creationTime": ct.to_int(),
            "cpu100ns": kt.to_int() + ut.to_int(),
            "privateBytes": int(pmc.PrivateUsage),
            "workingSetBytes": int(pmc.WorkingSetSize),
        }
    finally:
        kernel32.CloseHandle(handle)


def sleep_until_ns(target_ns: int, clock=time.monotonic_ns, sleep=time.sleep) -> int:
    """Sleep until clock() >= target_ns, guarding against sub-millisecond early wakeups."""
    while True:
        now = clock()
        rem_ns = target_ns - now
        if rem_ns <= 0:
            return now
        if rem_ns > 2_000_000:
            sleep((rem_ns - 1_000_000) / 1_000_000_000.0)
        else:
            sleep(0.0005)


def collect_samples(
    roots: list[int],
    *,
    tree: bool,
    warmup_seconds: int,
    count: int,
    interval_ms: int,
    index: int,
) -> dict:
    kernel32, psapi = _win32_apis()

    def current_group() -> tuple[list[int], dict[int, dict]]:
        if tree:
            table = snapshot_process_parents(kernel32)
            pids = descendant_pids(table, roots)
        else:
            pids = sorted(set(roots))
        stats: dict[int, dict] = {}
        for p in pids:
            st = read_process_stats(kernel32, psapi, p)
            if st is not None:
                stats[p] = st
        return pids, stats

    if warmup_seconds > 0:
        end_warmup = time.monotonic_ns() + int(warmup_seconds * 1_000_000_000)
        sleep_until_ns(end_warmup)

    failure: str | None = None
    noise: list[str] = []
    samples: list[dict] = []

    t0_ns = time.monotonic_ns()
    _, prev_stats = current_group()
    if not prev_stats or any(r not in prev_stats for r in roots):
        failure = "root PID missing at measurement start"
        return {
            "trial": {
                "index": index,
                "warmupSeconds": warmup_seconds,
                "sampleIntervalMs": interval_ms,
                "failure": failure,
                "noise": noise,
                "samples": samples,
            },
            "beforePids": {str(p): s["creationTime"] for p, s in sorted(prev_stats.items())},
            "afterPids": {},
        }

    known_creation: dict[int, int] = {p: s["creationTime"] for p, s in prev_stats.items()}
    before_pids = {str(p): c for p, c in sorted(known_creation.items())}
    prev_cpu: dict[int, int] = {p: s["cpu100ns"] for p, s in prev_stats.items()}
    prev_wall_ns = t0_ns
    interval_ns = interval_ms * 1_000_000

    for i in range(1, count + 1):
        target_ns = t0_ns + i * interval_ns
        now_ns = sleep_until_ns(target_ns)
        _, cur_stats = current_group()
        if any(r not in cur_stats for r in roots):
            failure = f"root PID exited during sample {i}"
            break
        reused = [
            p for p, s in cur_stats.items() if p in known_creation and known_creation[p] != s["creationTime"]
        ]
        if reused:
            failure = f"PID reuse detected: {reused}"
            break
        for p, s in cur_stats.items():
            known_creation.setdefault(p, s["creationTime"])

        dt_s = max((now_ns - prev_wall_ns) / 1_000_000_000.0, 1e-6)
        delta_100ns = 0
        for p, s in cur_stats.items():
            prev_val = prev_cpu.get(p)
            if prev_val is not None:
                delta_100ns += max(0, s["cpu100ns"] - prev_val)
            prev_cpu[p] = s["cpu100ns"]
        cpu_pct = 100.0 * (delta_100ns / 10_000_000.0) / dt_s
        priv_bytes = sum(s["privateBytes"] for s in cur_stats.values())
        ws_bytes = sum(s["workingSetBytes"] for s in cur_stats.values())
        elapsed_ms = (now_ns - t0_ns) / 1_000_000.0
        samples.append(
            {
                "elapsedMs": round(elapsed_ms, 3),
                "privateBytes": priv_bytes,
                "workingSetBytes": ws_bytes,
                "cpuPercent": round(cpu_pct, 4),
                "pidCount": len(cur_stats),
            }
        )
        prev_wall_ns = now_ns

    _, after_stats = current_group()
    after_pids = {str(p): s["creationTime"] for p, s in sorted(after_stats.items())}
    return {
        "trial": {
            "index": index,
            "warmupSeconds": warmup_seconds,
            "sampleIntervalMs": interval_ms,
            "failure": failure,
            "noise": noise,
            "samples": samples,
        },
        "beforePids": before_pids,
        "afterPids": after_pids,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Read-only Windows process memory/CPU collector")
    ap.add_argument("--pid", type=int, action="append", required=True, help="Root Windows PID(s)")
    ap.add_argument("--tree", action="store_true", help="Include all descendant PIDs under root PID(s)")
    ap.add_argument("--warmup", type=int, default=60, help="Warmup seconds before sampling")
    ap.add_argument("--count", type=int, default=180, help="Number of samples")
    ap.add_argument("--interval-ms", type=int, default=1000, help="Sample interval in ms")
    ap.add_argument("--index", type=int, default=0, help="Trial index")
    ap.add_argument("--out", type=Path, required=True, help="Output JSON path")
    args = ap.parse_args()

    result = collect_samples(
        args.pid,
        tree=args.tree,
        warmup_seconds=args.warmup,
        count=args.count,
        interval_ms=args.interval_ms,
        index=args.index,
    )
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    return 0 if result["trial"]["failure"] is None else 1


if __name__ == "__main__":
    raise SystemExit(main())
