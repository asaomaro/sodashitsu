#!/usr/bin/env node
/**
 * Real Windows 11 Chrome & Edge E2E orchestrator for T13.01.windows.
 * Starts isolated release `soda` + real PTY + per-run authenticated local control HTTP API,
 * verifies unauthenticated 401 on clipboard-image & dropped-file, and runs Windows-native
 * `node.exe` (`scripts/win_cdp_media_driver.mjs`) driving real `chrome.exe` & `msedge.exe`.
 */
import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { execFileSync, spawn } from 'node:child_process';
import {
  mkdtempSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  existsSync,
  rmSync,
  statSync,
} from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { deflateSync } from 'node:zlib';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const BIN_DIR = process.env.SODA_TEST_FIXED_BIN_DIR || join(ROOT, 'target/release');
const SODA_BIN = process.env.SODA_BIN || join(BIN_DIR, 'soda');
const WIN_NODE = '/mnt/c/Program Files/nodejs/node.exe';
const WIN_CHROME_WSL = '/mnt/c/Program Files/Google/Chrome/Application/chrome.exe';
const WIN_EDGE_WSL = '/mnt/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
const WIN_CHROME_EXE = 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe';
const WIN_EDGE_EXE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';

for (const p of [SODA_BIN, WIN_NODE, WIN_CHROME_WSL, WIN_EDGE_WSL]) {
  assert.ok(existsSync(p), `required binary not found: ${p}`);
}

process.umask(0o077);
const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-win-browser-media-'));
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
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([t, data])), 0);
  return Buffer.concat([len, t, data, crc]);
}
function makeSolidPng(width, height, r, g, b, a = 255) {
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const stride = 1 + width * 4;
  const raw = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    raw[y * stride] = 0;
    for (let x = 0; x < width; x++) {
      const o = y * stride + 1 + x * 4;
      raw[o] = r; raw[o + 1] = g; raw[o + 2] = b; raw[o + 3] = a;
    }
  }
  return Buffer.concat([sig, pngChunk('IHDR', ihdr), pngChunk('IDAT', deflateSync(raw)), pngChunk('IEND', Buffer.alloc(0))]);
}

function listFilesRecursive(dir) {
  if (!existsSync(dir)) return [];
  const out = [];
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) out.push(...listFilesRecursive(full));
    else out.push(full);
  }
  return out;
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

function startSoda() {
  return new Promise((resolvePromise, reject) => {
    const proc = spawn(SODA_BIN, ['serve', '--state-dir', SODA_STATE, '--listen', '127.0.0.1:0'], {
      env: childEnv,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let url = '', token = '', stdoutBuf = '', stderrBuf = '';
    const parse = text => {
      for (const line of text.split(/\r?\n/)) {
        const s = line.trim();
        if (s.startsWith('{')) {
          try {
            const obj = JSON.parse(s);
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
      if (url && token) { clearTimeout(timer); resolvePromise({ proc, url, token }); }
    };
    proc.stdout.on('data', c => { stdoutBuf += c.toString('utf8'); parse(stdoutBuf); check(); });
    proc.stderr.on('data', c => { stderrBuf += c.toString('utf8'); parse(stderrBuf); check(); });
    proc.on('exit', code => {
      if (!url || !token) { clearTimeout(timer); reject(new Error(`soda exited (${code})`)); }
    });
  });
}

async function apiJson(url, path, { method = 'GET', body, cookie } = {}) {
  const headers = {};
  if (cookie) headers.Cookie = cookie;
  if (body !== undefined) headers['Content-Type'] = 'application/json';
  const res = await fetch(`${url}${path}`, {
    method, headers, body: body !== undefined ? JSON.stringify(body) : undefined,
  });
  const text = await res.text();
  let json = null;
  try { json = text ? JSON.parse(text) : null; } catch {}
  return { status: res.status, json, text, setCookie: res.headers.get('set-cookie') };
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
        pane_id: paneId, run_id: runId, data_base64: Buffer.from(text, 'utf8').toString('base64url'),
      });
      assert.ok(!res.error, `pane_input failed: ${JSON.stringify(res)}`);
    },
    close() { ws.close(); },
  };
}

async function main() {
  const { proc, url, token } = await startSoda();
  let wsClient;
  let ctrlServer;
  try {
    // 1. Unauthenticated 401 checks
    const dummyId = randomUUID();
    const unauthClip = await apiJson(url, `/api/v1/panes/${dummyId}/clipboard-image`, { method: 'POST', body: {} });
    assert.equal(unauthClip.status, 401, `expected 401 for unauth clipboard-image, got ${unauthClip.status}`);
    const unauthDrop = await apiJson(url, `/api/v1/panes/${dummyId}/dropped-file`, { method: 'POST', body: {} });
    assert.equal(unauthDrop.status, 401, `expected 401 for unauth dropped-file, got ${unauthDrop.status}`);

    // 2. Auth + workspace + bash PTY
    const loginRes = await apiJson(url, '/api/v1/login', { method: 'POST', body: { token } });
    assert.equal(loginRes.status, 200, `login failed: ${loginRes.status}`);
    const cookie = loginRes.setCookie.split(';')[0];

    const wsRes = await apiJson(url, '/api/v1/workspaces', {
      method: 'POST', cookie, body: { cwd: WORK_DIR, shell: '/bin/bash' },
    });
    assert.ok(wsRes.status === 200 || wsRes.status === 201, `workspace create failed: ${wsRes.status}`);
    const paneId = wsRes.json.pane_id;
    const stRes = await apiJson(url, `/api/v1/panes/${paneId}/status`, { cookie });
    const runId = stRes.json.run_id;
    assert.ok(paneId && runId, 'missing paneId/runId');

    wsClient = await openWs(url, cookie);
    const sendPty = text => wsClient.input(paneId, runId, text);

    const readyFile = join(WORK_DIR, 'pty-ready.txt');
    await sendPty(`touch '${readyFile}'\n`);
    await until(() => existsSync(readyFile), 10000, 'PTY ready');

    const redPng = makeSolidPng(24, 24, 240, 20, 20);
    const greenPng = makeSolidPng(24, 24, 20, 220, 40);
    const clipPngB64 = makeSolidPng(8, 8, 255, 128, 0).toString('base64');
    const droppedDir = join(SODA_STATE, 'dropped-files');
    const clipDir = join(SODA_STATE, 'clipboard-images');

    async function waitCapture(captureName, predicate, label) {
      const capturePath = join(WORK_DIR, captureName);
      let lastNl = 0;
      const val = await until(async () => {
        if (existsSync(capturePath)) {
          const text = readFileSync(capturePath, 'utf8');
          const res = predicate(text);
          if (res) return res;
        }
        const now = Date.now();
        if (now - lastNl >= 250) {
          lastNl = now;
          await sendPty('\n');
        }
        return '';
      }, 15000, label);
      await sendPty('\x03\n');
      return val;
    }

    // 3. Per-run authenticated local control HTTP server for Windows CDP driver
    const secret = randomBytes(24).toString('hex');
    ctrlServer = createServer(async (req, res) => {
      if (req.headers['x-soda-win-secret'] !== secret) {
        res.writeHead(401); res.end('unauthorized'); return;
      }
      const chunks = [];
      for await (const c of req) chunks.push(c);
      const body = chunks.length ? JSON.parse(Buffer.concat(chunks).toString('utf8')) : {};
      try {
        if (req.url === '/emit-osc1337') {
          await sendPty(`printf '\\033[2J\\033[1;1H\\033]1337;File=inline=1;size=${redPng.length};width=4;height=2;preserveAspectRatio=0:${redPng.toString('base64')}\\007\\033[4;1H'\n`);
        } else if (req.url === '/emit-kitty') {
          await sendPty(`printf '\\033[2J\\033[1;1H\\033_Ga=T,f=100,c=4,r=2;${greenPng.toString('base64')}\\033\\\\\\033[4;1H'\n`);
        } else if (req.url === '/emit-sixel') {
          await sendPty(`printf '\\033[2J\\033[1;1H\\033Pq"1;1;24;12#0;2;0;0;100#0!24~-#0!24~\\033\\\\\\033[4;1H'\n`);
        } else if (req.url === '/start-capture') {
          await sendPty(`cat > '${join(WORK_DIR, body.name)}'\n`);
        } else if (req.url === '/wait-dropped') {
          await until(() => listFilesRecursive(droppedDir).length >= body.minFiles, 15000, 'dropped-files saved');
          await waitCapture(
            body.capture,
            t => {
              if (body.expect) return body.expect.every(s => t.includes(s)) ? t.trim() : '';
              if (body.expectOrder) {
                const i1 = t.indexOf(body.expectOrder[0]);
                const i2 = t.indexOf(body.expectOrder[1]);
                return i1 >= 0 && i2 > i1 ? t.trim() : '';
              }
              return '';
            },
            'dropped path in PTY',
          );
        } else if (req.url === '/wait-clip') {
          await until(() => listFilesRecursive(clipDir).length >= 1, 15000, 'clipboard-images saved');
          await waitCapture(
            body.capture,
            t => (t.includes('clipboard-images') && t.includes('.png') ? t.trim() : ''),
            'clipboard path in PTY',
          );
        } else if (req.url === '/verify-final-pty') {
          const f = join(WORK_DIR, body.marker);
          await sendPty(`touch '${f}'\n`);
          await until(() => existsSync(f), 10000, `final PTY ${body.marker}`);
        } else {
          res.writeHead(404); res.end('unknown'); return;
        }
        res.writeHead(200, { 'Content-Type': 'application/json' });
        res.end(JSON.stringify({ ok: true }));
      } catch (err) {
        res.writeHead(500, { 'Content-Type': 'text/plain' });
        res.end(String(err.stack || err));
      }
    });
    await new Promise(resolve => ctrlServer.listen(0, '127.0.0.1', resolve));
    const ctrlUrl = `http://127.0.0.1:${ctrlServer.address().port}`;

    // 4. Run Windows-native node.exe CDP driver (stdin closed so Windows process never hangs)
    const winDriverPath = execFileSync('wslpath', ['-w', join(ROOT, 'scripts/win_cdp_media_driver.mjs')], {
      encoding: 'utf8',
    }).trim();
    const out = await new Promise((resolve, reject) => {
      const child = spawn(
        WIN_NODE,
        [winDriverPath, url, token, ctrlUrl, secret, WIN_CHROME_EXE, WIN_EDGE_EXE, clipPngB64],
        { stdio: ['ignore', 'pipe', 'pipe'] },
      );
      let stdout = '', stderr = '';
      child.stdout.on('data', c => { stdout += c.toString('utf8'); });
      child.stderr.on('data', c => { stderr += c.toString('utf8'); });
      const timer = setTimeout(() => {
        child.kill('SIGKILL');
        reject(new Error(`Windows CDP driver timeout\nstdout=${stdout}\nstderr=${stderr}`));
      }, 90000);
      child.on('exit', code => {
        clearTimeout(timer);
        if (code === 0) resolve(stdout.trim());
        else reject(new Error(`Windows CDP driver exited ${code}\nstdout=${stdout}\nstderr=${stderr}`));
      });
    });

    const summary = JSON.parse(out.split(/\r?\n/).pop());
    assert.ok(summary.ok, out);
    console.log(
      `PASS: Windows 11 Chrome & Edge media/files/clipboard E2E ` +
        `(unauth=401x2, chrome[Win32]: osc1337=${summary.chrome.redPx}px kitty=${summary.chrome.greenPx}px sixel=${summary.chrome.bluePx}px dropSingle=ok dropMulti=ordered clipPng=ok, ` +
        `edge[Win32]: osc1337=${summary.edge.redPx}px, pageErrors=0, legacy=0)`,
    );
  } finally {
    if (ctrlServer) ctrlServer.close();
    if (wsClient) wsClient.close();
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
