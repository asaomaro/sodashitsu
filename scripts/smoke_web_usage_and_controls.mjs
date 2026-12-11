#!/usr/bin/env node
/**
 * Formal E2E browser smoke for T13.03.usage and T13.03.other-controls:
 * - Isolated release soda + sodactl + real Chromium (Playwright)
 * - Codex account quota fixture -> Dashboard ("状況") renders Codex + 12.5%/13% + Plus, no fabricated agent pane rows
 * - Adopted Vue controls: workspace create, manual group create, tab add & switch, reload persistence, sodactl state parity, live PTY input
 * - pageErrors === 0, legacyRequests === 0
 */
import assert from 'node:assert/strict';
import { spawn, execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, existsSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(join(ROOT, 'web/package.json'));
const { chromium } = require('@playwright/test');

const BIN_DIR = process.env.SODA_TEST_FIXED_BIN_DIR || join(ROOT, 'target/release');
const SODA_BIN = process.env.SODA_BIN || join(BIN_DIR, 'soda');
const SODACTL_BIN = process.env.SODACTL_BIN || join(BIN_DIR, 'sodactl');
assert.ok(existsSync(SODA_BIN), `soda binary not found at ${SODA_BIN}`);
assert.ok(existsSync(SODACTL_BIN), `sodactl binary not found at ${SODACTL_BIN}`);

const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-web-usage-controls-'));
const STATE_ROOT = join(OUT_DIR, 'state');
const HOME_DIR = join(STATE_ROOT, 'home');
const SODA_STATE = join(STATE_ROOT, 'soda-state');
const CODEX_HOME = join(HOME_DIR, '.codex');
const CODEX_SESS = join(CODEX_HOME, 'sessions/2026/12/11');
for (const dir of [
  HOME_DIR,
  SODA_STATE,
  CODEX_SESS,
  join(STATE_ROOT, 'xdg-config'),
  join(STATE_ROOT, 'xdg-state'),
  join(STATE_ROOT, 'xdg-data'),
]) {
  mkdirSync(dir, { recursive: true, mode: 0o700 });
}

// Place isolated Codex quota rollout fixture
const rolloutPath = join(
  CODEX_SESS,
  'rollout-2026-12-11T00-00-00-019d0000-0000-7000-8000-000000000001.jsonl',
);
writeFileSync(
  rolloutPath,
  JSON.stringify({
    timestamp: '2026-12-11T00:00:00.000Z',
    type: 'event_msg',
    payload: {
      type: 'token_count',
      rate_limits: {
        primary: { used_percent: 0.0, window_minutes: 300 },
        secondary: { used_percent: 12.5, window_minutes: 10080 },
        plan_type: 'plus',
      },
    },
  }) + '\n',
  { mode: 0o600 },
);

const childEnv = {};
for (const [k, v] of Object.entries(process.env)) {
  if (!k.startsWith('SODA_') && k !== 'DISPLAY' && k !== 'WAYLAND_DISPLAY' && k !== 'CODEX_HOME') {
    childEnv[k] = v;
  }
}
Object.assign(childEnv, {
  HOME: HOME_DIR,
  CODEX_HOME,
  XDG_CONFIG_HOME: join(STATE_ROOT, 'xdg-config'),
  XDG_STATE_HOME: join(STATE_ROOT, 'xdg-state'),
  XDG_DATA_HOME: join(STATE_ROOT, 'xdg-data'),
});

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

function runSodactl(args, extraEnv) {
  return execFileSync(SODACTL_BIN, args, {
    env: { ...childEnv, ...extraEnv },
    encoding: 'utf8',
    timeout: 15000,
  });
}

let proc;
let browser;

try {
  const started = await startSoda();
  proc = started.proc;
  const { url, token } = started;
  browser = await chromium.launch({ env: childEnv });
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, deviceScaleFactor: 1, colorScheme: 'dark' });
  const page = await context.newPage();
  const pageErrors = [];
  const legacyRequests = [];
  page.on('pageerror', err => pageErrors.push(String(err)));
  page.on('request', req => {
    const u = new URL(req.url());
    if (u.pathname === '/api/login' || u.pathname === '/api/session' || u.pathname === '/api/login-settings' || u.pathname === '/ws') {
      legacyRequests.push(u.pathname);
    }
  });

  // 1. Login
  await page.goto(url, { waitUntil: 'networkidle' });
  await page.locator('.login-view').waitFor({ state: 'visible', timeout: 10000 });
  await page.locator('.login-view input[type="password"], .login-view input').first().fill(token);
  await page.locator('.login-view button[type="submit"]').click();
  await page.locator('.app-shell').waitFor({ state: 'visible', timeout: 15000 });

  // 2. AC3 step 1: Create workspace via sidebar new menu
  await page.locator('button[data-sidebar-act="new"]').click();
  const firstMenuItem = page.locator('[role="menuitem"]').first();
  await firstMenuItem.waitFor({ state: 'visible', timeout: 5000 });
  await firstMenuItem.click();
  const createDialog = page.locator('dialog[open]').first();
  if (await createDialog.isVisible({ timeout: 3000 }).catch(() => false)) {
    await createDialog.locator('button[type="submit"], button:has-text("作成")').first().click();
  }
  await page.locator('.xterm-helper-textarea').first().waitFor({ state: 'attached', timeout: 10000 });

  // 3. AC2: Open Dashboard ("状況") and verify Codex account quota (Codex + 12.5%/13% + Plus) & non-fabricated pane rows
  await page.locator('button:has-text("状況")').first().click();
  await page.locator('h3:has-text("アカウントの利用枠")').waitFor({ state: 'visible', timeout: 10000 });
  // Wait for account quota card to load from agent_usage_accounts
  let dashText = '';
  for (let i = 0; i < 40; i++) {
    dashText = await page.locator('.dashboard-view, main, .app-shell').first().innerText();
    if (/Codex/i.test(dashText) && /(12\.5%|13%)/.test(dashText) && /plus/i.test(dashText)) break;
    await page.waitForTimeout(250);
  }
  assert.ok(/Codex/i.test(dashText), `Dashboard missing Codex account label: ${dashText.slice(0, 400)}`);
  assert.ok(/(12\.5%|13%)/.test(dashText), `Dashboard missing Codex 12.5%/13% usage rate: ${dashText.slice(0, 400)}`);
  assert.ok(/plus/i.test(dashText), `Dashboard missing Codex Plus plan label: ${dashText.slice(0, 400)}`);
  const fabricatedRows = await page.locator('[role="table"][aria-label="エージェントの利用状況"] [role="row"]').count();
  assert.equal(fabricatedRows, 0, `expected 0 fabricated agent rows on plain shell pane, got ${fabricatedRows}`);

  // Return to terminal and verify real PTY input
  await page.locator('button:has-text("端末")').first().click();
  await page.waitForTimeout(300);
  const proof1 = join(OUT_DIR, 'pty-after-dash.txt');
  await page.locator('.xterm-screen').first().click();
  await page.waitForTimeout(1000);
  await page.keyboard.type(`echo DASH_PTY_OK > ${proof1}`, { delay: 10 });
  await page.keyboard.press('Enter');
  for (let i = 0; i < 60 && !existsSync(proof1); i++) await page.waitForTimeout(150);
  assert.ok(existsSync(proof1) && readFileSync(proof1, 'utf8').includes('DASH_PTY_OK'), 'PTY proof after dashboard not written');

  // 4. AC3 step 2: Create manual group via sidebar "new" menu ("グループ…")
  await page.locator('button[data-sidebar-act="new"]').click();
  const newGroupItem = page.locator('[role="menuitem"]:has-text("グループ…")').first();
  await newGroupItem.waitFor({ state: 'visible', timeout: 5000 });
  await newGroupItem.click();
  const groupDialog = page.locator('dialog[open]').first();
  await groupDialog.waitFor({ state: 'visible', timeout: 5000 });
  await groupDialog.locator('input').first().fill('SmokeGroup');
  await groupDialog.locator('button[type="submit"], button:has-text("作成"), button:has-text("OK")').first().click();
  await page.locator('.sidebar-row:has-text("SmokeGroup")').first().waitFor({ state: 'visible', timeout: 10000 });

  // 5. AC3 step 3: Add a second tab and switch between tabs
  const newTabBtn = page.locator('button.tab-bar-new[aria-label="新しいタブ"]').first();
  await newTabBtn.waitFor({ state: 'visible', timeout: 5000 });
  await newTabBtn.click();
  const tabDialog = page.locator('dialog[open]').first();
  if (await tabDialog.isVisible({ timeout: 1000 }).catch(() => false)) {
    await tabDialog.locator('button[type="submit"], button:has-text("作成"), button:has-text("OK")').first().click();
  }
  const tabs = page.locator('button.tab-bar-item[role="tab"]');
  let tabCountBefore = 0;
  for (let i = 0; i < 30; i++) {
    tabCountBefore = await tabs.count();
    if (tabCountBefore >= 2) break;
    await page.waitForTimeout(200);
  }
  assert.ok(tabCountBefore >= 2, `expected >= 2 tabs after adding tab, got ${tabCountBefore}`);
  await tabs.first().click();
  for (let i = 0; i < 20 && (await tabs.first().getAttribute('aria-selected')) !== 'true'; i++) {
    await page.waitForTimeout(150);
  }
  assert.equal(await tabs.first().getAttribute('aria-selected'), 'true', 'expected first tab aria-selected=true after click');
  await tabs.nth(1).click();
  for (let i = 0; i < 20 && (await tabs.nth(1).getAttribute('aria-selected')) !== 'true'; i++) {
    await page.waitForTimeout(150);
  }
  assert.equal(await tabs.nth(1).getAttribute('aria-selected'), 'true', 'expected second tab aria-selected=true after click');

  // 6. AC3 step 4: Reload and confirm workspace + manual group + >=2 tabs preserved
  await page.reload({ waitUntil: 'networkidle' });
  await page.locator('.app-shell').waitFor({ state: 'visible', timeout: 15000 });
  await page.locator('.sidebar-row:has-text("SmokeGroup")').first().waitFor({ state: 'visible', timeout: 10000 });
  const tabCountAfter = await tabs.count();
  assert.ok(tabCountAfter >= 2, `expected >= 2 tabs after reload, got ${tabCountAfter}`);

  // 7. AC3 step 5: Cross-check server persistence via sodactl
  const session = runSodactl(['login', '--url', url], { SODA_TOKEN: token }).trim();
  const orgOut = JSON.parse(runSodactl(['workspace', 'organize', 'list', '--url', url], { SODA_SESSION: session }));
  assert.ok(JSON.stringify(orgOut).includes('SmokeGroup'), `sodactl workspace organize list missing SmokeGroup: ${JSON.stringify(orgOut)}`);
  const stateOut = JSON.parse(runSodactl(['state', '--url', url], { SODA_SESSION: session }));
  const workspaces = stateOut.snapshot?.workspaces || [];
  const groups = stateOut.snapshot?.groups || [];
  const totalTabs = workspaces.reduce((acc, w) => acc + (w.tabs ? w.tabs.length : 0), 0);
  assert.ok(workspaces.length >= 1, `expected >=1 workspace in server state: ${JSON.stringify(stateOut)}`);
  assert.ok(groups.some(g => g.label === 'SmokeGroup'), `expected SmokeGroup in server state groups: ${JSON.stringify(groups)}`);
  assert.ok(totalTabs >= 2, `expected >=2 tabs in server state, got ${totalTabs}`);

  // 8. AC3 step 6: Real PTY input works after reload
  const proof2 = join(OUT_DIR, 'pty-after-reload.txt');
  await page.locator('.xterm-screen').first().click();
  await page.waitForTimeout(1000);
  await page.keyboard.type(`echo RELOAD_PTY_OK > ${proof2}`, { delay: 10 });
  await page.keyboard.press('Enter');
  for (let i = 0; i < 60 && !existsSync(proof2); i++) await page.waitForTimeout(150);
  assert.ok(existsSync(proof2) && readFileSync(proof2, 'utf8').includes('RELOAD_PTY_OK'), 'PTY proof after reload not written');

  assert.equal(pageErrors.length, 0, `pageErrors: ${pageErrors.join('; ')}`);
  assert.equal(legacyRequests.length, 0, `legacyRequests: ${legacyRequests.join(', ')}`);
  await context.close();
  console.log(
    'ok web usage and controls smoke (Codex quota 12.5%/Plus rendered, 0 fabricated agent rows, SmokeGroup + 2 tabs persisted & sodactl-verified, PTY x2, pageErrors=0, legacy=0)',
  );
} finally {
  if (browser) await browser.close();
  if (proc) proc.kill('SIGTERM');
  rmSync(OUT_DIR, { recursive: true, force: true });
}
