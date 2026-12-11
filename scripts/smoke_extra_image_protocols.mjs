#!/usr/bin/env node
/**
 * Formal E2E smoke for T13.01.extra-protocols:
 * - Isolated release soda + real PTY + WS (inline_images: true) + real Chromium (adopted Vue)
 * - Unauthenticated POST /api/v1/workspaces -> 401
 * - Kitty f=100 chunked PNG (auto-sized), f=24 RGB + C=1 (multi-row cursor invariance),
 *   a=t / a=p / a=d (lowercase d=i retains stored, uppercase d=I frees stored),
 *   a=q (OK and t=f ENOTSUP via real PTY response), rejected t=f recovery
 * - Sixel omitted raster + VT340 default palette, 2-param "2;1 raster, rejected #256 recovery
 * - Adopted Vue in real Chromium: Sixel rendering (non-empty red-channel pixels on xterm canvas)
 *   + real PTY echo (WS framereceived + execution proof file), pageErrors=0, legacy=0
 */
import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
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
assert.ok(existsSync(SODA_BIN), `soda binary not found at ${SODA_BIN}`);

process.umask(0o077);
const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-extra-img-proto-smoke-'));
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

const b64UrlNoPad = s => Buffer.from(s, 'utf8').toString('base64url');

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
    proc.stdout.on('data', chunk => {
      stdoutBuf += chunk.toString('utf8');
      parse(stdoutBuf);
      if (url && token) {
        clearTimeout(timer);
        resolvePromise({ proc, url, token });
      }
    });
    proc.stderr.on('data', chunk => {
      stderrBuf += chunk.toString('utf8');
      parse(stderrBuf);
      if (url && token) {
        clearTimeout(timer);
        resolvePromise({ proc, url, token });
      }
    });
    proc.on('exit', code => {
      clearTimeout(timer);
      if (!url || !token) {
        reject(new Error(`soda exited early (${code})\nstdout=${stdoutBuf}\nstderr=${stderrBuf}`));
      }
    });
  });
}

async function waitForFile(filePath, timeoutMs = 15000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (existsSync(filePath)) return readFileSync(filePath, 'utf8');
    await new Promise(r => setTimeout(r, 50));
  }
  throw new Error(`timeout waiting for file ${filePath}`);
}

class SodaWsClient {
  constructor(url, sessionCookie) {
    this.wsUrl = url.replace(/^http/, 'ws') + '/api/v1/ws';
    this.origin = url;
    this.cookie = `soda_rust_session=${sessionCookie}`;
    this.nextId = 1;
    this.pending = new Map();
    this.commits = [];
    this.commitWaiters = [];
    this.curRowsText = '';
  }

  async connect() {
    this.ws = new WebSocket(this.wsUrl, {
      protocols: ['soda.v1'],
      headers: { Cookie: this.cookie, Origin: this.origin },
    });
    await new Promise((resolvePromise, reject) => {
      const t = setTimeout(() => reject(new Error('WS connect timeout')), 10000);
      this.ws.addEventListener('open', () => {
        clearTimeout(t);
        resolvePromise();
      });
      this.ws.addEventListener('error', err => {
        clearTimeout(t);
        reject(new Error(`WS error: ${err.message || err}`));
      });
    });
    this.ws.addEventListener('message', ev => {
      const msg = JSON.parse(typeof ev.data === 'string' ? ev.data : ev.data.toString());
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve: res } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        res(msg);
        return;
      }
      if (msg.event === 'terminal_begin') {
        this.curRowsText = '';
      } else if (msg.event === 'terminal_rows') {
        this.curRowsText += JSON.stringify(msg);
      } else if (msg.event === 'terminal_commit') {
        const entry = { commit: msg, rowsJson: this.curRowsText };
        this.commits.push(entry);
        // Auto-ack every commit immediately so server keeps streaming
        this.ws.send(
          JSON.stringify({
            id: 0,
            method: 'pane_ack',
            params: {
              pane_id: msg.pane_id,
              run_id: msg.run_id,
              sequence: msg.sequence,
            },
          }),
        );
        const waiters = this.commitWaiters.splice(0);
        for (const w of waiters) w();
      }
    });
  }

  request(method, params) {
    const id = this.nextId++;
    return new Promise((resolvePromise, reject) => {
      const t = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`WS request ${method} timed out`));
      }, 10000);
      this.pending.set(id, {
        resolve: msg => {
          clearTimeout(t);
          resolvePromise(msg);
        },
      });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async waitCommit(predicate, label, timeoutMs = 15000) {
    const deadline = Date.now() + timeoutMs;
    let idx = 0;
    while (Date.now() < deadline) {
      while (idx < this.commits.length) {
        const entry = this.commits[idx++];
        if (predicate(entry)) return entry;
      }
      const remaining = deadline - Date.now();
      if (remaining <= 0) break;
      await new Promise(resolvePromise => {
        const t = setTimeout(resolvePromise, Math.min(remaining, 100));
        this.commitWaiters.push(() => {
          clearTimeout(t);
          resolvePromise();
        });
      });
    }
    const last = this.commits.at(-1);
    throw new Error(
      `timeout waiting for commit (${label}); commits=${this.commits.length}, lastGraphics=${JSON.stringify(last?.commit?.graphics ?? null)}`,
    );
  }

  close() {
    try {
      this.ws?.close();
    } catch {}
  }
}

let sodaProc;
let browser;
let wsClient;

try {
  const started = await startSoda();
  sodaProc = started.proc;
  const { url, token } = started;

  // 1. Unauthenticated POST /api/v1/workspaces -> 401
  const unauthResp = await fetch(`${url}/api/v1/workspaces`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ name: 'unauth', path: WORK_DIR }),
  });
  assert.equal(unauthResp.status, 401, `expected 401 for unauthenticated request, got ${unauthResp.status}`);

  // Login and create workspace + pane
  const loginResp = await fetch(`${url}/api/v1/login`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ token }),
  });
  assert.equal(loginResp.status, 200, `login failed: ${loginResp.status}`);
  const setCookie = loginResp.headers.get('set-cookie') || '';
  const cookieMatch = setCookie.match(/soda_rust_session=([^;]+)/);
  assert.ok(cookieMatch, `missing soda_rust_session cookie: ${setCookie}`);
  const sessionCookie = cookieMatch[1];

  const createWsResp = await fetch(`${url}/api/v1/workspaces`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      Cookie: `soda_rust_session=${sessionCookie}`,
    },
    body: JSON.stringify({ cwd: WORK_DIR, shell: '/bin/bash' }),
  });
  const createBodyText = await createWsResp.text();
  assert.ok(
    createWsResp.status === 200 || createWsResp.status === 201,
    `workspace create failed: ${createWsResp.status} ${createBodyText}`,
  );
  const created = JSON.parse(createBodyText);
  const paneId = created.pane_id;
  assert.ok(paneId, `missing pane_id in ${JSON.stringify(created)}`);
  const statusResp = await fetch(`${url}/api/v1/panes/${paneId}/status`, {
    headers: { Cookie: `soda_rust_session=${sessionCookie}` },
  });
  assert.equal(statusResp.status, 200, `pane status failed: ${statusResp.status}`);
  const paneStatus = await statusResp.json();
  const runId = paneStatus.run_id;
  assert.ok(runId, `missing run_id in ${JSON.stringify(paneStatus)}`);

  // 2. Direct WS (inline_images: true) verification of all Kitty & Sixel extra protocols
  wsClient = new SodaWsClient(url, sessionCookie);
  await wsClient.connect();

  const subRes = await wsClient.request('pane_subscribe', {
    pane_id: paneId,
    run_id: runId,
    inline_images: true,
  });
  assert.ok(!subRes.error, `pane_subscribe error: ${JSON.stringify(subRes)}`);

  const resizeRes = await wsClient.request('pane_grid', {
    operation: 'acquire',
    pane_id: paneId,
    run_id: runId,
    lease_id: randomUUID(),
    geometry: {
      cols: 80,
      rows: 24,
      pixel_width: 640,
      pixel_height: 384,
    },
  });
  assert.ok(!resizeRes.error, `pane_grid acquire error: ${JSON.stringify(resizeRes)}`);

  const sendPty = async cmd => {
    const res = await wsClient.request('pane_input', {
      pane_id: paneId,
      run_id: runId,
      data_base64: b64UrlNoPad(cmd),
    });
    assert.ok(!res.error, `pane_input error: ${JSON.stringify(res)}`);
  };

  // Helper python script executed inside the real PTY to emit exact escape sequences & capture a=q replies
  const queryReplyFile = join(OUT_DIR, 'kitty_query_replies.txt');
  const driverPath = join(OUT_DIR, 'emit_protocols.py');
  writeFileSync(
    driverPath,
    `import os, sys, tty, termios, select, time
step = sys.argv[1]
PNG_B64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="
out = sys.stdout.buffer
def w(s):
    out.write(s.encode("ascii"))
    out.flush()

if step == "kitty_png_chunked":
    w("\\x1b[2J\\x1b[1;1H")
    half = (len(PNG_B64) // 2) & ~3
    w(f"\\x1b_Ga=T,f=100,m=1;{PNG_B64[:half]}\\x1b\\\\")
    w(f"\\x1b_Gm=0;{PNG_B64[half:]}\\x1b\\\\")
    w("STEP_KITTY_PNG_DONE\\r\\n")
elif step == "kitty_rgb_c1":
    w("\\x1b_Ga=d,d=A\\x1b\\\\\\x1b[2J\\x1b[1;1H")
    w("A\\x1b_Ga=T,f=24,s=1,v=1,c=2,r=2,C=1,z=-1;/wAA\\x1b\\\\B")
    w("\\x1b[4;1HSTEP_KITTY_RGB_C1_DONE\\r\\n")
elif step == "kitty_store_put":
    w("\\x1b_Ga=d,d=A\\x1b\\\\\\x1b[2J\\x1b[1;1H")
    w(f"\\x1b_Ga=t,f=100,i=42;{PNG_B64}\\x1b\\\\")
    w("\\x1b_Ga=p,i=42\\x1b\\\\STEP_STORE_PUT_DONE\\r\\n")
elif step == "kitty_del_lower_reput":
    w("\\x1b_Ga=d,d=i,i=42\\x1b\\\\\\x1b[2J\\x1b[1;1H")
    w("\\x1b_Ga=p,i=42\\x1b\\\\STEP_DEL_LOWER_REPUT_DONE\\r\\n")
elif step == "kitty_del_upper_reput":
    w("\\x1b_Ga=d,d=I,i=42\\x1b\\\\\\x1b[2J\\x1b[1;1H")
    w("\\x1b_Ga=p,i=42\\x1b\\\\STEP_DEL_UPPER_REPUT_DONE\\r\\n")
elif step == "kitty_query":
    fd = sys.stdin.fileno()
    old = termios.tcgetattr(fd)
    buf = b""
    try:
        tty.setraw(fd)
        w("\\x1b_Ga=q,i=7,f=100,t=d\\x1b\\\\")
        w("\\x1b_Ga=q,i=8,t=f\\x1b\\\\")
        w("\\x1b_Ga=q,i=9,o=z\\x1b\\\\")
        deadline = time.time() + 4.0
        while time.time() < deadline:
            r, _, _ = select.select([fd], [], [], 0.1)
            if r:
                chunk = os.read(fd, 4096)
                if not chunk:
                    break
                buf += chunk
                if b"i=7;OK" in buf and b"i=8;ENOTSUP" in buf and b"i=9;ENOTSUP" in buf:
                    break
    finally:
        termios.tcsetattr(fd, termios.TCSADRAIN, old)
    with open(${JSON.stringify(queryReplyFile)}, "wb") as f:
        f.write(buf)
    w("STEP_KITTY_QUERY_DONE\\r\\n")
elif step == "kitty_tf_recover":
    w("\\x1b_Ga=d,d=A\\x1b\\\\\\x1b[2J\\x1b[1;1H")
    w("\\x1b_Ga=T,t=f,f=100;L2V0Yy9wYXNzd2Q=\\x1b\\\\")
    w("KITTY_RECOVER_OK\\r\\n")
elif step == "sixel_omitted_raster":
    w("\\x1b_Ga=d,d=A\\x1b\\\\\\x1b[2J\\x1b[1;1H")
    w("\\x1bP0;1q#2~~\\x1b\\\\")
    w("\\x1b[2;1HSTEP_SIXEL_OMITTED_DONE\\r\\n")
elif step == "sixel_two_param_raster":
    w("\\x1b_Ga=d,d=A\\x1b\\\\\\x1b[2J\\x1b[1;1H")
    w('\\x1bP0;1q"2;1#1~\\x1b\\\\')
    w("\\x1b[2;1HSTEP_SIXEL_2PARAM_DONE\\r\\n")
elif step == "sixel_reject_recover":
    w("\\x1b_Ga=d,d=A\\x1b\\\\\\x1b[2J\\x1b[1;1H")
    w("\\x1bP0;1q#256~\\x1b\\\\")
    w("SIXEL_RECOVER_OK\\r\\n")
`,
    'utf8',
  );

  // Wait for initial shell prompt commit
  await wsClient.waitCommit(e => e.commit.sequence >= 1, 'initial prompt');

  // 2a. Kitty f=100 chunked PNG (auto-sized)
  wsClient.commits.length = 0;
  await sendPty(`python3 ${driverPath} kitty_png_chunked\n`);
  const pngCommit = await wsClient.waitCommit(
    e => e.rowsJson.includes('STEP_KITTY_PNG_DONE') && (e.commit.graphics?.assets?.length || 0) >= 1,
    'kitty_png_chunked',
  );
  const pngBuf = Buffer.from(pngCommit.commit.graphics.assets[0].data, 'base64');
  assert.ok(
    pngBuf.length > 20 && pngBuf.subarray(0, 8).equals(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10])),
    'expected valid PNG magic header in graphics.assets[0].data',
  );

  // 2b. Kitty f=24 RGB + C=1 multi-row cursor invariance ("AB" adjacent on row 0)
  wsClient.commits.length = 0;
  await sendPty(`python3 ${driverPath} kitty_rgb_c1\n`);
  const rgbCommit = await wsClient.waitCommit(
    e => e.rowsJson.includes('STEP_KITTY_RGB_C1_DONE') && (e.commit.graphics?.assets?.length || 0) >= 1,
    'kitty_rgb_c1',
  );
  assert.ok(
    rgbCommit.rowsJson.includes('AB'),
    `expected "AB" adjacent with C=1 cursor invariance, rows=${rgbCommit.rowsJson.slice(0, 400)}`,
  );

  // 2c. Kitty a=t store -> a=p put -> lowercase d=i reput -> uppercase d=I reput (no image)
  wsClient.commits.length = 0;
  await sendPty(`python3 ${driverPath} kitty_store_put\n`);
  await wsClient.waitCommit(
    e => e.rowsJson.includes('STEP_STORE_PUT_DONE') && (e.commit.graphics?.assets?.length || 0) >= 1,
    'kitty_store_put',
  );

  wsClient.commits.length = 0;
  await sendPty(`python3 ${driverPath} kitty_del_lower_reput\n`);
  await wsClient.waitCommit(
    e => e.rowsJson.includes('STEP_DEL_LOWER_REPUT_DONE') && (e.commit.graphics?.assets?.length || 0) >= 1,
    'kitty_del_lower_reput',
  );

  wsClient.commits.length = 0;
  await sendPty(`python3 ${driverPath} kitty_del_upper_reput\n`);
  const upperDelCommit = await wsClient.waitCommit(
    e => e.rowsJson.includes('STEP_DEL_UPPER_REPUT_DONE'),
    'kitty_del_upper_reput',
  );
  assert.equal(
    upperDelCommit.commit.graphics?.assets?.length || 0,
    0,
    `expected 0 assets after uppercase d=I + a=p, got ${JSON.stringify(upperDelCommit.commit.graphics)}`,
  );

  // 2d. Kitty a=q responses via real PTY
  wsClient.commits.length = 0;
  await sendPty(`python3 ${driverPath} kitty_query\n`);
  await wsClient.waitCommit(e => e.rowsJson.includes('STEP_KITTY_QUERY_DONE'), 'kitty_query');
  const queryReplies = await waitForFile(queryReplyFile);
  assert.ok(queryReplies.includes('\x1b_Gi=7;OK\x1b\\'), `missing OK reply in ${JSON.stringify(queryReplies)}`);
  assert.ok(queryReplies.includes('\x1b_Gi=8;ENOTSUP\x1b\\'), `missing t=f ENOTSUP in ${JSON.stringify(queryReplies)}`);
  assert.ok(queryReplies.includes('\x1b_Gi=9;ENOTSUP\x1b\\'), `missing o=z ENOTSUP in ${JSON.stringify(queryReplies)}`);

  // 2e. Kitty rejected t=f recovery
  wsClient.commits.length = 0;
  await sendPty(`python3 ${driverPath} kitty_tf_recover\n`);
  const tfCommit = await wsClient.waitCommit(
    e => e.rowsJson.includes('KITTY_RECOVER_OK'),
    'kitty_tf_recover',
  );
  assert.equal(tfCommit.commit.graphics?.assets?.length || 0, 0, 't=f must not produce an image');

  // 2f. Sixel omitted raster + VT340 default #2
  wsClient.commits.length = 0;
  await sendPty(`python3 ${driverPath} sixel_omitted_raster\n`);
  await wsClient.waitCommit(
    e => e.rowsJson.includes('STEP_SIXEL_OMITTED_DONE') && (e.commit.graphics?.assets?.length || 0) >= 1,
    'sixel_omitted_raster',
  );

  // 2g. Sixel 2-param "2;1 raster + VT340 default #1
  wsClient.commits.length = 0;
  await sendPty(`python3 ${driverPath} sixel_two_param_raster\n`);
  await wsClient.waitCommit(
    e => e.rowsJson.includes('STEP_SIXEL_2PARAM_DONE') && (e.commit.graphics?.assets?.length || 0) >= 1,
    'sixel_two_param_raster',
  );

  // 2h. Sixel rejected #256 recovery
  wsClient.commits.length = 0;
  await sendPty(`python3 ${driverPath} sixel_reject_recover\n`);
  const sixelRejectCommit = await wsClient.waitCommit(
    e => e.rowsJson.includes('SIXEL_RECOVER_OK'),
    'sixel_reject_recover',
  );
  assert.equal(sixelRejectCommit.commit.graphics?.assets?.length || 0, 0, '#256 must not produce an image');

  wsClient.close();
  wsClient = null;

  // 3. Adopted Vue in real Chromium: Sixel rendering + real PTY echo + pageErrors=0 + legacy=0
  browser = await chromium.launch({ headless: true });
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();

  const pageErrors = [];
  const legacyRequests = [];
  const wsFrames = [];
  page.on('pageerror', err => pageErrors.push(err.message));
  page.on('request', req => {
    const u = req.url();
    if (u.includes('/api/legacy') || u.includes('/legacy/')) legacyRequests.push(u);
  });
  page.on('websocket', ws => {
    ws.on('framereceived', frame => {
      if (typeof frame.payload === 'string') wsFrames.push(frame.payload);
    });
  });

  await page.goto(url, { waitUntil: 'networkidle' });
  const tokenInput = page.locator('input[type="password"], input[name="token"]').first();
  await tokenInput.waitFor({ state: 'visible', timeout: 10000 });
  await tokenInput.fill(token);
  await page.locator('button[type="submit"]').first().click();
  await page.locator('.app-shell').waitFor({ state: 'visible', timeout: 15000 });

  const paneEl = page.locator(`[data-pane-id="${paneId}"]`).first();
  await paneEl.waitFor({ state: 'visible', timeout: 10000 });
  const xtermInput = paneEl.locator('.xterm-helper-textarea').first();
  await xtermInput.waitFor({ state: 'attached', timeout: 10000 });

  // Wait for initial WS terminal frame for this pane
  {
    const deadline = Date.now() + 10000;
    while (
      Date.now() < deadline &&
      !wsFrames.some(f => f.includes(paneId) && (f.includes('pane_output') || f.includes('pane_snapshot')))
    ) {
      await new Promise(r => setTimeout(r, 50));
    }
  }

  // Emit a visible red Sixel block (omitted raster + VT340 default #2 red, 40x18 px) + PTY echo token + proof file
  const ptyProof = join(OUT_DIR, 'chromium_pty_proof.txt');
  const ptyToken = 'EXTRA_IMG_CHROMIUM_ECHO_OK';
  await paneEl.click();
  await page.keyboard.type(
    `printf '\\033[2J\\033[1;1H\\033P0;1q#2!40~-!40~-!40~\\033\\\\\\r\\n${ptyToken}\\r\\n' && echo ${ptyToken} > ${ptyProof}`,
  );
  await page.keyboard.press('Enter');

  const proofText = await waitForFile(ptyProof, 15000);
  assert.ok(proofText.includes(ptyToken), `missing PTY proof token: ${proofText}`);

  // Verify browser received the PTY echo via WebSocket framereceived (canvas substitute per e2e-observe-browser.md)
  {
    const deadline = Date.now() + 10000;
    let found = false;
    while (Date.now() < deadline) {
      for (const raw of wsFrames) {
        if (!raw.includes(paneId)) continue;
        if (raw.includes(ptyToken)) {
          found = true;
          break;
        }
        try {
          const obj = JSON.parse(raw);
          const b64 = obj?.params?.data_base64 || obj?.data_base64 || obj?.data;
          if (typeof b64 === 'string' && Buffer.from(b64, 'base64').toString('utf8').includes(ptyToken)) {
            found = true;
            break;
          }
        } catch {}
      }
      if (found) break;
      await new Promise(r => setTimeout(r, 50));
    }
    assert.ok(found, `expected WS framereceived containing ${ptyToken}`);
  }

  // Verify @xterm/addon-image actually rendered red-channel pixels from the Sixel image in the composited pane screenshot
  {
    const deadline = Date.now() + 10000;
    let redPixels = 0;
    while (Date.now() < deadline) {
      const shotB64 = (await paneEl.screenshot()).toString('base64');
      redPixels = await page.evaluate(async b64 => {
        const bin = atob(b64);
        const bytes = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
        const bmp = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
        const c = document.createElement('canvas');
        c.width = bmp.width;
        c.height = bmp.height;
        const ctx = c.getContext('2d');
        ctx.drawImage(bmp, 0, 0);
        bmp.close();
        const data = ctx.getImageData(0, 0, c.width, c.height).data;
        let count = 0;
        for (let i = 0; i < data.length; i += 4) {
          const r = data[i];
          const g = data[i + 1];
          const b = data[i + 2];
          if (r > 150 && r > g + 60 && r > b + 60) count++;
        }
        return count;
      }, shotB64);
      if (redPixels >= 20) break;
      await new Promise(r => setTimeout(r, 100));
    }
    assert.ok(redPixels >= 20, `expected >= 20 red Sixel pixels rendered in Chromium pane screenshot, got ${redPixels}`);
  }

  assert.equal(pageErrors.length, 0, `unexpected pageErrors: ${JSON.stringify(pageErrors)}`);
  assert.equal(legacyRequests.length, 0, `unexpected legacyRequests: ${JSON.stringify(legacyRequests)}`);

  console.log(
    'ok extra image protocols smoke (unauth=401, Kitty f=100/f=24+C=1/a=t+p+d(i/I)/a=q(OK+ENOTSUP)/t=f-recover, Sixel omitted+2param+#256-recover, Chromium Sixel canvas+PTY, pageErrors=0, legacy=0)',
  );
} finally {
  wsClient?.close();
  if (browser) await browser.close().catch(() => {});
  if (sodaProc && !sodaProc.killed) {
    sodaProc.kill('SIGTERM');
    await new Promise(r => setTimeout(r, 200));
    if (!sodaProc.killed) sodaProc.kill('SIGKILL');
  }
  rmSync(OUT_DIR, { recursive: true, force: true });
}
