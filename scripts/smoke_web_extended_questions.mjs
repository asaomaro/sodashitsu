#!/usr/bin/env node
/**
 * Formal E2E browser smoke for T13.02.extended-questions:
 * - Isolated release soda + sodactl + TWO real Chromium browser contexts (Screen A & Screen B)
 * - Unauthenticated HTTP POST /api/v1/workspaces -> 401
 * - Question 1 (`single` -> `show_if` conditional `text`, `multi`, `edit` with initial text):
 *   - Both Screen A and Screen B visibly render AskDialog
 *   - Screen A selects `detail` -> conditional `show_if` question becomes visible
 *   - Screen A fills conditional text, checks 2 `multi` options, edits `edit` text, submits
 *   - `sodactl ask` exits 0 with exact JSON answers (`status === "answered"`)
 *   - Both Screen A and Screen B close AskDialog automatically
 *   - Screen A focus returns to `.xterm` and browser-observed PTY echo succeeds
 * - Question 2 (cross-screen explicit cancel):
 *   - Both Screen A and Screen B visibly render AskDialog
 *   - Screen A explicitly cancels (Escape)
 *   - `sodactl ask` outputs `status === "cancelled"`
 *   - Both Screen A and Screen B close AskDialog automatically
 *   - Screen A focus returns to `.xterm` and browser-observed PTY echo succeeds
 * - pageErrors === 0, legacyRequests === 0 across both screens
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
const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-web-ext-questions-smoke-'));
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

async function waitForFile(filePath, timeoutMs = 12000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (existsSync(filePath)) return readFileSync(filePath, 'utf8');
    await new Promise(r => setTimeout(r, 40));
  }
  throw new Error(`timed out waiting for file: ${filePath}`);
}

function attachMonitors(page, pageErrors, legacyRequests, wsFrames) {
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
}

async function loginPage(page, url, token) {
  await page.goto(url, { waitUntil: 'networkidle' });
  await page.locator('.login-view').waitFor({ state: 'visible', timeout: 10000 });
  await page.locator('.login-view input[type="password"], .login-view input').first().fill(token);
  await page.keyboard.press('Enter');
  await page.locator('.app-shell').waitFor({ state: 'visible', timeout: 15000 });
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

function writeAskRunner(prefix, specObj) {
  const specPath = `${prefix}.spec.json`;
  const outPath = `${prefix}.out.json`;
  const errPath = `${prefix}.err`;
  const donePath = `${prefix}.code`;
  const runnerPath = `${prefix}.sh`;
  writeFileSync(specPath, JSON.stringify(specObj), { mode: 0o600 });
  writeFileSync(
    runnerPath,
    [
      '#!/bin/sh',
      `${shQuote(SODACTL_BIN)} ask --timeout 20000 < ${shQuote(specPath)} > ${shQuote(outPath)} 2> ${shQuote(errPath)}`,
      'code=$?',
      `printf '%s' "$code" > ${shQuote(donePath + '.tmp')}`,
      `mv ${shQuote(donePath + '.tmp')} ${shQuote(donePath)}`,
    ].join('\n') + '\n',
    { mode: 0o700 },
  );
  return { runnerPath, outPath, errPath, donePath };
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
  const pageErrors = [];
  const legacyRequests = [];
  const wsFramesA = [];
  const wsFramesB = [];

  // Screen A
  const ctxA = await browser.newContext({ viewport: { width: 1280, height: 900 }, deviceScaleFactor: 1, colorScheme: 'dark' });
  const pageA = await ctxA.newPage();
  attachMonitors(pageA, pageErrors, legacyRequests, wsFramesA);
  await loginPage(pageA, url, token);

  // Create workspace in Screen A
  await pageA.locator('button[data-sidebar-act="new"]').click();
  const firstMenuItem = pageA.locator('[role="menuitem"]').first();
  await firstMenuItem.waitFor({ state: 'visible', timeout: 5000 });
  await firstMenuItem.click();
  const createDialog = pageA.locator('dialog[open]').first();
  if (await createDialog.isVisible({ timeout: 3000 }).catch(() => false)) {
    await createDialog.locator('button[type="submit"], button:has-text("作成")').first().click();
  }
  await pageA.locator('.xterm-helper-textarea').first().waitFor({ state: 'attached', timeout: 10000 });
  {
    const deadline = Date.now() + 10000;
    while (Date.now() < deadline && !wsFramesA.some(f => f.includes('pane_output') || f.includes('pane_snapshot') || f.includes('$') || f.includes('#'))) {
      await new Promise(r => setTimeout(r, 50));
    }
  }
  await verifyBrowserPtyEcho(pageA, wsFramesA, 'EXT_Q_READY_A', WORK_DIR);

  // Screen B (second independent browser context logged into the same soda server)
  const ctxB = await browser.newContext({ viewport: { width: 1280, height: 900 }, deviceScaleFactor: 1, colorScheme: 'dark' });
  const pageB = await ctxB.newPage();
  attachMonitors(pageB, pageErrors, legacyRequests, wsFramesB);
  await loginPage(pageB, url, token);
  await pageB.locator('.xterm-helper-textarea').first().waitFor({ state: 'attached', timeout: 10000 });

  // 2. AC2: Extended question (`single` -> `show_if` text, `multi`, `edit`) synced across Screen A & Screen B
  const q1 = writeAskRunner(join(WORK_DIR, 'q1'), {
    title: '拡張質問テスト1',
    intro: '条件分岐・複数選択・初期値編集を確認します。',
    questions: [
      {
        id: 'mode',
        type: 'single',
        label: '方式',
        required: true,
        options: [
          { value: 'detail', label: '詳細モード' },
          { value: 'simple', label: '簡易モード' },
        ],
      },
      {
        id: 'cond',
        type: 'text',
        label: '条件メモ',
        required: true,
        show_if: { mode: 'detail' },
      },
      {
        id: 'tags',
        type: 'multi',
        label: '区分',
        required: true,
        options: [
          { value: 'code', label: 'コード' },
          { value: 'docs', label: '文書' },
        ],
      },
      {
        id: 'draft',
        type: 'edit',
        label: '編集案',
        required: true,
        text: '初期ドラフト',
      },
    ],
  });

  await pageA.keyboard.type(`${shQuote(q1.runnerPath)} &`);
  await pageA.keyboard.press('Enter');

  const dlgA1 = pageA.locator('dialog[open]').filter({ hasText: '拡張質問テスト1' }).first();
  const dlgB1 = pageB.locator('dialog[open]').filter({ hasText: '拡張質問テスト1' }).first();
  await Promise.all([
    dlgA1.waitFor({ state: 'visible', timeout: 10000 }),
    dlgB1.waitFor({ state: 'visible', timeout: 10000 }),
  ]);

  // Select `詳細モード` -> verify `show_if` conditional question (`条件メモ`) input becomes visible
  await dlgA1.getByText('詳細モード', { exact: true }).first().click();
  const condInput = dlgA1.getByRole('textbox', { name: '条件メモ' }).first();
  await condInput.waitFor({ state: 'visible', timeout: 5000 });
  await condInput.fill('分岐OK');

  // Check both `multi` options and edit `edit` field
  await dlgA1.getByText('コード', { exact: true }).first().click();
  await dlgA1.getByText('文書', { exact: true }).first().click();
  const editBox = dlgA1.getByRole('textbox', { name: '編集案' }).first();
  await editBox.waitFor({ state: 'visible', timeout: 5000 });
  assert.equal(await editBox.inputValue(), '初期ドラフト', 'expected initial edit text prefilled');
  await editBox.fill('編集後ドラフト');

  const submitA1 = dlgA1.locator('button:has-text("決定"), button:has-text("回答を送る")').first();
  await submitA1.click();

  // Both Screen A and Screen B close AskDialog automatically
  await Promise.all([
    dlgA1.waitFor({ state: 'hidden', timeout: 10000 }),
    dlgB1.waitFor({ state: 'hidden', timeout: 10000 }),
  ]);

  const q1Exit = (await waitForFile(q1.donePath, 10000)).trim();
  assert.equal(q1Exit, '0', `q1 sodactl ask exited ${q1Exit}: ${existsSync(q1.errPath) ? readFileSync(q1.errPath, 'utf8') : ''}`);
  const q1Res = JSON.parse(readFileSync(q1.outPath, 'utf8'));
  assert.equal(q1Res.status, 'answered', `unexpected q1 status: ${JSON.stringify(q1Res)}`);
  assert.equal(q1Res.answers?.mode, 'detail', `unexpected mode: ${JSON.stringify(q1Res)}`);
  assert.equal(q1Res.answers?.cond, '分岐OK', `unexpected cond: ${JSON.stringify(q1Res)}`);
  assert.deepEqual(q1Res.answers?.tags, ['code', 'docs'], `unexpected tags: ${JSON.stringify(q1Res)}`);
  assert.equal(q1Res.answers?.draft, '編集後ドラフト', `unexpected draft: ${JSON.stringify(q1Res)}`);

  // Focus returns to terminal in Screen A & browser-observed PTY echo works
  await pageA.waitForFunction(() => !!document.activeElement?.closest('.xterm'), { timeout: 5000 });
  await verifyBrowserPtyEcho(pageA, wsFramesA, 'EXT_Q1_SYNC_OK', WORK_DIR);

  // 3. AC3: Question 2 -> both screens receive -> Screen A explicitly cancels -> both close & CLI gets cancelled
  const q2 = writeAskRunner(join(WORK_DIR, 'q2'), {
    title: '拡張質問テスト2取消',
    intro: '画面間キャンセル同期を確認します。',
    questions: [
      { id: 'note', type: 'text', label: '取消確認メモ', required: true },
    ],
  });

  await pageA.keyboard.type(`${shQuote(q2.runnerPath)} &`);
  await pageA.keyboard.press('Enter');

  const dlgA2 = pageA.locator('dialog[open]').filter({ hasText: '拡張質問テスト2取消' }).first();
  const dlgB2 = pageB.locator('dialog[open]').filter({ hasText: '拡張質問テスト2取消' }).first();
  await Promise.all([
    dlgA2.waitFor({ state: 'visible', timeout: 10000 }),
    dlgB2.waitFor({ state: 'visible', timeout: 10000 }),
  ]);

  // Explicit cancel from Screen A via Escape
  await pageA.keyboard.press('Escape');
  await Promise.all([
    dlgA2.waitFor({ state: 'hidden', timeout: 10000 }),
    dlgB2.waitFor({ state: 'hidden', timeout: 10000 }),
  ]);

  await waitForFile(q2.donePath, 10000);
  const q2Out = readFileSync(q2.outPath, 'utf8').trim();
  const q2Res = JSON.parse(q2Out);
  assert.equal(q2Res.status, 'cancelled', `expected q2 cancelled, got: ${q2Out}`);

  // Focus returns to terminal in Screen A & browser-observed PTY echo works
  await pageA.waitForFunction(() => !!document.activeElement?.closest('.xterm'), { timeout: 5000 });
  await verifyBrowserPtyEcho(pageA, wsFramesA, 'EXT_Q2_CANCEL_SYNC_OK', WORK_DIR);

  assert.equal(pageErrors.length, 0, `unexpected pageErrors: ${pageErrors.join('; ')}`);
  assert.equal(legacyRequests.length, 0, `unexpected legacyRequests: ${legacyRequests.join(', ')}`);

  await ctxB.close();
  await ctxA.close();
  console.log(
    'ok web extended questions smoke ' +
    '(unauth=401, 2-screen single->show_if/multi/edit answer sync+focus+PTY, 2-screen explicit cancel sync+focus+PTY, pageErrors=0, legacy=0)',
  );
} finally {
  if (browser) await browser.close();
  proc.kill('SIGTERM');
  await new Promise(r => proc.once('exit', r));
  rmSync(OUT_DIR, { recursive: true, force: true });
}
