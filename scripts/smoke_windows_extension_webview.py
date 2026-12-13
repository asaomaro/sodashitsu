#!/usr/bin/env python3
"""Real Windows 11 WebView2 extension lifecycle smoke test for `soda-desktop-webview.exe` (T7.14.windows)."""

import argparse
from contextlib import ExitStack
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import uuid

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
sys.path.insert(0, str(SCRIPTS_DIR))

from smoke_agent_conversation import login
from smoke_agent_extra_detection import output, pane_status, with_socket
from smoke_desktop_extension_webview import (
    ACTION_PATH,
    BUTTON,
    COUNT,
    Operator,
    TITLE,
    active_registration,
    prepare_project,
)
from smoke_desktop_webview import terminal_output
import smoke_machine_ssh as fixture
from smoke_web_preview_registration import pane
from smoke_windows_desktop_webview import (
    WIN_NODE_EXE,
    close_win_window,
    launch_webview,
    pick_free_port,
    run_cmd_echo,
    run_driver,
    sha256_file,
    wait_for_win_window,
    wslpath,
)


def until(predicate, timeout: float = 15.0, interval: float = 0.05, message: str = "condition timed out"):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        val = predicate()
        if val:
            return val
        time.sleep(interval)
    raise AssertionError(message)


def verify_pty_alive(url: str, cookie: str, third_party_terminal, terminal: dict, expected_run_id: str, marker: str):
    st = pane_status(url, cookie, terminal["pane_id"])
    assert st["status"] == "running" and st["run_id"] == expected_run_id, st
    output(third_party_terminal, terminal, f"echo {marker}\r")
    terminal_output(url, cookie, terminal, marker)


def start_disable_control_server(on_disable):
    """Run a one-shot loopback HTTP server that executes `on_disable()` on POST /disable."""
    result_holder = {}

    class Handler(BaseHTTPRequestHandler):
        def do_POST(self):
            if self.path != "/disable":
                self.send_response(404)
                self.end_headers()
                return
            try:
                payload = on_disable()
                result_holder["result"] = payload
                raw = json.dumps(payload).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(raw)))
                self.end_headers()
                self.wfile.write(raw)
            except Exception as exc:
                result_holder["error"] = repr(exc)
                raw = json.dumps({"error": str(exc)}).encode("utf-8")
                self.send_response(500)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(raw)))
                self.end_headers()
                self.wfile.write(raw)

        def log_message(self, format, *args):
            return

    server = HTTPServer(("127.0.0.1", 0), Handler)
    port = server.server_address[1]
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, port, result_holder


def run_extension_case(
    exe_wsl: Path,
    driver_win: str,
    win_temp_wsl: Path,
    root: Path,
    execution: dict,
    name: str,
    check_unauth: bool,
) -> dict:
    win_userdata_name = f"soda-wv2-ext-{name}-{os.getpid()}-{int(time.time())}"
    win_userdata_wsl = win_temp_wsl / win_userdata_name
    win_userdata_wsl.mkdir(parents=True, exist_ok=True)
    win_userdata_win = wslpath(str(win_userdata_wsl), to_windows=True)
    wv_procs = []

    try:
        with ExitStack() as stack:
            root.mkdir(mode=0o700)
            home = root / "home"
            home.mkdir(mode=0o700)
            project = root / "project"
            env = {
                "PATH": "/usr/bin:/bin",
                "HOME": str(home),
                "TMPDIR": str(root),
                "LANG": "C.UTF-8",
            }
            extension_id = "win-wv2-" + name
            prepare_project(project, execution, extension_id, env)
            _, url, token = stack.enter_context(fixture.server(root / "state", env, home))
            soda_port = int(url.rsplit(":", 1)[1])

            unauth_codes = None
            if check_unauth:
                code_get, _, _ = fixture.http(url, "GET", "/api/v1/extensions")
                assert code_get == 401, f"unauth GET /api/v1/extensions expected 401, got {code_get}"
                code_post, _, _ = fixture.http(url, "POST", "/api/v1/extensions/reload")
                assert code_post == 401, f"unauth POST /api/v1/extensions/reload expected 401, got {code_post}"
                unauth_codes = {"getExtensions": code_get, "postReload": code_post}

            third_party_terminal, terminal = pane(stack, url, token, project)
            workspace = terminal["workspace_id"]
            cookie = login(url, token)
            pty_run_id = pane_status(url, cookie, terminal["pane_id"])["run_id"]
            assert pty_run_id, "expected running PTY run_id"

            sock = with_socket(url, cookie)
            stack.callback(sock.socket.close)
            operator = Operator(url, cookie, sock)
            operator.app(workspace, {"kind": "set_project", "workspace_id": workspace, "project_dir": str(project)})
            operator.call("POST", "extensions/reload")
            fixture.until(lambda: operator.extension(extension_id))

            # AC1: Pre-approval must be pending and not started
            row = operator.extension(extension_id)
            assert row["decision"] == "pending" and row["run_id"] is None, row

            # AC2: Approve extension and create main app
            operator.change(
                "extensions",
                {"key": row["key"], "digest": row["digest"], "change": {"kind": "approve"}},
            )
            until(
                lambda: (operator.extension(extension_id) or {}).get("run_id") is not None,
                timeout=15.0,
                message=f"extension {extension_id!r} run_id did not appear: {operator.extension(extension_id)}",
            )
            row = active_registration(operator.extension(extension_id))
            initial_run_id = row["run_id"]

            def create_app():
                cat = operator.call("POST", "apps/catalog", {"workspace_id": workspace})
                cand = next(
                    (e for e in cat["candidates"] if e["selection"]["extension_key"] == row["key"] and e["main"]["available"]),
                    None,
                )
                if not cand:
                    return False
                op_id = str(uuid.uuid4())
                operator.call(
                    "POST",
                    "apps/change",
                    {
                        "operation_id": op_id,
                        "expected_revision": cat["source_revision"],
                        "change": {
                            "kind": "create",
                            "label": TITLE,
                            "workspace_id": workspace,
                            "selection": cand["selection"],
                        },
                    },
                    status=202,
                )
                res = until(
                    lambda: (
                        v := operator.call("POST", "apps/operation", {"operation_id": op_id}),
                        v if v["status"] not in ("queued", "running") else None,
                    )[1],
                    timeout=10.0,
                    message="apps/change operation did not finish",
                )
                if res["status"] == "rejected" and res.get("error") == "conflict":
                    return False
                assert res["status"] == "succeeded", res
                return res

            until(create_app, timeout=15.0, message="could not create extension app")

            # Session 1 (AC2 + AC3): launch Windows WebView2 -> login -> count 0 -> increment -> count 1 -> WM_CLOSE exit 0
            cdp_port_1 = pick_free_port()
            p1 = launch_webview(exe_wsl, ["--url", url], win_userdata_win, cdp_port_1)
            wv_procs.append(p1)
            win_pid_1 = wait_for_win_window("操舵室 WebView")
            op_res = run_driver(
                driver_win,
                [
                    "--mode=operate",
                    f"--cdp-port={cdp_port_1}",
                    f"--soda-port={soda_port}",
                    f"--token={token}",
                    f"--title={TITLE}",
                    f"--button={BUTTON}",
                    f"--count-prefix={COUNT}",
                ],
            )
            stale_payload = op_res["actionPayload"]
            assert isinstance(stale_payload, dict) and stale_payload.get("action") == "increment", op_res
            assert op_res["actionStatus"] in (200, 202), op_res

            close_win_window(win_pid_1)
            rc1 = p1.wait(timeout=20)
            assert rc1 == 0, f"{name}: Session 1 WebView did not exit cleanly with 0: rc={rc1}"

            # AC3: Server PTY and extension run_id continue after WM_CLOSE
            verify_pty_alive(url, cookie, third_party_terminal, terminal, pty_run_id, f"WIN_WV2_EXT_{name.upper()}_ALIVE_1")
            assert operator.extension(extension_id)["run_id"] == initial_run_id

            # Session 2 (AC3 + AC4): relaunch with SAME WEBVIEW2_USER_DATA_FOLDER -> re-login -> persisted count 1 -> disable -> stale run rejected -> WM_CLOSE exit 0
            def perform_disable():
                operator.change(
                    "extensions",
                    {
                        "key": row["key"],
                        "digest": row["digest"],
                        "change": {"kind": "enabled", "enabled": False},
                    },
                )
                fixture.until(lambda: operator.extension(extension_id)["run_id"] is None)
                disabled_row = operator.extension(extension_id)
                assert disabled_row["disabled_by_user"] is True and disabled_row["run_id"] is None, disabled_row

                stale_body = dict(stale_payload)
                stale_body["operation_id"] = str(uuid.uuid4())
                stale_code, _, stale_reply = fixture.http(
                    url,
                    "POST",
                    ACTION_PATH,
                    stale_body,
                    cookie,
                    operator.headers,
                )
                assert stale_code in (404, 409), f"expected 404/409 for stale-run action, got {stale_code}: {stale_reply}"
                return {
                    "disabledByUser": disabled_row["disabled_by_user"],
                    "runIdAfterDisable": disabled_row["run_id"],
                    "staleActionStatus": stale_code,
                }

            ctl_server, ctl_port, ctl_holder = start_disable_control_server(perform_disable)
            stack.callback(ctl_server.shutdown)
            stack.callback(ctl_server.server_close)

            cdp_port_2 = pick_free_port()
            p2 = launch_webview(exe_wsl, ["--url", url], win_userdata_win, cdp_port_2)
            wv_procs.append(p2)
            win_pid_2 = wait_for_win_window("操舵室 WebView")
            relogin_res = run_driver(
                driver_win,
                [
                    "--mode=relogin-and-disable",
                    f"--cdp-port={cdp_port_2}",
                    f"--soda-port={soda_port}",
                    f"--token={token}",
                    f"--title={TITLE}",
                    f"--button={BUTTON}",
                    f"--count-prefix={COUNT}",
                    f"--control-port={ctl_port}",
                ],
            )
            assert "error" not in ctl_holder, ctl_holder

            close_win_window(win_pid_2)
            rc2 = p2.wait(timeout=20)
            assert rc2 == 0, f"{name}: Session 2 WebView did not exit cleanly with 0: rc={rc2}"

            # AC4: Server and PTY continue after final WM_CLOSE
            verify_pty_alive(url, cookie, third_party_terminal, terminal, pty_run_id, f"WIN_WV2_EXT_{name.upper()}_ALIVE_2")

            return {
                "kind": name,
                "unauth401": unauth_codes,
                "preApproval": {"decision": "pending", "runId": None},
                "initialRunId": initial_run_id,
                "session1": op_res,
                "session1CloseExit": rc1,
                "session2": relogin_res,
                "session2CloseExit": rc2,
                "ptyContinuedAfterBothCloses": True,
            }
    finally:
        for p in wv_procs:
            if p.poll() is None:
                p.terminate()
                try:
                    p.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    p.kill()
        shutil.rmtree(win_userdata_wsl, ignore_errors=True)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--soda", default=str(REPO_ROOT / "target" / "release" / "soda"))
    parser.add_argument("--webview-exe", default=None)
    parser.add_argument("--rust-ext", default=str(REPO_ROOT / "target" / "release" / "examples" / "app"))
    parser.add_argument("--js-ext", default=str(REPO_ROOT / "packages" / "extension-sdk" / "examples" / "app.mjs"))
    parser.add_argument("--linux-node", default=shutil.which("node") or "/usr/bin/node")
    args = parser.parse_args()

    win_temp = run_cmd_echo("TEMP")
    win_temp_wsl = Path(wslpath(win_temp, to_windows=False))
    exe_wsl = (
        Path(args.webview_exe)
        if args.webview_exe
        else (win_temp_wsl / "soda-win-target" / "release" / "soda-desktop-webview.exe")
    )
    soda_bin = Path(args.soda).resolve()
    rust_ext = Path(args.rust_ext).resolve()
    js_ext = Path(args.js_ext).resolve()
    linux_node = Path(args.linux_node).resolve()

    for label, p in (
        ("Windows webview binary", exe_wsl),
        ("Linux soda binary", soda_bin),
        ("Rust extension example", rust_ext),
        ("Node.js extension example", js_ext),
        ("Linux node binary", linux_node),
        ("Windows node.exe", WIN_NODE_EXE),
    ):
        if not p.is_file():
            raise FileNotFoundError(f"{label} not found: {p}")

    with exe_wsl.open("rb") as f:
        magic = f.read(2)
    assert magic == b"MZ", f"Expected PE MZ header, got {magic!r}"

    fixture.binary = str(soda_bin)
    driver_win = wslpath(str(REPO_ROOT / "scripts" / "win_cdp_extension_driver.mjs"), to_windows=True)

    with tempfile.TemporaryDirectory(prefix="soda-win-ext-wv2-") as tmp:
        root = Path(tmp)
        os.chmod(root, 0o700)
        rust_res = run_extension_case(
            exe_wsl,
            driver_win,
            win_temp_wsl,
            root / "rust",
            {"kind": "native", "program": str(rust_ext), "args": []},
            "rust",
            check_unauth=True,
        )
        node_res = run_extension_case(
            exe_wsl,
            driver_win,
            win_temp_wsl,
            root / "node",
            {"kind": "javascript", "node": str(linux_node), "script": str(js_ext), "args": []},
            "node",
            check_unauth=False,
        )

    summary = {
        "status": "PASS",
        "sha256": {
            "soda": sha256_file(soda_bin),
            "webviewExe": sha256_file(exe_wsl),
            "rustExt": sha256_file(rust_ext),
            "jsExt": sha256_file(js_ext),
        },
        "cases": {
            "rust": rust_res,
            "node": node_res,
        },
    }
    print(json.dumps(summary, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
