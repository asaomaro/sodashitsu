#!/usr/bin/env python3
"""Formal smoke for T8.17.claude-completion: Claude Code completion hooks, history retention, and run isolation."""
import json
import os
import select
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
from native_ws import WebSocket  # noqa: E402

BIN_DIR = Path(os.environ.get("SODA_TEST_FIXED_BIN_DIR") or (ROOT / "target/release"))
SODA = BIN_DIR / "soda"
SODACTL = BIN_DIR / "sodactl"


def run_cli(args, env):
    proc = subprocess.run(
        [str(SODACTL), *args],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=20,
    )
    if proc.returncode != 0:
        raise AssertionError(
            f"sodactl {args} failed ({proc.returncode}): stdout={proc.stdout} stderr={proc.stderr}"
        )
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
    raise AssertionError("failed to obtain session cookie")


def http_json(url, path, session, method="GET", body=None, extra_headers=None):
    headers = {
        "Cookie": f"soda_rust_session={session}",
        **({"content-type": "application/json"} if body is not None else {}),
        **(extra_headers or {}),
    }
    req = urllib.request.Request(
        f"{url}{path}",
        data=json.dumps(body).encode("utf-8") if body is not None else None,
        headers=headers,
        method=method,
    )
    with urllib.request.urlopen(req, timeout=10) as resp:
        raw = resp.read().decode("utf-8")
        return resp.status, json.loads(raw) if raw else {}


def start_server(state_dir, env):
    proc = subprocess.Popen(
        [str(SODA), "serve", "--state-dir", str(state_dir), "--listen", "127.0.0.1:0"],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    url = None
    token = None
    deadline = time.monotonic() + 20.0
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            out, err = proc.communicate(timeout=5)
            raise AssertionError(
                f"soda serve exited early ({proc.returncode}): stdout={out} stderr={err}"
            )
        ready, _, _ = select.select([proc.stdout, proc.stderr], [], [], 0.2)
        for stream in ready:
            line = stream.readline()
            if not line:
                continue
            stripped = line.strip()
            if stripped.startswith("{") and stripped.endswith("}"):
                try:
                    obj = json.loads(stripped)
                    if obj.get("url"):
                        url = obj["url"]
                    if obj.get("token"):
                        token = obj["token"]
                except json.JSONDecodeError:
                    pass
        if url and token:
            break
    if not url or not token:
        stop_server(proc)
        raise AssertionError(f"soda serve startup incomplete (url={url}, token={'set' if token else 'missing'})")
    return proc, url, token


def stop_server(proc):
    proc.terminate()
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=5)


def ws_call(ws, req_id, method, params=None):
    return ws.request(req_id, method, params)


def wait_file(path: Path, timeout_sec: float = 10.0):
    deadline = time.monotonic() + timeout_sec
    while time.monotonic() < deadline:
        if path.is_file():
            return
        time.sleep(0.05)
    raise AssertionError(f"timed out waiting for marker file {path}")


def prepare_claude_shell(script_dir: Path, claude_sess: str, prompt_id: str):
    claude_bin = script_dir / "claude"
    shutil.copyfile(sys.executable, claude_bin)
    os.chmod(claude_bin, 0o700)
    driver = script_dir / "claude_driver.py"
    marker_bad = script_dir / "done-bad"
    release_valid = script_dir / "go-valid"
    marker_valid = script_dir / "done-valid"
    driver.write_text(
        "import json, os, subprocess, sys, time\n"
        f"cli = {str(SODACTL)!r}\n"
        f"sess = {claude_sess!r}\n"
        f"pid = {prompt_id!r}\n"
        f"if os.path.exists({str(marker_valid)!r}):\n"
        "    time.sleep(30)\n"
        "    sys.exit(0)\n"
        "def emit(ev):\n"
        "    subprocess.run([cli, 'agent', 'report-hook', '--engine', 'claude'], "
        "input=json.dumps(ev).encode('utf-8'), check=True)\n"
        "emit({'hook_event_name': 'SessionStart', 'session_id': sess, 'source': 'startup'})\n"
        "emit({'hook_event_name': 'UserPromptSubmit', 'session_id': sess, 'prompt_id': pid})\n"
        "emit({'hook_event_name': 'Stop', 'session_id': sess, 'stop_hook_active': False})\n"
        "emit({'hook_event_name': 'Stop', 'session_id': sess, 'prompt_id': pid})\n"
        f"open({str(marker_bad)!r}, 'w').write('ok')\n"
        f"while not os.path.exists({str(release_valid)!r}):\n"
        "    time.sleep(0.05)\n"
        "rule = '─' * 40\n"
        "sys.stdout.write(f'\\x1b[2J\\x1b[20;1H{rule}\\r\\n❯\\r\\n{rule}\\r\\n? for shortcuts\\x1b[21;3H')\n"
        "sys.stdout.flush()\n"
        "time.sleep(0.15)\n"
        "emit({'hook_event_name': 'Stop', 'session_id': sess, 'prompt_id': pid, "
        "'stop_hook_active': False, 'last_assistant_message': 'Claude turn completed cleanly.'})\n"
        f"open({str(marker_valid)!r}, 'w').write('ok')\n"
        "time.sleep(30)\n",
        encoding="utf-8",
    )
    shell = script_dir / "enter.sh"
    shell.write_text(
        f"#!/bin/bash\nset -m\n{shlex.quote(str(claude_bin))} {shlex.quote(str(driver))}\n",
        encoding="utf-8",
    )
    os.chmod(shell, 0o700)
    return shell, marker_bad, release_valid, marker_valid


def query_inbox_notices(url: str, session: str) -> list[dict]:
    ws = WebSocket(url, session)
    try:
        watch_id = str(uuid.uuid4())
        reply = ws_call(ws, 1, "notification_inbox_subscribe", {"watch_id": watch_id})
        assert "result" in reply, f"notification_inbox_subscribe failed: {reply}"
        return reply["result"].get("notices", [])
    finally:
        ws.close()


def main():
    assert SODA.is_file() and SODACTL.is_file(), f"missing release binaries in {BIN_DIR}"
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix="soda-claude-completion-") as td:
        root = Path(td)
        os.chmod(root, 0o700)
        state = root / "state"
        home = root / "home"
        work = root / "work"
        scripts_dir = root / "hooks"
        for d in (state, home, work, scripts_dir):
            d.mkdir(mode=0o700)

        env = {k: v for k, v in os.environ.items() if not k.startswith("SODA_")}
        env.update(
            {
                "HOME": str(home),
                "XDG_CONFIG_HOME": str(home / ".config"),
                "XDG_DATA_HOME": str(home / ".local/share"),
                "XDG_CACHE_HOME": str(home / ".cache"),
                "LANG": "C.UTF-8",
            }
        )

        proc, url, token = start_server(state, env)
        try:
            # 1. AC3: Unauthenticated WS upgrade must be rejected with HTTP 401
            endpoint = urllib.parse.urlsplit(url)
            with socket.create_connection((endpoint.hostname, endpoint.port), timeout=5) as raw:
                raw.sendall(
                    (
                        f"GET /api/v1/ws HTTP/1.1\r\n"
                        f"Host: {endpoint.netloc}\r\n"
                        f"Origin: {url}\r\n"
                        f"Connection: Upgrade\r\n"
                        f"Upgrade: websocket\r\n"
                        f"Sec-WebSocket-Version: 13\r\n"
                        f"Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n"
                        f"Sec-WebSocket-Protocol: soda.v1\r\n"
                        f"Cookie: soda_rust_session={'A' * 43}\r\n\r\n"
                    ).encode("ascii")
                )
                status_line = raw.recv(256).decode("ascii", errors="replace").split("\r\n", 1)[0]
            assert status_line.startswith("HTTP/1.1 401 "), f"expected HTTP 401 on unauth WS, got: {status_line}"

            session = login_session(url, token)
            cli_env = {**env, "SODA_SESSION": session}

            claude_sess = "claude-smoke-sess"
            prompt_id = str(uuid.uuid4())
            shell, marker_bad, release_valid, marker_valid = prepare_claude_shell(
                scripts_dir, claude_sess, prompt_id
            )

            # 2. Create real workspace + PTY pane running foreground `claude` job under interactive shell
            created = json.loads(
                run_cli(["workspace", "create", "--cwd", str(work), "--shell", str(shell), "--url", url], cli_env).stdout
            )
            pane_id = created["pane_id"]
            _, st1 = http_json(url, f"/api/v1/panes/{pane_id}/status", session)
            run1 = st1.get("run_id")
            assert run1, f"expected running run_id, got {st1}"

            wait_file(marker_bad)
            time.sleep(0.4)

            # 3. AC3: Malformed Stop hooks (missing prompt_id & missing stop_hook_active) must NOT create completion
            bad_notices = query_inbox_notices(url, session)
            bad_completed = [
                n for n in bad_notices
                if n.get("pane_id") == pane_id
                and n.get("kind") != "waiting"
            ]
            assert len(bad_completed) == 0, f"malformed Stop fabricated completion notice: {bad_notices}"

            # 4. AC2: Release the same `claude` process to emit valid Stop hook
            release_valid.write_text("go", encoding="utf-8")
            wait_file(marker_valid)

            # Observe completion notice via notification_inbox_subscribe
            notice_row = None
            deadline = time.monotonic() + 10.0
            while time.monotonic() < deadline:
                notices = query_inbox_notices(url, session)
                for n in notices:
                    if n.get("pane_id") == pane_id and n.get("run_id") == run1 and n.get("kind") == "completed":
                        notice_row = n
                        break
                if notice_row is not None:
                    break
                time.sleep(0.15)
            assert notice_row is not None, (
                f"expected Claude completed notice for pane={pane_id} run={run1}, "
                f"inbox={query_inbox_notices(url, session)}, "
                f"status={http_json(url, f'/api/v1/panes/{pane_id}/status', session)}, "
                f"observe={http_json(url, '/api/v1/agents/observe', session, method='POST', body={'workspace_id': created['workspace_id'], 'pane_id': pane_id, 'run_id': run1})}"
            )
            notice_id = notice_row.get("notice_id")
            assert isinstance(notice_id, str) and len(notice_id) > 0, f"missing notice_id: {notice_row}"

            # 5. AC2: Reconnect on a separate WS and verify identical notice_id is retained in history
            reconnected = query_inbox_notices(url, session)
            matched = [
                n for n in reconnected
                if n.get("notice_id") == notice_id
                and n.get("pane_id") == pane_id
                and n.get("run_id") == run1
                and n.get("kind") == "completed"
            ]
            assert len(matched) == 1, f"expected retained notice_id={notice_id} on reconnect, got {reconnected}"

            # 6. AC3: Stop & restart pane -> new run2 != run1, old run1 completion must not pollute run2
            ctrl_ws = WebSocket(url, session)
            try:
                stop_status, _ = http_json(
                    url,
                    f"/api/v1/panes/{pane_id}/stop",
                    session,
                    method="POST",
                    body=None,
                    extra_headers={"soda-connection-id": ctrl_ws.connection, "soda-run-id": run1},
                )
                assert stop_status == 200, f"pane stop failed: {stop_status}"
                start_status, _ = http_json(
                    url,
                    f"/api/v1/panes/{pane_id}/start",
                    session,
                    method="POST",
                    body=None,
                    extra_headers={"soda-connection-id": ctrl_ws.connection},
                )
                assert start_status == 200, f"pane start failed: {start_status}"
            finally:
                ctrl_ws.close()

            run2 = None
            deadline = time.monotonic() + 10.0
            while time.monotonic() < deadline:
                _, st2 = http_json(url, f"/api/v1/panes/{pane_id}/status", session)
                if st2.get("run_id") and st2.get("run_id") != run1:
                    run2 = st2["run_id"]
                    break
                time.sleep(0.1)
            assert run2 and run2 != run1, f"expected new run2 != run1 after pane restart, got {run2}"

            after_restart = query_inbox_notices(url, session)
            pane_notices_after = [n for n in after_restart if n.get("pane_id") == pane_id]
            assert len(pane_notices_after) == 0, (
                f"expected old run1={run1} live notice retired and run2={run2} unpolluted, got {after_restart}"
            )
        finally:
            stop_server(proc)

        print(
            "ok claude completion smoke "
            "(WS unauth=401, malformed Stop x2 non-fabricated, valid Stop kind=completed + reconnect notice_id retained, pane restart run1/run2 isolated)"
        )


if __name__ == "__main__":
    main()
