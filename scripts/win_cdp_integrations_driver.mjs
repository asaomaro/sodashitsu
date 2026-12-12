#!/usr/bin/env node
/**
 * Windows-native (win32) CDP driver for T13.04.windows.
 * Runs under Windows `node.exe` (v24+, native fetch + WebSocket, zero external deps).
 * Verifies real Windows Chrome (`chrome.exe`) and Windows Edge (`msedge.exe`) against
 * isolated `soda` + `sodactl`:
 * - Chrome: Win32/UA, IME Japanese composition -> real PTY, ARIA + Escape focus return + browser keyboard PTY command,
 *   `sodactl ask` (<ask-form> shadowRoot title + answer + submit -> exit 0 JSON),
 *   `sodactl display set`/`close` ([data-display-grip] show & hide), pageErrors===0, legacyCount===0
 * - Edge: Win32/Edg/ UA, IME Japanese composition -> real PTY, pageErrors===0, legacyCount===0
 */
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

assert.equal(process.platform, 'win32', `must run under Windows node.exe, got ${process.platform}`);

const [, , sodaUrl, sodaToken, controlUrl, controlSecret, chromePath, edgePath] = process.argv;
assert.ok(sodaUrl && sodaToken && controlUrl && controlSecret && chromePath && edgePath, 'missing args');

const LEGACY_PATHS = ['/api/login', '/api/session', '/api/login-settings', '/api/workspaces', '/ws'];

function isLegacyUrl(rawUrl) {
  if (!rawUrl) return false;
  if (rawUrl.includes('/legacy') || rawUrl.includes('legacy-')) return true;
  try {
    const pathname = new URL(rawUrl).pathname;
    return LEGACY_PATHS.some(p => pathname === p || pathname.startsWith(p + '/'));
  } catch {
    return false;
  }
}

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
    this.paneStreamReady = false;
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
        if (isLegacyUrl(msg.params?.request?.url || '')) this.legacyCount++;
      } else if (msg.method === 'Network.webSocketFrameReceived') {
        const payload = msg.params?.response?.payloadData || '';
        if (payload.includes('terminal_commit') || payload.includes('pane_output') || payload.includes('pane_snapshot')) {
          this.paneStreamReady = true;
        }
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

  async pressKey(key, code, vk) {
    await this.send('Input.dispatchKeyEvent', {
      type: 'keyDown', key, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk,
    });
    await this.send('Input.dispatchKeyEvent', {
      type: 'keyUp', key, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk,
    });
  }

  close() {
    try { this.ws?.close(); } catch {}
  }
}

async function withWindowsBrowser(exePath, label, fn) {
  const port = await getFreePort();
  const profileDir = mkdtempSync(join(tmpdir(), `soda-win-cdp-int-${label}-`));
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

  await until(async () => {
    return await cdp.evalJson(`(() => {
      const btns = Array.from(document.querySelectorAll('button'));
      const skip = btns.find(b => (b.textContent || '').trim() === 'スキップ' && b.offsetParent !== null);
      if (skip) { skip.click(); return false; }
      return Boolean(document.querySelector('.terminal-pane textarea.xterm-helper-textarea'));
    })()`);
  }, 15000, 'terminal pane ready');

  await until(() => cdp.paneStreamReady, 15000, 'browser pane stream ready');

  return envInfo;
}

async function composeIme(cdp, text) {
  const half = text.slice(0, Math.max(1, Math.floor(text.length / 2)));
  await cdp.evalJson(`(() => {
    const ta = document.querySelector('.terminal-pane textarea.xterm-helper-textarea');
    ta.focus();
    if (document.activeElement !== ta) throw new Error('textarea not focused for IME');
    return true;
  })()`);
  await cdp.send('Input.imeSetComposition', {
    text: half,
    selectionStart: half.length,
    selectionEnd: half.length,
  });
  await cdp.send('Input.insertText', { text });
}

async function main() {
  // 1. Windows Chrome full suite
  const chromeRes = await withWindowsBrowser(chromePath, 'chrome', async cdp => {
    const envInfo = await loginAndReady(cdp, false);

    // (a) IME Japanese composition -> real PTY
    await ctrl('start-capture', { name: 'win-chrome-ime.txt' });
    await composeIme(cdp, '日本語連携確認');
    await ctrl('wait-ime', { capture: 'win-chrome-ime.txt', expect: '日本語連携確認' });

    // (b) ARIA landmarks + menu open -> Escape focus return + browser keyboard command into real PTY
    const ariaOk = await cdp.evalJson(`(() => {
      const nav = document.querySelector('[aria-label="画面の切り替え"]');
      const notices = document.querySelector('[aria-label="通知の一覧"]');
      const menu = document.querySelector('button[data-sidebar-act="menu"]');
      return Boolean(nav && notices && menu);
    })()`);
    assert.ok(ariaOk, 'expected primary ARIA elements (nav, notices, menu)');

    await cdp.evalJson(`(() => {
      const menu = document.querySelector('button[data-sidebar-act="menu"]');
      menu.focus();
      menu.click();
      return true;
    })()`);

    await until(async () => {
      return await cdp.evalJson(`Boolean(document.querySelector('[role="menu"]'))`);
    }, 5000, 'context menu open');

    await cdp.pressKey('Escape', 'Escape', 27);

    await until(async () => {
      return await cdp.evalJson(`!document.querySelector('[role="menu"]')`);
    }, 5000, 'context menu closed on Escape');

    const focusReturn = await cdp.evalJson(`(() => {
      const el = document.activeElement;
      if (!el) return { ok: false, desc: 'null' };
      const ok = Boolean(el.closest('.xterm')) || (el.className || '').includes('sidebar-footer-menu') || el.getAttribute('data-sidebar-act') === 'menu';
      return { ok, desc: el.tagName + '.' + (el.className || '') };
    })()`);
    assert.ok(focusReturn.ok, `unexpected focus after Escape: ${JSON.stringify(focusReturn)}`);

    // Focus terminal and type a real command from Windows Chrome keyboard via CDP Input.insertText + Enter
    await cdp.evalJson(`(() => {
      const ta = document.querySelector('.terminal-pane textarea.xterm-helper-textarea');
      ta.focus();
      if (document.activeElement !== ta) throw new Error('terminal focus failed');
      return true;
    })()`);
    await cdp.send('Input.insertText', { text: 'touch win-chrome-kbd-ok.txt' });
    await cdp.pressKey('Enter', 'Enter', 13);
    await ctrl('wait-work-file', { name: 'win-chrome-kbd-ok.txt' });

    // (c) `sodactl ask` -> <ask-form> shadowRoot title + answer + submit -> exit 0 JSON
    await ctrl('start-ask');
    await until(async () => {
      return await cdp.evalJson(`(() => {
        const dlg = document.querySelector('dialog[open]');
        if (!dlg) return false;
        const form = dlg.querySelector('ask-form');
        const sr = form && form.shadowRoot;
        const h1 = sr && sr.querySelector('h1[data-ask-title]');
        return Boolean(h1 && (h1.textContent || '').includes('Windows CLI統合テスト質問'));
      })()`);
    }, 15000, 'ask dialog open with shadowRoot h1[data-ask-title]');

    await cdp.evalJson(`(() => {
      const dlg = document.querySelector('dialog[open]');
      const sr = dlg.querySelector('ask-form').shadowRoot;
      const tb = sr.querySelector('textarea, input[type="text"]');
      if (!tb) throw new Error('ask-form text input not found');
      const proto = tb.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      Object.getOwnPropertyDescriptor(proto, 'value').set.call(tb, 'Windows統合OK');
      tb.dispatchEvent(new Event('input', { bubbles: true }));
      const opts = Array.from(sr.querySelectorAll('button, label, input[type="radio"]'));
      const adopt = opts.find(el => (el.textContent || '').includes('採用する'));
      if (!adopt) throw new Error('ask-form adopt option not found');
      adopt.click();
      return true;
    })()`);

    await until(async () => {
      return await cdp.evalJson(`(() => {
        const dlg = document.querySelector('dialog[open]');
        const sr = dlg && dlg.querySelector('ask-form')?.shadowRoot;
        const submit = sr && sr.querySelector('button[data-ask-submit]');
        if (!submit || submit.disabled) return false;
        submit.click();
        return true;
      })()`);
    }, 5000, 'ask-form submit enabled & clicked');

    await until(async () => {
      return await cdp.evalJson(`!document.querySelector('dialog[open]')`);
    }, 10000, 'ask dialog closed');
    await ctrl('wait-ask');

    // (d) `sodactl display set` / `close`
    await ctrl('display-set');
    await until(async () => {
      return await cdp.evalJson(`Boolean(document.querySelector('[data-display-grip][aria-label*="Smoke Panel"]'))`);
    }, 15000, 'display panel visible');

    await ctrl('display-close');
    await until(async () => {
      return await cdp.evalJson(`!document.querySelector('[data-display-grip][aria-label*="Smoke Panel"]')`);
    }, 15000, 'display panel hidden');

    await ctrl('verify-final-pty', { marker: 'win-chrome-int-ok.txt' });
    assert.equal(cdp.pageErrors.length, 0, `Chrome pageErrors: ${cdp.pageErrors.join('; ')}`);
    assert.equal(cdp.legacyCount, 0, `Chrome legacy requests: ${cdp.legacyCount}`);
    return { platform: envInfo.platform, focusReturn: focusReturn.desc };
  });

  // 2. Windows Edge real browser verification
  const edgeRes = await withWindowsBrowser(edgePath, 'edge', async cdp => {
    const envInfo = await loginAndReady(cdp, true);
    await ctrl('start-capture', { name: 'win-edge-ime.txt' });
    await composeIme(cdp, 'エッジ日本語');
    await ctrl('wait-ime', { capture: 'win-edge-ime.txt', expect: 'エッジ日本語' });
    await ctrl('verify-final-pty', { marker: 'win-edge-int-ok.txt' });
    assert.equal(cdp.pageErrors.length, 0, `Edge pageErrors: ${cdp.pageErrors.join('; ')}`);
    assert.equal(cdp.legacyCount, 0, `Edge legacy requests: ${cdp.legacyCount}`);
    return { platform: envInfo.platform };
  });

  console.log(JSON.stringify({ ok: true, chrome: chromeRes, edge: edgeRes }));
}

main().catch(err => {
  console.error(err);
  process.exit(1);
});
