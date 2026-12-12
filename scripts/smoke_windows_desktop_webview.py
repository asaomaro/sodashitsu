#!/usr/bin/env python3
"""Real Windows 11 WebView2 smoke test for `soda-desktop-webview.exe` (T10.02.windows)."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request


REPO_ROOT = Path(__file__).resolve().parent.parent
WIN_NODE_EXE = Path("/mnt/c/Program Files/nodejs/node.exe")


def run_cmd_echo(var_name: str) -> str:
    res = subprocess.run(
        ["cmd.exe", "/c", f"echo %{var_name}%"],
        cwd="/mnt/c",
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=True,
    )
    val = res.stdout.strip().splitlines()[-1].strip()
    if not val or val == f"%{var_name}%":
        raise RuntimeError(f"Failed to resolve Windows %{var_name}%: {res.stdout!r}")
    return val


def wslpath(path: str, to_windows: bool = False) -> str:
    flag = "-w" if to_windows else "-u"
    res = subprocess.run(
        ["wslpath", flag, path],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=True,
    )
    return res.stdout.strip()


def pick_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def http_json(url: str, method: str = "GET", body: dict | None = None, headers: dict | None = None):
    data = json.dumps(body).encode("utf-8") if body is not None else None
    req_headers = {"Content-Type": "application/json"} if body is not None else {}
    if headers:
        req_headers.update(headers)
    req = urllib.request.Request(url, data=data, headers=req_headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=10) as resp:
            raw = resp.read().decode("utf-8", errors="replace")
            return resp.status, json.loads(raw) if raw.strip() else None, dict(resp.headers)
    except urllib.error.HTTPError as e:
        raw = e.read().decode("utf-8", errors="replace")
        try:
            parsed = json.loads(raw) if raw.strip() else None
        except Exception:
            parsed = raw
        return e.code, parsed, dict(e.headers)


def start_isolated_soda(soda_bin: Path, tmp_dir: Path, port: int):
    home_dir = tmp_dir / "home"
    state_dir = tmp_dir / "state"
    work_dir = tmp_dir / "workspace"
    for d in (home_dir, state_dir, work_dir):
        d.mkdir(parents=True, exist_ok=True)
        os.chmod(d, 0o700)

    env = os.environ.copy()
    env["HOME"] = str(home_dir)
    env["XDG_CONFIG_HOME"] = str(home_dir / ".config")
    env["XDG_DATA_HOME"] = str(home_dir / ".local" / "share")
    env["XDG_STATE_HOME"] = str(home_dir / ".local" / "state")
    env["SHELL"] = "/bin/bash"

    log_path = tmp_dir / "soda.log"
    proc = subprocess.Popen(
        [
            str(soda_bin),
            "serve",
            "--state-dir",
            str(state_dir),
            "--listen",
            f"127.0.0.1:{port}",
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        env=env,
        cwd=str(work_dir),
    )

    token = None
    lines = []
    deadline = time.time() + 20.0
    while time.time() < deadline:
        line = proc.stdout.readline()
        if not line:
            if proc.poll() is not None:
                break
            time.sleep(0.05)
            continue
        lines.append(line)
        if "token:" in line.lower() or "ログイン" in line or "token=" in line.lower():
            for part in line.replace("=", " ").split():
                if len(part) >= 24 and all(c.isalnum() or c in "-_" for c in part):
                    token = part
        # Also check JSON/text token line
        if token is None:
            stripped = line.strip()
            if stripped.startswith("{") and "token" in stripped:
                try:
                    obj = json.loads(stripped)
                    if isinstance(obj.get("token"), str):
                        token = obj["token"]
                except Exception:
                    pass
        if token:
            break

    log_path.write_text("".join(lines), encoding="utf-8")
    if not token:
        proc.terminate()
        raise RuntimeError(f"Failed to capture soda token. Output:\n{''.join(lines)}")

    # Wait for HTTP readiness
    base = f"http://127.0.0.1:{port}"
    deadline = time.time() + 10.0
    while time.time() < deadline:
        try:
            code, _, _ = http_json(f"{base}/api/v1/state")
            if code in (200, 401):
                break
        except Exception:
            time.sleep(0.1)
    return proc, token, state_dir, work_dir


def find_win_webview_pids_and_titles() -> list[tuple[int, str, int]]:
    ps = (
        "$OutputEncoding = [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); "
        "Get-Process -Name 'soda-desktop-webview' -ErrorAction SilentlyContinue | "
        "ForEach-Object { [PSCustomObject]@{ Id = $_.Id; Title = $_.MainWindowTitle; Handle = [int64]$_.MainWindowHandle } } | "
        "ConvertTo-Json -Compress"
    )
    res = subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", ps],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
    )
    out = res.stdout.strip()
    if not out:
        return []
    data = json.loads(out)
    if isinstance(data, dict):
        data = [data]
    return [(int(item["Id"]), str(item.get("Title") or ""), int(item.get("Handle") or 0)) for item in data]


def wait_for_win_window(expected_title: str, timeout: float = 20.0) -> int:
    deadline = time.time() + timeout
    last = []
    while time.time() < deadline:
        last = find_win_webview_pids_and_titles()
        for pid, title, handle in last:
            if handle != 0 and title == expected_title:
                return pid
        time.sleep(0.2)
    raise RuntimeError(f"Timed out waiting for Win32 window title {expected_title!r}; seen={last!r}")


def close_win_window(win_pid: int) -> None:
    ps = (
        f"$p = Get-Process -Id {win_pid} -ErrorAction SilentlyContinue; "
        "if ($p) { [void]$p.CloseMainWindow() }"
    )
    subprocess.run(
        ["powershell.exe", "-NoProfile", "-Command", ps],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=True,
    )


def launch_webview(exe_wsl: Path, args: list[str], win_user_data_dir: str, cdp_port: int):
    env = os.environ.copy()
    env["WEBVIEW2_USER_DATA_FOLDER"] = win_user_data_dir
    env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={cdp_port}"
    env["WSLENV"] = "WEBVIEW2_USER_DATA_FOLDER/w:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS/w"
    return subprocess.Popen(
        [str(exe_wsl), *args],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        env=env,
    )


def run_driver(driver_win: str, extra_args: list[str]) -> dict:
    res = subprocess.run(
        [str(WIN_NODE_EXE), driver_win, *extra_args],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=90,
    )
    if res.returncode != 0:
        raise RuntimeError(
            f"CDP driver failed (exit {res.returncode}):\nSTDOUT:\n{res.stdout}\nSTDERR:\n{res.stderr}"
        )
    lines = [l.strip() for l in res.stdout.splitlines() if l.strip()]
    return json.loads(lines[-1])


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--soda", default=str(REPO_ROOT / "target" / "release" / "soda"))
    parser.add_argument("--webview-exe", default=None)
    args = parser.parse_args()

    win_temp = run_cmd_echo("TEMP")
    win_temp_wsl = Path(wslpath(win_temp, to_windows=False))
    exe_wsl = Path(args.webview_exe) if args.webview_exe else (win_temp_wsl / "soda-win-target" / "release" / "soda-desktop-webview.exe")
    soda_bin = Path(args.soda).resolve()

    if not exe_wsl.is_file():
        raise FileNotFoundError(f"Windows webview binary not found: {exe_wsl}")
    if not soda_bin.is_file():
        raise FileNotFoundError(f"Linux soda binary not found: {soda_bin}")
    if not WIN_NODE_EXE.is_file():
        raise FileNotFoundError(f"Windows node.exe not found: {WIN_NODE_EXE}")

    with exe_wsl.open("rb") as f:
        magic = f.read(2)
    assert magic == b"MZ", f"Expected PE MZ header, got {magic!r}"
    exe_sha = sha256_file(exe_wsl)
    soda_sha = sha256_file(soda_bin)

    # 1. CLI boundary checks
    cli_help = subprocess.run(
        [str(exe_wsl), "--help"],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        timeout=15,
    )
    assert cli_help.returncode == 0 and "Usage: soda-desktop-webview" in cli_help.stdout, (
        f"--help failed: rc={cli_help.returncode} out={cli_help.stdout!r} err={cli_help.stderr!r}"
    )

    bad_cases = [
        ["--url", "http://example.invalid:3000"],
        ["--url", "http://127.0.0.1:4400", "--workspace", "269a3d25-03c5-489b-a0ae-c4473946e59b"],
        [
            "--url",
            "http://127.0.0.1:4400",
            "--workspace",
            "269a3d25-03c5-489b-a0ae-c4473946e59b",
            "--pane",
            "5b15d403-f80e-4307-b7ab-cc6db37a6678",
            "--run",
            "9D73D082-2340-497E-912B-FDF39449FFC0",
        ],
    ]
    for bad_args in bad_cases:
        res = subprocess.run(
            [str(exe_wsl), *bad_args],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=15,
        )
        assert res.returncode == 2, f"Expected exit 2 for {bad_args}, got {res.returncode}"

    tmp_dir = Path(tempfile.mkdtemp(prefix="soda-win-wv2-"))
    win_userdata_name = f"soda-wv2-userdata-{os.getpid()}-{int(time.time())}"
    win_userdata_wsl = win_temp_wsl / win_userdata_name
    win_userdata_wsl.mkdir(parents=True, exist_ok=True)
    win_userdata_win = wslpath(str(win_userdata_wsl), to_windows=True)
    driver_win = wslpath(str(REPO_ROOT / "scripts" / "win_cdp_webview_driver.mjs"), to_windows=True)

    soda_proc = None
    wv_procs = []
    try:
        soda_port = pick_free_port()
        soda_proc, token, state_dir, work_dir = start_isolated_soda(soda_bin, tmp_dir, soda_port)
        base = f"http://127.0.0.1:{soda_port}"

        # 2. Unauth 401 checks
        code_state, _, _ = http_json(f"{base}/api/v1/state")
        assert code_state == 401, f"Expected 401 for unauth /api/v1/state, got {code_state}"

        # Authenticate via API and create an isolated workspace + bash PTY
        code_login, login_body, login_hdrs = http_json(
            f"{base}/api/v1/login", method="POST", body={"token": token}
        )
        assert code_login == 200, f"API login failed: {code_login} {login_body}"
        cookie = login_hdrs.get("Set-Cookie") or login_hdrs.get("set-cookie") or ""
        session_cookie = cookie.split(";", 1)[0]
        auth_headers = {"Cookie": session_cookie}

        code_ws, ws_body, _ = http_json(
            f"{base}/api/v1/workspaces",
            method="POST",
            body={"cwd": str(work_dir), "shell": "/bin/bash"},
            headers=auth_headers,
        )
        assert code_ws in (200, 201) and ws_body, f"Workspace create failed: {code_ws} {ws_body}"
        ws_id = ws_body.get("workspace_id") or ws_body.get("id")
        pane_id = ws_body["pane_id"]
        code_st, st_body, _ = http_json(f"{base}/api/v1/panes/{pane_id}/status", headers=auth_headers)
        assert code_st == 200 and st_body, f"Pane status failed: {code_st} {st_body}"
        run_id = st_body["run_id"]
        assert ws_id and pane_id and run_id, f"Missing IDs: ws={ws_id} pane={pane_id} run={run_id}"

        # Unauth clipboard-image must return 401
        code_clip_unauth, _, _ = http_json(
            f"{base}/api/v1/panes/{pane_id}/clipboard-image",
            method="POST",
            body={},
        )
        assert code_clip_unauth == 401, f"Expected 401 for unauth clipboard-image, got {code_clip_unauth}"

        work_dir_win = wslpath(str(work_dir), to_windows=True)

        # 3. Ordinary WebView
        cdp_port_1 = pick_free_port()
        p1 = launch_webview(exe_wsl, ["--url", base], win_userdata_win, cdp_port_1)
        wv_procs.append(p1)
        win_pid_1 = wait_for_win_window("操舵室 WebView")
        ordinary_res = run_driver(
            driver_win,
            [
                "--mode=ordinary",
                f"--cdp-port={cdp_port_1}",
                f"--soda-port={soda_port}",
                f"--token={token}",
                f"--work-dir-linux={work_dir}",
                f"--work-dir-win={work_dir_win}",
            ],
        )

        # Verify server-side clipboard-images artifact exists
        clip_dir = state_dir / "clipboard-images"
        clip_files = list(clip_dir.glob("*.png")) if clip_dir.is_dir() else []
        assert len(clip_files) >= 1 and clip_files[0].stat().st_size > 0, (
            f"Expected saved PNG in {clip_dir}, found {clip_files}"
        )

        # Close via WM_CLOSE -> exit 0
        close_win_window(win_pid_1)
        rc1 = p1.wait(timeout=20)
        assert rc1 == 0, f"Ordinary WebView did not exit cleanly with 0: rc={rc1}"

        # Verify server-side run is still alive
        code_after_1, st_after_1, _ = http_json(f"{base}/api/v1/panes/{pane_id}/status", headers=auth_headers)
        assert code_after_1 == 200 and st_after_1["run_id"] == run_id, (
            f"PTY runId changed after ordinary close: {st_after_1}"
        )

        # 4. Relaunch with SAME WEBVIEW2_USER_DATA_FOLDER -> incognito credential isolation
        cdp_port_2 = pick_free_port()
        p2 = launch_webview(exe_wsl, ["--url", base], win_userdata_win, cdp_port_2)
        wv_procs.append(p2)
        win_pid_2 = wait_for_win_window("操舵室 WebView")
        incognito_res = run_driver(
            driver_win,
            [
                "--mode=relaunch-incognito",
                f"--cdp-port={cdp_port_2}",
                f"--soda-port={soda_port}",
            ],
        )
        close_win_window(win_pid_2)
        rc2 = p2.wait(timeout=20)
        assert rc2 == 0, f"Incognito relaunch WebView did not exit cleanly with 0: rc={rc2}"

        # 5. Dedicated agent WebView with same workspace/pane/run
        cdp_port_3 = pick_free_port()
        expected_href = f"{base}/#soda-native-agent={ws_id}&pane={pane_id}&run={run_id}"
        p3 = launch_webview(
            exe_wsl,
            ["--url", base, "--workspace", ws_id, "--pane", pane_id, "--run", run_id],
            win_userdata_win,
            cdp_port_3,
        )
        wv_procs.append(p3)
        win_pid_3 = wait_for_win_window("エージェント端末 WebView")
        agent_res = run_driver(
            driver_win,
            [
                "--mode=agent",
                f"--cdp-port={cdp_port_3}",
                f"--soda-port={soda_port}",
                f"--token={token}",
                f"--expected-href={expected_href}",
                f"--work-dir-linux={work_dir}",
                f"--work-dir-win={work_dir_win}",
            ],
        )
        close_win_window(win_pid_3)
        rc3 = p3.wait(timeout=20)
        assert rc3 == 0, f"Agent WebView did not exit cleanly with 0: rc={rc3}"

        # Verify server-side PTY run STILL alive after agent close
        code_after_3, st_after_3, _ = http_json(f"{base}/api/v1/panes/{pane_id}/status", headers=auth_headers)
        assert code_after_3 == 200 and st_after_3["run_id"] == run_id, (
            f"PTY runId changed after agent close: {st_after_3}"
        )

        summary = {
            "status": "PASS",
            "sodaSha256": soda_sha,
            "webviewExeSha256": exe_sha,
            "cliBoundary": {"helpExit": 0, "rejectedCasesExit2": len(bad_cases)},
            "unauth401": {"state": code_state, "clipboardImage": code_clip_unauth},
            "ordinary": ordinary_res,
            "clipboardFilesSaved": len(clip_files),
            "ordinaryCloseExit": rc1,
            "incognitoRelaunch": incognito_res,
            "incognitoCloseExit": rc2,
            "agent": agent_res,
            "agentCloseExit": rc3,
            "ptyRunContinued": True,
            "target": {"workspace": ws_id, "pane": pane_id, "run": run_id},
        }
        print(json.dumps(summary, ensure_ascii=False, indent=2))
        return 0
    finally:
        for p in wv_procs:
            if p.poll() is None:
                p.terminate()
                try:
                    p.wait(timeout=5)
                except Exception:
                    p.kill()
        if soda_proc is not None and soda_proc.poll() is None:
            soda_proc.send_signal(signal.SIGTERM)
            try:
                soda_proc.wait(timeout=10)
            except Exception:
                soda_proc.kill()
        shutil.rmtree(tmp_dir, ignore_errors=True)
        shutil.rmtree(win_userdata_wsl, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
