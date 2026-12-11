#!/usr/bin/env node
/**
 * Formal E2E browser smoke for T13.04.mobile-features and T13.04.accessibility:
 * - Isolated release soda + real Chromium (Playwright)
 * - Desktop context (1280x900): ARIA landmarks/roles (tablist/tab/switch/dialog), keyboard-only menu -> Settings -> Space switch toggle -> Escape close -> focus return & real PTY input without mouse click
 * - Mobile context (390x844, hasTouch, isMobile): .mobile-shell, PanePicker, Dashboard dialog & Escape return, ExtraKeys toggle, Graph & return, Settings dialog, real PTY input
 * - pageErrors === 0, legacyRequests === 0
 */
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtempSync, mkdirSync, readFileSync, existsSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(join(ROOT, 'web/package.json'));
const { chromium } = require('@playwright/test');

const BIN_DIR = process.env.SODA_TEST_FIXED_BIN_DIR || join(ROOT, 'target/release');
const SODA_BIN = process.env.SODA_BIN || join(BIN_DIR, 'soda');
assert.ok(existsSync(SODA_BIN), `soda binary not found at ${SODA_BIN}`);

const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-web-mobile-a11y-'));
const STATE_ROOT = join(OUT_DIR, 'state');
const HOME_DIR = join(STATE_ROOT, 'home');
const SODA_STATE = join(STATE_ROOT, 'soda-state');
for (const dir of [
  HOME_DIR,
  SODA_STATE,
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

let proc;
let browser;

try {
  const started = await startSoda();
  proc = started.proc;
  const { url, token } = started;

  browser = await chromium.launch({ env: childEnv });
  const pageErrors = [];
  const legacyRequests = [];
  const attachMonitors = page => {
    page.on('pageerror', err => pageErrors.push(String(err)));
    page.on('request', req => {
      const u = new URL(req.url());
      if (u.pathname === '/api/login' || u.pathname === '/api/session' || u.pathname === '/api/login-settings' || u.pathname === '/ws') {
        legacyRequests.push(u.pathname);
      }
    });
  };

  // === PART 1 (AC3): Desktop keyboard & accessibility ===
  const deskCtx = await browser.newContext({
    viewport: { width: 1280, height: 900 },
    deviceScaleFactor: 1,
    colorScheme: 'dark',
  });
  const dPage = await deskCtx.newPage();
  attachMonitors(dPage);

  await dPage.goto(url, { waitUntil: 'networkidle' });
  await dPage.locator('.login-view').waitFor({ state: 'visible', timeout: 10000 });
  await dPage.locator('.login-view input[type="password"], .login-view input').first().fill(token);
  await dPage.keyboard.press('Enter');
  await dPage.locator('.app-shell').waitFor({ state: 'visible', timeout: 15000 });

  // Create workspace via UI so PTY is started and attached
  await dPage.locator('button[data-sidebar-act="new"]').click();
  const firstItem = dPage.locator('[role="menuitem"]').first();
  await firstItem.waitFor({ state: 'visible', timeout: 5000 });
  await firstItem.click();
  const createDialog = dPage.locator('dialog[open]').first();
  if (await createDialog.isVisible({ timeout: 3000 }).catch(() => false)) {
    await createDialog.locator('button[type="submit"], button:has-text("作成")').first().click();
  }
  await dPage.locator('.xterm-helper-textarea').first().waitFor({ state: 'attached', timeout: 10000 });
  await dPage.waitForTimeout(1000);

  // 1a. Verify ARIA roles & labels
  assert.ok((await dPage.locator('[role="tablist"]').count()) >= 1, 'missing role="tablist"');
  assert.ok((await dPage.locator('[role="tab"]').count()) >= 1, 'missing role="tab"');
  const menuBtn = dPage.locator('button[data-sidebar-act="menu"][aria-label="メニュー"]');
  await menuBtn.waitFor({ state: 'visible', timeout: 5000 });

  // 1b. Keyboard-only: focus menu button -> Enter -> Settings -> Enter -> verify focus inside dialog -> Space toggle switch -> Escape close
  await menuBtn.focus();
  await dPage.keyboard.press('Enter');
  const settingsItem = dPage.locator('[role="menuitem"]:has-text("設定")').first();
  await settingsItem.waitFor({ state: 'visible', timeout: 5000 });
  await settingsItem.focus();
  await dPage.keyboard.press('Enter');

  const dSettings = dPage.locator('dialog[open][aria-labelledby="settings-title"]').first();
  await dSettings.waitFor({ state: 'visible', timeout: 5000 });
  const focusInDialog = await dPage.evaluate(() => {
    const dlg = document.querySelector('dialog[open][aria-labelledby="settings-title"]');
    return !!dlg && dlg.contains(document.activeElement);
  });
  assert.ok(focusInDialog, 'expected focus to move inside open SettingsDialog');

  const toastSwitch = dSettings.locator('section[aria-labelledby="settings-notify"] button[role="switch"]').first();
  const beforeSwitch = await toastSwitch.getAttribute('aria-checked');
  await toastSwitch.focus();
  await dPage.keyboard.press('Space');
  const afterSwitch = await toastSwitch.getAttribute('aria-checked');
  assert.notEqual(afterSwitch, beforeSwitch, 'Space key did not toggle notification role="switch"');

  // 1c. Escape closes SettingsDialog and returns focus without mouse click -> verify activeElement & keyboard-only PTY input
  await dPage.keyboard.press('Escape');
  await dSettings.waitFor({ state: 'hidden', timeout: 5000 });
  await dPage.waitForTimeout(400);

  const activeInfo = await dPage.evaluate(() => ({
    tag: document.activeElement?.tagName || '',
    cls: document.activeElement?.className || '',
    inTerminal: !!document.activeElement?.closest('.xterm'),
  }));
  // WAI-ARIA dialog focus return: Escape returns focus to the menu opener button (or terminal)
  assert.ok(
    activeInfo.inTerminal || activeInfo.cls.includes('sidebar-footer-menu'),
    `expected focus restored to menu opener or terminal after Escape, got ${JSON.stringify(activeInfo)}`,
  );

  // Navigate back to terminal purely via keyboard Tab (no mouse click)
  let inTerminal = activeInfo.inTerminal;
  for (let i = 0; i < 30 && !inTerminal; i++) {
    await dPage.keyboard.press('Tab');
    inTerminal = await dPage.evaluate(() => !!document.activeElement?.closest('.xterm'));
  }
  assert.ok(inTerminal, 'expected keyboard Tab navigation to reach terminal (.xterm) without mouse click');
  const deskProof = join(OUT_DIR, 'desktop-a11y-pty.txt');
  await dPage.keyboard.type(`echo A11Y_PTY_OK > ${deskProof}`, { delay: 10 });
  await dPage.keyboard.press('Enter');
  for (let i = 0; i < 60 && !existsSync(deskProof); i++) await dPage.waitForTimeout(150);
  assert.ok(existsSync(deskProof) && readFileSync(deskProof, 'utf8').includes('A11Y_PTY_OK'), `desktop keyboard-only PTY proof not written (activeInfo=${JSON.stringify(activeInfo)})`);
  await deskCtx.close();

  // === PART 2 (AC2): Mobile context (390x844, hasTouch, isMobile) ===
  const mobileCtx = await browser.newContext({
    viewport: { width: 390, height: 844 },
    deviceScaleFactor: 2,
    hasTouch: true,
    isMobile: true,
    colorScheme: 'dark',
  });
  const mPage = await mobileCtx.newPage();
  attachMonitors(mPage);

  await mPage.goto(url, { waitUntil: 'networkidle' });
  await mPage.locator('.login-view').waitFor({ state: 'visible', timeout: 10000 });
  await mPage.locator('.login-view input[type="password"], .login-view input').first().fill(token);
  await mPage.locator('.login-view button[type="submit"]').tap();
  await mPage.locator('.mobile-shell').waitFor({ state: 'visible', timeout: 15000 });
  await mPage.locator('.xterm-helper-textarea').first().waitFor({ state: 'attached', timeout: 10000 });

  // 2a. PanePicker open -> navigate to Dashboard dialog -> Escape return to mobile shell
  await mPage.locator('.mobile-shell-title').tap();
  const picker = mPage.locator('[role="dialog"][aria-modal="true"][aria-label="pane の一覧"]');
  await picker.waitFor({ state: 'visible', timeout: 5000 });
  await picker.locator('button:has-text("ダッシュボード")').first().tap();
  const dashDialog = mPage.locator('dialog[open][aria-label="ダッシュボード"]').first();
  await dashDialog.waitFor({ state: 'visible', timeout: 10000 });
  await dashDialog.locator('h3:has-text("アカウントの利用枠")').waitFor({ state: 'visible', timeout: 10000 });
  await mPage.keyboard.press('Escape');
  await dashDialog.waitFor({ state: 'hidden', timeout: 5000 });
  await mPage.locator('.mobile-shell').waitFor({ state: 'visible', timeout: 5000 });

  // 2b. ExtraKeys toggle via keyboard button (open -> visible -> close -> hidden)
  const kbBtn = mPage.locator('.mobile-shell-keyboard-btn[aria-label="キーボード"]');
  await kbBtn.tap();
  const extraKeys = mPage.locator('.extra-keys, [aria-label*="補助"], .mobile-extra-keys').first();
  await extraKeys.waitFor({ state: 'visible', timeout: 5000 });
  await kbBtn.tap();
  await extraKeys.waitFor({ state: 'hidden', timeout: 5000 });

  // 2c. Graph dialog open (unconditional visible check) & Escape close (hidden check)
  await mPage.locator('.mobile-shell-graph-btn').tap();
  const graphDialog = mPage.locator('dialog[open][aria-label="連携（グラフ）"], #soda-graph-dialog[open]').first();
  await graphDialog.waitFor({ state: 'visible', timeout: 5000 });
  await mPage.keyboard.press('Escape');
  await graphDialog.waitFor({ state: 'hidden', timeout: 5000 });
  await mPage.locator('.mobile-shell').waitFor({ state: 'visible', timeout: 5000 });

  // 2d. Settings dialog open & Escape close
  await mPage.locator('.mobile-shell-settings-btn').tap();
  const mSettings = mPage.locator('dialog[open][aria-labelledby="settings-title"]').first();
  await mSettings.waitFor({ state: 'visible', timeout: 5000 });
  await mPage.keyboard.press('Escape');
  await mSettings.waitFor({ state: 'hidden', timeout: 5000 });

  // 2e. Real PTY input on mobile shell (wait for pane_subscribe/pane_ack after modal close)
  const mobileProof = join(OUT_DIR, 'mobile-pty.txt');
  await mPage.locator('.xterm-screen').first().click({ force: true });
  await mPage.waitForTimeout(1500);
  await mPage.keyboard.type(`echo MOBILE_PTY_OK > ${mobileProof}`, { delay: 15 });
  await mPage.keyboard.press('Enter');
  for (let i = 0; i < 60 && !existsSync(mobileProof); i++) await mPage.waitForTimeout(150);
  assert.ok(existsSync(mobileProof) && readFileSync(mobileProof, 'utf8').includes('MOBILE_PTY_OK'), 'mobile PTY proof not written');
  await mobileCtx.close();

  assert.equal(pageErrors.length, 0, `pageErrors: ${pageErrors.join('; ')}`);
  assert.equal(legacyRequests.length, 0, `legacyRequests: ${legacyRequests.join(', ')}`);
  console.log(
    'ok web mobile and a11y smoke (desktop ARIA/keyboard Space+Escape focus return/PTY, mobile 390x844 PanePicker/Dashboard/ExtraKeys/Graph/Settings/PTY, pageErrors=0, legacy=0)',
  );
} finally {
  if (browser) await browser.close();
  if (proc) proc.kill('SIGTERM');
  rmSync(OUT_DIR, { recursive: true, force: true });
}
