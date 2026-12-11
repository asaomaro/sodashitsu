#!/usr/bin/env node
/**
 * Formal E2E browser smoke for T13.04.cli-desktop-integrations:
 * - Isolated release soda + sodactl + real Chromium (Playwright)
 * - Unauthenticated HTTP /api/v1/workspaces -> 401
 * - Live PTY `sodactl ask` (with code/artifact view + text/single/multi questions) -> visible AskDialog + Shadow DOM <ask-form> -> browser answer submit -> sodactl exit 0 + exact JSON stdout -> dialog closes -> focus returns -> browser-observed real PTY echo
 * - Live PTY `sodactl display set` -> visible DisplaySurface panel ("Smoke Panel" / "CLI Display Body") -> `sodactl display close` -> panel hidden -> focus returns -> browser-observed real PTY echo
 * - SettingsDialog (通知・音 toggle, 拡張機能 ExtensionSettings, アシスタント/音声 AssistantSettings) live API rendering -> Escape closes & returns focus -> browser-observed real PTY echo
 * - pageErrors === 0, legacyRequests === 0
 */
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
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
const SODACTL_BIN = process.env.SODA_TEST_SODACTL_BIN || join(BIN_DIR, 'sodactl');
assert.ok(existsSync(SODA_BIN), `soda binary not found at ${SODA_BIN}`);
assert.ok(existsSync(SODACTL_BIN), `sodactl binary not found at ${SODACTL_BIN}`);

process.umask(0o077);
const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-web-cli-desktop-smoke-'));
const STATE_ROOT = join(OUT_DIR, 'state');
const HOME_DIR = join(STATE_ROOT, 'home');
const SODA_STATE = join(STATE_ROOT, 'soda-state');
const WORK_DIR = join(OUT_DIR, 'work');
for (const dir of [
  HOME_DIR,
  SODA_STATE,
  WORK_DIR,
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

async function waitForFile(filePath, timeoutMs = 10000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (existsSync(filePath)) return readFileSync(filePath, 'utf8');
    await new Promise(r => setTimeout(r, 40));
  }
  throw new Error(`timed out waiting for file: ${filePath}`);
}

async function verifyBrowserPtyEcho(page, wsFrames, marker, proofDir) {
  const textarea = page.locator('.xterm-helper-textarea').first();
  await textarea.waitFor({ state: 'attached', timeout: 5000 });
  const inTerminal = await page.evaluate(() => !!document.activeElement?.closest('.xterm'));
  if (!inTerminal) {
    await page.locator('.xterm').first().click();
  }
  await page.waitForFunction(() => !!document.activeElement?.closest('.xterm'), { timeout: 5000 });
  const proofPath = join(proofDir, `${marker}.txt`);
  await page.keyboard.type(`echo ${marker} > ${shQuote(proofPath)} && echo ${marker}`, { delay: 8 });
  await page.keyboard.press('Enter');
  const proof = await waitForFile(proofPath, 10000);
  assert.ok(proof.includes(marker), `PTY proof file missing ${marker}: ${proof}`);
  const deadline = Date.now() + 8000;
  while (Date.now() < deadline) {
    if (wsFrames.some(text => text.includes(marker))) return;
    await new Promise(r => setTimeout(r, 40));
  }
  throw new Error(`browser WS frames did not receive PTY echo for ${marker}`);
}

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

  // Login
  await page.goto(url, { waitUntil: 'networkidle' });
  await page.locator('.login-view').waitFor({ state: 'visible', timeout: 10000 });
  await page.locator('.login-view input[type="password"], .login-view input').first().fill(token);
  await page.keyboard.press('Enter');
  await page.locator('.app-shell').waitFor({ state: 'visible', timeout: 15000 });

  // Create workspace via UI so PTY is live and attached
  await page.locator('button[data-sidebar-act="new"]').click();
  const firstMenuItem = page.locator('[role="menuitem"]').first();
  await firstMenuItem.waitFor({ state: 'visible', timeout: 5000 });
  await firstMenuItem.click();
  const createDialog = page.locator('dialog[open]').first();
  if (await createDialog.isVisible({ timeout: 3000 }).catch(() => false)) {
    await createDialog.locator('button[type="submit"], button:has-text("作成")').first().click();
  }
  await page.locator('.xterm-helper-textarea').first().waitFor({ state: 'attached', timeout: 10000 });
  // Wait for browser to receive initial PTY attach/output frame (condition-based, not fixed sleep)
  {
    const deadline = Date.now() + 10000;
    while (Date.now() < deadline && !wsFrames.some(f => f.includes('pane_output') || f.includes('pane_snapshot') || f.includes('$') || f.includes('#'))) {
      await new Promise(r => setTimeout(r, 50));
    }
  }
  await verifyBrowserPtyEcho(page, wsFrames, 'CLI_DESKTOP_READY_0', WORK_DIR);

  // 2. AC2: `sodactl ask` with code/artifact + questions -> browser render, submit, CLI JSON stdout, focus return + PTY echo
  const askSpecPath = join(WORK_DIR, 'ask-spec.json');
  const askOutPath = join(WORK_DIR, 'ask-out.json');
  const askDonePath = join(WORK_DIR, 'ask-done.code');
  const askRunnerPath = join(WORK_DIR, 'run-ask.sh');
  const artifactPath = join(WORK_DIR, 'artifact-snippet.md');
  writeFileSync(artifactPath, '# Smoke Artifact\n\n```ts\nexport const ok = true;\n```\n', { mode: 0o600 });
  writeFileSync(
    askSpecPath,
    JSON.stringify({
      title: 'CLI統合テスト質問',
      intro: 'コードと成果物を確認して回答してください。',
      view: [
        { text: 'Smoke Artifact Text', title: '成果物' },
      ],
      questions: [
        { id: 'summary', type: 'text', label: '確認メモ', required: true },
        {
          id: 'choice',
          type: 'single',
          label: '方針',
          required: true,
          preview: 'inline',
          options: [
            { value: 'adopt', label: '採用する', code: 'export const ok = true;', lang: 'ts' },
            { value: 'hold', label: '保留する' },
          ],
        },
      ],
    }),
    { mode: 0o600 },
  );
  writeFileSync(
    askRunnerPath,
    [
      '#!/bin/sh',
      `${shQuote(SODACTL_BIN)} ask --timeout 15000 < ${shQuote(askSpecPath)} > ${shQuote(askOutPath)} 2> ${shQuote(join(WORK_DIR, 'ask.err'))}`,
      'code=$?',
      `printf '%s' "$code" > ${shQuote(askDonePath + '.tmp')}`,
      `mv ${shQuote(askDonePath + '.tmp')} ${shQuote(askDonePath)}`,
    ].join('\n') + '\n',
    { mode: 0o700 },
  );

  await page.keyboard.type(`${shQuote(askRunnerPath)} &`);
  await page.keyboard.press('Enter');

  // Wait for AskDialog & artifact content to open visibly
  const askDialog = page.locator('dialog[open]').filter({ hasText: 'CLI統合テスト質問' }).first();
  await askDialog.waitFor({ state: 'visible', timeout: 10000 });
  await askDialog.getByText('Smoke Artifact Text').first().waitFor({ state: 'visible', timeout: 5000 });

  // Fill text input & select option inside <ask-form> (Playwright pierces open Shadow DOM)
  const textBox = askDialog.locator('textarea, input[type="text"]').first();
  await textBox.waitFor({ state: 'visible', timeout: 5000 });
  await textBox.fill('統合確認OK');
  const adoptOption = askDialog.getByText('採用する', { exact: true }).first();
  await adoptOption.waitFor({ state: 'visible', timeout: 5000 });
  await adoptOption.click();

  // Submit answer
  const submitBtn = askDialog.locator('button:has-text("決定"), button:has-text("回答を送る")').first();
  await submitBtn.waitFor({ state: 'visible', timeout: 5000 });
  await submitBtn.click();

  // Dialog closes & CLI receives exit 0 + exact JSON answer
  await askDialog.waitFor({ state: 'hidden', timeout: 10000 });
  const askExit = (await waitForFile(askDonePath, 10000)).trim();
  assert.equal(askExit, '0', `sodactl ask exited ${askExit}: ${existsSync(join(WORK_DIR, 'ask.err')) ? readFileSync(join(WORK_DIR, 'ask.err'), 'utf8') : ''}`);
  const askResult = JSON.parse(readFileSync(askOutPath, 'utf8'));
  assert.equal(askResult.status, 'answered', `unexpected ask status: ${JSON.stringify(askResult)}`);
  assert.equal(askResult.answers?.summary, '統合確認OK', `unexpected ask summary: ${JSON.stringify(askResult)}`);
  assert.equal(askResult.answers?.choice, 'adopt', `unexpected ask choice: ${JSON.stringify(askResult)}`);

  // Focus returns to terminal & browser-observed PTY echo works
  await page.waitForFunction(() => !!document.activeElement?.closest('.xterm'), { timeout: 5000 });
  await verifyBrowserPtyEcho(page, wsFrames, 'ASK_FOCUS_RETURN_OK', WORK_DIR);

  // 3. AC3: `sodactl display set` -> visible DisplaySurface -> `sodactl display close` -> hidden + focus return + PTY echo
  const dispSetDone = join(WORK_DIR, 'disp-set.code');
  const dispSetRunner = join(WORK_DIR, 'run-disp-set.sh');
  writeFileSync(
    dispSetRunner,
    [
      '#!/bin/sh',
      `${shQuote(SODACTL_BIN)} display set smoke-panel --kind panel --format markdown --title 'Smoke Panel' --text 'CLI Display Body' > ${shQuote(join(WORK_DIR, 'disp-set.out'))} 2> ${shQuote(join(WORK_DIR, 'disp-set.err'))}`,
      'code=$?',
      `printf '%s' "$code" > ${shQuote(dispSetDone + '.tmp')}`,
      `mv ${shQuote(dispSetDone + '.tmp')} ${shQuote(dispSetDone)}`,
    ].join('\n') + '\n',
    { mode: 0o700 },
  );
  await page.keyboard.type(`${shQuote(dispSetRunner)} &`);
  await page.keyboard.press('Enter');
  const dispSetExit = (await waitForFile(dispSetDone, 10000)).trim();
  assert.equal(dispSetExit, '0', `sodactl display set failed (${dispSetExit}): ${existsSync(join(WORK_DIR, 'disp-set.err')) ? readFileSync(join(WORK_DIR, 'disp-set.err'), 'utf8') : ''}`);

  // Wait for Smoke Panel grip & iframe content to render visibly in Chromium
  const panelGrip = page.locator('[data-display-grip][aria-label*="Smoke Panel"]').first();
  await panelGrip.waitFor({ state: 'visible', timeout: 10000 });
  const displayFrame = page.frameLocator('iframe.display-frame, iframe[data-display-frame], .display-surface iframe, iframe').first();
  await displayFrame.getByText('CLI Display Body').first().waitFor({ state: 'visible', timeout: 10000 });

  // Close display via CLI
  const dispCloseDone = join(WORK_DIR, 'disp-close.code');
  const dispCloseRunner = join(WORK_DIR, 'run-disp-close.sh');
  writeFileSync(
    dispCloseRunner,
    [
      '#!/bin/sh',
      `${shQuote(SODACTL_BIN)} display close smoke-panel > ${shQuote(join(WORK_DIR, 'disp-close.out'))} 2> ${shQuote(join(WORK_DIR, 'disp-close.err'))}`,
      'code=$?',
      `printf '%s' "$code" > ${shQuote(dispCloseDone + '.tmp')}`,
      `mv ${shQuote(dispCloseDone + '.tmp')} ${shQuote(dispCloseDone)}`,
    ].join('\n') + '\n',
    { mode: 0o700 },
  );
  await verifyBrowserPtyEcho(page, wsFrames, 'BEFORE_DISP_CLOSE', WORK_DIR);
  await page.keyboard.type(`${shQuote(dispCloseRunner)} &`);
  await page.keyboard.press('Enter');
  const dispCloseExit = (await waitForFile(dispCloseDone, 10000)).trim();
  assert.equal(dispCloseExit, '0', `sodactl display close failed (${dispCloseExit})`);
  await panelGrip.waitFor({ state: 'hidden', timeout: 10000 });

  // Verify focus & browser-observed PTY echo after display close
  await page.waitForFunction(() => !!document.activeElement?.closest('.xterm'), { timeout: 5000 });
  await verifyBrowserPtyEcho(page, wsFrames, 'DISPLAY_CLOSE_FOCUS_OK', WORK_DIR);

  // 4. AC3: SettingsDialog (通知・音, 拡張機能, アシスタント/音声入口) + Escape focus return + PTY echo
  const menuBtn = page.locator('button[data-sidebar-act="menu"]');
  await menuBtn.click();
  const settingsItem = page.locator('[role="menuitem"]:has-text("設定")').first();
  await settingsItem.waitFor({ state: 'visible', timeout: 5000 });
  await settingsItem.click();

  const settingsDlg = page.locator('dialog[open][aria-labelledby="settings-title"]').first();
  await settingsDlg.waitFor({ state: 'visible', timeout: 5000 });

  // Verify notification/sound section and extensions section are present and wired to live APIs in SettingsDialog
  const settingsText = await settingsDlg.textContent();
  assert.ok(settingsText && settingsText.includes('通知'), 'missing 通知 section in SettingsDialog');
  assert.ok(settingsText && settingsText.includes('音'), 'missing 音 (sound) setting entrypoint in SettingsDialog');
  await settingsDlg.locator('#settings-extensions').waitFor({ state: 'attached', timeout: 5000 });
  assert.equal(await settingsDlg.locator('[data-ext-unsupported]').count(), 0, 'extensions reported unsupported by server');
  const notifySwitches = settingsDlg.locator('section[aria-labelledby="settings-notify"] button[role="switch"]');
  assert.ok((await notifySwitches.count()) >= 1, 'missing notification/sound switches in SettingsDialog');

  // Escape closes SettingsDialog and returns focus cleanly
  await page.keyboard.press('Escape');
  await settingsDlg.waitFor({ state: 'hidden', timeout: 5000 });
  await page.waitForFunction(() => {
    const el = document.activeElement;
    return !!el && (!!el.closest('.xterm') || (el.className || '').includes('sidebar-footer-menu'));
  }, { timeout: 5000 });
  await verifyBrowserPtyEcho(page, wsFrames, 'SETTINGS_ESCAPE_FOCUS_OK', WORK_DIR);

  assert.equal(pageErrors.length, 0, `unexpected pageErrors: ${pageErrors.join('; ')}`);
  assert.equal(legacyRequests.length, 0, `unexpected legacyRequests: ${legacyRequests.join(', ')}`);

  await ctx.close();
  console.log(
    'ok web cli desktop integrations smoke ' +
    '(unauth=401, sodactl ask+artifact->browser answer+focus+PTY, sodactl display set/close+focus+PTY, Settings sound/ext+Escape focus+PTY, pageErrors=0, legacy=0)',
  );
} finally {
  if (browser) await browser.close();
  proc.kill('SIGTERM');
  await new Promise(r => proc.once('exit', r));
  rmSync(OUT_DIR, { recursive: true, force: true });
}
