#!/usr/bin/env python3
"""End-to-end smoke test for Linux live handoff (`soda handoff`) and `SODA_WEB_DIST_DIR`."""
import json
import os
import shutil
import signal
import subprocess
import tempfile
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SODA = ROOT / "target" / "release" / "soda"
SODACTL = ROOT / "target" / "release" / "sodactl"


def run_sodactl(args, env):
    res = subprocess.run(
        [str(SODACTL), *args],
        env=env,
        capture_output=True,
        text=True,
        timeout=15,
    )
    if res.returncode != 0:
        raise AssertionError(
            f"sodactl {args} failed ({res.returncode}): out={res.stdout!r} err={res.stderr!r}"
        )
    return json.loads(res.stdout) if res.stdout.strip() else None


def get_pane_status(url, session, pane_id):
    req = urllib.request.Request(
        f"{url}/api/v1/panes/{pane_id}/status",
        headers={"Cookie": f"soda_rust_session={session}"},
    )
    with urllib.request.urlopen(req, timeout=5) as resp:
        return json.loads(resp.read().decode("utf-8"))


def main():
    assert SODA.exists(), f"missing {SODA}"
    assert SODACTL.exists(), f"missing {SODACTL}"

    # 1. Verify handoff-preflight exits 0
    pf = subprocess.run([str(SODA), "handoff-preflight"], capture_output=True, text=True)
    assert pf.returncode == 0, f"handoff-preflight failed: {pf.returncode} {pf.stderr}"

    # 2. Verify `soda handoff` returns exit 3 when no server is running
    tmp = Path(tempfile.mkdtemp(prefix="soda-ho-"))
    try:
        state_dir = tmp / "state"
        state_dir.mkdir(mode=0o700)
        web_dist = tmp / "web"
        (web_dist / "assets").mkdir(parents=True)
        (web_dist / "index.html").write_text("<html>SODA_DISK_OVERRIDE_OK</html>", encoding="utf-8")

        not_running = subprocess.run(
            [str(SODA), "handoff", "--state-dir", str(state_dir)],
            capture_output=True,
            text=True,
        )
        assert not_running.returncode == 3, f"expected exit 3, got {not_running.returncode}: {not_running.stderr}"

        # 3. Start `soda serve` with SODA_WEB_DIST_DIR
        server_env = os.environ.copy()
        server_env["SODA_WEB_DIST_DIR"] = str(web_dist)
        proc = subprocess.Popen(
            [str(SODA), "serve", "--state-dir", str(state_dir), "--listen", "127.0.0.1:0"],
            env=server_env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            token = None
            url = None
            deadline = time.time() + 15
            while time.time() < deadline and (token is None or url is None):
                if token is None:
                    line = proc.stderr.readline()
                    if line:
                        msg = json.loads(line)
                        if msg.get("event") == "token_created":
                            token = msg["token"]
                if url is None:
                    line = proc.stdout.readline()
                    if line:
                        msg = json.loads(line)
                        if msg.get("event") == "ready":
                            url = msg["url"]
            assert token and url, f"server failed to start: token={bool(token)} url={url}"

            # 4. Verify SODA_WEB_DIST_DIR serves the disk file without rebuilding soda
            with urllib.request.urlopen(f"{url}/", timeout=5) as resp:
                body = resp.read().decode("utf-8")
            assert "SODA_DISK_OVERRIDE_OK" in body, f"unexpected body: {body!r}"

            # Update disk file on the fly and verify immediate reload!
            (web_dist / "index.html").write_text("<html>SODA_DISK_UPDATED_V2</html>", encoding="utf-8")
            with urllib.request.urlopen(f"{url}/", timeout=5) as resp:
                body2 = resp.read().decode("utf-8")
            assert "SODA_DISK_UPDATED_V2" in body2, f"unexpected updated body: {body2!r}"

            # 5. Login via sodactl and create a workspace with a live shell
            cli_env = os.environ.copy()
            cli_env["SODA_TOKEN"] = token
            login_res = subprocess.run(
                [str(SODACTL), "login", "--url", url],
                env=cli_env,
                capture_output=True,
                text=True,
                timeout=15,
            )
            assert login_res.returncode == 0, f"login failed: {login_res.stdout!r} {login_res.stderr!r}"
            session = login_res.stdout.strip()
            assert session, "empty session from sodactl login"
            cli_env["SODA_SESSION"] = session

            ws = run_sodactl(
                ["workspace", "create", "--cwd", "/tmp", "--shell", "/bin/sh", "--url", url],
                cli_env,
            )
            pane_id = ws["pane_id"]
            before = get_pane_status(url, session, pane_id)
            assert before["status"] == "running", f"expected running before handoff: {before}"
            pid_before = before["pid"]
            assert isinstance(pid_before, int) and pid_before > 0

            # 6. Run `soda handoff --state-dir <state_dir>`!
            ho = subprocess.run(
                [str(SODA), "handoff", "--state-dir", str(state_dir)],
                capture_output=True,
                text=True,
                timeout=20,
            )
            assert ho.returncode == 0, f"soda handoff failed ({ho.returncode}): out={ho.stdout!r} err={ho.stderr!r}"
            assert "1 pane(s) kept running" in ho.stdout, f"unexpected handoff stdout: {ho.stdout!r}"

            # 7. Verify the SAME server URL is up and the SAME shell PID is still running!
            after = get_pane_status(url, session, pane_id)
            assert after["status"] == "running", f"expected running after handoff: {after}"
            assert after["pid"] == pid_before, f"PID changed across handoff: {pid_before} -> {after['pid']}"

            print(
                f"PASS: SODA_WEB_DIST_DIR live reload + soda handoff kept PID {pid_before} alive across execve!"
            )
        finally:
            if proc.poll() is None:
                proc.send_signal(signal.SIGTERM)
                try:
                    proc.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=5)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
