#!/usr/bin/env python3
"""Real Windows 11 native Win32 GUI smoke test for `soda-desktop-screenshot.exe` (T10.03.windows-capture)."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import time

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

from smoke_windows_desktop_webview import run_cmd_echo, sha256_file, wslpath

PS_DRIVE_SCRIPT = r"""
$OutputEncoding = [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class Win32Driver {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr GetDlgItem(IntPtr hDlg, int nIDDlgItem);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr SendMessageW(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr SendMessageW(IntPtr hWnd, uint Msg, IntPtr wParam, StringBuilder lParam);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern bool PostMessageW(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern int GetWindowTextW(IntPtr hWnd, StringBuilder lpString, int nMaxCount);

    [DllImport("user32.dll")]
    public static extern bool GetWindowDisplayAffinity(IntPtr hWnd, out uint pdwAffinity);

    public static string GetText(IntPtr hWnd) {
        var sb = new StringBuilder(512);
        int len = GetWindowTextW(hWnd, sb, sb.Capacity);
        return sb.ToString(0, Math.Max(0, len));
    }

    public static string GetListItem(IntPtr listHwnd, int idx) {
        var sb = new StringBuilder(512);
        SendMessageW(listHwnd, 0x0189, (IntPtr)idx, sb); // LB_GETTEXT
        return sb.ToString();
    }
}
"@

$exePath = $env:SODA_WIN_SHOT_EXE
$savePath = $env:SODA_WIN_SHOT_SAVE
$mode = $env:SODA_WIN_SHOT_MODE

$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $exePath
if ($savePath) {
    $psi.Arguments = "--save-path `"$savePath`""
}
$psi.UseShellExecute = $false
$proc = [System.Diagnostics.Process]::Start($psi)

try {
    $hwnd = [IntPtr]::Zero
    $deadline = (Get-Date).AddSeconds(15)
    while ((Get-Date) -lt $deadline) {
        $proc.Refresh()
        if ($proc.HasExited) { throw "Process exited early with code $($proc.ExitCode)" }
        if ($proc.MainWindowHandle -ne [IntPtr]::Zero -and $proc.MainWindowTitle -eq "画面取得") {
            $hwnd = $proc.MainWindowHandle
            break
        }
        Start-Sleep -Milliseconds 100
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "Timed out waiting for 画面取得 window" }

    [uint32]$affinity = 0
    $affOk = [Win32Driver]::GetWindowDisplayAffinity($hwnd, [ref]$affinity)
    $listHwnd = [Win32Driver]::GetDlgItem($hwnd, 101)
    $statusHwnd = [Win32Driver]::GetDlgItem($hwnd, 106)
    $count = [int][Win32Driver]::SendMessageW($listHwnd, 0x018B, [IntPtr]::Zero, [IntPtr]::Zero) # LB_GETCOUNT
    $firstMonitor = if ($count -gt 0) { [Win32Driver]::GetListItem($listHwnd, 0) } else { "" }
    $initialStatus = [Win32Driver]::GetText($statusHwnd)

    # WM_COMMAND = 0x0111; IDC_REFRESH=102, IDC_CAPTURE=103, IDC_SAVE=104
    [void][Win32Driver]::SendMessageW($hwnd, 0x0111, [IntPtr]102, [IntPtr]::Zero)
    $afterRefreshStatus = [Win32Driver]::GetText($statusHwnd)

    $afterCaptureStatus = ""
    $afterSecondCaptureStatus = ""
    $afterSaveStatus = ""
    if ($mode -eq "capture-save") {
        [void][Win32Driver]::SendMessageW($hwnd, 0x0111, [IntPtr]103, [IntPtr]::Zero)
        $afterCaptureStatus = [Win32Driver]::GetText($statusHwnd)
        # Second capture without refresh must be rejected (single-use choice)
        [void][Win32Driver]::SendMessageW($hwnd, 0x0111, [IntPtr]103, [IntPtr]::Zero)
        $afterSecondCaptureStatus = [Win32Driver]::GetText($statusHwnd)
        [void][Win32Driver]::SendMessageW($hwnd, 0x0111, [IntPtr]104, [IntPtr]::Zero)
        $afterSaveStatus = [Win32Driver]::GetText($statusHwnd)
    }

    # WM_CLOSE = 0x0010
    [void][Win32Driver]::PostMessageW($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
    if (-not $proc.WaitForExit(15000)) {
        $proc.Kill()
        throw "Process did not exit after WM_CLOSE"
    }

    [PSCustomObject]@{
        title = "画面取得"
        affinityOk = $affOk
        affinity = $affinity
        monitorCount = $count
        firstMonitor = $firstMonitor
        initialStatus = $initialStatus
        afterRefreshStatus = $afterRefreshStatus
        afterCaptureStatus = $afterCaptureStatus
        afterSecondCaptureStatus = $afterSecondCaptureStatus
        afterSaveStatus = $afterSaveStatus
        exitCode = $proc.ExitCode
    } | ConvertTo-Json -Compress
} finally {
    if (-not $proc.HasExited) {
        try { $proc.Kill() } catch {}
    }
}
"""


def run_ps_case(exe_win: str, mode: str, save_win: str = "") -> dict:
    env = os.environ.copy()
    env["SODA_WIN_SHOT_EXE"] = exe_win
    env["SODA_WIN_SHOT_MODE"] = mode
    env["SODA_WIN_SHOT_SAVE"] = save_win
    env["WSLENV"] = "SODA_WIN_SHOT_EXE/w:SODA_WIN_SHOT_MODE/w:SODA_WIN_SHOT_SAVE/w"
    res = subprocess.run(
        [
            "powershell.exe",
            "-NoProfile",
            "-NonInteractive",
            "-InputFormat",
            "None",
            "-Command",
            PS_DRIVE_SCRIPT,
        ],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        env=env,
        timeout=45,
    )
    if res.returncode != 0:
        raise RuntimeError(
            f"PowerShell driver failed (mode={mode}, exit={res.returncode}):\nSTDOUT:\n{res.stdout}\nSTDERR:\n{res.stderr}"
        )
    lines = [l.strip() for l in res.stdout.splitlines() if l.strip()]
    return json.loads(lines[-1])


def parse_png_ihdr(path: Path) -> tuple[int, int, int]:
    raw = path.read_bytes()
    assert raw[:8] == b"\x89PNG\r\n\x1a\n", f"invalid PNG signature: {raw[:8]!r}"
    assert raw[12:16] == b"IHDR", f"missing IHDR chunk: {raw[12:16]!r}"
    width, height = struct.unpack(">II", raw[16:24])
    return width, height, len(raw)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--exe", default=None)
    args = parser.parse_args()

    win_temp = run_cmd_echo("TEMP")
    win_temp_wsl = Path(wslpath(win_temp, to_windows=False))
    exe_wsl = (
        Path(args.exe)
        if args.exe
        else (win_temp_wsl / "soda-win-target" / "release" / "soda-desktop-screenshot.exe")
    )
    if not exe_wsl.is_file():
        raise FileNotFoundError(f"Windows screenshot binary not found: {exe_wsl}")
    with exe_wsl.open("rb") as f:
        magic = f.read(2)
    assert magic == b"MZ", f"Expected PE MZ header, got {magic!r}"
    exe_sha = sha256_file(exe_wsl)
    exe_win = wslpath(str(exe_wsl), to_windows=True)

    # 1. CLI boundary checks
    help_res = subprocess.run(
        [str(exe_wsl), "--help"],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=15,
    )
    assert help_res.returncode == 0 and "Usage: soda-desktop-screenshot" in help_res.stdout, help_res

    bad_cases = [["--unknown-flag"], ["--save-path"]]
    for bad in bad_cases:
        r = subprocess.run(
            [str(exe_wsl), *bad],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=15,
        )
        assert r.returncode == 2, f"expected exit 2 for {bad}, got {r.returncode}"

    run_dir_wsl = win_temp_wsl / f"soda-win-shot-smoke-{os.getpid()}-{int(time.time())}"
    run_dir_wsl.mkdir(parents=True, exist_ok=True)
    try:
        # 2. List & refresh without capture -> close exit 0, zero files created
        unused_path_wsl = run_dir_wsl / "never-created.png"
        unused_path_win = wslpath(str(unused_path_wsl), to_windows=True)
        cancel_res = run_ps_case(exe_win, "cancel", unused_path_win)
        assert cancel_res["exitCode"] == 0, cancel_res
        assert cancel_res["affinityOk"] is True and cancel_res["affinity"] == 0x11, cancel_res
        assert cancel_res["monitorCount"] >= 1, cancel_res
        assert "未取得" in cancel_res["initialStatus"] and "未取得" in cancel_res["afterRefreshStatus"], cancel_res
        assert not unused_path_wsl.exists(), "cancel without capture must not create any file"

        # 3. Real capture -> preview -> save new PNG -> verify IHDR dimensions match real monitor
        out_png_wsl = run_dir_wsl / "captured.png"
        out_png_win = wslpath(str(out_png_wsl), to_windows=True)
        save_res = run_ps_case(exe_win, "capture-save", out_png_win)
        assert save_res["exitCode"] == 0, save_res
        assert save_res["affinityOk"] is True and save_res["affinity"] == 0x11, save_res
        assert "取得完了" in save_res["afterCaptureStatus"] and "回数 1" in save_res["afterCaptureStatus"], save_res
        assert "一度だけ取得" in save_res["afterSecondCaptureStatus"], save_res
        assert "保存完了" in save_res["afterSaveStatus"], save_res
        assert out_png_wsl.is_file(), f"expected saved PNG at {out_png_wsl}"

        png_w, png_h, png_len = parse_png_ihdr(out_png_wsl)
        assert 0 < png_w <= 8192 and 0 < png_h <= 8192 and png_w * png_h <= 16_777_216, (png_w, png_h)
        assert 0 < png_len <= 8 * 1024 * 1024, png_len
        m = re.search(r"(\d+)x(\d+)", save_res["firstMonitor"])
        assert m, f"could not parse monitor dimensions from {save_res['firstMonitor']!r}"
        assert (png_w, png_h) == (int(m.group(1)), int(m.group(2))), (
            f"PNG dimensions {(png_w, png_h)} != monitor {(m.group(1), m.group(2))}"
        )

        # 4. Existing file protection -> must NOT overwrite
        existing_wsl = run_dir_wsl / "existing.png"
        sentinel = b"SODASHITSU-EXISTING-FILE-SENTINEL-20261213"
        existing_wsl.write_bytes(sentinel)
        sentinel_sha = hashlib.sha256(sentinel).hexdigest()
        existing_win = wslpath(str(existing_wsl), to_windows=True)

        exist_res = run_ps_case(exe_win, "capture-save", existing_win)
        assert exist_res["exitCode"] == 0, exist_res
        assert "既存ファイルがあるため上書きしませんでした" in exist_res["afterSaveStatus"], exist_res
        assert existing_wsl.read_bytes() == sentinel, "existing file content was modified!"
        assert sha256_file(existing_wsl) == sentinel_sha

        summary = {
            "status": "PASS",
            "exeSha256": exe_sha,
            "cliBoundary": {"helpExit": 0, "rejectedCasesExit2": len(bad_cases)},
            "cancelWithoutCapture": cancel_res,
            "captureAndSave": {
                **save_res,
                "pngWidth": png_w,
                "pngHeight": png_h,
                "pngBytes": png_len,
            },
            "existingFilePreserved": {
                **exist_res,
                "sentinelSha256": sentinel_sha,
            },
        }
        print(json.dumps(summary, ensure_ascii=False, indent=2))
        return 0
    finally:
        shutil.rmtree(run_dir_wsl, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
