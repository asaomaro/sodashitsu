#!/usr/bin/env python3
"""Formal smoke for T8.08: additional agent conversations, usage, and account quotas."""
import json
import os
import select
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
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


def run_cli(args, env, *, stdin_text=None, check=True):
    proc = subprocess.run(
        [str(SODACTL), *args],
        env=env,
        input=stdin_text,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=20,
    )
    if check and proc.returncode != 0:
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


def main():
    assert SODA.exists(), f"missing soda binary: {SODA}"
    assert SODACTL.exists(), f"missing sodactl binary: {SODACTL}"
    os.umask(0o077)

    with tempfile.TemporaryDirectory(prefix="soda-additional-agents-smoke-") as tmp:
        root = Path(tmp)
        home = root / "home"
        state = root / "state"
        work = root / "work"
        for d in (home, state, work, root / "xdg-config", root / "xdg-state", root / "xdg-data"):
            d.mkdir(mode=0o700, parents=True, exist_ok=True)

        env = {
            **{k: v for k, v in os.environ.items() if not k.startswith("SODA_") and k != "CODEX_HOME"},
            "HOME": str(home),
            "XDG_CONFIG_HOME": str(root / "xdg-config"),
            "XDG_STATE_HOME": str(root / "xdg-state"),
            "XDG_DATA_HOME": str(root / "xdg-data"),
            "TERM": "xterm-256color",
        }

        # Place isolated Codex rollout fixture with real rate_limits + user message
        codex_dir = home / ".codex" / "sessions" / "2026" / "01" / "01"
        codex_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
        record = codex_dir / "rollout-smoke.jsonl"
        row = lambda pct: json.dumps({
            "type": "event_msg",
            "payload": {
                "type": "token_count",
                "rate_limits": {
                    "primary": {"used_percent": pct, "window_minutes": 300},
                    "secondary": {"used_percent": 12.5, "window_minutes": 10080},
                    "plan_type": "plus",
                },
            },
        })
        record.write_text(row(0.0) + "\n", encoding="utf-8")

        proc, url, token = start_server(state, env)
        try:
            session = login_session(url, token)
            cli_env = {**env, "SODA_SESSION": session}

            # 1. Unauthenticated WS upgrade must be rejected with HTTP 401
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
                        f"Cookie: soda_rust_session={'0' * 64}\r\n\r\n"
                    ).encode("ascii")
                )
                status_line = raw.recv(256).decode("ascii", errors="replace").split("\r\n", 1)[0]
            assert status_line.startswith("HTTP/1.1 401 "), f"expected HTTP 401 on unauthenticated WS upgrade, got: {status_line}"

            # 2. Create workspace + pane via CLI, then start pane via WS to get its running run_id
            created = json.loads(
                run_cli(["workspace", "create", "--cwd", str(work), "--shell", "/bin/sh", "--url", url], cli_env).stdout
            )
            ws_id = created["workspace_id"]
            pane_id = created["pane_id"]

            # Query current running pane run_id via HTTP GET /api/v1/panes/{pane_id}/status
            req = urllib.request.Request(
                f"{url}/api/v1/panes/{pane_id}/status",
                headers={"Cookie": f"soda_rust_session={session}"},
            )
            with urllib.request.urlopen(req, timeout=10) as resp:
                st = json.loads(resp.read().decode("utf-8"))
            run_id = st.get("run_id")
            assert run_id, f"failed to observe running pane run_id in /api/v1/panes/{pane_id}/status: {st}"

            ws = WebSocket(url, session)
            try:

                # 3. AC1: agent_sessions & agent_conversation fail-closed / stale-run rejection
                sessions_reply = ws_call(ws, 1, "agent_sessions", {})
                assert "result" in sessions_reply, f"agent_sessions failed: {sessions_reply}"
                bad_conv = ws_call(ws, 2, "agent_conversation", {"pane_id": pane_id, "run_id": str(uuid.uuid4())})
                assert "error" in bad_conv, f"expected stale run_id rejection on agent_conversation: {bad_conv}"

                # 4. AC2: sodactl agent usage non-fabrication on non-agent pane + stale run rejection
                usage_out = json.loads(
                    run_cli(
                        ["agent", "usage", "--workspace", ws_id, "--pane", pane_id, "--run", run_id, "--url", url],
                        cli_env,
                    ).stdout
                )
                assert (
                    "usage" in usage_out
                    and usage_out["usage"] is None
                    and usage_out.get("status") in ("unreported", "unavailable", "not_recorded")
                ), f"expected non-fabricated null usage on non-agent pane: {usage_out}"
                stale_usage = run_cli(
                    ["agent", "usage", "--workspace", ws_id, "--pane", pane_id, "--run", str(uuid.uuid4()), "--url", url],
                    cli_env,
                    check=False,
                )
                assert stale_usage.returncode != 0, "expected stale run_id to fail on sodactl agent usage"

                # 5. AC3: agent_usage_accounts (unknown field rejection, Codex fixture quota, cache preservation, account_cost)
                bad_acc = ws_call(ws, 3, "agent_usage_accounts", {"path": "/not-allowed"})
                assert "error" in bad_acc, f"expected unknown param rejection: {bad_acc}"

                first = ws_call(ws, 4, "agent_usage_accounts", {})
                assert first.get("result", {}).get("version") == 1, f"unexpected accounts reply: {first}"
                accounts = first["result"]["accounts"]
                assert len(accounts) == 1, f"expected 1 codex account, got: {first}"
                acc = accounts[0]
                assert acc["kind"] == "codex" and acc["source"] == "rollout"
                assert len(acc["key"]) == 16 and acc["recorded_at_ms"] is None and acc["observed_at_ms"] > 0
                assert acc["windows"][0]["used_percent"] == 0.0
                assert acc["windows"][1]["used_percent"] == 12.5
                assert str(home) not in json.dumps(first), "home path leaked in agent_usage_accounts"

                # Verify cache keeps observed snapshot without fabricating immediate refresh
                record.write_text(row(40.0) + "\n", encoding="utf-8")
                cached = ws_call(ws, 5, "agent_usage_accounts", {})
                assert cached["result"] == first["result"], "expected cached account quota snapshot"

                # Verify agent_usage_account_cost (known key non-fabricated null, unknown key rejected)
                cost = ws_call(ws, 6, "agent_usage_account_cost", {"account_key": acc["key"]})
                assert cost["result"]["account_key"] == acc["key"] and cost["result"]["total_usd"] is None
                bad_cost = ws_call(ws, 7, "agent_usage_account_cost", {"account_key": "0000000000000000"})
                assert bad_cost.get("error", {}).get("code") == "agent_not_found", f"unexpected bad_cost: {bad_cost}"
            finally:
                ws.socket.close()

            # 6. AC3: sodactl statusline-run safe completion with isolated stdin
            sl = run_cli(["statusline-run"], env, stdin_text="{}\n", check=False)
            assert sl.returncode == 0, f"statusline-run failed ({sl.returncode}): {sl.stderr}"
        finally:
            stop_server(proc)

    print("ok additional agents smoke (WS unauth=401, agent_sessions/conversation stale-run, sodactl agent usage, Codex quota+cache+cost, statusline-run)")


if __name__ == "__main__":
    main()
