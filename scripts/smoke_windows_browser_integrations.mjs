#!/usr/bin/env node
/**
 * Real Windows 11 Chrome & Edge E2E orchestrator for T13.04.windows.
 * Starts isolated release `soda` + real PTY + per-run authenticated local control HTTP API,
 * verifies unauthenticated 401 on POST /api/v1/workspaces, and runs Windows-native `node.exe`
 * (`scripts/win_cdp_integrations_driver.mjs`) driving real `chrome.exe` & `msedge.exe` with
 * IME composition, ARIA/Escape focus return + browser keyboard PTY input, and `sodactl ask`/`display`.
 */
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { execFileSync, spawn } from 'node:child_process';
import {
  mkdtempSync,
  mkdirSync,
  writeFileSync,
  readFileSync,
  existsSync,
  rmSync,
} from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join, resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const BIN_DIR = process.env.SODA_TEST_FIXED_BIN_DIR || join(ROOT, 'target/release');
const SODA_BIN = process.env.SODA_BIN || join(BIN_DIR, 'soda');
const SODACTL_BIN = process.env.SODA_TEST_SODACTL_BIN || join(BIN_DIR, 'sodactl');
const WIN_NODE = '/mnt/c/Program Files/nodejs/node.exe';
const WIN_CHROME_WSL = '/mnt/c/Program Files/Google/Chrome/Application/chrome.exe';
const WIN_EDGE_WSL = '/mnt/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
const WIN_CHROME_EXE = 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe';
const WIN_EDGE_EXE = 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe';

for (const p of [SODA_BIN, SODACTL_BIN, WIN_NODE, WIN_CHROME_WSL, WIN_EDGE_WSL]) {
  assert.ok(existsSync(p), `required binary not found: ${p}`);
}

process.umask(0o077);
const OUT_DIR = mkdtempSync(join(tmpdir(), 'soda-win-browser-int-'));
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

const shQuote = s => `'${String(s).replace(/'/g, `'\\''`)}'`;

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
    // 1. Unauthenticated 401 check
    const unauthWs = await apiJson(url, '/api/v1/workspaces', {
      method: 'POST', body: { cwd: WORK_DIR, shell: '/bin/bash' },
    });
    assert.equal(unauthWs.status, 401, `expected 401 for unauth POST /api/v1/workspaces, got ${unauthWs.status}`);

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
    await sendPty(`touch ${shQuote(readyFile)}\n`);
    await until(() => existsSync(readyFile), 10000, 'PTY ready');

    // Prepare ask-spec & runner scripts
    const askSpecPath = join(WORK_DIR, 'ask-spec.json');
    const askOutPath = join(WORK_DIR, 'ask-out.json');
    const askErrPath = join(WORK_DIR, 'ask.err');
    const askDonePath = join(WORK_DIR, 'ask-done.code');
    const askRunnerPath = join(WORK_DIR, 'run-ask.sh');
    writeFileSync(
      askSpecPath,
      JSON.stringify({
        title: 'Windows CLI統合テスト質問',
        intro: 'Windows実機ブラウザー連携を確認します。',
        view: [{ text: 'Win Smoke Artifact', title: '成果物' }],
        questions: [
          { id: 'summary', type: 'text', label: '確認メモ', required: true },
          {
            id: 'choice',
            type: 'single',
            label: '方針',
            required: true,
            options: [
              { value: 'adopt', label: '採用する' },
              { value: 'skip', label: '見送る' },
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
        `${shQuote(SODACTL_BIN)} ask --timeout 15000 < ${shQuote(askSpecPath)} > ${shQuote(askOutPath)} 2> ${shQuote(askErrPath)}`,
        'code=$?',
        `printf '%s' "$code" > ${shQuote(askDonePath + '.tmp')}`,
        `mv ${shQuote(askDonePath + '.tmp')} ${shQuote(askDonePath)}`,
      ].join('\n') + '\n',
      { mode: 0o700 },
    );

    const dispSetDone = join(WORK_DIR, 'disp-set.code');
    const dispSetErr = join(WORK_DIR, 'disp-set.err');
    const dispSetRunner = join(WORK_DIR, 'run-disp-set.sh');
    writeFileSync(
      dispSetRunner,
      [
        '#!/bin/sh',
        `${shQuote(SODACTL_BIN)} display set smoke-panel --kind panel --format markdown --title 'Smoke Panel' --text 'Windows CLI Display Body' > ${shQuote(join(WORK_DIR, 'disp-set.out'))} 2> ${shQuote(dispSetErr)}`,
        'code=$?',
        `printf '%s' "$code" > ${shQuote(dispSetDone + '.tmp')}`,
        `mv ${shQuote(dispSetDone + '.tmp')} ${shQuote(dispSetDone)}`,
      ].join('\n') + '\n',
      { mode: 0o700 },
    );

    const dispCloseDone = join(WORK_DIR, 'disp-close.code');
    const dispCloseErr = join(WORK_DIR, 'disp-close.err');
    const dispCloseRunner = join(WORK_DIR, 'run-disp-close.sh');
    writeFileSync(
      dispCloseRunner,
      [
        '#!/bin/sh',
        `${shQuote(SODACTL_BIN)} display close smoke-panel > ${shQuote(join(WORK_DIR, 'disp-close.out'))} 2> ${shQuote(dispCloseErr)}`,
        'code=$?',
        `printf '%s' "$code" > ${shQuote(dispCloseDone + '.tmp')}`,
        `mv ${shQuote(dispCloseDone + '.tmp')} ${shQuote(dispCloseDone)}`,
      ].join('\n') + '\n',
      { mode: 0o700 },
    );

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

    // 3. Per-run authenticated local control HTTP server
    const secret = randomBytes(24).toString('hex');
    ctrlServer = createServer(async (req, res) => {
      if (req.headers['x-soda-win-secret'] !== secret) {
        res.writeHead(401); res.end('unauthorized'); return;
      }
      const chunks = [];
      for await (const c of req) chunks.push(c);
      const body = chunks.length ? JSON.parse(Buffer.concat(chunks).toString('utf8')) : {};
      try {
        if (req.url === '/start-capture') {
          const readyFlag = join(WORK_DIR, `${body.name}.ready`);
          await sendPty(`touch ${shQuote(readyFlag)} && cat > ${shQuote(join(WORK_DIR, body.name))}\n`);
          await until(() => existsSync(readyFlag), 10000, `capture ready ${body.name}`);
        } else if (req.url === '/wait-ime') {
          await waitCapture(body.capture, t => (t.includes(body.expect) ? t.trim() : ''), `IME ${body.expect}`);
        } else if (req.url === '/wait-work-file') {
          const f = join(WORK_DIR, body.name);
          await until(() => existsSync(f), 10000, `work file ${body.name}`);
        } else if (req.url === '/start-ask') {
          await sendPty(`${shQuote(askRunnerPath)} &\n`);
        } else if (req.url === '/wait-ask') {
          await until(() => existsSync(askDonePath), 15000, 'sodactl ask exit');
          const code = readFileSync(askDonePath, 'utf8').trim();
          assert.equal(code, '0', `sodactl ask exited ${code}: ${existsSync(askErrPath) ? readFileSync(askErrPath, 'utf8') : ''}`);
          const ans = JSON.parse(readFileSync(askOutPath, 'utf8'));
          assert.equal(ans.status, 'answered', JSON.stringify(ans));
          assert.equal(ans.answers?.summary, 'Windows統合OK', JSON.stringify(ans));
          assert.equal(ans.answers?.choice, 'adopt', JSON.stringify(ans));
        } else if (req.url === '/display-set') {
          await sendPty(`${shQuote(dispSetRunner)}\n`);
          await until(() => existsSync(dispSetDone), 15000, 'sodactl display set exit');
          const code = readFileSync(dispSetDone, 'utf8').trim();
          assert.equal(code, '0', `sodactl display set exited ${code}: ${existsSync(dispSetErr) ? readFileSync(dispSetErr, 'utf8') : ''}`);
        } else if (req.url === '/display-close') {
          await sendPty(`${shQuote(dispCloseRunner)}\n`);
          await until(() => existsSync(dispCloseDone), 15000, 'sodactl display close exit');
          const code = readFileSync(dispCloseDone, 'utf8').trim();
          assert.equal(code, '0', `sodactl display close exited ${code}: ${existsSync(dispCloseErr) ? readFileSync(dispCloseErr, 'utf8') : ''}`);
        } else if (req.url === '/verify-final-pty') {
          const f = join(WORK_DIR, body.marker);
          await sendPty(`touch ${shQuote(f)}\n`);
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

    // 4. Run Windows-native node.exe CDP driver
    const winDriverPath = execFileSync('wslpath', ['-w', join(ROOT, 'scripts/win_cdp_integrations_driver.mjs')], {
      encoding: 'utf8',
    }).trim();
    const out = await new Promise((resolve, reject) => {
      const child = spawn(
        WIN_NODE,
        [winDriverPath, url, token, ctrlUrl, secret, WIN_CHROME_EXE, WIN_EDGE_EXE],
        { stdio: ['ignore', 'pipe', 'pipe'] },
      );
      let stdout = '', stderr = '';
      child.stdout.on('data', c => { stdout += c.toString('utf8'); });
      child.stderr.on('data', c => { stderr += c.toString('utf8'); });
      const timer = setTimeout(() => {
        child.kill('SIGKILL');
        reject(new Error(`Windows CDP integrations driver timeout\nstdout=${stdout}\nstderr=${stderr}`));
      }, 90000);
      child.on('exit', code => {
        clearTimeout(timer);
        if (code === 0) resolve(stdout.trim());
        else reject(new Error(`Windows CDP integrations driver exited ${code}\nstdout=${stdout}\nstderr=${stderr}`));
      });
    });

    const summary = JSON.parse(out.split(/\r?\n/).pop());
    assert.ok(summary.ok, out);
    console.log(
      `PASS: Windows 11 Chrome & Edge integrations E2E ` +
        `(unauth=401, chrome[Win32]: ime="日本語連携確認" aria+Escape->${summary.chrome.focusReturn}+kbdPty=ok sodactl-ask=answered sodactl-display=set+close, ` +
        `edge[Win32]: ime="エッジ日本語", pageErrors=0, legacy=0)`,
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
