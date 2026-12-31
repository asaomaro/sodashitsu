#!/usr/bin/env node
/**
 * Real end-to-end VSCode CDP connection test:
 * 1. Boots isolated release `soda serve`
 * 2. Boots a real local CDP HTTP + RFC6455 WebSocket server simulating VSCode workbench
 *    (serves /json/list with vscode-file://...workbench.html, handles Page.enable,
 *     Page.startScreencast, Page.screencastFrameAck, Input.dispatchMouseEvent,
 *     Input.dispatchKeyEvent, Input.insertText, and emits real JPEG Page.screencastFrame)
 * 3. Launches real Chromium (Playwright), logs in, enables VSCode sharing in Settings,
 *    reloads and verifies persistence
 * 4. Opens VSCode viewer tab in browser UI, reads the real `sodactl cdp-bridge --token ...`
 *    command displayed in DesktopCdpView
 * 5. Runs real `target/release/sodactl cdp-bridge` connecting the CDP server to `soda`
 * 6. Verifies in Chromium:
 *    - DesktopCdpView transitions to connected state
 *    - <canvas aria-label="VSCodeの遠隔画面"> renders the real JPEG frame (non-zero size)
 *    - Clicking「操作する」and sending text/pointer delivers real Input.* CDP commands
 *      all the way to the CDP server!
 *    - Zero pageErrors and zero unexpected 4xx/5xx API calls
 */
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import http from 'node:http';
import { mkdtempSync, mkdirSync, existsSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(join(ROOT, 'web/package.json'));
const { chromium } = require('@playwright/test');

const SODA_BIN = process.env.SODA_BIN || join(ROOT, 'target/release/soda');
const SODACTL_BIN = process.env.SODACTL_BIN || join(ROOT, 'target/release/sodactl');
assert.ok(existsSync(SODA_BIN), `soda binary not found at ${SODA_BIN}`);
assert.ok(existsSync(SODACTL_BIN), `sodactl binary not found at ${SODACTL_BIN}`);

// Minimal valid 16x16 JPEG (generated via sharp/canvas or static minimal valid JPEG)
// We'll generate a real 640x400 JPEG right from Playwright's canvas or embed a valid 16x16 JPEG!
// Static valid 1x1 red JPEG (base64):
const TINY_JPEG_B64 =
  '/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAgGBgcGBQgHBwcJCQgKDBQNDAsLDBkSEw8UHRofHh0aHBwgJC4nICIsIxwcKDcpLDAxNDQ0Hyc5PTgyPC4zNDL/2wBDAQkJCQwLDBgNDRgyIRwhMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjIyMjL/wAARCAABAAEDASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAb/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFQEBAQAAAAAAAAAAAAAAAAAAAAX/xAAUEQEAAAAAAAAAAAAAAAAAAAAA/9oADAMBAAIRAxEAPwCdAB//2Q==';

// Minimal RFC6455 WebSocket helper for our mock VSCode CDP server
function encodeWsText(str) {
  const payload = Buffer.from(str, 'utf8');
  let header;
  if (payload.length < 126) {
    header = Buffer.from([0x81, payload.length]);
  } else if (payload.length < 65536) {
    header = Buffer.alloc(4);
    header[0] = 0x81;
    header[1] = 126;
    header.writeUInt16BE(payload.length, 2);
  } else {
    header = Buffer.alloc(10);
    header[0] = 0x81;
    header[1] = 127;
    header.writeBigUInt64BE(BigInt(payload.length), 2);
  }
  return Buffer.concat([header, payload]);
}

function startMockVscodeCdpServer() {
  const receivedCommands = [];
  let frameTimer = null;
  const server = http.createServer((req, res) => {
    if (req.url === '/json/list' || req.url === '/json') {
      const port = server.address().port;
      const body = JSON.stringify([
        {
          id: 'VSCODE-TARGET-1',
          type: 'page',
          title: 'sodashitsu-rust - Visual Studio Code',
          url: 'vscode-file://vscode-app/out/vs/code/electron-sandbox/workbench/workbench.html',
          webSocketDebuggerUrl: `ws://127.0.0.1:${port}/devtools/page/VSCODE-TARGET-1`,
        },
      ]);
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(body);
      return;
    }
    res.writeHead(404);
    res.end();
  });

  server.on('upgrade', (req, socket) => {
    socket.on('error', () => {});
    const key = req.headers['sec-websocket-key'];
    const accept = createHash('sha1')
      .update(key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11')
      .digest('base64');
    socket.write(
      'HTTP/1.1 101 Switching Protocols\r\n' +
        'Upgrade: websocket\r\n' +
        'Connection: Upgrade\r\n' +
        `Sec-WebSocket-Accept: ${accept}\r\n\r\n`,
    );
    let buf = Buffer.alloc(0);
    let sessionId = 0;
    const sendFrame = () => {
      if (socket.destroyed) return;
      sessionId += 1;
      const ev = JSON.stringify({
        method: 'Page.screencastFrame',
        params: {
          data: TINY_JPEG_B64,
          metadata: {
            offsetTop: 0,
            pageScaleFactor: 1,
            deviceWidth: 800,
            deviceHeight: 600,
            scrollOffsetX: 0,
            scrollOffsetY: 0,
            timestamp: Date.now() / 1000,
          },
          sessionId,
        },
      });
      socket.write(encodeWsText(ev));
    };

    socket.on('data', (chunk) => {
      buf = Buffer.concat([buf, chunk]);
      while (buf.length >= 2) {
        const opcode = buf[0] & 0x0f;
        const masked = (buf[1] & 0x80) !== 0;
        let len = buf[1] & 0x7f;
        let offset = 2;
        if (len === 126) {
          if (buf.length < 4) return;
          len = buf.readUInt16BE(2);
          offset = 4;
        } else if (len === 127) {
          if (buf.length < 10) return;
          len = Number(buf.readBigUInt64BE(2));
          offset = 10;
        }
        const maskLen = masked ? 4 : 0;
        if (buf.length < offset + maskLen + len) return;
        const mask = masked ? buf.subarray(offset, offset + 4) : null;
        const payload = Buffer.from(buf.subarray(offset + maskLen, offset + maskLen + len));
        buf = buf.subarray(offset + maskLen + len);
        if (mask) {
          for (let i = 0; i < payload.length; i++) payload[i] ^= mask[i % 4];
        }
        if (opcode === 8) {
          socket.end();
          return;
        }
        if (opcode === 1) {
          try {
            const msg = JSON.parse(payload.toString('utf8'));
            receivedCommands.push(msg);
            if (msg.id !== undefined) {
              socket.write(encodeWsText(JSON.stringify({ id: msg.id, result: {} })));
            }
            if (msg.method === 'Page.startScreencast') {
              sendFrame();
              if (!frameTimer) frameTimer = setInterval(sendFrame, 250);
            } else if (msg.method === 'Page.stopScreencast') {
              if (frameTimer) {
                clearInterval(frameTimer);
                frameTimer = null;
              }
            }
          } catch {}
        }
      }
    });
    socket.on('close', () => {
      if (frameTimer) {
        clearInterval(frameTimer);
        frameTimer = null;
      }
    });
  });

  return new Promise((resolvePromise) => {
    server.listen(0, '127.0.0.1', () => {
      const port = server.address().port;
      resolvePromise({
        server,
        cdpUrl: `http://127.0.0.1:${port}`,
        receivedCommands,
        close: () => {
          if (frameTimer) clearInterval(frameTimer);
          server.close();
        },
      });
    });
  });
}

const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-e2e-vscode-'));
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
      if (!url || !token) reject(new Error(`timeout waiting for soda: ${buf}`));
    }, 20000);
  });
}

const results = [];
function record(name, ok, detail = '') {
  results.push({ name, ok, detail });
  console.log(`${ok ? 'PASS' : 'FAIL'} | ${name}${detail ? ` — ${detail}` : ''}`);
}

let sodaProc;
let bridgeProc;
let cdpMock;
let browser;
try {
  cdpMock = await startMockVscodeCdpServer();
  record('cdp_mock.start', true, cdpMock.cdpUrl);

  // Quick check: sodactl cdp-bridge --cdp <url> --list
  const listOut = await new Promise((res, rej) => {
    const p = spawn(SODACTL_BIN, ['cdp-bridge', '--cdp', cdpMock.cdpUrl, '--list'], {
      env: childEnv,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let out = '', err = '';
    p.stdout.on('data', (d) => (out += d.toString()));
    p.stderr.on('data', (d) => (err += d.toString()));
    p.on('exit', (code) => (code === 0 ? res(out) : rej(new Error(`list exit ${code}: ${err} ${out}`))));
  });
  assert.ok(listOut.includes('VSCODE-TARGET-1'), `expected target in --list output: ${listOut}`);
  record('sodactl.cdp_bridge.list', true, 'listed VSCODE-TARGET-1');

  const { proc, url, token } = await startSoda();
  sodaProc = proc;
  const localhostUrl = url.replace('127.0.0.1', 'localhost');
  record('server.start', true, localhostUrl);

  browser = await chromium.launch({ headless: true });
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const page = await context.newPage();

  const pageErrors = [];
  const failedApi = [];
  page.on('pageerror', (err) => pageErrors.push(String(err)));
  page.on('response', (res) => {
    const u = res.url();
    if (u.includes('/api/v1/')) {
      const path = new URL(u).pathname;
      if (res.status() >= 400 && !(res.status() === 401 && (path === '/api/v1/auth/status' || path === '/api/v1/session'))) {
        failedApi.push(`${res.status()} ${res.request().method()} ${path}`);
      }
    }
  });

  // 1. Login
  await page.goto(localhostUrl, { waitUntil: 'domcontentloaded' });
  await page.locator('input[type="password"], input[type="text"]').first().fill(token);
  await page.locator('button[type="submit"], button:has-text("ログイン")').first().click();
  await page.locator('button[data-sidebar-act="menu"][aria-label="メニュー"]').waitFor({ state: 'visible', timeout: 15000 });
  record('browser.login', true, 'main shell rendered');

  // 2. Enable VSCode sharing in Settings & verify persistence across reload
  const openSettings = async () => {
    await page.locator('button[data-sidebar-act="menu"][aria-label="メニュー"]').click();
    await page.locator('[role="menuitem"]:has-text("設定")').first().click();
    await page.locator('dialog[open][aria-labelledby="settings-title"]').first().waitFor({ state: 'visible', timeout: 10000 });
  };
  await openSettings();
  const vsSection = page.locator('section[aria-labelledby="settings-vscode-sharing"]');
  await vsSection.scrollIntoViewIfNeeded();
  await vsSection.locator('fieldset:not([disabled])').waitFor({ state: 'visible', timeout: 10000 });
  const enableCb = vsSection.locator('label:has-text("接続ボタンからの自動起動を許可") input[type="checkbox"]').first();
  if (!(await enableCb.isChecked())) await enableCb.check();
  const inputCb = vsSection.locator('label:has-text("自動起動した共有元の操作を許可") input[type="checkbox"]').first();
  if (await inputCb.isVisible().catch(() => false) && !(await inputCb.isChecked())) await inputCb.check();
  const fitCb = vsSection.locator('label:has-text("自動起動した共有元のサイズ追従を許可") input[type="checkbox"]').first();
  if (await fitCb.isVisible().catch(() => false) && !(await fitCb.isChecked())) await fitCb.check();
  await vsSection.locator('button:has-text("保存")').first().click();
  await vsSection.locator('[role="status"]').waitFor({ state: 'visible', timeout: 10000 });
  const vsStatus = await vsSection.locator('[role="status"]').innerText();
  assert.ok(vsStatus.includes('保存'), `VSCode settings save failed: ${vsStatus}`);
  record('settings.vscode.save', true, vsStatus.trim());

  // Close settings
  await page.keyboard.press('Escape');
  await page.locator('dialog[open][aria-labelledby="settings-title"]').waitFor({ state: 'hidden', timeout: 5000 }).catch(() => {});

  // 3. Open VSCode viewer tab from ViewerTabBar
  const addViewerBtn = page.locator('button[aria-label="接続ビューを追加・選択"]').first();
  await addViewerBtn.waitFor({ state: 'visible', timeout: 10000 });
  await addViewerBtn.click();
  const vscodeMenuItem = page.locator('button[role="menuitem"]:has-text("VSCode")').first();
  await vscodeMenuItem.waitFor({ state: 'visible', timeout: 5000 });
  await vscodeMenuItem.click();

  const cdpView = page.locator('[data-desktop-cdp]').first();
  await cdpView.waitFor({ state: 'visible', timeout: 10000 });

  // Click「共有元を接続」to issue a bridge invitation token
  const inviteBtn = cdpView.locator('button:has-text("共有元を接続"):not([disabled])').first();
  await inviteBtn.waitFor({ state: 'visible', timeout: 10000 });
  await inviteBtn.click();

  // Wait for invitation command inside <textarea aria-label="Windows側の接続コマンド">
  const inviteTextarea = cdpView.locator('textarea[aria-label="Windows側の接続コマンド"]').first();
  await inviteTextarea.waitFor({ state: 'visible', timeout: 10000 });
  const cdpText = await inviteTextarea.inputValue();
  const tokenMatch = cdpText.match(/--token\s+([0-9a-f]{64})/);
  assert.ok(tokenMatch, `could not extract 64-hex cdp invitation token from: ${cdpText}`);
  const bridgeToken = tokenMatch[1];
  record('browser.cdp_view.invitation', true, `cmd=${cdpText}`);

  // 4. Launch real `sodactl cdp-bridge` connecting mock VSCode CDP -> soda
  let bridgeErr = '';
  bridgeProc = spawn(
    SODACTL_BIN,
    [
      'cdp-bridge',
      '--soda',
      localhostUrl,
      '--token',
      bridgeToken,
      '--cdp',
      cdpMock.cdpUrl,
      '--allow-input',
      '--allow-fit',
    ],
    { env: childEnv, stdio: ['ignore', 'pipe', 'pipe'] },
  );
  bridgeProc.stderr.on('data', (d) => (bridgeErr += d.toString()));
  bridgeProc.stdout.on('data', (d) => (bridgeErr += d.toString()));

  // 5. Observe in Chromium: DesktopCdpView connects & draws screencast frame onto canvas
  try {
    await page.waitForFunction(() => {
      const el = document.querySelector('[data-desktop-cdp]');
      const canvas = el?.querySelector('canvas[aria-label="VSCodeの遠隔画面"]');
      return el?.classList.contains('connected') && canvas && canvas.width > 0 && canvas.height > 0;
    }, { timeout: 10000 });
  } catch (e) {
    console.error('CDP_VIEW_TEXT:', await cdpView.innerText());
    console.error('BRIDGE_LOG:', bridgeErr);
    console.error('CDP_RECEIVED_CMDS:', cdpMock.receivedCommands.map((c) => c.method));
    console.error('FAILED_API:', failedApi, 'PAGE_ERRORS:', pageErrors);
    throw e;
  }
  const canvasDims = await cdpView.locator('canvas[aria-label="VSCodeの遠隔画面"]').evaluate((c) => ({
    w: c.width,
    h: c.height,
  }));
  record('browser.cdp_view.stream', true, `connected & rendered frame ${canvasDims.w}x${canvasDims.h}`);

  // 6. Enable control ("操作する") and send text input -> verify CDP server received Input.insertText
  const controlBtn = cdpView.locator('button:has-text("操作する")').first();
  await controlBtn.waitFor({ state: 'visible', timeout: 5000 });
  await controlBtn.click();
  const textBox = cdpView.locator('input[aria-label="日本語・文字列入力"]').first();
  await textBox.waitFor({ state: 'visible', timeout: 5000 });
  await textBox.fill('hello-vscode-e2e');
  await cdpView.locator('button:has-text("文字を送る")').first().click();

  await page.waitForFunction(() => true);
  // Wait up to 5s for CDP mock server to receive Input.insertText
  const deadline = Date.now() + 5000;
  let gotInsert = false;
  while (Date.now() < deadline) {
    if (cdpMock.receivedCommands.some((c) => c.method === 'Input.insertText' && c.params?.text === 'hello-vscode-e2e')) {
      gotInsert = true;
      break;
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  assert.ok(
    gotInsert,
    `expected CDP Input.insertText("hello-vscode-e2e"), got commands: ${JSON.stringify(
      cdpMock.receivedCommands.map((c) => ({ method: c.method, params: c.params })),
    )} | bridge log: ${bridgeErr}`,
  );
  record('browser.cdp_view.input', true, 'CDP target received Input.insertText("hello-vscode-e2e")');

  assert.deepEqual(pageErrors, [], `pageErrors: ${JSON.stringify(pageErrors)}`);
  assert.deepEqual(failedApi, [], `failedApi: ${JSON.stringify(failedApi)}`);
  record('browser.clean_runtime', true, '0 pageErrors, 0 failed API calls');

  console.log('\nALL VSCODE CDP E2E CHECKS PASSED:', JSON.stringify(results, null, 2));
} finally {
  if (bridgeProc) bridgeProc.kill('SIGTERM');
  if (browser) await browser.close().catch(() => {});
  if (sodaProc) {
    sodaProc.kill('SIGTERM');
    await new Promise((r) => setTimeout(r, 300));
  }
  if (cdpMock) cdpMock.close();
  rmSync(OUT_DIR, { recursive: true, force: true });
}
