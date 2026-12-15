#!/usr/bin/env python3
"""Formal E2E smoke for T8.17.default-codex: default Codex (no --no-daemon) completion notifications."""
from __future__ import annotations

import argparse
import json
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import smoke_machine_operator_real_input as engine  # noqa: E402
import smoke_machine_ssh as ssh_smoke  # noqa: E402
from native_ws import WebSocket  # noqa: E402


class MockResponsesHandler(BaseHTTPRequestHandler):
    inputs: list[str] = []

    def do_POST(self) -> None:
        route = urllib.parse.urlsplit(self.path).path.strip("/").split("/")
        if len(route) != 2 or route != ["v1", "responses"]:
            self.send_error(404)
            return
        size = int(self.headers.get("Content-Length", "0"))
        assert 0 < size < 1024 * 1024
        request = json.loads(self.rfile.read(size))
        self.inputs.append(engine.latest_user_text(request))
        body = "".join(
            f"event: {ev['type']}\ndata: {json.dumps(ev)}\n\n" for ev in engine.stream(request, "codex")
        ).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_: object) -> None:
        pass


def find_codex() -> Path:
    candidates = [
        Path.home() / ".local/bin/codex",
        *(Path(p) for p in [shutil.which("codex")] if p),
    ]
    for path in candidates:
        if path.is_file() and os.access(path, os.X_OK):
            return path
    raise AssertionError("codex binary not found in ~/.local/bin/codex or PATH")


def wait_until(pred, timeout: float = 20.0, desc: str = "condition"):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        val = pred()
        if val:
            return val
        time.sleep(0.1)
    raise AssertionError(f"timed out waiting for {desc}")


def read_hooks(path: Path) -> list[dict]:
    if not path.is_file():
        return []
    out = []
    for line in path.read_text("utf-8", errors="replace").splitlines():
        line = line.strip()
        if line:
            try:
                out.append(json.loads(line))
            except json.JSONDecodeError:
                pass
    return out


def main() -> None:
    parser = argparse.ArgumentParser(description="E2E smoke for T8.17.default-codex")
    parser.add_argument("--soda", default=str(ROOT / "target/release/soda"))
    parser.add_argument("--sodactl", default=str(ROOT / "target/release/sodactl"))
    args = parser.parse_args()

    os.umask(0o077)
    soda_bin = str(Path(args.soda).resolve(strict=True))
    cli_bin = str(Path(args.sodactl).resolve(strict=True))
    codex_bin = find_codex()
    version_out = subprocess.check_output([str(codex_bin), "--version"], text=True, timeout=10).strip()
    assert version_out.startswith("codex-cli "), version_out

    ssh_smoke.binary = soda_bin
    ssh_smoke.cli_binary = cli_bin

    server = ThreadingHTTPServer(("127.0.0.1", 0), MockResponsesHandler)
    model_port = server.server_address[1]
    srv_thread = threading.Thread(target=server.serve_forever, daemon=True)
    srv_thread.start()

    try:
        with tempfile.TemporaryDirectory(prefix="soda-default-codex-") as temporary:
            root = Path(temporary)
            os.chmod(root, 0o700)
            state_dir = root / "state"
            work_dir = root / "work"
            codex_home = root / "codex_home"
            for d in (state_dir, work_dir, codex_home):
                d.mkdir(mode=0o700)

            hooks_log = root / "hooks.ndjson"
            env_capture = root / "pane.env.json"
            hook_logger = root / "hook_logger.py"
            hook_logger.write_text(
                "#!/usr/bin/python3\n"
                "import json, os, sys\n"
                f"LOG = {str(hooks_log)!r}\n"
                f"ENV_OUT = {str(env_capture)!r}\n"
                "raw = sys.stdin.buffer.read(128 * 1024)\n"
                "ev = json.loads(raw)\n"
                "if ev.get('hook_event_name') == 'Stop':\n"
                "    print('{}')\n"
                "with open(LOG, 'a', encoding='utf-8') as f:\n"
                "    f.write(json.dumps({k: ev[k] for k in ('hook_event_name', 'session_id', 'turn_id', 'stop_hook_active') if k in ev}) + '\\n')\n"
                "if not os.path.exists(ENV_OUT):\n"
                "    keep = {k: v for k, v in os.environ.items() if k.startswith('SODA_') or k in ('PATH', 'HOME', 'LANG')}\n"
                "    with open(ENV_OUT, 'w', encoding='utf-8') as f:\n"
                "        json.dump(keep, f)\n",
                encoding="utf-8",
            )
            os.chmod(hook_logger, 0o700)

            (codex_home / "config.toml").write_text(
                'model = "gpt-5"\n'
                'model_provider = "fixture"\n'
                "check_for_update_on_startup = false\n"
                "[analytics]\n"
                "enabled = false\n"
                "[features]\n"
                "codex_hooks = true\n"
                "[model_providers.fixture]\n"
                'name = "Fixture"\n'
                f'base_url = "http://127.0.0.1:{model_port}/v1"\n'
                'wire_api = "responses"\n'
                'env_key = "SODA_FIXTURE_MODEL_TOKEN"\n'
                f'[projects.{json.dumps(str(work_dir))}]\n'
                'trust_level = "trusted"\n',
                encoding="utf-8",
            )
            report_cmd = f"{shlex.quote(cli_bin)} agent report-hook --engine codex"
            stop_cmd = f"( {report_cmd}; printf '{{}}\\n' )"
            (codex_home / "hooks.json").write_text(
                json.dumps(
                    {
                        "hooks": {
                            ev: [
                                {
                                    "hooks": [
                                        {"type": "command", "command": stop_cmd if ev == "Stop" else report_cmd},
                                        {"type": "command", "command": str(hook_logger)},
                                    ]
                                }
                            ]
                            for ev in ("SessionStart", "UserPromptSubmit", "Stop", "SessionEnd")
                        }
                    }
                ),
                encoding="utf-8",
            )

            env = {
                "HOME": str(root),
                "XDG_CONFIG_HOME": str(root),
                "TMPDIR": str(root),
                "PATH": "/usr/bin:/bin",
                "LANG": "C.UTF-8",
                "TERM": "xterm-256color",
                "CODEX_HOME": str(codex_home),
                "SODA_FIXTURE_MODEL_TOKEN": "isolated",
                "NO_PROXY": "127.0.0.1,localhost",
            }

            with ssh_smoke.server(state_dir, env, work_dir) as (_srv, url, token):
                code, headers, _ = ssh_smoke.http(url, "POST", "/api/v1/login", {"token": token})
                assert code == 200
                cookie = headers["set-cookie"].split(";")[0]
                session = cookie.split("=", 1)[1]

                code, _, ws_res = ssh_smoke.http(
                    url, "POST", "/api/v1/workspaces", {"cwd": str(work_dir), "shell": "/bin/bash"}, cookie
                )
                assert code == 201, (code, ws_res)
                ws_id = ws_res["workspace_id"]
                pane_id = ws_res["pane_id"]
                code, _, st0 = ssh_smoke.http(url, "GET", f"/api/v1/panes/{pane_id}/status", cookie=cookie)
                assert code == 200 and st0["status"] == "running", st0
                run1 = st0["run_id"]
                target = {"workspace_id": ws_id, "pane_id": pane_id, "run_id": run1}

                ws = WebSocket(url, session)
                try:
                    live0 = ws.request(
                        1, "notification_live_subscribe", {"workspace_id": ws_id, "watch_id": str(uuid.uuid4())}
                    )
                    assert live0.get("result", {}).get("notices") == [], live0

                    # 1. Negative control 1: spoofed hook from plain shell inside pane (non-codex parent)
                    spoof_sess = f"spoof-{uuid.uuid4()}"
                    spoof_turn = str(uuid.uuid4())
                    spoof_marker = root / "spoof.done"
                    spoof_cmd = (
                        f"printf '%s' {shlex.quote(json.dumps({'hook_event_name': 'SessionStart', 'session_id': spoof_sess}))} | {shlex.quote(cli_bin)} agent report-hook --engine codex; "
                        f"printf '%s' {shlex.quote(json.dumps({'hook_event_name': 'UserPromptSubmit', 'session_id': spoof_sess, 'turn_id': spoof_turn}))} | {shlex.quote(cli_bin)} agent report-hook --engine codex; "
                        f"printf '%s' {shlex.quote(json.dumps({'hook_event_name': 'Stop', 'session_id': spoof_sess, 'turn_id': spoof_turn, 'stop_hook_active': False}))} | {shlex.quote(cli_bin)} agent report-hook --engine codex; "
                        f"touch {shlex.quote(str(spoof_marker))}\n"
                    ).encode("utf-8")
                    assert ws.input(pane_id, run1, spoof_cmd)["accepted_bytes"] == len(spoof_cmd)
                    wait_until(lambda: spoof_marker.is_file(), 10.0, "spoof hook execution")
                    time.sleep(0.8)
                    cur_spoof = ws.request(2, "notification_current", target)
                    assert cur_spoof.get("result") == {"notice": None}, f"spoofed hook fabricated notice: {cur_spoof}"

                    # 2. Launch REAL default Codex (NO --no-daemon!) inside the live PTY
                    launch_cmd = (
                        f"CODEX_HOME={shlex.quote(str(codex_home))} SODA_FIXTURE_MODEL_TOKEN=isolated "
                        f"{shlex.quote(str(codex_bin))} -c 'mcp_servers={{}}' MEASURE_TURN_1\n"
                    ).encode("utf-8")
                    assert ws.input(pane_id, run1, launch_cmd)["accepted_bytes"] == len(launch_cmd)

                    # Auto-accept "Review hooks" prompt if shown by codex 0.177.3
                    trusted = False
                    deadline = time.monotonic() + 30.0
                    while time.monotonic() < deadline:
                        hooks = read_hooks(hooks_log)
                        stopped = [
                            h for h in hooks if h.get("hook_event_name") == "Stop" and h.get("stop_hook_active") is False
                        ]
                        if stopped:
                            break
                        if not trusted and engine.terminal_has(url, cookie, target, "Review hooks"):
                            trusted = True
                            ws.input(pane_id, run1, b"2")
                            time.sleep(0.15)
                            ws.input(pane_id, run1, b"\r")
                        time.sleep(0.2)
                    hooks = read_hooks(hooks_log)
                    submitted = [h for h in hooks if h.get("hook_event_name") == "UserPromptSubmit"]
                    stopped = [
                        h for h in hooks if h.get("hook_event_name") == "Stop" and h.get("stop_hook_active") is False
                    ]
                    assert len(submitted) >= 1 and len(stopped) >= 1, f"codex hooks not observed: {hooks}"
                    assert (submitted[0]["session_id"], submitted[0]["turn_id"]) == (
                        stopped[0]["session_id"],
                        stopped[0]["turn_id"],
                    ), hooks

                    # Wait for genuine kind=="completed" notice via notification_current
                    def get_completed():
                        res = ws.request(10, "notification_current", target)
                        n = (res.get("result") or {}).get("notice")
                        return n if n and n.get("kind") == "completed" else None

                    notice1 = wait_until(get_completed, 15.0, "default codex turn 1 completed notice")
                    assert isinstance(notice1.get("occurred_at"), int), notice1

                    # 3. Negative control 2: stop_hook_active=True (Continued) cancels existing completion without fabricating
                    wait_until(lambda: env_capture.is_file(), 5.0, "pane env capture")
                    captured_env = json.loads(env_capture.read_text("utf-8"))
                    cont_payload = dict(stopped[0], stop_hook_active=True)
                    subprocess.run(
                        [cli_bin, "agent", "report-hook", "--engine", "codex"],
                        input=json.dumps(cont_payload).encode("utf-8"),
                        env=captured_env,
                        check=True,
                        timeout=10,
                        stdout=subprocess.DEVNULL,
                    )
                    wait_until(
                        lambda: ws.request(11, "notification_current", target).get("result") == {"notice": None},
                        10.0,
                        "completion retired by stop_hook_active=True",
                    )

                    # 4. Positive turn 2 + real PTY input retirement
                    stop_count_before = len(stopped)
                    ws.input(pane_id, run1, b"MEASURE_TURN_2")
                    time.sleep(0.25)
                    ws.input(pane_id, run1, b"\r")
                    wait_until(
                        lambda: len(
                            [
                                h
                                for h in read_hooks(hooks_log)
                                if h.get("hook_event_name") == "Stop" and h.get("stop_hook_active") is False
                            ]
                        )
                        > stop_count_before,
                        25.0,
                        "default codex turn 2 Stop hook",
                    )
                    notice2 = wait_until(get_completed, 15.0, "default codex turn 2 completed notice")
                    assert notice2["notice_id"] != notice1["notice_id"], (notice1, notice2)

                    # Real PTY input into the original run retires notice2
                    ws.input(pane_id, run1, b"X")
                    wait_until(
                        lambda: ws.request(12, "notification_current", target).get("result") == {"notice": None},
                        10.0,
                        "completion retired by real PTY input",
                    )

                    # 5. Pane stop & start -> run1/run2 isolation
                    stop_hdr = {"soda-connection-id": ws.connection, "soda-run-id": run1, "Content-Length": "0"}
                    code, _, resp_stop = ssh_smoke.http(url, "POST", f"/api/v1/panes/{pane_id}/stop", None, cookie, stop_hdr)
                    assert code == 200, (code, resp_stop)
                    start_hdr = {"soda-connection-id": ws.connection, "Content-Length": "0"}
                    code, _, resp_start = ssh_smoke.http(url, "POST", f"/api/v1/panes/{pane_id}/start", None, cookie, start_hdr)
                    assert code == 200, (code, resp_start)
                    run2 = wait_until(
                        lambda: (
                            (r := ssh_smoke.http(url, "GET", f"/api/v1/panes/{pane_id}/status", cookie=cookie)[2])
                            and r.get("status") == "running"
                            and r.get("run_id") != run1
                            and r.get("run_id")
                        ),
                        10.0,
                        "pane restart run2",
                    )
                    assert run2 != run1
                    cur_run2 = ws.request(
                        13, "notification_current", {"workspace_id": ws_id, "pane_id": pane_id, "run_id": run2}
                    )
                    assert cur_run2.get("result") == {"notice": None}, cur_run2
                finally:
                    ws.close()
    finally:
        server.shutdown()
        server.server_close()

    print(
        json.dumps(
            {
                "ok": True,
                "codex_version": version_out,
                "spoofed_hook_rejected": True,
                "default_codex_turn1_completed": True,
                "stop_hook_active_cancelled": True,
                "default_codex_turn2_and_pty_retire": True,
                "run1_run2_isolated": True,
            },
            ensure_ascii=False,
        )
    )


if __name__ == "__main__":
    main()
