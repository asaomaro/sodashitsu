#!/usr/bin/env python3
"""Formal CLI + TUI + restart persistence smoke for workspace organization."""
import fcntl
import json
import os
import pty
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BIN_DIR = Path(os.environ.get("SODA_TEST_FIXED_BIN_DIR") or (ROOT / "target/release"))
SODA = BIN_DIR / "soda"
SODACTL = BIN_DIR / "sodactl"


def run_cli(args, env, check=True):
    proc = subprocess.run(
        [str(SODACTL), *args],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=20,
    )
    if check and proc.returncode != 0:
        raise AssertionError(f"sodactl {args} failed ({proc.returncode}): stdout={proc.stdout} stderr={proc.stderr}")
    return proc


def login_session(url, token):
    req = urllib.request.Request(
        f"{url}/api/v1/login",
        data=json.dumps({"token": token}).encode("utf-8"),
        headers={"content-type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=10) as resp:
        assert resp.status == 200
        cookie = (resp.headers.get("Set-Cookie") or "").split(";", 1)[0].strip()
        if "=" in cookie:
            return cookie.split("=", 1)[1]
    raise AssertionError(f"failed to obtain session cookie from Set-Cookie={resp.headers.get('Set-Cookie')!r}")


def start_server(state_dir, env, expect_token=True):
    proc = subprocess.Popen(
        [str(SODA), "serve", "--state-dir", str(state_dir), "--listen", "127.0.0.1:0"],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    url = None
    token = None
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        rlist, _, _ = select.select([proc.stdout, proc.stderr], [], [], 0.2)
        for stream in rlist:
            line = stream.readline()
            if not line:
                continue
            s = line.strip()
            if s.startswith("{"):
                try:
                    obj = json.loads(s)
                    if isinstance(obj.get("url"), str):
                        url = obj["url"]
                    if isinstance(obj.get("token"), str):
                        token = obj["token"]
                except json.JSONDecodeError:
                    pass
        if url and (token if expect_token else True):
            break
    if not url or (expect_token and not token):
        proc.terminate()
        raise AssertionError(f"soda serve startup incomplete (url={url}, token={'set' if token else 'missing'})")
    return proc, url, token


def stop_server(proc):
    proc.terminate()
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=5)


def exercise_tui_overlay_and_pty_return(url, state_dir, env, proof_path):
    """Open soda tui on an outer PTY, open Ctrl+B U, cancel with Esc, and prove PTY input returns."""
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 32, 100, 0, 0))
    def set_ctty():
        os.setsid()
        fcntl.ioctl(0, termios.TIOCSCTTY, 0)

    proc = subprocess.Popen(
        [str(SODA), "--state-dir", str(state_dir)],
        env=env,
        stdin=slave,
        stdout=slave,
        stderr=slave,
        close_fds=True,
        preexec_fn=set_ctty,
    )
    os.close(slave)
    buf = bytearray()

    def read_for(seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            r, _, _ = select.select([master], [], [], 0.1)
            if master in r:
                try:
                    chunk = os.read(master, 8192)
                    if chunk:
                        buf.extend(chunk)
                except OSError:
                    break

    try:
        # Advance initial prompt if shown, then answer DECRQM terminal capability queries
        read_for(0.8)
        os.write(master, b"\n")
        read_for(0.8)
        os.write(master, b"\x1b[?25;2$y\x1b[?1049;2$y\x1b[?2004;2$y")
        read_for(1.5)
        # Open Ctrl+B U workspace organization overlay
        os.write(master, b"\x02U")
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline and b"Workspace organization" not in buf:
            read_for(0.2)
        assert b"Workspace organization" in buf, f"Ctrl+B U overlay did not appear (got {len(buf)} bytes: {bytes(buf)!r})"
        # Cancel with Esc -> must restore overlay to None and return PTY input
        os.write(master, b"\x1b")
        read_for(1.2)
        # Send real command to the underlying PTY shell to prove input returned cleanly
        cmd = f"echo TUI_ORG_RETURN_OK > {proof_path}\r".encode("utf-8")
        os.write(master, cmd)
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline and not proof_path.exists():
            read_for(0.2)
        assert proof_path.exists() and "TUI_ORG_RETURN_OK" in proof_path.read_text(), (
            "PTY input did not return after closing Ctrl+B U overlay with Esc"
        )
        # Clean detach with Ctrl+B q
        os.write(master, b"\x02q")
        proc.wait(timeout=10)
    finally:
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
        os.close(master)


def main():
    assert SODA.exists(), f"missing soda binary: {SODA}"
    assert SODACTL.exists(), f"missing sodactl binary: {SODACTL}"
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix="soda-ws-org-smoke-") as tmp:
        root = Path(tmp)
        home = root / "home"
        state = root / "state"
        work = root / "work"
        for d in (home, state, work, root / "xdg-config", root / "xdg-state", root / "xdg-data"):
            d.mkdir(mode=0o700, parents=True, exist_ok=True)
        env = {
            **{k: v for k, v in os.environ.items() if not k.startswith("SODA_")},
            "HOME": str(home),
            "XDG_CONFIG_HOME": str(root / "xdg-config"),
            "XDG_STATE_HOME": str(root / "xdg-state"),
            "XDG_DATA_HOME": str(root / "xdg-data"),
            "TERM": "xterm-256color",
        }
        proc, url, token = start_server(state, env, expect_token=True)
        try:
            session = login_session(url, token)
            cli_env = {**env, "SODA_SESSION": session}

            # 1. Create two workspaces
            w1 = json.loads(run_cli(["workspace", "create", "--cwd", str(work), "--shell", "/bin/sh", "--url", url], cli_env).stdout)["workspace_id"]
            w2 = json.loads(run_cli(["workspace", "create", "--cwd", str(work), "--shell", "/bin/sh", "--url", url], cli_env).stdout)["workspace_id"]

            # 2. Create groups, rename, assign/unassign, reorder workspaces & groups, collapse/expand
            g1 = json.loads(run_cli(["workspace", "organize", "group-create", "--label", "初期グループ", "--url", url], cli_env).stdout)["target_id"]
            run_cli(["workspace", "organize", "group-rename", "--group", g1, "--label", "本番作業", "--url", url], cli_env)
            run_cli(["workspace", "organize", "set-membership", "--workspace", w1, "--expect-group", "none", "--group", g1, "--url", url], cli_env)
            run_cli(["workspace", "organize", "set-membership", "--workspace", w2, "--expect-group", "none", "--group", g1, "--url", url], cli_env)
            run_cli(["workspace", "organize", "move-workspace", "--workspace", w2, "--expect-group", g1, "--direction", "previous", "--url", url], cli_env)
            run_cli(["workspace", "organize", "collapse-group", "--group", g1, "--url", url], cli_env)
            run_cli(["workspace", "organize", "expand-group", "--group", g1, "--url", url], cli_env)
            run_cli(["workspace", "organize", "collapse-group", "--group", g1, "--url", url], cli_env)

            # Verify state via organize list
            listed = json.loads(run_cli(["workspace", "organize", "list", "--url", url], cli_env).stdout)
            groups = {g["group_id"]: g for g in listed["groups"]}
            assert groups[g1]["label"] == "本番作業" and groups[g1]["collapsed"] is True
            ws_order = [w["workspace_id"] for w in listed["workspaces"] if w.get("group_id") == g1]
            assert ws_order == [w2, w1], f"expected [w2, w1], got {ws_order}"

            # 3. Preview group-delete and reject stale label
            preview = json.loads(run_cli(["workspace", "organize", "group-delete", "--group", g1, "--url", url], cli_env).stdout)
            assert preview["group_id"] == g1 and set(preview["member_ids"]) == {w1, w2}
            bad = run_cli(
                ["workspace", "organize", "group-delete", "--group", g1, "--confirm", g1, "--expect-label", "別名", "--expect-members", f"{w2},{w1}", "--url", url],
                cli_env,
                check=False,
            )
            assert bad.returncode != 0, "expected stale delete confirmation to be rejected"

            # 4. Create second group, reorder groups, confirm delete g1 -> members remain ungrouped, assign/unassign check
            g2 = json.loads(run_cli(["workspace", "organize", "group-create", "--label", "永続グループ", "--url", url], cli_env).stdout)["target_id"]
            run_cli(["workspace", "organize", "move-group", "--group", g2, "--direction", "previous", "--url", url], cli_env)
            run_cli(
                ["workspace", "organize", "group-delete", "--group", g1, "--confirm", g1, "--expect-label", "本番作業", "--expect-members", f"{w2},{w1}", "--url", url],
                cli_env,
            )
            run_cli(["workspace", "organize", "set-membership", "--workspace", w1, "--expect-group", "none", "--group", g2, "--url", url], cli_env)
            run_cli(["workspace", "organize", "set-membership", "--workspace", w2, "--expect-group", "none", "--group", g2, "--url", url], cli_env)
            run_cli(["workspace", "organize", "set-membership", "--workspace", w2, "--expect-group", g2, "--group", "none", "--url", url], cli_env)
            run_cli(["workspace", "organize", "collapse-group", "--group", g2, "--url", url], cli_env)

            # 5. Auth rejection returns exit code 3 (valid session format, wrong secret)
            wrong_session = session[:-2] + ("A" if session[-2] != "A" else "B") + session[-1]
            unauth = run_cli(["workspace", "organize", "group-create", "--label", "x", "--url", url], {**env, "SODA_SESSION": wrong_session}, check=False)
            assert unauth.returncode == 3, f"expected exit 3 on unauthorized, got {unauth.returncode}: {unauth.stderr}"

            # 6. TUI Ctrl+B U overlay + Esc cancel + real PTY input return
            exercise_tui_overlay_and_pty_return(url, state, env, root / "tui-proof.txt")
        finally:
            stop_server(proc)

        # 7. Restart server on same state-dir and verify persistence
        proc2, url2, _ = start_server(state, env, expect_token=False)
        try:
            session2 = login_session(url2, token)
            cli_env2 = {**env, "SODA_SESSION": session2}
            listed2 = json.loads(run_cli(["workspace", "organize", "list", "--url", url2], cli_env2).stdout)
            groups2 = {g["group_id"]: g for g in listed2["groups"]}
            assert g1 not in groups2 and g2 in groups2
            assert groups2[g2]["label"] == "永続グループ" and groups2[g2]["collapsed"] is True
            ws_map = {w["workspace_id"]: w for w in listed2["workspaces"]}
            assert ws_map[w1]["group_id"] == g2 and ws_map[w2]["group_id"] is None
        finally:
            stop_server(proc2)

    print("ok workspace organization smoke (CLI CRUD/reorder/collapse/delete/auth=3, TUI Ctrl+B U/Esc/PTY return, restart persistence)")


if __name__ == "__main__":
    main()
