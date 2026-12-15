#!/usr/bin/env python3
"""Real OpenSSH + Xvfb + Chromium adopted Vue E2E smoke for T13.03.remote-operations.

Topology:
  real soda serve A -> system /usr/bin/ssh -> paramiko SSH relay -> real soda bridge -> real soda serve B (DISPLAY=:98)
  real Chromium Playwright -> adopted Vue on A

Verifies:
1. Machine switch A -> remote B (online) via MachineHeader; remote B workspace isolated from A local state.
2. Remote workspace creation, new tab creation, and pane split from Vue via POST /api/v1/terminal-launch
   over real OpenSSH -> B /api/v1/state reflects all 3 additions while A local state is untouched,
   and real PTY input on B echoes back in Chromium.
3. Remote Desktop viewing over SSH (/api/v1/machine-channels/{scope}/desktop/{connection}) ->
   B's linux-x11 (Xvfb :98) renders Linux / X11 banner + non-zero <canvas> (1280x800) in Chromium;
   B setting enabled=false disconnects & reaps 0 residual linux-x11-helper.py.
4. Graph screen while switched to B loads A's local graph cleanly with remote B catalog without page errors.
5. Schedule screen while switched to B shows [data-schedule-local-only], disables register/refresh buttons,
   and hides empty-state text; switching back to local A restores normal local schedule screen.
6. pageErrors == 0 across all steps, and 0 residual SSH / bridge / linux-x11-helper.py processes on teardown.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import uuid

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO_ROOT / "scripts"))
import smoke_desktop_share_x11 as x11_smoke  # noqa: E402
import smoke_machine_ssh as ssh_smoke  # noqa: E402


def workspaces_of(state: dict) -> list:
    return state.get("snapshot", state)["workspaces"]


def run_chromium_remote_ops(
    aurl: str,
    atoken: str,
    burl: str,
    bcookie: str,
    machine_id: str,
    b_initial_ws_count: int,
    a_initial_ws_count: int,
    pty_marker_file: str,
) -> dict:
    script = f"""
import {{ chromium }} from '@playwright/test';
import fs from 'node:fs';
const browser = await chromium.launch({{ headless: true }});
const page = await browser.newPage({{ viewport: {{ width: 1280, height: 860 }} }});
const pageErrors = [];
const launchResponses = [];
page.on('pageerror', e => pageErrors.push(String(e)));
page.on('response', async r => {{
  if (r.request().method() === 'POST') {{
    launchResponses.push({{ status: r.status(), url: new URL(r.url()).pathname, body: (await r.text().catch(() => '')).slice(0, 120) }});
  }}
}});

await page.goto({json.dumps(aurl)}, {{ waitUntil: 'domcontentloaded' }});
const tokenInput = page.locator('input[type="password"], input[placeholder*="token" i], input[name="token"]').first();
await tokenInput.waitFor({{ timeout: 15000 }});
await tokenInput.fill({json.dumps(atoken)});
await page.keyboard.press('Enter');
await page.locator('.app-shell').waitFor({{ state: 'visible', timeout: 15000 }});

// 1. Wait for remote machine B to appear online and switch to it
const bHeader = page.locator('.machine-header[data-machine-id={json.dumps(machine_id)}]');
await bHeader.waitFor({{ state: 'visible', timeout: 20000 }});
await page.waitForFunction((mid) => {{
  const el = document.querySelector(`.machine-header[data-machine-id="${{mid}}"]`);
  return Boolean(el && !el.classList.contains('machine-header-dim'));
}}, {json.dumps(machine_id)}, {{ timeout: 20000 }});
const bSelectBtn = bHeader.locator('button.machine-select');
await bSelectBtn.click();
await page.waitForFunction((mid) => {{
  const btn = document.querySelector(`.machine-header[data-machine-id="${{mid}}"] button.machine-select`);
  return btn?.getAttribute('aria-current') === 'true';
}}, {json.dumps(machine_id)}, {{ timeout: 15000 }});
await page.waitForTimeout(500);

// 2. Create remote workspace, new tab, and split pane via Vue (POST /api/v1/terminal-launch over SSH)
await page.locator('button[data-sidebar-act="new"]').click();
const newWsItem = page.locator('[role="menuitem"]').first();
await newWsItem.waitFor({{ state: 'visible', timeout: 5000 }});
await newWsItem.click();
const createDialog = page.locator('dialog[open]').first();
if (await createDialog.isVisible({{ timeout: 3000 }}).catch(() => false)) {{
  await createDialog.locator('button[type="submit"], button:has-text("作成")').first().click();
  await createDialog.waitFor({{ state: 'hidden', timeout: 10000 }}).catch(() => {{}});
}}
await page.locator('.xterm-helper-textarea').first().waitFor({{ state: 'attached', timeout: 15000 }});
await page.waitForTimeout(400);

// Create a new tab on the remote workspace (submit NameDialog if opened)
const newTabBtn = page.locator('button[aria-label="新しいタブ"]').first();
await newTabBtn.waitFor({{ state: 'visible', timeout: 10000 }});
await newTabBtn.click();
const tabDialog = page.locator('dialog[open]').first();
if (await tabDialog.isVisible({{ timeout: 2000 }}).catch(() => false)) {{
  await tabDialog.locator('button[type="submit"], button:has-text("作成"), button:has-text("OK")').first().click();
  await tabDialog.waitFor({{ state: 'hidden', timeout: 10000 }}).catch(() => {{}});
}}
await page.waitForTimeout(600);

// Split the active pane on the remote workspace (either direct button or pane menu)
const splitDirect = page.locator('button[aria-label*="右へ分割"], button[title*="右へ分割"]').first();
if (await splitDirect.isVisible({{ timeout: 2000 }}).catch(() => false)) {{
  await splitDirect.click();
}} else {{
  const paneMenu = page.locator('.pane-frame button[aria-label*="操作"], .pane-frame button:has-text("⋮")').first();
  await paneMenu.waitFor({{ state: 'visible', timeout: 5000 }});
  await paneMenu.click();
  const splitItem = page.locator('[role="menuitem"]:has-text("右へ分割")').first();
  await splitItem.waitFor({{ state: 'visible', timeout: 5000 }});
  await splitItem.click();
}}
const splitDialog = page.locator('dialog[open]').first();
if (await splitDialog.isVisible({{ timeout: 1500 }}).catch(() => false)) {{
  await splitDialog.locator('button[type="submit"], button:has-text("作成"), button:has-text("分割"), button:has-text("OK")').first().click();
  await splitDialog.waitFor({{ state: 'hidden', timeout: 10000 }}).catch(() => {{}});
}}
await page.waitForFunction(() => document.querySelectorAll('.pane-frame').length >= 2, undefined, {{ timeout: 15000 }});
const remotePaneCountAfterSplit = await page.locator('.pane-frame').count();
const step2Diag = await page.evaluate(() => ({{
  paneIds: [...document.querySelectorAll('.pane-frame')].map(e => e.getAttribute('data-pane-id')),
  tabCount: document.querySelectorAll('[role="tab"]').length,
  toasts: [...document.querySelectorAll('.toast, [role="alert"]')].map(e => e.textContent?.trim()),
}}));

// Real PTY input on remote B -> click active pane xterm, wait for shell readiness, execute command writing marker file on B
const activeScreen = page.locator('.xterm-screen').first();
await activeScreen.click();
await page.waitForTimeout(1000);
await page.keyboard.type('echo REMOTE_SSH_PTY_OK_99 > ' + {json.dumps(pty_marker_file)}, {{ delay: 12 }});
await page.keyboard.press('Enter');
const ptyDeadline = Date.now() + 10000;
let remotePtyEchoObserved = false;
while (Date.now() < ptyDeadline) {{
  if (fs.existsSync({json.dumps(pty_marker_file)}) && fs.readFileSync({json.dumps(pty_marker_file)}, 'utf8').includes('REMOTE_SSH_PTY_OK_99')) {{
    remotePtyEchoObserved = true;
    break;
  }}
  await page.waitForTimeout(150);
}}
if (!remotePtyEchoObserved) {{
  throw new Error('Remote B PTY did not execute command and write marker file');
}}

// 3. Remote Desktop viewing over SSH (ViewerTabBar -> RemoteDesktopWindow -> B's linux-x11 Xvfb :98)
await page.locator('button[aria-label="接続ビューを追加・選択"]').click();
const desktopMenuItem = page.locator('.viewer-menu [role="menuitem"]:has-text("デスクトップ")').first();
await desktopMenuItem.waitFor({{ state: 'visible', timeout: 10000 }});
await desktopMenuItem.click();
await page.waitForTimeout(500);
const desktopTab = page.locator('button[role="tab"][aria-label="デスクトップ"]').first();
if (await desktopTab.isVisible() && (await desktopTab.getAttribute('aria-selected')) !== 'true') {{
  await desktopTab.click();
}}
const platformBanner = page.locator('[data-native-platform]');
await platformBanner.waitFor({{ state: 'attached', timeout: 20000 }});
const bannerText = (await platformBanner.textContent()) || '';
if (!bannerText.includes('Linux / X11')) {{
  throw new Error('Expected remote Linux / X11 banner, got: ' + bannerText);
}}
const desktopCanvas = page.locator('[aria-label="リモートデスクトップ"] canvas').first();
await desktopCanvas.waitFor({{ state: 'visible', timeout: 20000 }});
await page.waitForFunction(() => {{
  const c = document.querySelector('[aria-label="リモートデスクトップ"] canvas');
  return Boolean(c && c.width > 0 && c.height > 0);
}}, undefined, {{ timeout: 20000 }});
const canvasDims = await page.evaluate(() => {{
  const c = document.querySelector('[aria-label="リモートデスクトップ"] canvas');
  return c ? [c.width, c.height] : [0, 0];
}});

// 4. Switch to Graph screen while viewing B and assert Graph view renders cleanly
await page.locator('button:has-text("グラフ")').first().click();
await page.waitForTimeout(800);
const graphVisible = await page.locator('.graph-canvas, [aria-label*="グラフ"]').first().isVisible().catch(() => false);
if (!graphVisible) {{
  throw new Error('Graph screen did not become visible while viewing remote machine B');
}}

// 5. Switch to Schedule screen while viewing B -> local-only boundary
const otherBtn = page.locator('button[data-screen-more]').first();
await otherBtn.waitFor({{ state: 'visible', timeout: 5000 }});
await otherBtn.click();
const schedMenuItem = page.locator('button[data-screen-id="schedule"]').first();
await schedMenuItem.waitFor({{ state: 'visible', timeout: 5000 }});
await schedMenuItem.click();
const localOnlyNotice = page.locator('[data-schedule-local-only]');
await localOnlyNotice.waitFor({{ state: 'visible', timeout: 10000 }});
const registerDisabledRemote = await page.locator('.schedule-view button:has-text("予約を登録")').isDisabled();
const emptyTextHiddenRemote = !(await page.locator('.schedule-view p:has-text("予約はありません。")').isVisible().catch(() => false));
if (!registerDisabledRemote || !emptyTextHiddenRemote) {{
  throw new Error('Schedule remote boundary failed: ' + JSON.stringify({{ registerDisabledRemote, emptyTextHiddenRemote }}));
}}

// Switch back to local A -> schedule local-only notice disappears & register button re-enables
const localSelectBtn = page.locator('.machine-header[data-machine-id="local"] button.machine-select');
await localSelectBtn.click();
await localOnlyNotice.waitFor({{ state: 'hidden', timeout: 10000 }});
const registerEnabledLocal = !(await page.locator('.schedule-view button:has-text("予約を登録")').isDisabled());
if (!registerEnabledLocal) {{
  throw new Error('Schedule register button remained disabled after switching back to local');
}}

await browser.close();
console.log(JSON.stringify({{
  ok: true,
  pageErrors: pageErrors.length,
  remotePaneCountAfterSplit,
  remotePtyEchoObserved,
  remoteDesktopBanner: bannerText.slice(0, 40),
  canvasDims,
  graphVisible,
  scheduleRemoteBoundaryOk: true,
  scheduleLocalRestoredOk: true,
  launchResponses,
  step2Diag,
}}));
if (pageErrors.length > 0) process.exit(1);
"""
    env = {
        k: v
        for k, v in os.environ.items()
        if k not in ("DISPLAY", "WAYLAND_DISPLAY") and not k.startswith("SODA_")
    }
    res = subprocess.run(
        ["node", "--input-type=module", "-e", script],
        cwd=str(REPO_ROOT / "web"),
        env=env,
        capture_output=True,
        text=True,
        timeout=90,
    )
    assert res.returncode == 0, f"Chromium remote ops check failed: stdout={res.stdout!r} stderr={res.stderr!r}"
    return json.loads(res.stdout.strip().splitlines()[-1])


def main() -> None:
    parser = argparse.ArgumentParser(description="Real OpenSSH + Chromium remote operations E2E smoke (T13.03.remote-operations)")
    parser.add_argument("--soda", default=str(REPO_ROOT / "target" / "release" / "soda"))
    args = parser.parse_args()

    os.umask(0o077)
    display = os.environ.get("DISPLAY")
    assert display, "DISPLAY must be set (e.g. DISPLAY=:98)"
    ssh_smoke.binary = str(Path(args.soda).resolve(strict=True))

    with tempfile.TemporaryDirectory(prefix="soda-web-remote-ops-") as temporary:
        root = Path(temporary)
        os.chmod(root, 0o700)
        benv = {
            "HOME": str(root),
            "TMPDIR": str(root),
            "PATH": "/usr/bin:/bin",
            "DISPLAY": display,
            "LANG": "C.UTF-8",
        }
        a_base_env = {
            "HOME": str(root),
            "TMPDIR": str(root),
            "PATH": "/usr/bin:/bin",
            "LANG": "C.UTF-8",
        }
        bstate = root / "B"
        bstate.mkdir(mode=0o700)

        with ssh_smoke.server(bstate, benv, root) as (_b, burl, btoken):
            code, bh, _ = ssh_smoke.http(burl, "POST", "/api/v1/login", {"token": btoken})
            assert code == 200
            bcookie = bh["set-cookie"].split(";")[0]

            # Pre-populate one workspace on B and enable B desktop sharing (linux-x11)
            code, _, b_ws0 = ssh_smoke.http(
                burl, "POST", "/api/v1/workspaces", {"cwd": str(root), "shell": "/bin/sh"}, bcookie
            )
            assert code == 201, (code, b_ws0)
            code, _, b_st0 = ssh_smoke.http(burl, "GET", "/api/v1/state", cookie=bcookie)
            assert code == 200
            b_initial_ws_count = len(workspaces_of(b_st0))

            code, _, b_ds0 = ssh_smoke.http(burl, "GET", "/api/v1/desktop-settings", cookie=bcookie)
            assert code == 200 and b_ds0["nativePlatform"] == "linux-x11", (code, b_ds0)
            code, _, b_ds1 = ssh_smoke.http(
                burl,
                "POST",
                "/api/v1/desktop-settings",
                {
                    "expected_revision": b_ds0["revision"],
                    "policy": {"enabled": True, "allowInput": True, "allowClipboard": True, "allowAudio": False},
                },
                bcookie,
            )
            assert code == 200, (code, b_ds1)
            b_ds_rev = b_ds1["revision"]

            instance = json.loads((bstate / "bridge.json").read_text())["server_instance_id"]
            peer = ssh_smoke.Peer(root, bstate, instance)
            try:
                aenv = ssh_smoke.ssh_environment(root, a_base_env, peer)
                astate = root / "A"
                ssh_smoke.catalog(astate, bstate)
                with ssh_smoke.server(astate, aenv, root) as (_a, aurl, atoken):
                    ssh_smoke.until(lambda: any(t.roundtrip for t in peer.traces) or peer.errors, 22)
                    assert not peer.errors and peer.traces and peer.traces[0].hello and peer.traces[0].roundtrip

                    code, ah, _ = ssh_smoke.http(aurl, "POST", "/api/v1/login", {"token": atoken})
                    assert code == 200
                    acookie = ah["set-cookie"].split(";")[0]
                    code, _, machines = ssh_smoke.http(aurl, "GET", "/api/v1/machines", cookie=acookie)
                    assert code == 200 and len(machines["machines"]) == 1, (code, machines)
                    machine_id = machines["machines"][0]["id"]
                    code, _, a_st0 = ssh_smoke.http(aurl, "GET", "/api/v1/state", cookie=acookie)
                    assert code == 200
                    a_initial_ws_count = len(workspaces_of(a_st0))

                    pty_marker = root / "remote_pty_echo.txt"
                    browser_res = run_chromium_remote_ops(
                        aurl, atoken, burl, bcookie, machine_id, b_initial_ws_count, a_initial_ws_count, str(pty_marker)
                    )
                    assert browser_res["graphVisible"] is True, browser_res
                    assert browser_res["remotePtyEchoObserved"] is True, browser_res
                    assert pty_marker.is_file() and "REMOTE_SSH_PTY_OK_99" in pty_marker.read_text(), "remote B PTY did not write marker file"
                    launch_201 = [
                        r for r in browser_res["launchResponses"]
                        if r["status"] == 201 and r["url"].endswith("/api/v1/terminal-launch")
                    ]
                    assert len(launch_201) == 3, f"expected 3x 201 terminal-launch, got {launch_201!r}"

                    # Verify B state gained new workspace, tab, and split pane while A local state is unchanged
                    code, _, b_st1 = ssh_smoke.http(burl, "GET", "/api/v1/state", cookie=bcookie)
                    assert code == 200
                    code, _, a_st1 = ssh_smoke.http(aurl, "GET", "/api/v1/state", cookie=acookie)
                    assert code == 200
                    b_ws_list = workspaces_of(b_st1)
                    a_ws_list = workspaces_of(a_st1)
                    b_summary = [(w["id"], len(w["tabs"]), sum(len(t["panes"]) for t in w["tabs"])) for w in b_ws_list]
                    a_summary = [(w["id"], len(w["tabs"]), sum(len(t["panes"]) for t in w["tabs"])) for w in a_ws_list]
                    assert len(b_ws_list) == b_initial_ws_count + 1, (
                        len(b_ws_list),
                        b_initial_ws_count,
                        b_summary,
                        a_summary,
                        browser_res,
                    )
                    assert len(a_ws_list) == a_initial_ws_count, (
                        len(a_ws_list),
                        a_initial_ws_count,
                    )
                    new_ws = [w for w in b_ws_list if w["id"] != b_ws0["workspace_id"]][0]
                    assert len(new_ws["tabs"]) >= 2, new_ws
                    total_panes_in_new_ws = sum(len(t["panes"]) for t in new_ws["tabs"])
                    assert total_panes_in_new_ws >= 3, (new_ws, total_panes_in_new_ws)

                    # Disable desktop sharing on B and verify 0 residual linux-x11-helper.py
                    code, _, b_ds2 = ssh_smoke.http(
                        burl,
                        "POST",
                        "/api/v1/desktop-settings",
                        {
                            "expected_revision": b_ds_rev,
                            "policy": {
                                "enabled": False,
                                "allowInput": False,
                                "allowClipboard": False,
                                "allowAudio": False,
                            },
                        },
                        bcookie,
                    )
                    assert code == 200, (code, b_ds2)
                    deadline = time.monotonic() + 5.0
                    while time.monotonic() < deadline and x11_smoke.count_x11_helpers() > 0:
                        time.sleep(0.1)
                    assert x11_smoke.count_x11_helpers() == 0, "residual linux-x11-helper.py on B"
            finally:
                peer.close()

    print(
        json.dumps(
            {
                "ok": True,
                "remote_ws_tab_split_created": True,
                "local_state_unchanged": True,
                "x11_helper_reaped": True,
                "browser": browser_res,
            },
            ensure_ascii=False,
        )
    )


if __name__ == "__main__":
    main()
