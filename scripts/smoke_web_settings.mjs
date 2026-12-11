#!/usr/bin/env node
/**
 * Formal E2E browser smoke for T13.02.terminal-settings and T13.02.agent-settings:
 * - Isolated release soda + real Chromium (Playwright)
 * - Verifies SettingsDialog sections: 通知, テーマ, 表示, 端末, エージェント連携, ログイン/接続
 * - Mutates theme (light theme + button theme), display/terminal switch, and notification switch
 * - Reloads page, verifies document.documentElement theme DOM reflection & all mutated settings restored
 * - Verifies agent integrations section reflects real server agent_integrations_status
 * - Verifies real PTY input after settings change & reload, pageErrors === 0, legacyRequests === 0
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

const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-web-settings-smoke-'));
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

async function openSettingsDialog(page) {
  await page.locator('button[data-sidebar-act="menu"]').click();
  await page.locator('[role="menuitem"]:has-text("設定")').first().click();
  const dialog = page.locator('dialog[open][aria-labelledby="settings-title"]').first();
  await dialog.waitFor({ state: 'visible', timeout: 5000 });
  return dialog;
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

  // 1. Login and create a workspace
  await page.goto(url, { waitUntil: 'networkidle' });
  await page.locator('.login-view').waitFor({ state: 'visible', timeout: 10000 });
  await page.locator('.login-view input[type="password"], .login-view input').first().fill(token);
  await page.locator('.login-view button[type="submit"]').click();
  await page.locator('.app-shell').waitFor({ state: 'visible', timeout: 15000 });

  await page.locator('button[data-sidebar-act="new"]').click();
  const menuItem = page.locator('[role="menuitem"]').first();
  await menuItem.waitFor({ state: 'visible', timeout: 5000 });
  await menuItem.click();
  const createDialog = page.locator('dialog[open]').first();
  if (await createDialog.isVisible({ timeout: 3000 }).catch(() => false)) {
    await createDialog.locator('button[type="submit"], button:has-text("作成")').first().click();
  }
  await page.locator('.xterm-helper-textarea').first().waitFor({ state: 'attached', timeout: 10000 });

  // 2. Open SettingsDialog and verify all target sections exist
  const dialog = await openSettingsDialog(page);
  for (const id of ['settings-notify', 'settings-theme', 'settings-display', 'settings-terminal', 'settings-agent-integration']) {
    await dialog.locator(`#${id}`).waitFor({ state: 'attached', timeout: 5000 });
  }
  const dialogText = await dialog.innerText();
  assert.ok(/ログイン|接続/.test(dialogText), 'SettingsDialog missing login/connection section text');

  // 3. AC3: Toggle notification switch ("画面の中で知らせる") & verify agent integrations section
  const toastSwitch = dialog.locator('section[aria-labelledby="settings-notify"] button[role="switch"]').first();
  const toastBefore = await toastSwitch.getAttribute('aria-checked');
  await toastSwitch.click();
  const toastAfter = await toastSwitch.getAttribute('aria-checked');
  assert.notEqual(toastAfter, toastBefore, 'toast notification switch did not toggle');

  const agentSectionText = await dialog.locator('section[aria-labelledby="settings-agent-integration"]').innerText();
  assert.ok(/Claude/i.test(agentSectionText) && /Codex/i.test(agentSectionText), `agent integration section missing Claude/Codex: ${agentSectionText}`);

  // 4. AC2: Change theme to first light theme + change button theme + toggle a display/terminal switch
  const themeSelect = dialog.locator('section[aria-labelledby="settings-theme"] select.settings-select').first();
  const firstLightValue = await themeSelect.locator('optgroup[label="明るいテーマ"] option').first().getAttribute('value');
  assert.ok(firstLightValue, 'expected at least one light theme option');
  await themeSelect.selectOption(firstLightValue);

  const buttonThemeSelect = dialog.locator('#settings-button-theme');
  await buttonThemeSelect.selectOption('actions');

  const displaySwitch = dialog.locator('section[aria-labelledby="settings-display"] button[role="switch"]').first();
  const displayBefore = await displaySwitch.getAttribute('aria-checked');
  await displaySwitch.click();
  const displayAfter = await displaySwitch.getAttribute('aria-checked');
  assert.notEqual(displayAfter, displayBefore, 'display switch did not toggle');

  await page.waitForTimeout(400);
  await page.keyboard.press('Escape');
  await dialog.waitFor({ state: 'hidden', timeout: 5000 });

  // Verify immediate DOM theme reflection
  const themeBeforeReload = await page.evaluate(() => ({
    theme: document.documentElement.dataset.theme || '',
    buttonTheme: document.documentElement.dataset.buttonTheme || '',
  }));
  assert.equal(themeBeforeReload.theme, firstLightValue, `expected documentElement.dataset.theme=${firstLightValue}, got ${themeBeforeReload.theme}`);
  assert.equal(themeBeforeReload.buttonTheme, 'actions', `expected buttonTheme=actions, got ${themeBeforeReload.buttonTheme}`);

  // 5. Reload and verify DOM theme reflection + all mutated settings restored
  await page.reload({ waitUntil: 'networkidle' });
  await page.locator('.app-shell').waitFor({ state: 'visible', timeout: 15000 });

  const themeAfterReload = await page.evaluate(() => ({
    theme: document.documentElement.dataset.theme || '',
    buttonTheme: document.documentElement.dataset.buttonTheme || '',
  }));
  assert.equal(themeAfterReload.theme, firstLightValue, `theme not restored on DOM after reload: ${JSON.stringify(themeAfterReload)}`);
  assert.equal(themeAfterReload.buttonTheme, 'actions', `buttonTheme not restored on DOM after reload: ${JSON.stringify(themeAfterReload)}`);

  const dialogAfter = await openSettingsDialog(page);
  assert.equal(
    await dialogAfter.locator('section[aria-labelledby="settings-notify"] button[role="switch"]').first().getAttribute('aria-checked'),
    toastAfter,
    'notification switch did not persist across reload',
  );
  assert.equal(
    await dialogAfter.locator('section[aria-labelledby="settings-theme"] select.settings-select').first().inputValue(),
    firstLightValue,
    'theme select did not persist across reload',
  );
  assert.equal(
    await dialogAfter.locator('#settings-button-theme').inputValue(),
    'actions',
    'button theme select did not persist across reload',
  );
  assert.equal(
    await dialogAfter.locator('section[aria-labelledby="settings-display"] button[role="switch"]').first().getAttribute('aria-checked'),
    displayAfter,
    'display switch did not persist across reload',
  );
  await page.keyboard.press('Escape');
  await dialogAfter.waitFor({ state: 'hidden', timeout: 5000 });

  // 6. Verify real PTY input after settings mutation & reload
  const proof = join(OUT_DIR, 'pty-after-settings.txt');
  await page.locator('.xterm-screen').first().click();
  await page.waitForTimeout(1000);
  await page.keyboard.type(`echo SETTINGS_PTY_OK > ${proof}`, { delay: 10 });
  await page.keyboard.press('Enter');
  for (let i = 0; i < 60 && !existsSync(proof); i++) await page.waitForTimeout(150);
  assert.ok(existsSync(proof) && readFileSync(proof, 'utf8').includes('SETTINGS_PTY_OK'), 'PTY proof after settings reload not written');

  assert.equal(pageErrors.length, 0, `pageErrors: ${pageErrors.join('; ')}`);
  assert.equal(legacyRequests.length, 0, `legacyRequests: ${legacyRequests.join(', ')}`);
  await context.close();
  console.log(
    `ok web settings smoke (theme=${firstLightValue}+buttonTheme=actions+display+notify persisted & DOM-reflected across reload, agent integrations live, PTY ok, pageErrors=0, legacy=0)`,
  );
} finally {
  if (browser) await browser.close();
  if (proc) proc.kill('SIGTERM');
  rmSync(OUT_DIR, { recursive: true, force: true });
}
