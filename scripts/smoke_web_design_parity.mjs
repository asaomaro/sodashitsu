#!/usr/bin/env node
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

const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-web-parity-smoke-'));
const STATE_ROOT = join(OUT_DIR, 'state');
const HOME_DIR = join(STATE_ROOT, 'home');
const SODA_STATE = join(STATE_ROOT, 'soda-state');
for (const dir of [HOME_DIR, SODA_STATE, join(STATE_ROOT, 'xdg-config'), join(STATE_ROOT, 'xdg-state'), join(STATE_ROOT, 'xdg-data')]) {
  mkdirSync(dir, { recursive: true, mode: 0o700 });
}

const childEnv = {
  ...process.env,
  HOME: HOME_DIR,
  XDG_CONFIG_HOME: join(STATE_ROOT, 'xdg-config'),
  XDG_STATE_HOME: join(STATE_ROOT, 'xdg-state'),
  XDG_DATA_HOME: join(STATE_ROOT, 'xdg-data'),
};
delete childEnv.DISPLAY;
delete childEnv.WAYLAND_DISPLAY;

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
      if (!url) {
        const m = text.match(/https?:\/\/127\.0\.0\.1:\d+/);
        if (m) url = m[0];
      }
      if (!token) {
        const t = text.match(/token["':=\s]+([A-Za-z0-9._-]{16,})/i) || text.match(/\b([0-9a-f]{64})\b/);
        if (t) token = t[1];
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

const { proc, url, token } = await startSoda();
let browser;

try {
  // 1. Live HTTP embedded static asset whitelist & 404 checks
  const allowed = [
    '/', '/assets/app.js', '/assets/app.css', '/assets/microphoneWorklet.js',
    '/theme-boot.js', '/logo.svg', '/display/static.html', '/display/script.html',
    '/ask-view/html.html', '/ask-view/markdown.html', '/ask-view/bootstrap.js',
    '/ask-view/links.js', '/ask-view/markdown.js',
    '/ask-view/vendor/marked.umd.js', '/ask-view/vendor/mermaid.min.js',
    '/ask-view/vendor/LICENSE-marked.txt', '/ask-view/vendor/LICENSE-mermaid.txt',
    '/fonts/nerd-symbols.ttf', '/fonts/nerd-symbols/SymbolsNerdFontMono-Regular.ttf',
    '/licenses/web.txt',
  ];
  for (const path of allowed) {
    const res = await fetch(`${url}${path}`);
    const body = await res.arrayBuffer();
    assert.equal(res.status, 200, `expected 200 for ${path}, got ${res.status}`);
    assert.ok(body.byteLength > 0, `expected non-empty body for ${path}`);
    assert.equal(res.headers.get('x-content-type-options'), 'nosniff');
    assert.equal(res.headers.get('cache-control'), 'no-store');
    assert.equal(res.headers.get('referrer-policy'), 'no-referrer');
    if (path === '/') {
      const html = new TextDecoder().decode(body);
      assert.ok(html.includes('/theme-boot.js') && html.includes('/assets/app.js') && html.includes('/assets/app.css'));
      assert.equal(res.headers.get('x-frame-options'), 'DENY');
    }
  }
  const disallowed = ['/index.html', '/src/main.ts', '/assets/app.js.map', '/auth.json', '/display/static.sha256'];
  for (const path of disallowed) {
    const res = await fetch(`${url}${path}`);
    assert.equal(res.status, 404, `expected 404 for ${path}, got ${res.status}`);
  }

  // 2. End-to-end live GUI smoke on embedded Rust soda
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

  await page.goto(url, { waitUntil: 'networkidle' });
  await page.locator('.login-view').waitFor({ state: 'visible', timeout: 10000 });
  const logoLoaded = await page.evaluate(() => {
    const img = document.querySelector('.login-view-logo');
    return !!img && img.complete && img.naturalWidth > 0;
  });
  assert.ok(logoLoaded, 'login logo.svg did not load');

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

  const proof1 = join(OUT_DIR, 'pty-proof-1.txt');
  const proof2 = join(OUT_DIR, 'pty-proof-2.txt');
  await page.locator('.xterm-screen').first().click();
  await page.waitForTimeout(1500);
  await page.keyboard.type(`echo FORMAL_SMOKE_OK > ${proof1}`, { delay: 10 });
  await page.keyboard.press('Enter');
  for (let i = 0; i < 60 && !existsSync(proof1); i++) await page.waitForTimeout(150);
  assert.ok(existsSync(proof1) && readFileSync(proof1, 'utf8').includes('FORMAL_SMOKE_OK'), 'PTY proof 1 not written');

  const baseBoxBefore = await page.locator('.xterm-screen').first().boundingBox();
  await page.locator('button:has-text("グラフ")').first().click();
  await page.waitForTimeout(300);
  const baseBoxHidden = await page.locator('.xterm-screen').first().boundingBox();
  assert.ok(baseBoxBefore && baseBoxHidden && baseBoxHidden.width > 100 && baseBoxHidden.height > 100, 'base terminal shrank while hidden');

  await page.locator('button:has-text("状況")').first().click();
  await page.waitForTimeout(300);
  await page.locator('button:has-text("端末")').first().click();
  await page.waitForTimeout(300);
  await page.locator('.xterm-screen').first().click();
  await page.waitForTimeout(500);
  await page.keyboard.type(`echo AFTER_SCREENS_OK > ${proof2}`, { delay: 10 });
  await page.keyboard.press('Enter');
  for (let i = 0; i < 60 && !existsSync(proof2); i++) await page.waitForTimeout(150);
  assert.ok(existsSync(proof2) && readFileSync(proof2, 'utf8').includes('AFTER_SCREENS_OK'), 'PTY proof 2 not written');

  await page.locator('button[data-sidebar-act="menu"]').click();
  await page.locator('[role="menuitem"]:has-text("設定")').first().click();
  await page.locator('dialog[open]').first().waitFor({ state: 'visible', timeout: 5000 });
  await page.keyboard.press('Escape');

  await page.reload({ waitUntil: 'networkidle' });
  await page.locator('.app-shell').waitFor({ state: 'visible', timeout: 15000 });

  await page.setViewportSize({ width: 390, height: 844 });
  await page.waitForTimeout(400);

  assert.equal(pageErrors.length, 0, `pageErrors: ${pageErrors.join('; ')}`);
  assert.equal(legacyRequests.length, 0, `legacyRequests: ${legacyRequests.join(', ')}`);
  await context.close();
  console.log('ok embedded web design parity smoke (20 assets, 5x404, login, PTY x2, screens, settings, reload, mobile, pageErrors=0, legacy=0)');
} finally {
  if (browser) await browser.close();
  proc.kill('SIGTERM');
  rmSync(OUT_DIR, { recursive: true, force: true });
}
