#!/usr/bin/env node
/**
 * Formal E2E browser smoke for T8.18.other-lineage:
 * - Isolated release soda + sodactl + real Chromium (Playwright)
 * - Unauthenticated HTTP POST /api/v1/workspaces -> 401
 * - Parent pane real PTY runs `sodactl pane split --current --direction right` -> child pane created
 * - Child pane runs foreground `claude` job reporting `SessionStart` via `sodactl agent report-hook --engine claude`
 * - `sodactl graph show --json --url <URL>` confirms auto-lineage links (`from === child_pane_id`, `to === parent_pane_id`)
 * - Real Chromium opens Graph screen (`グラフ`), verifies parent & child nodes and SVG lineage edges visibly render
 * - Reloads page, reopens Graph screen, verifies identical parent-child lineage nodes & edges persist
 * - Closes Graph screen back to base terminal view, verifies parent pane real PTY echo via browser-received WS `framereceived` (canvas substitute per e2e-observe-browser.md) + execution proof file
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
const SODACTL_BIN = process.env.SODA_TEST_SODACTL_BIN || join(BIN_DIR, 'sodactl');
assert.ok(existsSync(SODA_BIN), `soda binary not found at ${SODA_BIN}`);
assert.ok(existsSync(SODACTL_BIN), `sodactl binary not found at ${SODACTL_BIN}`);

process.umask(0o077);
const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-graph-lineage-smoke-'));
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

  // Create parent pane with `/bin/bash`
  const created = JSON.parse(
    runCli(['workspace', 'create', '--cwd', WORK_DIR, '--shell', '/bin/bash', '--url', url], cliEnv),
  );
  const parentPaneId = created.pane_id;
  assert.ok(parentPaneId, `missing parent pane_id: ${JSON.stringify(created)}`);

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
  {
    const deadline = Date.now() + 10000;
    while (Date.now() < deadline && !wsFrames.some(f => f.includes('pane_output') || f.includes('pane_snapshot') || f.includes('$') || f.includes('#'))) {
      await new Promise(r => setTimeout(r, 50));
    }
  }

  // 2. AC2: Run `sodactl pane split --current --direction right` inside parent PTY to create child pane
  const sessionFilePath = join(WORK_DIR, 'mgmt.session');
  writeFileSync(sessionFilePath, session, { mode: 0o600 });
  const splitOutPath = join(WORK_DIR, 'split.json');
  const splitDonePath = join(WORK_DIR, 'split.code');
  const splitRunner = join(WORK_DIR, 'run-split.sh');
  writeFileSync(
    splitRunner,
    [
      '#!/bin/sh',
      `SODA_SESSION="$(/bin/cat ${shQuote(sessionFilePath)})" ${shQuote(SODACTL_BIN)} pane split --current --direction right > ${shQuote(splitOutPath)} 2> ${shQuote(join(WORK_DIR, 'split.err'))}`,
      'code=$?',
      `printf '%s' "$code" > ${shQuote(splitDonePath + '.tmp')}`,
      `mv ${shQuote(splitDonePath + '.tmp')} ${shQuote(splitDonePath)}`,
    ].join('\n') + '\n',
    { mode: 0o700 },
  );

  await page.locator(`[data-pane-id="${parentPaneId}"] .xterm, .xterm`).first().click();
  await page.waitForFunction(() => !!document.activeElement?.closest('.xterm'), { timeout: 5000 });
  await page.keyboard.type(`${shQuote(splitRunner)}`);
  await page.keyboard.press('Enter');

  const splitExit = (await waitForFile(splitDonePath, 10000)).trim();
  assert.equal(splitExit, '0', `sodactl pane split failed (${splitExit}): ${existsSync(join(WORK_DIR, 'split.err')) ? readFileSync(join(WORK_DIR, 'split.err'), 'utf8') : ''}`);
  const splitReply = JSON.parse(readFileSync(splitOutPath, 'utf8'));
  const childPaneId = splitReply?.result?.pane_id || splitReply?.pane_id;
  assert.ok(childPaneId && childPaneId !== parentPaneId, `unexpected split reply: ${JSON.stringify(splitReply)}`);

  // Wait for child pane to appear and attach its PTY in Chromium, focus it, and emit Claude `SessionStart` hook
  const childPaneEl = page.locator(`[data-pane-id="${childPaneId}"]`).first();
  await childPaneEl.waitFor({ state: 'visible', timeout: 10000 });
  await childPaneEl.locator('.xterm-helper-textarea').first().waitFor({ state: 'attached', timeout: 10000 });
  {
    const deadline = Date.now() + 10000;
    while (
      Date.now() < deadline &&
      !wsFrames.some(f => f.includes(childPaneId) && (f.includes('pane_output') || f.includes('pane_snapshot')))
    ) {
      await new Promise(r => setTimeout(r, 50));
    }
  }
  await childPaneEl.locator('.xterm').first().click();
  await page.waitForFunction(
    id => !!document.activeElement?.closest(`[data-pane-id="${id}"] .xterm`),
    childPaneId,
    { timeout: 5000 },
  );

  const hookPayloadPath = join(WORK_DIR, 'child-start.json');
  const hookDonePath = join(WORK_DIR, 'child-start.code');
  const hookRunner = join(WORK_DIR, 'run-child-hook.sh');
  writeFileSync(
    hookPayloadPath,
    JSON.stringify({ hook_event_name: 'SessionStart', session_id: 'lineage-child-sess', source: 'startup' }),
    { mode: 0o600 },
  );
  writeFileSync(
    hookRunner,
    [
      '#!/bin/sh',
      `/bin/cat ${shQuote(hookPayloadPath)} | ${shQuote(SODACTL_BIN)} agent report-hook --engine claude`,
      'code=$?',
      `printf '%s' "$code" > ${shQuote(hookDonePath + '.tmp')}`,
      `mv ${shQuote(hookDonePath + '.tmp')} ${shQuote(hookDonePath)}`,
    ].join('\n') + '\n',
    { mode: 0o700 },
  );

  await page.keyboard.type(`${shQuote(hookRunner)}`, { delay: 8 });
  await page.keyboard.press('Enter');
  const hookExit = (await waitForFile(hookDonePath, 10000)).trim();
  assert.equal(hookExit, '0', `child SessionStart hook failed (${hookExit})`);

  // Poll `sodactl graph show --json --url <URL>` until child -> parent auto-lineage links appear
  let graphJson = null;
  let lastRaw = '';
  {
    const deadline = Date.now() + 10000;
    while (Date.now() < deadline) {
      lastRaw = runCli(['graph', 'show', '--json', '--url', url], cliEnv);
      const parsed = JSON.parse(lastRaw);
      const links = parsed?.links || parsed?.settings?.links || parsed?.result?.links || [];
      const matching = links.filter(l => l.from === childPaneId && l.to === parentPaneId);
      if (matching.length >= 1) {
        graphJson = { ...parsed, links };
        break;
      }
      await new Promise(r => setTimeout(r, 100));
    }
  }
  assert.ok(graphJson, `expected child(${childPaneId}) -> parent(${parentPaneId}) auto-lineage links in sodactl graph show --json, last=${lastRaw.slice(0, 400)}`);
  const lineageLinks = graphJson.links.filter(l => l.from === childPaneId && l.to === parentPaneId);
  assert.ok(lineageLinks.length >= 2, `expected supervision + approval auto-lineage links (from=child, to=parent), got ${JSON.stringify(graphJson.links)}`);

  // Helper to open Graph screen and verify exact parent/child nodes + SVG lineage edges visibly render
  const expectedLinkIds = lineageLinks.map(l => String(l.id));
  async function openGraphAndVerifyNodesAndEdges() {
    const graphBtn = page.locator('[aria-label="画面の切り替え"] button:has-text("グラフ")').first();
    await graphBtn.waitFor({ state: 'visible', timeout: 5000 });
    await graphBtn.click();
    await page.waitForFunction(
      ([pId, cId, linkIds]) => {
        const nodes = Array.from(document.querySelectorAll('.graph-node[data-node-key]'));
        const keys = nodes.map(n => n.getAttribute('data-node-key') || '');
        const hasParent = keys.some(k => k.includes(pId));
        const hasChild = keys.some(k => k.includes(cId));
        const renderedLinkIds = new Set(
          Array.from(document.querySelectorAll('.graph-edges .graph-edge[data-link-id]'))
            .map(el => el.getAttribute('data-link-id') || ''),
        );
        const hasAllLinks = linkIds.every(id => renderedLinkIds.has(id));
        return hasParent && hasChild && hasAllLinks;
      },
      [parentPaneId, childPaneId, expectedLinkIds],
      { timeout: 10000 },
    );
  }

  await openGraphAndVerifyNodesAndEdges();

  // 3. AC3: Reload page, reopen Graph screen, verify parent-child lineage nodes & SVG edges persist
  wsFrames.length = 0;
  await page.reload({ waitUntil: 'networkidle' });
  await page.locator('.app-shell').waitFor({ state: 'visible', timeout: 15000 });
  await openGraphAndVerifyNodesAndEdges();

  // Return to base terminal view & verify parent pane real PTY echo
  // (WebSocket `framereceived` + execution proof file used because xterm renders to canvas, per e2e-observe-browser.md)
  const baseBtn = page.locator('[aria-label="画面の切り替え"] button:has-text("基本"), [aria-label="画面の切り替え"] button:has-text("端末")').first();
  await baseBtn.waitFor({ state: 'visible', timeout: 5000 });
  await baseBtn.click();

  const parentPaneEl = page.locator(`[data-pane-id="${parentPaneId}"]`).first();
  await parentPaneEl.waitFor({ state: 'visible', timeout: 10000 });
  await parentPaneEl.locator('.xterm-helper-textarea').first().waitFor({ state: 'attached', timeout: 10000 });
  {
    const deadline = Date.now() + 10000;
    while (
      Date.now() < deadline &&
      !wsFrames.some(f => f.includes(parentPaneId) && (f.includes('pane_output') || f.includes('pane_snapshot')))
    ) {
      await new Promise(r => setTimeout(r, 50));
    }
  }
  await parentPaneEl.locator('.xterm').first().click();
  await page.waitForFunction(
    id => !!document.activeElement?.closest(`[data-pane-id="${id}"] .xterm`),
    parentPaneId,
    { timeout: 5000 },
  );

  const marker = 'LINEAGE_PARENT_PTY_OK';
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
    `ok graph other lineage smoke ` +
    `(unauth=401, CLI split->child SessionStart->from=child/to=parent x${lineageLinks.length} links, Web Graph nodes+SVG edges+reload persist+parent PTY, pageErrors=0, legacy=0)`,
  );
} finally {
  if (browser) await browser.close();
  proc.kill('SIGTERM');
  await new Promise(r => proc.once('exit', r));
  rmSync(OUT_DIR, { recursive: true, force: true });
}
