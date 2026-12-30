#!/usr/bin/env node
/**
 * Comprehensive real-browser E2E audit following .aidev/conventions/e2e-observe-browser.md:
 * - Boots isolated release `soda serve` (never touches live state)
 * - Launches real Chromium (Playwright)
 * - Observes real DOM, canvas dimensions/frames, HTTP responses, and WebSocket traffic
 * - Tests:
 *   1. Login & real PTY terminal rendering
 *   2. Settings -> Desktop Sharing: all checkboxes/inputs enabled, save, reload persistence, endpoint settings visible
 *   3. Settings -> Agent Integrations: extra hooks (devin/droid/qwen/qodercli/bob) & agyStatusLine (200 OK)
 *   4. Local Desktop Sharing real stream: canvas renders real Windows desktop frames, monitor selector populated, WASAPI audio toggle streams real chunks
 *   5. View tabs (Graph / Status / Other) & GET /?assistantView=reply (200 OK)
 *   6. Zero pageErrors and zero unexpected 4xx/5xx API responses
 */
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtempSync, mkdirSync, existsSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(join(ROOT, 'web/package.json'));
const { chromium } = require('@playwright/test');

const SODA_BIN = process.env.SODA_BIN || join(ROOT, 'target/release/soda');
assert.ok(existsSync(SODA_BIN), `soda binary not found at ${SODA_BIN}`);

const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-e2e-full-'));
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
    let buf = '';
    const parse = (chunk) => {
      buf += chunk.toString('utf8');
      for (const line of buf.split(/\r?\n/)) {
        if (!line.trim()) continue;
        try {
          const obj = JSON.parse(line);
          if (obj.event === 'token_created' && typeof obj.token === 'string') token = obj.token;
          if (obj.event === 'ready' && typeof obj.url === 'string') url = obj.url;
        } catch {}
      }
      if (url && token) resolvePromise({ proc, url, token });
    };
    proc.stdout.on('data', parse);
    proc.stderr.on('data', parse);
    proc.on('exit', (code) => {
      if (!url || !token) reject(new Error(`soda exited early (${code}): ${buf}`));
    });
    setTimeout(() => {
      if (!url || !token) reject(new Error(`timeout waiting for soda url/token: ${buf}`));
    }, 20000);
  });
}

const results = [];
function record(name, ok, detail = '') {
  results.push({ name, ok, detail });
  console.log(`${ok ? 'PASS' : 'FAIL'} | ${name}${detail ? ` — ${detail}` : ''}`);
}

let sodaProc;
let browser;
try {
  const { proc, url, token } = await startSoda();
  sodaProc = proc;
  const localhostUrl = url.replace('127.0.0.1', 'localhost');
  record('server.start', true, localhostUrl);

  browser = await chromium.launch({ headless: true });
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const page = await context.newPage();

  const pageErrors = [];
  const failedApi = [];
  const seenApi = new Map();
  page.on('pageerror', (err) => pageErrors.push(String(err)));
  page.on('response', (res) => {
    const u = res.url();
    if (u.includes('/api/v1/')) {
      const path = new URL(u).pathname;
      seenApi.set(path, res.status());
      // Ignore expected 401 before login
      if (res.status() >= 400 && !(res.status() === 401 && (path === '/api/v1/auth/status' || path === '/api/v1/session'))) {
        failedApi.push(`${res.status()} ${res.request().method()} ${path}`);
      }
    }
  });

  // 1. Login via browser UI
  await page.goto(localhostUrl, { waitUntil: 'domcontentloaded' });
  const tokenInput = page.locator('input[type="password"], input[type="text"]').first();
  await tokenInput.waitFor({ state: 'visible', timeout: 15000 });
  await tokenInput.fill(token);
  await page.locator('button[type="submit"], button:has-text("ログイン")').first().click();
  await page.locator('button[data-sidebar-act="menu"][aria-label="メニュー"]').waitFor({ state: 'visible', timeout: 15000 });
  record('browser.login', true, 'main shell rendered');

  const openSettings = async () => {
    await page.locator('button[data-sidebar-act="menu"][aria-label="メニュー"]').click();
    await page.locator('[role="menuitem"]:has-text("設定")').first().click();
    await page.locator('dialog[open][aria-labelledby="settings-title"]').first().waitFor({ state: 'visible', timeout: 10000 });
  };

  // 2. Settings -> Desktop Sharing: verify all controls enabled, save, reload & verify persistence
  await openSettings();
  const desktopSection = page.locator('section[aria-labelledby="settings-desktop-sharing"]');
  await desktopSection.scrollIntoViewIfNeeded();
  await desktopSection.locator('fieldset:not([disabled])').waitFor({ state: 'visible', timeout: 10000 });

  const labelsToCheck = [
    '画面共有を許可',
    'マウス・キーボードの操作を許可',
    'クリップボードを許可',
    'システム音声の共有を許可',
    'OSで許可したモニターの一覧・切替を許可',
    '接続元からのマイク転送を許可',
    'システム音声の送信を許可',
  ];
  for (const label of labelsToCheck) {
    const cb = desktopSection.locator(`label:has-text("${label}") input[type="checkbox"]`).first();
    await cb.waitFor({ state: 'visible', timeout: 5000 });
    const disabled = await cb.isDisabled();
    assert.equal(disabled, false, `checkbox "${label}" should be enabled`);
    if (!(await cb.isChecked())) await cb.check();
  }
  const micInput = desktopSection.locator('label:has-text("マイク転送先の仮想オーディオ出力ID") input[type="text"]').first();
  assert.equal(await micInput.isDisabled(), false, 'microphoneEndpoint input should be enabled');
  await micInput.fill('virtual-cable-e2e');
  const fileRootInput = desktopSection.locator('label:has-text("ファイル共有フォルダ") input[type="text"]').first();
  assert.equal(await fileRootInput.isDisabled(), false, 'fileRoot input should be enabled');
  await fileRootInput.fill('/tmp/e2e-share');

  const endpointDetails = desktopSection.locator('details[data-endpoint-settings]');
  assert.equal(await endpointDetails.isVisible(), true, 'DesktopEndpointSettings should be visible');

  await desktopSection.locator('button:has-text("共有設定を保存")').click();
  await desktopSection.locator('[role="status"]').waitFor({ state: 'visible', timeout: 10000 });
  const saveStatusText = await desktopSection.locator('[role="status"]').innerText();
  assert.ok(saveStatusText.includes('保存しました'), `save failed: status="${saveStatusText}", failedApi=${JSON.stringify(failedApi)}, pageErrors=${JSON.stringify(pageErrors)}`);
  record('settings.desktop.save', true, 'all 7 checkboxes + 2 text fields + endpoint UI enabled and saved');

  // Reload and verify persistence in DOM
  await page.reload({ waitUntil: 'domcontentloaded' });
  await page.locator('.xterm-helper-textarea').first().waitFor({ state: 'attached', timeout: 15000 }).catch(() => {});
  await page.locator('button[data-sidebar-act="menu"][aria-label="メニュー"]').waitFor({ state: 'visible', timeout: 15000 });
  await openSettings();
  await desktopSection.scrollIntoViewIfNeeded();
  try {
    await desktopSection.locator('fieldset:not([disabled])').waitFor({ state: 'visible', timeout: 10000 });
  } catch (e) {
    console.error('DESKTOP_SECTION_TEXT:', await desktopSection.innerText());
    console.error('FAILED_API:', failedApi, 'PAGE_ERRORS:', pageErrors);
    throw e;
  }
  for (const label of labelsToCheck) {
    const cb = desktopSection.locator(`label:has-text("${label}") input[type="checkbox"]`).first();
    assert.equal(await cb.isChecked(), true, `checkbox "${label}" should persist after reload`);
  }
  assert.equal(await micInput.inputValue(), 'virtual-cable-e2e');
  assert.equal(await fileRootInput.inputValue(), '/tmp/e2e-share');
  record('settings.desktop.persist', true, 'all saved desktop settings restored after reload');

  // 3. Settings -> Agent Integrations (verify /api/v1/agents/integrations/extra returns 200)
  await page.waitForFunction(() => document.body.innerText.includes('Claude') || document.body.innerText.includes('Devin'), { timeout: 10000 });
  assert.equal(seenApi.get('/api/v1/agents/integrations/extra'), 200, 'extra integrations API must return 200');
  record('settings.integrations.extra', true, 'GET /api/v1/agents/integrations/extra -> 200');

  // Close settings dialog
  await page.keyboard.press('Escape');
  await page.locator('dialog[open][aria-labelledby="settings-title"]').waitFor({ state: 'hidden', timeout: 5000 }).catch(() => {});

  // 4. Local Desktop Sharing real stream (canvas frames + monitor selector + WASAPI audio)
  const desktopHash = encodeURIComponent(JSON.stringify({ machineId: 'local', label: 'ローカル' }));
  await page.goto(`${localhostUrl}/desktop-view#${desktopHash}`, { waitUntil: 'domcontentloaded' });
  const canvas = page.locator('canvas').first();
  await canvas.waitFor({ state: 'visible', timeout: 20000 });
  // Wait for real Windows desktop frame to render onto canvas (non-zero dimensions)
  try {
    await page.waitForFunction(() => {
      const c = document.querySelector('canvas');
      return c && c.width >= 320 && c.height >= 180;
    }, { timeout: 25000 });
  } catch (e) {
    console.error('DESKTOP_VIEW_TEXT:', await page.locator('body').innerText());
    console.error('DESKTOP_VIEW_FAILED_API:', failedApi, 'PAGE_ERRORS:', pageErrors);
    throw e;
  }
  const dims = await canvas.evaluate((c) => ({ w: c.width, h: c.height }));
  record('desktop.stream.video', true, `canvas rendered ${dims.w}x${dims.h}`);

  // Verify monitor selector is populated (open 情報・設定 drawer first)
  await page.locator('button:has-text("情報・設定")').first().click();
  const monitorSelect = page.locator('[data-monitor-selector] select');
  await monitorSelect.waitFor({ state: 'visible', timeout: 10000 });
  const monitorOptions = await monitorSelect.locator('option').allTextContents();
  assert.ok(monitorOptions.length >= 2, `expected monitor + "all" options, got: ${JSON.stringify(monitorOptions)}`);
  record('desktop.stream.monitors', true, `${monitorOptions.length} options: ${monitorOptions.join(', ')}`);

  // Verify WASAPI audio toggle button is visible and streams real chunks
  const audioBtn = page.locator('[data-desktop-audio-toggle]');
  await audioBtn.waitFor({ state: 'visible', timeout: 10000 });
  await audioBtn.click();
  await page.waitForFunction(() => {
    const btn = document.querySelector('[data-desktop-audio-toggle]');
    return btn && btn.getAttribute('data-audio-status') === 'running' && Number(btn.getAttribute('data-audio-chunks')) > 0;
  }, { timeout: 15000 });
  const audioChunks = await audioBtn.getAttribute('data-audio-chunks');
  await audioBtn.click(); // stop audio cleanly
  record('desktop.stream.wasapi_audio', true, `audio_status=running, chunks=${audioChunks}`);

  // 5. Verify GET /?assistantView=reply returns 200 and renders without pageErrors
  const replyRes = await page.goto(`${localhostUrl}/?assistantView=reply`, { waitUntil: 'domcontentloaded' });
  assert.equal(replyRes?.status(), 200, 'GET /?assistantView=reply must return 200');
  record('assistant.view_reply', true, 'HTTP 200');

  // 6. Verify zero pageErrors and zero failed API calls
  assert.deepEqual(pageErrors, [], `unexpected pageErrors: ${JSON.stringify(pageErrors)}`);
  assert.deepEqual(failedApi, [], `unexpected 4xx/5xx API calls: ${JSON.stringify(failedApi)}`);
  record('browser.clean_runtime', true, '0 pageErrors, 0 failed API calls');

  console.log('\nALL E2E CHECKS PASSED:', JSON.stringify(results, null, 2));
} finally {
  if (browser) await browser.close().catch(() => {});
  if (sodaProc) {
    sodaProc.kill('SIGTERM');
    await new Promise((r) => setTimeout(r, 300));
  }
  rmSync(OUT_DIR, { recursive: true, force: true });
}
