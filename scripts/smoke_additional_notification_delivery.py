#!/usr/bin/env python3
"""Formal E2E smoke for T8.17.additional-delivery: TUI outer-terminal OSC/BEL + Web Audio ToneSound."""
from __future__ import annotations

import argparse
import fcntl
import json
import os
import pty
import select
import shlex
import shutil
import struct
import subprocess
import sys
import tempfile
import termios
import time
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import smoke_machine_ssh as ssh_smoke  # noqa: E402
from native_ws import WebSocket  # noqa: E402


def wait_file(path: Path, timeout: float = 12.0) -> None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if path.is_file():
            return
        time.sleep(0.05)
    raise AssertionError(f"timed out waiting for {path}")


class OuterTui:
    def __init__(self, argv: list[str], env: dict[str, str], cwd: Path, cols: int = 120, rows: int = 36) -> None:
        self.master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))

        def _ctty() -> None:
            os.setsid()
            fcntl.ioctl(slave, termios.TIOCSCTTY, 0)

        self.proc = subprocess.Popen(
            argv, stdin=slave, stdout=slave, stderr=slave, env=env, cwd=cwd, preexec_fn=_ctty
        )
        os.close(slave)
        self.buf = bytearray()

    def pump(self, duration: float = 0.2) -> None:
        end = time.monotonic() + duration
        while time.monotonic() < end:
            remain = max(0.01, end - time.monotonic())
            r, _, _ = select.select([self.master], [], [], min(0.05, remain))
            if not r:
                continue
            try:
                chunk = os.read(self.master, 65536)
            except OSError:
                break
            if not chunk:
                break
            self.buf.extend(chunk)

    def send(self, data: bytes) -> None:
        os.write(self.master, data)

    def wait_raw(self, needle: bytes, timeout: float = 12.0, from_pos: int = 0) -> bytes:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            self.pump(0.1)
            chunk = bytes(self.buf[from_pos:])
            if needle in chunk:
                return chunk
        tail = bytes(self.buf[from_pos:])[-600:]
        raise AssertionError(f"timed out waiting for raw {needle!r}; rc={self.proc.poll()}; tail={tail!r}")

    def close(self) -> int:
        try:
            self.send(b"\x02q")
        except OSError:
            pass
        try:
            rc = self.proc.wait(timeout=6)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            rc = self.proc.wait(timeout=4)
        try:
            os.close(self.master)
        except OSError:
            pass
        return rc


def prepare_repeatable_claude(script_dir: Path, cli_bin: str) -> tuple[Path, Path, Path, Path]:
    claude_bin = script_dir / "claude"
    shutil.copyfile(sys.executable, claude_bin)
    os.chmod(claude_bin, 0o700)
    driver = script_dir / "claude_driver.py"
    ready_file = script_dir / "ready"
    trig_dir = script_dir / "triggers"
    done_dir = script_dir / "done"
    trig_dir.mkdir(mode=0o700)
    done_dir.mkdir(mode=0o700)
    sess = f"delivery-claude-{uuid.uuid4()}"
    driver.write_text(
        "import json, os, subprocess, sys, time, uuid\n"
        f"cli = {cli_bin!r}\n"
        f"sess = {sess!r}\n"
        f"ready_file = {str(ready_file)!r}\n"
        f"trig_dir = {str(trig_dir)!r}\n"
        f"done_dir = {str(done_dir)!r}\n"
        "def emit(ev):\n"
        "    subprocess.run([cli, 'agent', 'report-hook', '--engine', 'claude'], "
        "input=json.dumps(ev).encode('utf-8'), check=True)\n"
        "def draw_idle():\n"
        "    rule = '─' * 40\n"
        "    sys.stdout.write(f'\\x1b[2J\\x1b[20;1H{rule}\\r\\n❯\\r\\n{rule}\\r\\n? for shortcuts\\x1b[21;3H')\n"
        "    sys.stdout.flush()\n"
        "    time.sleep(0.15)\n"
        "emit({'hook_event_name': 'SessionStart', 'session_id': sess, 'source': 'startup'})\n"
        "open(ready_file, 'w').write('ok')\n"
        "seen = set()\n"
        "deadline = time.monotonic() + 150.0\n"
        "while time.monotonic() < deadline:\n"
        "    for name in sorted(os.listdir(trig_dir)):\n"
        "        if name in seen:\n"
        "            continue\n"
        "        seen.add(name)\n"
        "        pid = str(uuid.uuid4())\n"
        "        emit({'hook_event_name': 'UserPromptSubmit', 'session_id': sess, 'prompt_id': pid})\n"
        "        draw_idle()\n"
        "        emit({'hook_event_name': 'Stop', 'session_id': sess, 'prompt_id': pid, "
        "'stop_hook_active': False, 'last_assistant_message': f'Turn {name} done.'})\n"
        "        open(os.path.join(done_dir, name), 'w').write('ok')\n"
        "    time.sleep(0.05)\n",
        encoding="utf-8",
    )
    shell = script_dir / "enter.sh"
    shell.write_text(
        f"#!/bin/bash\nset -m\n{shlex.quote(str(claude_bin))} {shlex.quote(str(driver))}\n",
        encoding="utf-8",
    )
    os.chmod(shell, 0o700)
    return shell, ready_file, trig_dir, done_dir


def trigger_completion(
    ws: WebSocket, target: dict, trig_dir: Path, done_dir: Path, seq_name: str, req_id: int
) -> str:
    (trig_dir / seq_name).write_text("go", encoding="utf-8")
    wait_file(done_dir / seq_name, 12.0)
    deadline = time.monotonic() + 10.0
    while time.monotonic() < deadline:
        res = ws.request(req_id, "notification_current", target)
        notice = (res.get("result") or {}).get("notice")
        if notice and notice.get("kind") == "completed":
            return notice["notice_id"]
        time.sleep(0.1)
    raise AssertionError(f"timed out waiting for completed notice on {seq_name}")


def resolve_notice(ws: WebSocket, target: dict, notice_id: str, req_id: int) -> None:
    res = ws.request(req_id, "notification_update", {**target, "notice_id": notice_id, "status": "resolved"})
    assert "result" in res, res


def run_browser_sound_check(url: str, token: str, trig_dir: Path, done_dir: Path) -> dict:
    script = r"""
import fs from 'node:fs';
import path from 'node:path';
import { chromium } from '@playwright/test';

const url = process.env.SODA_URL;
const token = process.env.SODA_TOKEN;
const trigDir = process.env.TRIG_DIR;
const doneDir = process.env.DONE_DIR;

const browser = await chromium.launch({ headless: true, args: ['--autoplay-policy=no-user-gesture-required'] });
const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
const page = await context.newPage();
const pageErrors = [];
page.on('pageerror', err => pageErrors.push(String(err)));

// Observe real ToneSound Web Audio oscillator starts and allow simulating OS window blur in headless Chromium
await page.addInitScript(() => {
  window.__sodaSoundStarts = 0;
  window.__sodaAudioStates = [];
  window.__sodaSimulatedFocus = true;
  document.hasFocus = () => window.__sodaSimulatedFocus;
  const Orig = window.AudioContext || window.webkitAudioContext;
  if (!Orig) return;
  class TrackedAudioContext extends Orig {
    constructor(...args) {
      super(...args);
      window.__sodaAudioStates.push(this.state);
    }
    createOscillator() {
      const osc = super.createOscillator();
      const origStart = osc.start.bind(osc);
      osc.start = (...a) => {
        window.__sodaSoundStarts++;
        return origStart(...a);
      };
      return osc;
    }
  }
  window.AudioContext = TrackedAudioContext;
  if ('webkitAudioContext' in window) window.webkitAudioContext = TrackedAudioContext;
});

await page.goto(url, { waitUntil: 'domcontentloaded' });
const tokenInput = page.locator('input[type="password"], input[name="token"]').first();
await tokenInput.waitFor({ state: 'visible', timeout: 15000 });
await tokenInput.fill(token);
await page.locator('button[type="submit"]').first().click();
await page.locator('.xterm-screen').first().waitFor({ state: 'visible', timeout: 15000 });

// Open Settings -> enable notification sound toggle ("音で知らせる")
await page.locator('button[data-sidebar-act="menu"]').first().click();
await page.locator('[role="menuitem"]:has-text("設定")').first().click();
const soundRow = page.locator('button[role="switch"]:has-text("音で知らせる")').first();
await soundRow.waitFor({ state: 'visible', timeout: 10000 });
if (await soundRow.getAttribute('aria-checked') !== 'true') {
  await soundRow.click();
}
await page.waitForTimeout(300);
await page.keyboard.press('Escape');
await page.waitForTimeout(400);

// Simulate OS window unfocused (!document.hasFocus()) while sound is ON -> ToneSound must play (oscillatorStarts >= 1)
await page.evaluate(() => { window.__sodaSimulatedFocus = false; });
const startsBefore = await page.evaluate(() => window.__sodaSoundStarts);
fs.writeFileSync(path.join(trigDir, 'web_sound_on'), 'go');
for (let i = 0; i < 80; i++) {
  if (fs.existsSync(path.join(doneDir, 'web_sound_on'))) break;
  await new Promise(r => setTimeout(r, 100));
}
let startsAfterOn = startsBefore;
for (let i = 0; i < 60; i++) {
  startsAfterOn = await page.evaluate(() => window.__sodaSoundStarts);
  if (startsAfterOn > startsBefore) break;
  await new Promise(r => setTimeout(r, 100));
}

// Negative control: disable notification sound -> unfocused completion must NOT increment oscillatorStarts
await page.evaluate(() => { window.__sodaSimulatedFocus = true; });
await page.locator('button[data-sidebar-act="menu"]').first().click();
await page.locator('[role="menuitem"]:has-text("設定")').first().click();
await soundRow.waitFor({ state: 'visible', timeout: 10000 });
if (await soundRow.getAttribute('aria-checked') === 'true') {
  await soundRow.click();
}
await page.waitForTimeout(300);
await page.keyboard.press('Escape');
await page.waitForTimeout(300);
await page.evaluate(() => { window.__sodaSimulatedFocus = false; });

fs.writeFileSync(path.join(trigDir, 'web_sound_off'), 'go');
for (let i = 0; i < 80; i++) {
  if (fs.existsSync(path.join(doneDir, 'web_sound_off'))) break;
  await new Promise(r => setTimeout(r, 100));
}
await new Promise(r => setTimeout(r, 1200));
const startsAfterOff = await page.evaluate(() => window.__sodaSoundStarts);

await browser.close();
console.log(JSON.stringify({ startsBefore, startsAfterOn, startsAfterOff, pageErrors }));
if (!(startsAfterOn > startsBefore) || startsAfterOff !== startsAfterOn || pageErrors.length !== 0) {
  process.exit(1);
}
"""
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": os.environ.get("HOME", "/root"),
        "NODE_PATH": str(ROOT / "web/node_modules"),
        "SODA_URL": url,
        "SODA_TOKEN": token,
        "TRIG_DIR": str(trig_dir),
        "DONE_DIR": str(done_dir),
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
        raise AssertionError(f"browser sound check failed ({proc.returncode}): stdout={proc.stdout} stderr={proc.stderr}")
    return json.loads(proc.stdout.strip().splitlines()[-1])


def main() -> None:
    parser = argparse.ArgumentParser(description="E2E smoke for T8.17.additional-delivery")
    parser.add_argument("--soda", default=str(ROOT / "target/release/soda"))
    parser.add_argument("--sodactl", default=str(ROOT / "target/release/sodactl"))
    args = parser.parse_args()

    os.umask(0o077)
    soda_bin = str(Path(args.soda).resolve(strict=True))
    cli_bin = str(Path(args.sodactl).resolve(strict=True))
    ssh_smoke.binary = soda_bin
    ssh_smoke.cli_binary = cli_bin

    with tempfile.TemporaryDirectory(prefix="soda-additional-delivery-") as temporary:
        root = Path(temporary)
        os.chmod(root, 0o700)
        state_dir = root / "state"
        work_dir = root / "work"
        scripts_dir = root / "hooks"
        for d in (state_dir, work_dir, scripts_dir):
            d.mkdir(mode=0o700)

        shell, ready_file, trig_dir, done_dir = prepare_repeatable_claude(scripts_dir, cli_bin)
        base_env = {"HOME": str(root), "TMPDIR": str(root), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "TERM": "xterm-256color"}

        with ssh_smoke.server(state_dir, base_env, work_dir) as (_srv, url, token):
            code, headers, _ = ssh_smoke.http(url, "POST", "/api/v1/login", {"token": token})
            assert code == 200
            cookie = headers["set-cookie"].split(";")[0]
            session = cookie.split("=", 1)[1]

            # Workspace with Tab 1 (Claude completion pane) and Tab 2 (plain shell)
            code, _, ws_res = ssh_smoke.http(
                url, "POST", "/api/v1/workspaces", {"cwd": str(work_dir), "shell": str(shell)}, cookie
            )
            assert code == 201, (code, ws_res)
            ws_id = ws_res["workspace_id"]
            pane1 = ws_res["pane_id"]
            wait_file(ready_file, 15.0)
            code, _, st1 = ssh_smoke.http(url, "GET", f"/api/v1/panes/{pane1}/status", cookie=cookie)
            assert code == 200 and st1["status"] == "running", st1
            run1 = st1["run_id"]
            target = {"workspace_id": ws_id, "pane_id": pane1, "run_id": run1}

            ws = WebSocket(url, session)
            try:
                # Create Tab 2 in the same workspace via POST /api/v1/terminal-launch
                code, _, launch_res = ssh_smoke.http(
                    url,
                    "POST",
                    "/api/v1/terminal-launch",
                    {"intent": {"kind": "add_tab", "workspace_id": ws_id}, "cwd": {"policy": "path", "path": str(work_dir)}},
                    cookie,
                    {"Soda-Connection-Id": ws.connection},
                )
                assert code == 201, (code, launch_res)

                # 1. TUI outer-terminal delivery modes (watching Tab 2 while Tab 1 completes)
                # Switch active tab to Tab 2 on server via Ctrl+B n inside each TUI run
                cases = [
                    ("osc9", {"TERM_PROGRAM": "WezTerm"}, b"\x1b]9;\xe5\xae\x8c\xe4\xba\x86: ", True),
                    ("osc99", {"KITTY_WINDOW_ID": "1"}, b"\x1b]99;i=1:d=0;\xe5\xae\x8c\xe4\xba\x86\x1b\\\x1b]99;i=1:p=body;", True),
                    ("osc777", {"WT_SESSION": "wt-1"}, b"\x1b]777;notify;\xe5\xae\x8c\xe4\xba\x86;", True),
                    ("bell", {"SODA_TUI_NOTIFY_DELIVERY": "bell"}, b"\x07", True),
                    (
                        "tmux_osc9",
                        {"TERM_PROGRAM": "WezTerm", "TMUX": "/tmp/tmux-1000/default,1,0"},
                        b"\x1bPtmux;\x1b\x1b]9;\xe5\xae\x8c\xe4\xba\x86: ",
                        True,
                    ),
                    ("off", {"TERM_PROGRAM": "WezTerm", "SODA_TUI_NOTIFY_DELIVERY": "off"}, b"\x1b]9;", False),
                ]
                tui_verified = {}
                req_seq = 100
                for name, extra_env, needle, expect_present in cases:
                    tui_env = {**base_env, "SODA_SESSION": session, **extra_env}
                    tui = OuterTui([soda_bin, "--state-dir", str(state_dir)], tui_env, work_dir)
                    try:
                        tui.wait_raw(b"\x1b[?1049h", timeout=15.0)
                        tui.pump(0.5)
                        # Ensure TUI is viewing Tab 2 (not Tab 1) via Ctrl+B 2
                        tui.send(b"\x022")
                        tui.pump(0.6)
                        pos = len(tui.buf)
                        nid = trigger_completion(ws, target, trig_dir, done_dir, f"tui_{name}", req_seq)
                        req_seq += 1
                        if expect_present:
                            tui.wait_raw(needle, timeout=10.0, from_pos=pos)
                        else:
                            tui.pump(1.2)
                            assert needle not in tui.buf[pos:], f"unexpected {needle!r} emitted when {name}"
                        resolve_notice(ws, target, nid, req_seq)
                        req_seq += 1
                        tui_verified[name] = True
                    finally:
                        rc = tui.close()
                        assert rc == 0, f"TUI {name} exited with {rc}"

                # Active-pane suppression check: stay on Tab 1 (the completing pane) -> OSC 9 must NOT emit
                tui_env = {**base_env, "SODA_SESSION": session, "TERM_PROGRAM": "WezTerm"}
                tui = OuterTui([soda_bin, "--state-dir", str(state_dir)], tui_env, work_dir)
                try:
                    tui.wait_raw(b"\x1b[?1049h", timeout=15.0)
                    tui.pump(0.5)
                    tui.send(b"\x021")  # Switch to Tab 1 (the completing pane)
                    tui.pump(0.6)
                    pos = len(tui.buf)
                    nid = trigger_completion(ws, target, trig_dir, done_dir, "tui_active_suppressed", req_seq)
                    req_seq += 1
                    tui.pump(1.2)
                    assert b"\x1b]9;" not in tui.buf[pos:], "OSC 9 emitted for currently focused pane!"
                    resolve_notice(ws, target, nid, req_seq)
                    req_seq += 1
                    tui_verified["active_pane_suppressed"] = True
                finally:
                    rc = tui.close()
                    assert rc == 0, f"TUI active_pane_suppressed exited with {rc}"

                # 2. Real Chromium adopted Vue Web Audio ToneSound delivery (unfocused sound ON vs OFF)
                web_sound = run_browser_sound_check(url, token, trig_dir, done_dir)
            finally:
                ws.close()

    print(
        json.dumps(
            {
                "ok": True,
                "tui_outer_delivery": tui_verified,
                "web_tone_sound": web_sound,
            },
            ensure_ascii=False,
        )
    )


if __name__ == "__main__":
    main()
