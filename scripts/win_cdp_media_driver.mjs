#!/usr/bin/env node
/**
 * Windows-native (win32) CDP driver for T13.01.windows.
 * Runs under Windows `node.exe` (v24+, native fetch + WebSocket, zero external deps).
 * Drives real Windows Chrome (`chrome.exe`) and Windows Edge (`msedge.exe`) against
 * isolated `soda` reachable on `http://127.0.0.1:<port>`, coordinating PTY actions and
 * server-side file checks with the WSL2 orchestrator via an authenticated local control HTTP API.
 */
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

assert.equal(process.platform, 'win32', `must run under Windows node.exe, got ${process.platform}`);

const [, , sodaUrl, sodaToken, controlUrl, controlSecret, chromePath, edgePath, clipPngB64] = process.argv;
assert.ok(sodaUrl && sodaToken && controlUrl && controlSecret && chromePath && edgePath && clipPngB64, 'missing args');

async function until(fn, timeoutMs = 20000, label = 'condition') {
  const deadline = Date.now() + timeoutMs;
  let lastErr;
  while (Date.now() < deadline) {
    try {
      const val = await fn();
      if (val) return val;
    } catch (e) {
      lastErr = e;
    }
    await new Promise(r => setTimeout(r, 60));
  }
  throw new Error(`timeout waiting for ${label}${lastErr ? `: ${lastErr}` : ''}`);
}

function getFreePort() {
  return new Promise((resolve, reject) => {
    const srv = createServer();
    srv.listen(0, '127.0.0.1', () => {
      const { port } = srv.address();
      srv.close(err => (err ? reject(err) : resolve(port)));
    });
    srv.on('error', reject);
  });
}

async function ctrl(action, body = {}) {
  const res = await fetch(`${controlUrl}/${action}`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      'X-Soda-Win-Secret': controlSecret,
    },
    body: JSON.stringify(body),
  });
  const text = await res.text();
  if (!res.ok) throw new Error(`control ${action} failed (${res.status}): ${text}`);
  return text ? JSON.parse(text) : {};
}

class CdpSession {
  constructor(wsUrl) {
    this.wsUrl = wsUrl;
    this.nextId = 1;
    this.pending = new Map();
    this.pageErrors = [];
    this.legacyCount = 0;
  }

  async connect() {
    this.ws = new WebSocket(this.wsUrl);
    await new Promise((resolve, reject) => {
      const t = setTimeout(() => reject(new Error('CDP WebSocket open timeout')), 10000);
      this.ws.addEventListener('open', () => { clearTimeout(t); resolve(); });
      this.ws.addEventListener('error', e => { clearTimeout(t); reject(new Error(String(e.message || e))); });
    });
    this.ws.addEventListener('message', ev => {
      const msg = JSON.parse(typeof ev.data === 'string' ? ev.data : ev.data.toString());
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(`CDP error ${msg.error.code}: ${msg.error.message}`));
        else resolve(msg.result);
        return;
      }
      if (msg.method === 'Runtime.exceptionThrown') {
        const d = msg.params?.exceptionDetails;
        this.pageErrors.push(d?.exception?.description || d?.text || JSON.stringify(d));
      } else if (msg.method === 'Network.requestWillBeSent') {
        const u = msg.params?.request?.url || '';
        if (u.includes('/legacy') || u.includes('legacy-')) this.legacyCount++;
      }
    });
  }

  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      const t = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`CDP ${method} timeout`));
      }, 15000);
      this.pending.set(id, {
        resolve: v => { clearTimeout(t); resolve(v); },
        reject: e => { clearTimeout(t); reject(e); },
      });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async evalJson(expression) {
    const res = await this.send('Runtime.evaluate', {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (res.exceptionDetails) {
      throw new Error(`Runtime.evaluate exception: ${res.exceptionDetails.exception?.description || res.exceptionDetails.text}`);
    }
    return res.result?.value;
  }

  close() {
    try { this.ws?.close(); } catch {}
  }
}

async function withWindowsBrowser(exePath, label, fn) {
  const port = await getFreePort();
  const profileDir = mkdtempSync(join(tmpdir(), `soda-win-cdp-${label}-`));
  const proc = spawn(
    exePath,
    [
      '--headless=new',
      '--enable-unsafe-swiftshader',
      '--no-first-run',
      '--no-default-browser-check',
      '--window-size=1280,860',
      `--user-data-dir=${profileDir}`,
      `--remote-debugging-port=${port}`,
      'about:blank',
    ],
    { stdio: ['ignore', 'ignore', 'pipe'] },
  );
  let stderrBuf = '';
  proc.stderr.on('data', chunk => {
    if (stderrBuf.length < 4000) stderrBuf += chunk.toString('utf8');
  });

  let cdp;
  try {
    const target = await until(async () => {
      const res = await fetch(`http://127.0.0.1:${port}/json/list`);
      if (!res.ok) return null;
      const list = await res.json();
      return list.find(t => t.type === 'page' && t.webSocketDebuggerUrl) || null;
    }, 15000, `${label} CDP target (stderr=${stderrBuf.slice(0, 300)})`);

    cdp = new CdpSession(target.webSocketDebuggerUrl);
    await cdp.connect();
    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');
    await cdp.send('Network.enable');
    await cdp.send('DOM.enable');

    return await fn(cdp);
  } finally {
    try { await cdp?.send('Browser.close'); } catch {}
    cdp?.close();
    try { proc.kill('SIGKILL'); } catch {}
    await new Promise(r => setTimeout(r, 300));
    try { rmSync(profileDir, { recursive: true, force: true }); } catch {}
  }
}

async function loginAndReady(cdp, expectEdge) {
  await cdp.send('Page.navigate', { url: sodaUrl });

  // Wait for login password input, set token via native setter + input event (Vue v-model), and submit
  await until(async () => {
    return await cdp.evalJson(`Boolean(document.querySelector('input[type="password"]') && document.querySelector('button[type="submit"]'))`);
  }, 15000, 'login form');

  const envInfo = await cdp.evalJson(`({ platform: navigator.platform, ua: navigator.userAgent })`);
  assert.equal(envInfo.platform, 'Win32', `expected Win32 platform, got ${JSON.stringify(envInfo)}`);
  if (expectEdge) {
    assert.ok(envInfo.ua.includes('Edg/'), `expected Edge UA containing Edg/, got ${envInfo.ua}`);
  } else {
    assert.ok(envInfo.ua.includes('Chrome/') && !envInfo.ua.includes('Edg/'), `expected Chrome UA, got ${envInfo.ua}`);
  }

  await cdp.evalJson(`(() => {
    const inp = document.querySelector('input[type="password"]');
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
    setter.call(inp, ${JSON.stringify(sodaToken)});
    inp.dispatchEvent(new Event('input', { bubbles: true }));
    return true;
  })()`);

  await until(async () => {
    return await cdp.evalJson(`(() => {
      const btn = document.querySelector('button[type="submit"]');
      if (!btn || btn.disabled) return false;
      btn.click();
      return true;
    })()`);
  }, 5000, 'submit login button enabled');

  // Dismiss welcome modal ("スキップ") if present and wait for terminal pane + helper textarea
  try {
    await until(async () => {
      return await cdp.evalJson(`(() => {
        const btns = Array.from(document.querySelectorAll('button'));
        const skip = btns.find(b => (b.textContent || '').trim() === 'スキップ' && b.offsetParent !== null);
        if (skip) { skip.click(); return false; }
        return Boolean(document.querySelector('.terminal-pane textarea.xterm-helper-textarea'));
      })()`);
    }, 15000, 'terminal pane ready');
  } catch (err) {
    const diag = await cdp.evalJson(`({ text: (document.body?.innerText || '').slice(0, 400), panes: document.querySelectorAll('.terminal-pane').length, tas: document.querySelectorAll('textarea').length, paneHtml: (document.querySelector('.terminal-pane')?.innerHTML || '').slice(0, 300), errs: ${JSON.stringify(cdp.pageErrors)} })`).catch(() => ({}));
    throw new Error(`${err.message} | diag=${JSON.stringify(diag)}`);
  }

  return envInfo;
}

async function countPaneColorPixels(cdp, color) {
  const rect = await cdp.evalJson(`(() => {
    const el = document.querySelector('.terminal-pane');
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return { x: r.x, y: r.y, width: r.width, height: r.height };
  })()`);
  assert.ok(rect && rect.width > 50 && rect.height > 50, `invalid pane rect: ${JSON.stringify(rect)}`);

  const shot = await cdp.send('Page.captureScreenshot', {
    format: 'png',
    clip: { x: rect.x, y: rect.y, width: rect.width, height: rect.height, scale: 1 },
  });
  return await cdp.evalJson(`(async () => {
    const bin = atob(${JSON.stringify(shot.data)});
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    const bmp = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
    const c = document.createElement('canvas');
    c.width = bmp.width;
    c.height = bmp.height;
    const ctx = c.getContext('2d');
    ctx.drawImage(bmp, 0, 0);
    bmp.close();
    const d = ctx.getImageData(0, 0, c.width, c.height).data;
    let count = 0;
    const target = ${JSON.stringify(color)};
    for (let i = 0; i < d.length; i += 4) {
      const r = d[i], g = d[i + 1], b = d[i + 2];
      if (target === 'red' && r > 180 && g < 80 && b < 80) count++;
      else if (target === 'green' && g > 170 && r < 80 && b < 90) count++;
      else if (target === 'blue' && b > 180 && r < 80 && g < 80) count++;
    }
    return count;
  })()`);
}

async function main() {
  // 1. Windows Chrome full suite
  const chromeRes = await withWindowsBrowser(chromePath, 'chrome', async cdp => {
    const envInfo = await loginAndReady(cdp, false);

    // Inline images: OSC 1337 red, Kitty f=100 green, Sixel blue
    await ctrl('emit-osc1337');
    const redPx = await until(async () => {
      const n = await countPaneColorPixels(cdp, 'red');
      return n >= 30 ? n : 0;
    }, 15000, 'Win Chrome OSC 1337 red pixels');

    await ctrl('emit-kitty');
    const greenPx = await until(async () => {
      const n = await countPaneColorPixels(cdp, 'green');
      return n >= 30 ? n : 0;
    }, 15000, 'Win Chrome Kitty green pixels');

    await ctrl('emit-sixel');
    const bluePx = await until(async () => {
      const n = await countPaneColorPixels(cdp, 'blue');
      return n >= 30 ? n : 0;
    }, 15000, 'Win Chrome Sixel blue pixels');

    // Single file drop
    await ctrl('start-capture', { name: 'win-drop-single.txt' });
    await cdp.evalJson(`(() => {
      const pane = document.querySelector('.terminal-pane');
      const dt = new DataTransfer();
      dt.items.add(new File(['hello-win-single\\n'], 'win-single.txt', { type: 'text/plain' }));
      pane.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }));
      return true;
    })()`);
    await ctrl('wait-dropped', { minFiles: 1, capture: 'win-drop-single.txt', expect: ['dropped-files', 'win-single.txt'] });

    // Multi (2) file drop
    await ctrl('start-capture', { name: 'win-drop-multi.txt' });
    await cdp.evalJson(`(() => {
      const pane = document.querySelector('.terminal-pane');
      const dt = new DataTransfer();
      dt.items.add(new File(['win-multi-one\\n'], 'win-multi-1.txt', { type: 'text/plain' }));
      dt.items.add(new File(['win-multi-two\\n'], 'win-multi-2.txt', { type: 'text/plain' }));
      pane.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer: dt }));
      return true;
    })()`);
    await ctrl('wait-dropped', { minFiles: 3, capture: 'win-drop-multi.txt', expectOrder: ['win-multi-1.txt', 'win-multi-2.txt'] });

    // Clipboard PNG paste
    await ctrl('start-capture', { name: 'win-clip-paste.txt' });
    await cdp.evalJson(`(() => {
      const ta = document.querySelector('.terminal-pane textarea.xterm-helper-textarea');
      ta.focus();
      if (document.activeElement !== ta) throw new Error('textarea not focused');
      const bin = atob(${JSON.stringify(clipPngB64)});
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      const dt = new DataTransfer();
      dt.items.add(new File([bytes], 'win-clip.png', { type: 'image/png' }));
      ta.dispatchEvent(new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: dt }));
      return true;
    })()`);
    await ctrl('wait-clip', { capture: 'win-clip-paste.txt' });

    await ctrl('verify-final-pty', { marker: 'win-chrome-final-ok.txt' });
    assert.equal(cdp.pageErrors.length, 0, `Chrome pageErrors: ${cdp.pageErrors.join('; ')}`);
    assert.equal(cdp.legacyCount, 0, `Chrome legacy requests: ${cdp.legacyCount}`);
    return { platform: envInfo.platform, redPx, greenPx, bluePx };
  });

  // 2. Windows Edge real browser verification
  const edgeRes = await withWindowsBrowser(edgePath, 'edge', async cdp => {
    const envInfo = await loginAndReady(cdp, true);
    await ctrl('emit-osc1337');
    const redPx = await until(async () => {
      const n = await countPaneColorPixels(cdp, 'red');
      return n >= 30 ? n : 0;
    }, 15000, 'Win Edge OSC 1337 red pixels');

    await ctrl('verify-final-pty', { marker: 'win-edge-final-ok.txt' });
    assert.equal(cdp.pageErrors.length, 0, `Edge pageErrors: ${cdp.pageErrors.join('; ')}`);
    assert.equal(cdp.legacyCount, 0, `Edge legacy requests: ${cdp.legacyCount}`);
    return { platform: envInfo.platform, redPx };
  });

  console.log(JSON.stringify({ ok: true, chrome: chromeRes, edge: edgeRes }));
}

main().catch(err => {
  console.error(err);
  process.exit(1);
});
