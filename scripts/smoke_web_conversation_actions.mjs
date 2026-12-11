#!/usr/bin/env node
/**
 * Formal E2E browser smoke for T13.03.conversation-actions:
 * - Isolated release soda + sodactl + real Chromium (Playwright)
 * - Unauthenticated HTTP POST /api/v1/workspaces -> 401
 * - Live PTY foreground `claude` job (`#!/bin/bash` + `set -m`, real ELF copy of python3)
 *   - Reports `SessionStart` + `SubagentStart` (`agent_id: "child_smoke_1"`, `agent_type: "research:SmokeChild"`)
 *   - Renames agent via `sodactl agent rename <PANE> --name smoke-agent --url <URL>`
 * - In Chromium:
 *   - Verifies `smoke-agent` appears visibly in sidebar/pane DOM (condition-based wait)
 *   - Expands sidebar subagent list (`[data-subagent-pane="<paneId>"]`) and positively observes `[data-subagent-id="child_smoke_1"]` before `SubagentStop`
 *   - Opens pane context menu -> `サブエージェントの一覧` (`SubagentListDialog`) -> verifies `research:SmokeChild` -> Escape closes & focus restores automatically
 *   - Opens pane context menu -> `Statuslineの設定…` (`StatuslineSettingsDialog`) -> visible -> Escape closes & focus restores automatically
 *   - Opens pane header `[data-pane-action="info"]` (`PaneInfoPopover`) -> visible -> Escape closes & focus restores automatically
 *   - Signals driver to report `SubagentStop` and exit back to `/bin/bash` in the SAME pane
 *   - Verifies `[data-subagent-id="child_smoke_1"]` disappears from sidebar DOM after `SubagentStop`
 *   - Types into auto-restored `.xterm` focus on the same pane -> verifies browser-observed WS `framereceived` PTY echo + execution proof file
 * - pageErrors === 0, legacyRequests === 0
 */
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, copyFileSync, chmodSync, existsSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(join(ROOT, 'web/package.json'));
const { chromium } = require('@playwright/test');

const BIN_DIR = process.env.SODA_TEST_FIXED_BIN_DIR || join(ROOT, 'target/release');
const SODA_BIN = process.env.SODA_BIN || join(BIN_DIR, 'soda');
const SODACTL_BIN = process.env.SODA_TEST_SODACTL_BIN || join(BIN_DIR, 'sodactl');
assert.ok(existsSync(SODA_BIN), `soda binary not found at ${SODA_BIN}`);
assert.ok(existsSync(SODACTL_BIN), `sodactl binary not found at ${SODACTL_BIN}`);

const PYTHON_BIN = execFileSync('which', ['python3'], { encoding: 'utf8' }).trim();
assert.ok(existsSync(PYTHON_BIN), `python3 not found at ${PYTHON_BIN}`);

process.umask(0o077);
const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-web-conv-actions-smoke-'));
const STATE_ROOT = join(OUT_DIR, 'state');
const HOME_DIR = join(STATE_ROOT, 'home');
const SODA_STATE = join(STATE_ROOT, 'soda-state');
const WORK_DIR = join(OUT_DIR, 'work');
const HOOKS_DIR = join(OUT_DIR, 'hooks');
for (const dir of [
  HOME_DIR,
  SODA_STATE,
  WORK_DIR,
  HOOKS_DIR,
  join(STATE_ROOT, 'xdg-config'),
  join(STATE_ROOT, 'xdg-state'),
  join(STATE_ROOT, 'xdg-data'),
]) {
  mkdirSync(dir, { recursive: true, mode: 0o700 });
}

const childEnv = {};
for (const [k, v] of Object.entries(process.env)) {
  if (!k.startsWith('SODA_') && k !== 'DISPLAY' && k !== 'WAYLAND_DISPLAY') {
    childEnv[k] = v;
  }
}
Object.assign(childEnv, {
  HOME: HOME_DIR,
  XDG_CONFIG_HOME: join(STATE_ROOT, 'xdg-config'),
  XDG_STATE_HOME: join(STATE_ROOT, 'xdg-state'),
  XDG_DATA_HOME: join(STATE_ROOT, 'xdg-data'),
});

const shQuote = s => "'" + String(s).replaceAll("'", "'\\''") + "'";

function startSoda() {
  return new Promise((resolvePromise, reject) => {
    const proc = spawn(SODA_BIN, ['serve', '--state-dir', SODA_STATE, '--listen', '127.0.0.1:0'], {
      env: childEnv,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let url = '';
    let token = '';
    let stdoutBuf = '';
    let stderrBuf = '';
    const parse = text => {
      for (const line of text.split(/\r?\n/)) {
        const trimmed = line.trim();
        if (trimmed.startsWith('{')) {
          try {
            const obj = JSON.parse(trimmed);
            if (typeof obj.url === 'string') url = obj.url;
            if (typeof obj.token === 'string') token = obj.token;
          } catch {}
        }
      }
    };
    const check = () => {
      if (url && token) resolvePromise({ proc, url, token });
    };
    proc.stdout.on('data', chunk => { stdoutBuf += chunk.toString('utf8'); parse(stdoutBuf); check(); });
    proc.stderr.on('data', chunk => { stderrBuf += chunk.toString('utf8'); parse(stderrBuf); check(); });
    proc.on('exit', code => {
      if (!url || !token) reject(new Error(`soda exited early (${code}): ${stderrBuf.slice(0, 300)}`));
    });
    setTimeout(() => {
      if (!url || !token) {
        proc.kill('SIGTERM');
        reject(new Error(`soda startup timeout: ${stderrBuf.slice(0, 300)}`));
      }
    }, 15000);
  });
}

async function waitForFile(filePath, timeoutMs = 12000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (existsSync(filePath)) return readFileSync(filePath, 'utf8');
    await new Promise(r => setTimeout(r, 40));
  }
  throw new Error(`timed out waiting for file: ${filePath}`);
}

async function loginApi(url, token) {
  const resp = await fetch(`${url}/api/v1/login`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ token }),
  });
  assert.equal(resp.status, 200, `login API failed: ${resp.status}`);
  const setCookie = resp.headers.get('set-cookie') || '';
  const m = setCookie.match(/soda_rust_session=([^;]+)/);
  assert.ok(m, `missing session cookie: ${setCookie}`);
  return m[1];
}

function runCli(args, env) {
  return execFileSync(SODACTL_BIN, args, { env, encoding: 'utf8', timeout: 15000 });
}

// Prepare foreground `claude` driver that reports SessionStart + SubagentStart, waits for stop signal, reports SubagentStop, then exits back to `/bin/bash`
const claudeBin = join(HOOKS_DIR, 'claude');
copyFileSync(PYTHON_BIN, claudeBin);
chmodSync(claudeBin, 0o700);
const driverPath = join(HOOKS_DIR, 'claude_driver.py');
const startedMarker = join(HOOKS_DIR, 'started');
const stopTrigger = join(HOOKS_DIR, 'stop-now');
const stoppedMarker = join(HOOKS_DIR, 'stopped');
writeFileSync(
  driverPath,
  [
    'import json, os, subprocess, sys, time',
    `cli = ${JSON.stringify(SODACTL_BIN)}`,
    'sess = "claude-conv-smoke-sess"',
    'def emit(ev):',
    '    subprocess.run([cli, "agent", "report-hook", "--engine", "claude"], input=json.dumps(ev).encode("utf-8"), check=True)',
    'rule = "─" * 40',
    'sys.stdout.write(f"\\x1b[2J\\x1b[20;1H{rule}\\r\\n❯\\r\\n{rule}\\r\\n? for shortcuts\\x1b[21;3H")',
    'sys.stdout.flush()',
    'emit({"hook_event_name": "SessionStart", "session_id": sess, "source": "startup"})',
    'emit({"hook_event_name": "SubagentStart", "session_id": sess, "agent_id": "child_smoke_1", "agent_type": "research:SmokeChild"})',
    `open(${JSON.stringify(startedMarker)}, "w").write("ok")`,
    `while not os.path.exists(${JSON.stringify(stopTrigger)}):`,
    '    time.sleep(0.05)',
    'emit({"hook_event_name": "SubagentStop", "session_id": sess, "agent_id": "child_smoke_1", "agent_type": "research:SmokeChild", "last_assistant_message": "done"})',
    `open(${JSON.stringify(stoppedMarker)}, "w").write("ok")`,
  ].join('\n') + '\n',
  { mode: 0o700 },
);
const enterShell = join(HOOKS_DIR, 'enter.sh');
writeFileSync(
  enterShell,
  `#!/bin/bash\nset -m\n${shQuote(claudeBin)} ${shQuote(driverPath)}\nexec /bin/bash -i\n`,
  { mode: 0o700 },
);

const { proc, url, token } = await startSoda();
let browser;
try {
  // 1. AC3: Unauthenticated HTTP rejection (401)
  const unauthResp = await fetch(`${url}/api/v1/workspaces`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ cwd: WORK_DIR }),
  });
  assert.equal(unauthResp.status, 401, `expected HTTP 401 on unauth /api/v1/workspaces, got ${unauthResp.status}`);

  const session = await loginApi(url, token);
  const cliEnv = { ...childEnv, SODA_SESSION: session };

  // Create real workspace + PTY pane running foreground `claude` job
  const created = JSON.parse(
    runCli(['workspace', 'create', '--cwd', WORK_DIR, '--shell', enterShell, '--url', url], cliEnv),
  );
  const paneId = created.pane_id;
  assert.ok(paneId, `missing pane_id: ${JSON.stringify(created)}`);
  await waitForFile(startedMarker, 10000);

  // Rename agent via official CLI `sodactl agent rename`
  runCli(['agent', 'rename', paneId, '--name', 'smoke-agent', '--url', url], cliEnv);

  browser = await chromium.launch({ headless: true });
  const ctx = await browser.newContext({
    viewport: { width: 1280, height: 900 },
    deviceScaleFactor: 1,
    colorScheme: 'dark',
  });
  const page = await ctx.newPage();

  const pageErrors = [];
  const legacyRequests = [];
  const wsFrames = [];
  page.on('pageerror', err => pageErrors.push(String(err)));
  page.on('request', req => {
    const u = new URL(req.url());
    if (
      u.pathname === '/api/login' ||
      u.pathname === '/api/session' ||
      u.pathname === '/api/login-settings' ||
      u.pathname === '/api/workspaces' ||
      u.pathname === '/ws'
    ) {
      legacyRequests.push(u.pathname);
    }
  });
  page.on('websocket', ws => {
    ws.on('framereceived', ev => {
      if (typeof ev.payload === 'string') {
        wsFrames.push(ev.payload);
        try {
          const msg = JSON.parse(ev.payload);
          if (typeof msg?.data_base64 === 'string') {
            wsFrames.push(Buffer.from(msg.data_base64, 'base64').toString('utf8'));
          }
          if (typeof msg?.data === 'string') {
            wsFrames.push(msg.data);
          }
        } catch {}
      } else if (Buffer.isBuffer(ev.payload)) {
        wsFrames.push(ev.payload.toString('utf8'));
      }
    });
  });

  // Login in Chromium
  await page.goto(url, { waitUntil: 'networkidle' });
  await page.locator('.login-view').waitFor({ state: 'visible', timeout: 10000 });
  await page.locator('.login-view input[type="password"], .login-view input').first().fill(token);
  await page.keyboard.press('Enter');
  await page.locator('.app-shell').waitFor({ state: 'visible', timeout: 15000 });
  await page.locator('.xterm-helper-textarea').first().waitFor({ state: 'attached', timeout: 10000 });

  // 2. AC2: Verify renamed agent `smoke-agent` appears visibly in sidebar/pane DOM and browser received subagent state
  await page.getByText('smoke-agent').first().waitFor({ state: 'visible', timeout: 10000 });
  {
    const deadline = Date.now() + 10000;
    while (Date.now() < deadline && !wsFrames.some(f => f.includes('child_smoke_1') || f.includes('SmokeChild'))) {
      await new Promise(r => setTimeout(r, 50));
    }
  }

  // Helper to open pane context menu from sidebar pane row (or pane frame)
  async function openPaneContextMenu() {
    const row = page.locator('.sidebar-pane-row, [data-pane-id]').filter({ hasText: 'smoke-agent' }).first();
    if (await row.isVisible({ timeout: 2000 }).catch(() => false)) {
      await row.click({ button: 'right' });
    } else {
      await page.locator('.pane-frame, .terminal-pane').first().click({ button: 'right' });
    }
    const menu = page.locator('[role="menu"]').first();
    await menu.waitFor({ state: 'visible', timeout: 5000 });
    return menu;
  }

  // 2a. AC2 & AC3: Open `サブエージェントの一覧` (`SubagentListDialog`), verify `research:SmokeChild`, Escape closes + focus restores
  const menu1 = await openPaneContextMenu();
  const subMenuItem = menu1.locator('[role="menuitem"]:has-text("サブエージェントの一覧")').first();
  await subMenuItem.waitFor({ state: 'visible', timeout: 5000 });
  await subMenuItem.click();
  const subDlg = page.locator('dialog[open][aria-labelledby="subagent-dialog-title"]').first();
  await subDlg.waitFor({ state: 'visible', timeout: 10000 });
  await subDlg.getByText('research:SmokeChild').first().waitFor({ state: 'visible', timeout: 10000 });
  await page.keyboard.press('Escape');
  await subDlg.waitFor({ state: 'hidden', timeout: 5000 });
  await page.waitForFunction(() => {
    const el = document.activeElement;
    return !!el && (!!el.closest('.xterm') || el.tagName === 'BUTTON' || el.getAttribute('role') === 'button' || !!el.closest('.sidebar'));
  }, { timeout: 5000 });

  // 3a. AC3: Open `Statuslineの設定…` (`StatuslineSettingsDialog`) -> visible -> Escape closes + auto focus return
  const menu2 = await openPaneContextMenu();
  const statusMenuItem = menu2.locator('[role="menuitem"]:has-text("Statuslineの設定")').first();
  await statusMenuItem.waitFor({ state: 'visible', timeout: 5000 });
  await statusMenuItem.click();
  const statusDlg = page.locator('dialog[open][aria-label="Statuslineの設定"]').first();
  await statusDlg.waitFor({ state: 'visible', timeout: 5000 });
  await page.keyboard.press('Escape');
  await statusDlg.waitFor({ state: 'hidden', timeout: 5000 });
  await page.waitForFunction(() => {
    const el = document.activeElement;
    return !!el && (!!el.closest('.xterm') || el.tagName === 'BUTTON' || !!el.closest('.sidebar'));
  }, { timeout: 5000 });

  // 3b. AC3: Open `利用状況` popover via pane header `[data-pane-action="info"]` -> visible -> Escape closes + auto focus return
  const infoBtn = page.locator('[data-pane-action="info"]').first();
  await infoBtn.waitFor({ state: 'visible', timeout: 5000 });
  await infoBtn.click();
  const infoDlg = page.locator('[data-pane-info-window], [aria-label="pane の利用状況"]').first();
  await infoDlg.waitFor({ state: 'visible', timeout: 5000 });
  await page.keyboard.press('Escape');
  await infoDlg.waitFor({ state: 'hidden', timeout: 5000 });
  await page.waitForFunction(() => {
    const el = document.activeElement;
    return !!el && (!!el.closest('.xterm') || el.tagName === 'BUTTON' || !!el.closest('.sidebar'));
  }, { timeout: 5000 });

  // 2b. AC2: Positively observe active subagent row in sidebar BEFORE SubagentStop, then signal SubagentStop and verify it disappears
  const subToggle = page.locator(`[data-subagent-pane="${paneId}"]`).first();
  await subToggle.waitFor({ state: 'visible', timeout: 10000 });
  await subToggle.click();
  const subRow = page.locator('[data-subagent-id="child_smoke_1"]').first();
  await subRow.waitFor({ state: 'visible', timeout: 10000 });

  writeFileSync(stopTrigger, 'stop', { mode: 0o600 });
  await waitForFile(stoppedMarker, 10000);

  // Verify previously visible sidebar subagent row disappears after `SubagentStop`
  await subRow.waitFor({ state: 'hidden', timeout: 10000 });

  // 3c. AC3: With the same pane returned to `/bin/bash`, open pane context menu, close with Escape, verify automatic focus return to `.xterm` (no manual .focus()) & real PTY echo
  // (WebSocket `framereceived` + execution proof file used because xterm renders to canvas, per e2e-observe-browser.md)
  await page.locator('.xterm').first().click();
  await page.waitForFunction(() => !!document.activeElement?.closest('.xterm'), { timeout: 5000 });
  const menu4 = await openPaneContextMenu();
  await page.keyboard.press('Escape');
  await menu4.waitFor({ state: 'hidden', timeout: 5000 });
  await page.waitForFunction(() => !!document.activeElement?.closest('.xterm'), { timeout: 5000 });

  const marker = 'CONV_ACTIONS_PTY_OK';
  const proofPath = join(WORK_DIR, `${marker}.txt`);
  await page.keyboard.type(`echo ${marker} > ${shQuote(proofPath)} && echo ${marker}`, { delay: 8 });
  await page.keyboard.press('Enter');
  const proof = await waitForFile(proofPath, 10000);
  assert.ok(proof.includes(marker), `PTY proof file missing ${marker}: ${proof}`);
  {
    const deadline = Date.now() + 8000;
    let seen = false;
    while (Date.now() < deadline) {
      if (wsFrames.some(text => text.includes(marker))) {
        seen = true;
        break;
      }
      await new Promise(r => setTimeout(r, 40));
    }
    assert.ok(seen, `browser WS frames did not receive PTY echo for ${marker}`);
  }

  assert.equal(pageErrors.length, 0, `unexpected pageErrors: ${pageErrors.join('; ')}`);
  assert.equal(legacyRequests.length, 0, `unexpected legacyRequests: ${legacyRequests.join(', ')}`);

  await ctx.close();
  console.log(
    'ok web conversation actions smoke ' +
    '(unauth=401, smoke-agent rename+SubagentStart/Stop->SubagentListDialog, Statusline+Usage popover+Escape auto-focus+same-pane PTY, pageErrors=0, legacy=0)',
  );
} finally {
  if (browser) await browser.close();
  proc.kill('SIGTERM');
  await new Promise(r => proc.once('exit', r));
  rmSync(OUT_DIR, { recursive: true, force: true });
}
