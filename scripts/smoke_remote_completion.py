#!/usr/bin/env python3
"""Formal E2E smoke for T8.17.remote-completion: remote SSH Completed notices + adopted Vue."""
from __future__ import annotations

import argparse
import json
import os
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.parse
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import smoke_machine_ssh as ssh_smoke  # noqa: E402
from native_ws import WebSocket  # noqa: E402


def wait_file(path: Path, timeout: float = 12.0) -> str:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if path.is_file():
            return path.read_text("utf-8", errors="replace")
        time.sleep(0.05)
    raise AssertionError(f"timed out waiting for {path}")


def check_unauth_ws(url: str, path: str) -> None:
    parsed = urllib.parse.urlparse(url)
    host = parsed.hostname or "127.0.0.1"
    port = parsed.port or 80
    req = (
        f"GET {path} HTTP/1.1\r\n"
        f"Host: {host}:{port}\r\n"
        "Upgrade: websocket\r\n"
        "Connection: Upgrade\r\n"
        "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n"
        "Sec-WebSocket-Version: 13\r\n"
        "\r\n"
    ).encode("ascii")
    with socket.create_connection((host, port), timeout=5) as sock:
        sock.sendall(req)
        head = sock.recv(512).decode("latin1", "replace")
    assert head.startswith("HTTP/1.1 401 "), f"expected 401 on unauth WS {path}, got {head!r}"


def next_event(ws: WebSocket, name: str, timeout: float = 10.0) -> dict:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        ws.socket.settimeout(max(0.1, deadline - time.monotonic()))
        msg = ws.event()
        if msg.get("event") == name:
            return msg
    raise AssertionError(f"timed out waiting for event {name!r}")


def prepare_claude_shell(script_dir: Path, cli_bin: str) -> tuple[Path, Path, Path, Path, Path, Path]:
    claude_bin = script_dir / "claude"
    shutil.copyfile(sys.executable, claude_bin)
    os.chmod(claude_bin, 0o700)
    driver = script_dir / "claude_driver.py"
    ready_file = script_dir / "ready"
    trig1 = script_dir / "trig1"
    done1 = script_dir / "done1"
    trig2 = script_dir / "trig2"
    done2 = script_dir / "done2"
    rx_log = script_dir / "pty_rx.log"
    sess = f"remote-claude-{uuid.uuid4()}"
    p1 = str(uuid.uuid4())
    p2 = str(uuid.uuid4())
    driver.write_text(
        "import json, os, select, subprocess, sys, termios, time, tty\n"
        f"cli = {cli_bin!r}\n"
        f"sess = {sess!r}\n"
        f"p1, p2 = {p1!r}, {p2!r}\n"
        f"ready_file = {str(ready_file)!r}\n"
        f"trig1, done1 = {str(trig1)!r}, {str(done1)!r}\n"
        f"trig2, done2 = {str(trig2)!r}, {str(done2)!r}\n"
        f"rx_log = {str(rx_log)!r}\n"
        "def emit(ev):\n"
        "    subprocess.run([cli, 'agent', 'report-hook', '--engine', 'claude'], "
        "input=json.dumps(ev).encode('utf-8'), check=True)\n"
        "def draw_idle():\n"
        "    rule = '─' * 40\n"
        "    sys.stdout.write(f'\\x1b[2J\\x1b[20;1H{rule}\\r\\n❯\\r\\n{rule}\\r\\n? for shortcuts\\x1b[21;3H')\n"
        "    sys.stdout.flush()\n"
        "    time.sleep(0.15)\n"
        "def drain_stdin():\n"
        "    while True:\n"
        "        r, _, _ = select.select([sys.stdin], [], [], 0)\n"
        "        if not r:\n"
        "            break\n"
        "        data = os.read(sys.stdin.fileno(), 4096)\n"
        "        if not data:\n"
        "            break\n"
        "        with open(rx_log, 'ab') as f:\n"
        "            f.write(data)\n"
        "        sys.stdout.write(data.decode('utf-8', 'replace'))\n"
        "        sys.stdout.flush()\n"
        "fd = sys.stdin.fileno()\n"
        "old = termios.tcgetattr(fd)\n"
        "tty.setraw(fd)\n"
        "try:\n"
        "    emit({'hook_event_name': 'SessionStart', 'session_id': sess, 'source': 'startup'})\n"
        "    open(ready_file, 'w').write('ready')\n"
        "    step1 = step2 = False\n"
        "    deadline = time.monotonic() + 120.0\n"
        "    while time.monotonic() < deadline:\n"
        "        drain_stdin()\n"
        "        if not step1 and os.path.exists(trig1):\n"
        "            step1 = True\n"
        "            emit({'hook_event_name': 'UserPromptSubmit', 'session_id': sess, 'prompt_id': p1})\n"
        "            draw_idle()\n"
        "            emit({'hook_event_name': 'Stop', 'session_id': sess, 'prompt_id': p1, "
        "'stop_hook_active': False, 'last_assistant_message': 'Remote turn 1 done.'})\n"
        "            open(done1, 'w').write('ok')\n"
        "        if not step2 and os.path.exists(trig2):\n"
        "            step2 = True\n"
        "            emit({'hook_event_name': 'UserPromptSubmit', 'session_id': sess, 'prompt_id': p2})\n"
        "            draw_idle()\n"
        "            emit({'hook_event_name': 'Stop', 'session_id': sess, 'prompt_id': p2, "
        "'stop_hook_active': False, 'last_assistant_message': 'Remote turn 2 done.'})\n"
        "            open(done2, 'w').write('ok')\n"
        "        time.sleep(0.05)\n"
        "finally:\n"
        "    termios.tcsetattr(fd, termios.TCSADRAIN, old)\n",
        encoding="utf-8",
    )
    shell = script_dir / "enter.sh"
    shell.write_text(
        f"#!/bin/bash\nset -m\n{shlex.quote(str(claude_bin))} {shlex.quote(str(driver))}\n",
        encoding="utf-8",
    )
    os.chmod(shell, 0o700)
    return shell, ready_file, trig1, done1, trig2, done2, rx_log


def run_browser_check(aurl: str, atoken: str, trig2: Path, done2: Path, b_pane: str, rx_log: Path) -> dict:
    script = r"""
import fs from 'node:fs';
import { chromium } from '@playwright/test';

const url = process.env.SODA_URL;
const token = process.env.SODA_TOKEN;
const trig2 = process.env.TRIG2;
const done2 = process.env.DONE2;
const rxLog = process.env.RX_LOG;

const browser = await chromium.launch({ headless: true });
const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
const page = await context.newPage();
const pageErrors = [];
page.on('pageerror', err => pageErrors.push(String(err)));

await page.goto(url, { waitUntil: 'domcontentloaded' });
const tokenInput = page.locator('input[type="password"], input[name="token"]').first();
await tokenInput.waitFor({ state: 'visible', timeout: 15000 });
await tokenInput.fill(token);
await page.locator('button[type="submit"]').first().click();
await page.locator('.xterm-screen').first().waitFor({ state: 'visible', timeout: 15000 });

// Switch to remote machine B via sidebar machine switcher
const machineBtn = page.locator('button[aria-label*="接続先"], button[data-machine-switcher], button:has-text("ローカル"), button:has-text("Local")').first();
await machineBtn.waitFor({ state: 'visible', timeout: 10000 });
await machineBtn.click();
const remoteItem = page.locator('[role="menuitem"]:has-text("private native B"), [role="option"]:has-text("private native B"), button:has-text("private native B")').first();
await remoteItem.waitFor({ state: 'visible', timeout: 10000 });
await remoteItem.click();
await page.waitForTimeout(1200);

// Create a second tab on remote B via the UI "+" button (submit NameDialog if opened) so tab 1 is not visible -> notification queues!
const newTabBtn = page.locator('button[aria-label="新しいタブ"]').first();
await newTabBtn.waitFor({ state: 'visible', timeout: 10000 });
await newTabBtn.click();
const tabDialog = page.locator('dialog[open]').first();
if (await tabDialog.isVisible({ timeout: 2000 }).catch(() => false)) {
  await tabDialog.locator('button[type="submit"], button:has-text("作成"), button:has-text("OK")').first().click();
  await tabDialog.waitFor({ state: 'hidden', timeout: 10000 }).catch(() => {});
}
await page.waitForTimeout(800);
const tabs = page.locator('[role="tab"]');
const tabCount = await tabs.count();
if (tabCount < 2) throw new Error(`expected >=2 tabs on remote B after add, got ${tabCount}`);
await tabs.nth(1).click();
await page.waitForTimeout(800);

// Trigger completion #2 on remote B while viewing tab 2
fs.writeFileSync(trig2, 'go');
for (let i = 0; i < 80; i++) {
  if (fs.existsSync(done2)) break;
  await page.waitForTimeout(100);
}
if (!fs.existsSync(done2)) throw new Error('done2 not written');

// Expect sticky completion toast with "が完了しました" and "移動" button
const moveBtn = page.locator('button:has-text("移動")').first();
await moveBtn.waitFor({ state: 'visible', timeout: 12000 });
const toastText = await page.locator('[role="status"], .toast, .toasts').allInnerTexts();
const hasDoneText = toastText.some(t => t.includes('が完了しました'));

// Click "移動" to navigate to the remote completed pane
await moveBtn.click();
await page.waitForTimeout(1000);

// Type into the remote Claude PTY and verify it lands in B's rx_log
await page.locator('.xterm-screen').first().click();
await page.waitForTimeout(300);
await page.keyboard.type('REMOTE_VUE_OK');
let rxOk = false;
for (let i = 0; i < 60; i++) {
  if (fs.existsSync(rxLog) && fs.readFileSync(rxLog, 'utf8').includes('REMOTE_VUE_OK')) {
    rxOk = true;
    break;
  }
  await page.waitForTimeout(100);
}
if (!rxOk) throw new Error('REMOTE_VUE_OK not observed in remote B PTY rx_log');

// Switch back to Local A and verify no remote notices leak into Local A
const machineBtn2 = page.locator('button:has-text("private native B")').first();
await machineBtn2.waitFor({ state: 'visible', timeout: 10000 });
await machineBtn2.click();
const localItem = page.locator('[role="menuitem"]:has-text("ローカル"), [role="menuitem"]:has-text("Local"), button:has-text("ローカル"), button:has-text("Local")').first();
await localItem.waitFor({ state: 'visible', timeout: 10000 });
await localItem.click();
await page.waitForTimeout(1000);
const leakedToasts = await page.locator('button:has-text("移動")').count();

await browser.close();
console.log(JSON.stringify({ hasDoneText, rxOk, leakedToasts, pageErrors }));
if (!hasDoneText || !rxOk || leakedToasts !== 0 || pageErrors.length !== 0) {
  process.exit(1);
}
"""
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": os.environ.get("HOME", "/root"),
        "NODE_PATH": str(ROOT / "web/node_modules"),
        "SODA_URL": aurl,
        "SODA_TOKEN": atoken,
        "TRIG2": str(trig2),
        "DONE2": str(done2),
        "RX_LOG": str(rx_log),
    }
    proc = subprocess.run(
        ["node", "--input-type=module", "-e", script],
        cwd=str(ROOT / "web"),
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=90,
    )
    if proc.returncode != 0:
        raise AssertionError(f"browser check failed ({proc.returncode}): stdout={proc.stdout} stderr={proc.stderr}")
    return json.loads(proc.stdout.strip().splitlines()[-1])


def main() -> None:
    parser = argparse.ArgumentParser(description="E2E smoke for T8.17.remote-completion")
    parser.add_argument("--soda", default=str(ROOT / "target/release/soda"))
    parser.add_argument("--sodactl", default=str(ROOT / "target/release/sodactl"))
    args = parser.parse_args()

    os.umask(0o077)
    soda_bin = str(Path(args.soda).resolve(strict=True))
    cli_bin = str(Path(args.sodactl).resolve(strict=True))
    ssh_smoke.binary = soda_bin
    ssh_smoke.cli_binary = cli_bin

    with tempfile.TemporaryDirectory(prefix="soda-remote-completion-") as temporary:
        root = Path(temporary)
        os.chmod(root, 0o700)
        scripts_dir = root / "hooks"
        b_dir = root / "b-work"
        a_dir = root / "a-work"
        for d in (scripts_dir, b_dir, a_dir):
            d.mkdir(mode=0o700)

        shell, ready_file, trig1, done1, trig2, done2, rx_log = prepare_claude_shell(scripts_dir, cli_bin)
        env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "TERM": "xterm-256color"}

        bstate = root / "B"
        bstate.mkdir(mode=0o700)
        with ssh_smoke.server(bstate, env, b_dir) as (_b, burl, btoken):
            code, bh, _ = ssh_smoke.http(burl, "POST", "/api/v1/login", {"token": btoken})
            assert code == 200
            bcookie = bh["set-cookie"].split(";")[0]
            bsession = bcookie.split("=", 1)[1]

            # Create B workspace with Tab 1 (Claude completion pane) and Tab 2 (plain shell for switching away in Vue)
            code, _, b_ws = ssh_smoke.http(
                burl, "POST", "/api/v1/workspaces", {"cwd": str(b_dir), "shell": str(shell)}, bcookie
            )
            assert code == 201, (code, b_ws)
            b_ws_id = b_ws["workspace_id"]
            b_pane = b_ws["pane_id"]
            wait_file(ready_file, 15.0)
            code, _, b_status0 = ssh_smoke.http(burl, "GET", f"/api/v1/panes/{b_pane}/status", cookie=bcookie)
            assert code == 200 and b_status0["status"] == "running", b_status0
            b_run0 = b_status0["run_id"]

            b_instance = json.loads((bstate / "bridge.json").read_text())["server_instance_id"]
            peer = ssh_smoke.Peer(root, bstate, b_instance)
            try:
                aenv = ssh_smoke.ssh_environment(root, env, peer)
                astate = root / "A"
                ssh_smoke.catalog(astate, bstate)
                with ssh_smoke.server(astate, aenv, a_dir) as (_a, aurl, atoken):
                    ssh_smoke.until(lambda: any(t.roundtrip for t in peer.traces) or peer.errors, 22)
                    assert not peer.errors and peer.traces and peer.traces[0].hello and peer.traces[0].roundtrip

                    code, ah, _ = ssh_smoke.http(aurl, "POST", "/api/v1/login", {"token": atoken})
                    assert code == 200
                    acookie = ah["set-cookie"].split(";")[0]
                    asession = acookie.split("=", 1)[1]
                    code, _, a_ws = ssh_smoke.http(
                        aurl, "POST", "/api/v1/workspaces", {"cwd": str(a_dir), "shell": "/bin/sh"}, acookie
                    )
                    assert code == 201

                    aboot = json.loads((astate / "bridge.json").read_text())["server_instance_id"]
                    ac_mgmt, _, scope, _, conn_id = ssh_smoke.check_management(aurl, atoken, aboot, b_instance)
                    mgmt_session = ac_mgmt.split("=", 1)[1]
                    ws_path = f"/api/v1/machine-channels/{scope}/ws/{conn_id}"

                    # 1. Unauthenticated WS -> 401; bridged notification_inbox_subscribe -> authentication_required
                    check_unauth_ws(aurl, ws_path)
                    ws1 = WebSocket(aurl, mgmt_session, path=ws_path)
                    ws2 = WebSocket(aurl, mgmt_session, path=ws_path)
                    try:
                        inbox_err = ws1.request(10, "notification_inbox_subscribe", {"watch_id": str(uuid.uuid4())})
                        assert inbox_err.get("error", {}).get("code") == "authentication_required", inbox_err

                        # Subscribe live + decisions on bridged WS1 & WS2
                        watch_id = str(uuid.uuid4())
                        live0 = ws1.request(11, "notification_live_subscribe", {"workspace_id": b_ws_id, "watch_id": watch_id})
                        assert live0.get("result", {}).get("notices") == [], live0
                        sub2 = ws2.request(12, "notification_subscribe", {})
                        assert "result" in sub2, sub2

                        # 2. Trigger completion #1 on B -> observe via bridged WS1 live/current/state/subscribe
                        trig1.write_text("go", encoding="utf-8")
                        wait_file(done1, 15.0)
                        live_ev = next_event(ws1, "notification_live_changed", timeout=12.0)
                        assert len(live_ev["notices"]) == 1, live_ev
                        n1 = live_ev["notices"][0]
                        assert n1["kind"] == "completed" and n1.get("occurred_at") is not None, n1
                        assert n1["workspace_id"] == b_ws_id and n1["pane_id"] == b_pane and n1["run_id"] == b_run0, n1

                        target = {"workspace_id": b_ws_id, "pane_id": b_pane, "run_id": b_run0}
                        cur1 = ws1.request(13, "notification_current", target)
                        assert cur1["result"]["notice"]["notice_id"] == n1["notice_id"] and cur1["result"]["notice"]["kind"] == "completed", cur1

                        # 3. confirm_open + update(deferred) + notification_changed + update(resolved) + post-resolved rejection
                        opened = ws1.request(14, "notification_confirm_open", {**target, "notice_id": n1["notice_id"]})
                        assert opened["result"]["notice"]["notice_id"] == n1["notice_id"], opened

                        upd_def = ws1.request(
                            15,
                            "notification_update",
                            {**target, "notice_id": n1["notice_id"], "status": "deferred"},
                        )
                        assert upd_def["result"]["record"]["status"] == "deferred" and upd_def["result"]["record"]["kind"] == "completed", upd_def
                        ch_ev = next_event(ws2, "notification_changed", timeout=8.0)
                        assert any(
                            r["notice_id"] == n1["notice_id"] and r["kind"] == "completed" and r["status"] == "deferred"
                            for r in ch_ev["notices"]
                        ), ch_ev
                        st1 = ws1.request(16, "notification_state", {})
                        assert any(
                            r["notice_id"] == n1["notice_id"] and r["kind"] == "completed" and r["status"] == "deferred"
                            for r in st1["result"]["notices"]
                        ), st1

                        upd_res = ws1.request(
                            17,
                            "notification_update",
                            {**target, "notice_id": n1["notice_id"], "status": "resolved"},
                        )
                        assert upd_res["result"]["record"]["status"] == "resolved", upd_res
                        # Stale / resolved notice_id rejected on confirm_open & update
                        stale_open = ws1.request(18, "notification_confirm_open", {**target, "notice_id": n1["notice_id"]})
                        assert "error" in stale_open, stale_open
                        stale_run = ws1.request(
                            19,
                            "notification_confirm_open",
                            {"workspace_id": b_ws_id, "pane_id": b_pane, "run_id": str(uuid.uuid4()), "notice_id": n1["notice_id"]},
                        )
                        assert "error" in stale_run, stale_run

                        # 4. Real Chromium adopted Vue: switch to B, view tab 2, trigger completion #2, click "移動", type into B PTY, switch back to Local A
                        vue_result = run_browser_check(aurl, atoken, trig2, done2, b_pane, rx_log)

                        # Verify live PTY input from Chromium retired completion #2 on bridged live subscription
                        # Drain until we see notices == []
                        deadline = time.monotonic() + 10.0
                        retired_live = False
                        while time.monotonic() < deadline:
                            ev = next_event(ws1, "notification_live_changed", timeout=max(0.2, deadline - time.monotonic()))
                            if ev["notices"] == []:
                                retired_live = True
                                break
                        assert retired_live, "completion #2 was not retired on live subscription after Chromium PTY input"
                    finally:
                        ws1.close()
                        ws2.close()

                    # 5. Stale connection channel rejection after closing/re-opening SSH bridge
                    peer.close()
                    stale_ws_ok = False
                    try:
                        bad_ws = WebSocket(aurl, mgmt_session, path=ws_path)
                        try:
                            resp = bad_ws.request(99, "notification_current", target)
                            stale_ws_ok = "error" in resp
                        finally:
                            bad_ws.close()
                    except Exception:
                        stale_ws_ok = True
                    assert stale_ws_ok, "expected stale SSH channel to fail after bridge shutdown"
            finally:
                peer.close()
            assert not peer.errors, f"unexpected SSH peer errors: {peer.errors}"

    print(
        json.dumps(
            {
                "ok": True,
                "unauth_401_and_inbox_rejected": True,
                "remote_completed_live_current_state_subscribe": True,
                "confirm_open_deferred_resolved_and_stale_rejected": True,
                "vue_remote_completion_open_pty_and_switch_isolation": vue_result,
                "live_retired_after_pty_input": True,
                "stale_channel_rejected_after_bridge_close": True,
            },
            ensure_ascii=False,
        )
    )


if __name__ == "__main__":
    main()
