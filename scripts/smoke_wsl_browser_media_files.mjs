#!/usr/bin/env node
/**
 * Real WSL2 Chromium E2E verification for T13.01.more-linux:
 * - Requires real WSL_INTEROP or WSL_DISTRO_NAME
 * - Isolated release `soda` (umask 077, 0700 state/HOME/XDG_*, SODA_* stripped) + real PTY + adopted Vue in Chromium
 * - Unauthenticated POST /api/v1/panes/<id>/clipboard-image -> 401 and POST /api/v1/panes/<id>/dropped-file -> 401
 * - Inline images 3 protocols rendered with real non-background pixels:
 *   1. OSC 1337 iTerm2 PNG (red)
 *   2. Kitty f=100 PNG (green)
 *   3. Sixel #0;2;0;0;100 (blue)
 * - File drop on `.terminal-pane` (single + multi 2 files) -> saved in `state/dropped-files/` + ordered quoted paths in real PTY
 * - Clipboard PNG paste on focused `.xterm-helper-textarea` -> saved in `state/clipboard-images/` + path in real PTY
 * - IME composition (`compositionstart`/`compositionupdate`/`compositionend` "日本語入力") -> UTF-8 arrives in real PTY
 * - Terminal text selection -> non-empty selected text + pageErrors===0 + legacyCount===0 + real PTY continues
 */
import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { spawn } from 'node:child_process';
import {
  mkdtempSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  existsSync,
  rmSync,
  statSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { deflateSync } from 'node:zlib';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const require = createRequire(join(ROOT, 'web/package.json'));
const { chromium } = require('@playwright/test');

assert.ok(
  process.env.WSL_INTEROP || process.env.WSL_DISTRO_NAME,
  'WSL_INTEROP or WSL_DISTRO_NAME must be set (real WSL2 environment required)',
);

const BIN_DIR = process.env.SODA_TEST_FIXED_BIN_DIR || join(ROOT, 'target/release');
const SODA_BIN = process.env.SODA_BIN || join(BIN_DIR, 'soda');
assert.ok(existsSync(SODA_BIN), `soda binary not found at ${SODA_BIN}`);

process.umask(0o077);
const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-wsl-browser-media-'));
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

// Minimal valid solid RGBA PNG generator (no external deps)
function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c ^= buf[i];
    for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
  }
  return (c ^ 0xffffffff) >>> 0;
}
function pngChunk(type, data) {
  const t = Buffer.from(type, 'ascii');
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const crcBuf = Buffer.concat([t, data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(crcBuf), 0);
  return Buffer.concat([len, t, data, crc]);
}
function makeSolidPng(width, height, r, g, b, a = 255) {
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  const stride = 1 + width * 4;
  const raw = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    raw[y * stride] = 0;
    for (let x = 0; x < width; x++) {
      const o = y * stride + 1 + x * 4;
      raw[o] = r;
      raw[o + 1] = g;
      raw[o + 2] = b;
      raw[o + 3] = a;
    }
  }
  return Buffer.concat([
    sig,
    pngChunk('IHDR', ihdr),
    pngChunk('IDAT', deflateSync(raw)),
    pngChunk('IEND', Buffer.alloc(0)),
  ]);
}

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
    const timer = setTimeout(() => {
      proc.kill('SIGKILL');
      reject(new Error(`soda startup timeout\nstdout=${stdoutBuf}\nstderr=${stderrBuf}`));
    }, 15000);
    const check = () => {
      if (url && token) {
        clearTimeout(timer);
        resolvePromise({ proc, url, token });
      }
    };
    proc.stdout.on('data', chunk => {
      stdoutBuf += chunk.toString('utf8');
      parse(stdoutBuf);
      check();
    });
    proc.stderr.on('data', chunk => {
      stderrBuf += chunk.toString('utf8');
      parse(stderrBuf);
      check();
    });
    proc.on('exit', code => {
      if (!url || !token) {
        clearTimeout(timer);
        reject(new Error(`soda exited early (${code})\nstdout=${stdoutBuf}\nstderr=${stderrBuf}`));
      }
    });
  });
}

async function until(fn, timeoutMs = 15000, label = 'condition') {
  const deadline = Date.now() + timeoutMs;
  let lastErr;
  while (Date.now() < deadline) {
    try {
      const val = await fn();
      if (val) return val;
    } catch (e) {
      lastErr = e;
    }
    await new Promise(r => setTimeout(r, 50));
  }
  throw new Error(`timeout waiting for ${label}${lastErr ? `: ${lastErr}` : ''}`);
}

async function apiJson(url, path, { method = 'GET', body, cookie } = {}) {
  const headers = {};
  if (cookie) headers.Cookie = cookie;
  if (body !== undefined) headers['Content-Type'] = 'application/json';
  const res = await fetch(`${url}${path}`, {
    method,
    headers,
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
  const text = await res.text();
  let json = null;
  try {
    json = text ? JSON.parse(text) : null;
  } catch {}
  return { status: res.status, json, text, setCookie: res.headers.get('set-cookie') };
}

async function countColorPixels(page, paneEl, color) {
  const shot = await paneEl.screenshot({ type: 'png' });
  const b64 = shot.toString('base64');
  return await page.evaluate(
    async ({ b64Data, targetColor }) => {
      const bin = atob(b64Data);
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      const bmp = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
      const canvas = document.createElement('canvas');
      canvas.width = bmp.width;
      canvas.height = bmp.height;
      const ctx = canvas.getContext('2d');
      ctx.drawImage(bmp, 0, 0);
      const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      let count = 0;
      for (let i = 0; i < data.length; i += 4) {
        const r = data[i];
        const g = data[i + 1];
        const b = data[i + 2];
        if (targetColor === 'red' && r > 180 && g < 80 && b < 80) count++;
        else if (targetColor === 'green' && g > 170 && r < 80 && b < 90) count++;
        else if (targetColor === 'blue' && b > 180 && r < 80 && g < 80) count++;
      }
      return count;
    },
    { b64Data: b64, targetColor: color },
  );
}

async function openWs(url, cookie) {
  const ws = new WebSocket(url.replace(/^http/, 'ws') + '/api/v1/ws', {
    protocols: ['soda.v1'],
    headers: { Cookie: cookie, Origin: url },
  });
  await new Promise((res, rej) => {
    const t = setTimeout(() => rej(new Error('WS open timeout')), 10000);
    ws.addEventListener('open', () => { clearTimeout(t); res(); });
    ws.addEventListener('error', e => { clearTimeout(t); rej(new Error(String(e.message || e))); });
  });
  let nextId = 1;
  const pending = new Map();
  ws.addEventListener('message', ev => {
    const msg = JSON.parse(typeof ev.data === 'string' ? ev.data : ev.data.toString());
    if (msg.id && pending.has(msg.id)) {
      const { resolve } = pending.get(msg.id);
      pending.delete(msg.id);
      resolve(msg);
    }
  });
  return {
    ws,
    request(method, params) {
      const id = nextId++;
      return new Promise((res, rej) => {
        const t = setTimeout(() => { pending.delete(id); rej(new Error(`WS ${method} timeout`)); }, 10000);
        pending.set(id, { resolve: m => { clearTimeout(t); res(m); } });
        ws.send(JSON.stringify({ id, method, params }));
      });
    },
    async input(paneId, runId, text) {
      const res = await this.request('pane_input', {
        pane_id: paneId,
        run_id: runId,
        data_base64: Buffer.from(text, 'utf8').toString('base64url'),
      });
      assert.ok(!res.error, `pane_input failed: ${JSON.stringify(res)}`);
    },
    close() { ws.close(); },
  };
}

function listFilesRecursive(dir) {
  if (!existsSync(dir)) return [];
  const out = [];
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) out.push(...listFilesRecursive(full));
    else out.push(full);
  }
  return out;
}

async function main() {
  const { proc, url, token } = await startSoda();
  let browser;
  let wsClient;
  try {
    // 1. Unauthenticated 401 checks
    const dummyId = randomUUID();
    const unauthClip = await apiJson(url, `/api/v1/panes/${dummyId}/clipboard-image`, {
      method: 'POST',
      body: {},
    });
    assert.equal(unauthClip.status, 401, `expected 401 for unauth clipboard-image, got ${unauthClip.status}`);
    const unauthDrop = await apiJson(url, `/api/v1/panes/${dummyId}/dropped-file`, {
      method: 'POST',
      body: {},
    });
    assert.equal(unauthDrop.status, 401, `expected 401 for unauth dropped-file, got ${unauthDrop.status}`);

    // Authenticate API client and create workspace + bash PTY in WORK_DIR
    const loginRes = await apiJson(url, '/api/v1/login', {
      method: 'POST',
      body: { token },
    });
    assert.equal(loginRes.status, 200, `login failed: ${loginRes.status}`);
    const cookie = loginRes.setCookie.split(';')[0];

    const wsRes = await apiJson(url, '/api/v1/workspaces', {
      method: 'POST',
      cookie,
      body: { cwd: WORK_DIR, shell: '/bin/bash' },
    });
    assert.ok(wsRes.status === 200 || wsRes.status === 201, `workspace create failed: ${wsRes.status} ${wsRes.text}`);
    const paneId = wsRes.json.pane_id;
    assert.ok(paneId, `missing pane_id in ${wsRes.text}`);
    const stRes = await apiJson(url, `/api/v1/panes/${paneId}/status`, { cookie });
    assert.equal(stRes.status, 200, `pane status failed: ${stRes.status}`);
    const runId = stRes.json.run_id;
    assert.ok(runId, `missing run_id in ${stRes.text}`);

    wsClient = await openWs(url, cookie);
    const sendPtyInput = (_u, _c, pid, text) => wsClient.input(pid, runId, text);

    // 2. Launch Chromium and login to adopted Vue
    browser = await chromium.launch({ headless: true });
    const context = await browser.newContext({ viewport: { width: 1280, height: 860 } });
    const page = await context.newPage();

    const pageErrors = [];
    let legacyCount = 0;
    page.on('pageerror', err => pageErrors.push(String(err)));
    page.on('request', req => {
      const u = req.url();
      if (u.includes('/legacy') || u.includes('legacy-')) legacyCount++;
    });

    await page.goto(url, { waitUntil: 'domcontentloaded' });
    await page.locator('input[type="password"]').fill(token);
    await page.locator('button[type="submit"]').click();

    // Dismiss first-run welcome modal ("スキップ") if shown
    await until(async () => {
      const skip = page.getByRole('button', { name: 'スキップ' });
      if (await skip.isVisible().catch(() => false)) {
        await skip.click();
        return false;
      }
      return await page.locator('.terminal-pane').first().isVisible().catch(() => false);
    }, 15000, 'terminal pane visible');

    const paneEl = page.locator('.terminal-pane').first();
    const textarea = paneEl.locator('textarea.xterm-helper-textarea');
    await textarea.waitFor({ state: 'attached', timeout: 10000 });

    // Wait for bash PTY ready
    const readyFile = join(WORK_DIR, 'pty-ready.txt');
    await sendPtyInput(url, cookie, paneId, `touch '${readyFile}'\n`);
    await until(() => existsSync(readyFile), 10000, 'PTY ready');

    // 3. Inline images 3 protocols: OSC 1337 PNG (red), Kitty f=100 PNG (green), Sixel (blue)
    const redPng = makeSolidPng(24, 24, 240, 20, 20);
    const redPngB64 = redPng.toString('base64');
    await sendPtyInput(
      url,
      cookie,
      paneId,
      `printf '\\033[2J\\033[1;1H\\033]1337;File=inline=1;size=${redPng.length};width=4;height=2;preserveAspectRatio=0:${redPngB64}\\007\\033[4;1H'\n`,
    );
    const redPx = await until(async () => {
      const n = await countColorPixels(page, paneEl, 'red');
      return n >= 30 ? n : 0;
    }, 15000, 'OSC 1337 red PNG pixels');

    const greenPngB64 = makeSolidPng(24, 24, 20, 220, 40).toString('base64');
    await sendPtyInput(
      url,
      cookie,
      paneId,
      `printf '\\033[2J\\033[1;1H\\033_Ga=T,f=100,c=4,r=2;${greenPngB64}\\033\\\\\\033[4;1H'\n`,
    );
    const greenPx = await until(async () => {
      const n = await countColorPixels(page, paneEl, 'green');
      return n >= 30 ? n : 0;
    }, 15000, 'Kitty f=100 green PNG pixels');

    // Sixel solid blue (#0;2;0;0;100) 24x12 pixels
    const sixelBlue = '\\033Pq"1;1;24;12#0;2;0;0;100#0!24~-#0!24~\\033\\\\';
    await sendPtyInput(url, cookie, paneId, `printf '\\033[2J\\033[1;1H${sixelBlue}\\033[4;1H'\n`);
    const bluePx = await until(async () => {
      const n = await countColorPixels(page, paneEl, 'blue');
      return n >= 30 ? n : 0;
    }, 15000, 'Sixel blue pixels');

    async function waitPtyCapture(captureFile, predicate, label) {
      let lastNl = 0;
      const val = await until(async () => {
        if (existsSync(captureFile)) {
          const text = readFileSync(captureFile, 'utf8');
          const res = predicate(text);
          if (res) return res;
        }
        const now = Date.now();
        if (now - lastNl >= 250) {
          lastNl = now;
          await sendPtyInput(url, cookie, paneId, '\n');
        }
        return '';
      }, 12000, label);
      await sendPtyInput(url, cookie, paneId, '\x03\n');
      return val;
    }

    // 4. File drop on `.terminal-pane` (single + multi 2 files)
    const droppedDir = join(SODA_STATE, 'dropped-files');
    const singleCapture = join(WORK_DIR, 'drop-single.txt');
    await sendPtyInput(url, cookie, paneId, `cat > '${singleCapture}'\n`);
    await page.evaluate(() => {
      const pane = document.querySelector('.terminal-pane');
      const dt = new DataTransfer();
      dt.items.add(new File(['hello-wsl-single\n'], 'wsl-single.txt', { type: 'text/plain' }));
      pane.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }));
    });
    await until(() => listFilesRecursive(droppedDir).length >= 1, 10000, 'single dropped file saved');
    const singleLine = await waitPtyCapture(
      singleCapture,
      t => (t.includes('dropped-files') && t.includes('wsl-single.txt') ? t.trim() : ''),
      'single dropped file path pasted into PTY',
    );

    const multiCapture = join(WORK_DIR, 'drop-multi.txt');
    await sendPtyInput(url, cookie, paneId, `cat > '${multiCapture}'\n`);
    await page.evaluate(() => {
      const pane = document.querySelector('.terminal-pane');
      const dt = new DataTransfer();
      dt.items.add(new File(['multi-one\n'], 'wsl-multi-1.txt', { type: 'text/plain' }));
      dt.items.add(new File(['multi-two\n'], 'wsl-multi-2.txt', { type: 'text/plain' }));
      pane.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }));
    });
    await until(() => listFilesRecursive(droppedDir).length >= 3, 10000, 'multi dropped files saved');
    const multiLine = await waitPtyCapture(
      multiCapture,
      t => {
        const i1 = t.indexOf('wsl-multi-1.txt');
        const i2 = t.indexOf('wsl-multi-2.txt');
        return i1 >= 0 && i2 > i1 ? t.trim() : '';
      },
      'ordered multi dropped file paths pasted into PTY',
    );

    // 5. Clipboard PNG image paste on focused `.xterm-helper-textarea`
    const clipDir = join(SODA_STATE, 'clipboard-images');
    const clipCapture = join(WORK_DIR, 'clip-paste.txt');
    await sendPtyInput(url, cookie, paneId, `cat > '${clipCapture}'\n`);
    const clipPngB64 = makeSolidPng(8, 8, 255, 128, 0).toString('base64');
    await page.evaluate(b64 => {
      const ta = document.querySelector('.terminal-pane textarea.xterm-helper-textarea');
      ta.focus();
      if (document.activeElement !== ta) throw new Error('textarea did not receive focus');
      const bin = atob(b64);
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      const dt = new DataTransfer();
      dt.items.add(new File([bytes], 'wsl-clip.png', { type: 'image/png' }));
      ta.dispatchEvent(new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: dt }));
    }, clipPngB64);
    await until(() => listFilesRecursive(clipDir).length >= 1, 10000, 'clipboard image saved');
    const clipLine = await waitPtyCapture(
      clipCapture,
      t => (t.includes('clipboard-images') && t.includes('.png') ? t.trim() : ''),
      'clipboard image path pasted into PTY',
    );

    // 6. IME composition ("日本語入力") -> arrives in real PTY
    const imeCapture = join(WORK_DIR, 'ime-capture.txt');
    await sendPtyInput(url, cookie, paneId, `cat > '${imeCapture}'\n`);
    await page.evaluate(() => {
      const ta = document.querySelector('.terminal-pane textarea.xterm-helper-textarea');
      ta.focus();
      ta.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true, cancelable: true, data: '' }));
      ta.value = '日本語';
      ta.dispatchEvent(new CompositionEvent('compositionupdate', { bubbles: true, cancelable: true, data: '日本語' }));
      ta.value = '日本語入力';
      ta.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, cancelable: true, data: '日本語入力' }));
    });
    const imeLine = await waitPtyCapture(
      imeCapture,
      t => (t.includes('日本語入力') ? t.trim() : ''),
      'IME Japanese text in real PTY',
    );

    // 7. Terminal text selection -> condition-wait until printed marker is selected & copied
    const selectReadyFile = join(WORK_DIR, 'select-ready.txt');
    await sendPtyInput(
      url,
      cookie,
      paneId,
      `printf '\\033[2J\\033[1;1HWSL_SELECT_TARGET_12345\\n' && touch '${selectReadyFile}'\n`,
    );
    await until(() => existsSync(selectReadyFile), 10000, 'selection marker emitted');
    const screenBox = await paneEl.locator('.xterm-screen').boundingBox();
    assert.ok(screenBox && screenBox.width > 100 && screenBox.height > 100, 'xterm-screen bounding box');
    const selectedText = await until(async () => {
      await page.mouse.move(screenBox.x + 2, screenBox.y + 6);
      await page.mouse.down();
      await page.mouse.move(screenBox.x + Math.min(360, screenBox.width - 8), screenBox.y + 60, { steps: 8 });
      await page.mouse.up();
      const txt = await page.evaluate(() => {
        let copied = '';
        const onCopy = ev => {
          copied = ev.clipboardData?.getData('text/plain') || '';
          ev.preventDefault();
        };
        document.addEventListener('copy', onCopy, { once: true });
        document.execCommand('copy');
        const winSel = window.getSelection()?.toString() || '';
        return (copied || winSel).trim();
      });
      return txt.includes('WSL_SELECT_TARGET_12345') ? txt : '';
    }, 10000, 'terminal selection containing WSL_SELECT_TARGET_12345');

    // Final PTY liveness proof + zero errors/legacy
    const finalFile = join(WORK_DIR, 'wsl-media-final-ok.txt');
    await sendPtyInput(url, cookie, paneId, `touch '${finalFile}'\n`);
    await until(() => existsSync(finalFile), 10000, 'final PTY command');
    assert.equal(pageErrors.length, 0, `unexpected pageErrors: ${pageErrors.join('; ')}`);
    assert.equal(legacyCount, 0, `unexpected legacy requests: ${legacyCount}`);

    console.log(
      `PASS: WSL2 browser media/files/IME/selection E2E ` +
        `(unauth=401x2, osc1337=${redPx}px, kitty=${greenPx}px, sixel=${bluePx}px, ` +
        `dropSingle=ok, dropMulti=ordered, clipPng=ok, ime=${JSON.stringify(imeLine)}, ` +
        `selected=${JSON.stringify(selectedText.slice(0, 40))}, pageErrors=0, legacy=0)`,
    );
  } finally {
    if (wsClient) wsClient.close();
    if (browser) await browser.close().catch(() => {});
    proc.kill('SIGTERM');
    await new Promise(r => setTimeout(r, 200));
    if (proc.exitCode === null) proc.kill('SIGKILL');
    rmSync(OUT_DIR, { recursive: true, force: true });
  }
}

main().catch(err => {
  console.error(err);
  process.exit(1);
});
