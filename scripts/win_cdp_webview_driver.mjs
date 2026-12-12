// Windows-native CDP driver for real `soda-desktop-webview.exe` (WebView2).
// Runs under Windows `node.exe` (v24+, native fetch & WebSocket, zero external deps).
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { deflateSync } from "node:zlib";

function makeSolidPng(width, height, r, g, b, a = 255) {
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  const crcTable = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    crcTable[n] = c >>> 0;
  }
  const crc32 = (buf) => {
    let c = 0xffffffff;
    for (let i = 0; i < buf.length; i++) c = crcTable[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
    return (c ^ 0xffffffff) >>> 0;
  };
  const chunk = (type, data) => {
    const t = Buffer.from(type, "ascii");
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length, 0);
    const body = Buffer.concat([t, data]);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(crc32(body), 0);
    return Buffer.concat([len, body, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const rows = [];
  for (let y = 0; y < height; y++) {
    const row = Buffer.alloc(1 + width * 4);
    row[0] = 0;
    for (let x = 0; x < width; x++) {
      row[1 + x * 4] = r;
      row[2 + x * 4] = g;
      row[3 + x * 4] = b;
      row[4 + x * 4] = a;
    }
    rows.push(row);
  }
  const idat = deflateSync(Buffer.concat(rows));
  return Buffer.concat([sig, chunk("IHDR", ihdr), chunk("IDAT", idat), chunk("IEND", Buffer.alloc(0))]);
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function waitForTarget(cdpPort, urlPrefix, timeoutMs = 20000) {
  const deadline = Date.now() + timeoutMs;
  let lastErr = null;
  while (Date.now() < deadline) {
    try {
      const res = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
      if (res.ok) {
        const list = await res.json();
        const hit = list.find(
          (t) => t.type === "page" && typeof t.url === "string" && t.url.startsWith(urlPrefix) && t.webSocketDebuggerUrl
        );
        if (hit) return hit;
      }
    } catch (e) {
      lastErr = e;
    }
    await sleep(150);
  }
  throw new Error(`CDP target not found on port ${cdpPort} for ${urlPrefix}: ${lastErr}`);
}

class CdpClient {
  constructor(wsUrl) {
    this.ws = new WebSocket(wsUrl);
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
    this.ready = new Promise((resolve, reject) => {
      this.ws.addEventListener("open", () => resolve());
      this.ws.addEventListener("error", (e) => reject(new Error(`CDP WS error: ${e.message || e}`)));
    });
    this.ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(String(ev.data));
      if (msg.id) {
        const p = this.pending.get(msg.id);
        if (p) {
          this.pending.delete(msg.id);
          if (msg.error) p.reject(new Error(`CDP ${msg.error.code}: ${msg.error.message}`));
          else p.resolve(msg.result);
        }
      } else if (msg.method) {
        const list = this.listeners.get(msg.method);
        if (list) for (const fn of list) fn(msg.params);
      }
    });
  }
  on(method, fn) {
    if (!this.listeners.has(method)) this.listeners.set(method, []);
    this.listeners.get(method).push(fn);
  }
  async send(method, params = {}) {
    await this.ready;
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  async eval(expression) {
    const res = await this.send("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (res.exceptionDetails) {
      throw new Error(`Eval exception: ${JSON.stringify(res.exceptionDetails)}`);
    }
    return res.result ? res.result.value : undefined;
  }
  async pressKey(key, code, vk) {
    await this.send("Input.dispatchKeyEvent", {
      type: "keyDown",
      key,
      code,
      windowsVirtualKeyCode: vk,
      nativeVirtualKeyCode: vk,
    });
    await this.send("Input.dispatchKeyEvent", {
      type: "keyUp",
      key,
      code,
      windowsVirtualKeyCode: vk,
      nativeVirtualKeyCode: vk,
    });
  }
  close() {
    try {
      this.ws.close();
    } catch {}
  }
}

async function waitUntil(fn, label, timeoutMs = 15000, intervalMs = 120) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const val = await fn();
    if (val) return val;
    await sleep(intervalMs);
  }
  throw new Error(`Timeout waiting for: ${label}`);
}

async function focusXterm(cdp) {
  await waitUntil(
    () =>
      cdp.eval(`(() => {
        const host = document.querySelector('.terminal-pane .xterm') || document.querySelector('.terminal-pane');
        if (host) host.click();
        const ta = document.querySelector('textarea.xterm-helper-textarea');
        if (!ta) return false;
        ta.focus();
        return document.activeElement === ta;
      })()`),
    "xterm textarea focused"
  );
}

async function loginAndReady(cdp, token, state, selector = "textarea.xterm-helper-textarea") {
  await waitUntil(
    () => cdp.eval(`Boolean(document.querySelector('input[type="password"]'))`),
    "login password input"
  );
  await cdp.eval(`(() => {
    const input = document.querySelector('input[type="password"]');
    const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set;
    setter.call(input, ${JSON.stringify(token)});
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
  await waitUntil(
    () =>
      cdp.eval(`(() => {
        const btn = document.querySelector('button[type="submit"]');
        return Boolean(btn && !btn.disabled);
      })()`),
    "login submit enabled"
  );
  await cdp.eval(`document.querySelector('button[type="submit"]').click()`);
  try {
    await waitUntil(
      () =>
        cdp.eval(`(() => {
          for (const b of document.querySelectorAll('button')) {
            if (b.offsetParent !== null && (b.textContent || '').trim() === 'スキップ') {
              b.click();
              return false;
            }
          }
          return Boolean(document.querySelector(${JSON.stringify(selector)}));
        })()`),
      "terminal pane ready"
    );
  } catch (err) {
    const diag = await cdp.eval(`({ href: location.href, text: (document.body?.innerText || '').slice(0, 300) })`).catch(() => ({}));
    throw new Error(`${err.message} | diag=${JSON.stringify(diag)}`);
  }
  await waitUntil(() => state.paneStreamReady, "pane WS stream ready");
  await focusXterm(cdp);
}

async function countRedPixels(cdp) {
  const rect = await cdp.eval(`(() => {
    const el = document.querySelector('.terminal-pane');
    if (!el) return null;
    const r = el.getBoundingClientRect();
    return { x: r.x, y: r.y, width: r.width, height: r.height };
  })()`);
  if (!rect || rect.width < 50 || rect.height < 50) return 0;
  const shot = await cdp.send("Page.captureScreenshot", {
    format: "png",
    clip: { x: rect.x, y: rect.y, width: rect.width, height: rect.height, scale: 1 },
  });
  return await cdp.eval(`(async () => {
    const bin = atob(${JSON.stringify(shot.data)});
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    const bmp = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
    const c = document.createElement('canvas');
    c.width = bmp.width;
    c.height = bmp.height;
    const ctx = c.getContext('2d');
    ctx.drawImage(bmp, 0, 0);
    const data = ctx.getImageData(0, 0, c.width, c.height).data;
    let count = 0;
    for (let i = 0; i < data.length; i += 4) {
      if (data[i] > 180 && data[i + 1] < 80 && data[i + 2] < 80) count++;
    }
    return count;
  })()`);
}

async function main() {
  const args = Object.fromEntries(
    process.argv.slice(2).map((a) => {
      const idx = a.indexOf("=");
      return idx === -1 ? [a.replace(/^--/, ""), "true"] : [a.slice(0, idx).replace(/^--/, ""), a.slice(idx + 1)];
    })
  );
  const mode = args.mode;
  const cdpPort = Number(args["cdp-port"]);
  const sodaPort = Number(args["soda-port"]);
  const token = args.token || "";
  const workDirLinux = args["work-dir-linux"] || "";
  const workDirWin = args["work-dir-win"] || "";
  const origin = `http://127.0.0.1:${sodaPort}`;

  const target = await waitForTarget(cdpPort, `${origin}/`);
  const cdp = new CdpClient(target.webSocketDebuggerUrl);
  await cdp.ready;

  const pageErrors = [];
  const state = {
    paneStreamReady: false,
    clipboardImageStatus: null,
  };
  cdp.on("Runtime.exceptionThrown", (p) => pageErrors.push(p.exceptionDetails?.text || JSON.stringify(p)));
  cdp.on("Network.webSocketFrameReceived", (p) => {
    const payload = p.response?.payloadData || "";
    if (payload.includes("terminal_commit") || payload.includes("pane_output") || payload.includes("pane_snapshot")) {
      state.paneStreamReady = true;
    }
  });
  cdp.on("Network.responseReceived", (p) => {
    if (p.response?.url?.includes("/clipboard-image")) {
      state.clipboardImageStatus = p.response.status;
    }
  });
  await cdp.send("Runtime.enable");
  await cdp.send("Page.enable");
  await cdp.send("Network.enable");

  try {
    if (mode === "ordinary") {
      await loginAndReady(cdp, token, state);

      // Focus xterm textarea
      await cdp.eval(`(() => {
        const ta = document.querySelector('.terminal-pane .xterm-helper-textarea');
        if (ta) ta.focus();
      })()`);

      // 1. Set same-run guard env var + Japanese IME composition & commit
      const imeFileLinux = `${workDirLinux}/ime.txt`;
      const imeFileWin = join(workDirWin, "ime.txt");
      await cdp.send("Input.imeSetComposition", { text: "日本語", selectionStart: 3, selectionEnd: 3 });
      await cdp.send("Input.insertText", {
        text: `export WIN_WV_RUN_GUARD=alive_wv2; printf '%s\\n' 'WIN_WV_IME_日本語確認' > '${imeFileLinux}'`,
      });
      await cdp.pressKey("Enter", "Enter", 13);
      await waitUntil(() => {
        if (!existsSync(imeFileWin)) return false;
        return readFileSync(imeFileWin, "utf8").includes("WIN_WV_IME_日本語確認");
      }, "Japanese IME output in PTY");

      // 2. Clipboard PNG paste on focused xterm-helper-textarea (verify both HTTP 200 and PTY path delivery)
      const clipCaptureLinux = `${workDirLinux}/clip.txt`;
      const clipCaptureWin = join(workDirWin, "clip.txt");
      await cdp.send("Input.insertText", { text: `printf '%s\\n' ` });
      const clipPngB64 = makeSolidPng(8, 8, 20, 180, 60).toString("base64");
      const pasteDiag = await cdp.eval(`(() => {
        const pane = document.querySelector('.terminal-pane');
        if (pane) pane.click();
        const ta = document.querySelector('.terminal-pane textarea.xterm-helper-textarea');
        ta.focus();
        const focused = document.activeElement === ta;
        const bin = atob(${JSON.stringify(clipPngB64)});
        const bytes = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
        const file = new File([bytes], 'wv2-clip.png', { type: 'image/png' });
        const dt = new DataTransfer();
        dt.items.add(file);
        const ev = new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true });
        ta.dispatchEvent(ev);
        return { focused, activeTag: document.activeElement?.tagName, activeClass: document.activeElement?.className };
      })()`);
      if (!pasteDiag.focused) {
        throw new Error(`xterm textarea not focused before paste: ${JSON.stringify(pasteDiag)}`);
      }
      await waitUntil(
        () => state.clipboardImageStatus !== null,
        `clipboard-image response (status=${state.clipboardImageStatus})`
      );
      if (state.clipboardImageStatus !== 200 && state.clipboardImageStatus !== 201) {
        throw new Error(`clipboard-image returned HTTP ${state.clipboardImageStatus}`);
      }
      await sleep(300);
      await cdp.send("Input.insertText", { text: ` > '${clipCaptureLinux}'` });
      await cdp.pressKey("Enter", "Enter", 13);
      const pastedPath = await waitUntil(() => {
        if (!existsSync(clipCaptureWin)) return false;
        const txt = readFileSync(clipCaptureWin, "utf8").trim();
        return txt.includes("clipboard-images") && txt.endsWith(".png") ? txt : false;
      }, "clipboard image path delivered to PTY");

      // 3. Inline image (OSC 1337) real rendering
      const redPng = makeSolidPng(24, 24, 230, 30, 30);
      const redB64 = redPng.toString("base64");
      await cdp.send("Input.insertText", {
        text: `printf '\\033]1337;File=inline=1;size=${redPng.length};width=4;height=2;preserveAspectRatio=0:${redB64}\\007\\n'`,
      });
      await cdp.pressKey("Enter", "Enter", 13);
      const redPixels = await waitUntil(async () => {
        const n = await countRedPixels(cdp);
        return n >= 30 ? n : 0;
      }, "OSC 1337 red pixels");

      // 4. External origin navigation blocked by permits_navigation
      await cdp.eval(`(() => { try { window.location.href = 'https://example.invalid/'; } catch {} })()`);
      await sleep(700);
      const afterExtOrigin = await cdp.eval(`window.location.origin`);
      if (afterExtOrigin !== origin) {
        throw new Error(`External navigation was not blocked: origin=${afterExtOrigin}`);
      }

      console.log(
        JSON.stringify({
          mode,
          pageErrors,
          imeOk: true,
          clipboardImageStatus: state.clipboardImageStatus,
          pastedPath,
          inlineImageRedPixels: redPixels,
          externalNavBlocked: true,
          originAfterExternalAttempt: afterExtOrigin,
        })
      );
    } else if (mode === "relaunch-incognito") {
      await waitUntil(
        () => cdp.eval(`Boolean(document.querySelector('input[type="password"]'))`),
        "incognito relaunch login screen"
      );
      const hasTerminal = await cdp.eval(`Boolean(document.querySelector('.terminal-pane'))`);
      if (hasTerminal) {
        throw new Error("Incognito boundary violated: terminal pane visible without login");
      }
      console.log(
        JSON.stringify({
          mode,
          pageErrors,
          requiresLogin: true,
          hasTerminal,
        })
      );
    } else if (mode === "agent") {
      const expectedHref = args["expected-href"];
      const initialHref = await cdp.eval(`window.location.href`);
      if (initialHref !== expectedHref) {
        throw new Error(`Pinned agent URL mismatch: got ${initialHref}, expected ${expectedHref}`);
      }
      await loginAndReady(cdp, token, state);

      // Verify same-run PTY continuity (WIN_WV_RUN_GUARD from ordinary session)
      const agentFileLinux = `${workDirLinux}/agent.txt`;
      const agentFileWin = join(workDirWin, "agent.txt");
      await cdp.eval(`(() => {
        const ta = document.querySelector('textarea.xterm-helper-textarea');
        if (ta) ta.focus();
      })()`);
      await cdp.send("Input.insertText", {
        text: `printf 'WIN_WV_AGENT_SAME_RUN:%s\\n' "$WIN_WV_RUN_GUARD" > '${agentFileLinux}'`,
      });
      await cdp.pressKey("Enter", "Enter", 13);
      await waitUntil(() => {
        if (!existsSync(agentFileWin)) return false;
        return readFileSync(agentFileWin, "utf8").includes("WIN_WV_AGENT_SAME_RUN:alive_wv2");
      }, "same-run PTY guard variable");

      // Verify pinned navigation block (attempting to leave pinned fragment URL)
      await cdp.eval(`(() => { try { window.location.href = ${JSON.stringify(origin + "/")}; } catch {} })()`);
      await sleep(700);
      const hrefAfterEscape = await cdp.eval(`window.location.href`);
      if (hrefAfterEscape !== expectedHref) {
        throw new Error(`Pinned agent navigation was not blocked: got ${hrefAfterEscape}`);
      }

      console.log(
        JSON.stringify({
          mode,
          pageErrors,
          pinnedUrlOk: true,
          sameRunMarkerOk: true,
          pinnedNavBlocked: true,
          hrefAfterEscape,
        })
      );
    } else {
      throw new Error(`Unknown mode: ${mode}`);
    }

    if (pageErrors.length > 0) {
      throw new Error(`Page errors observed: ${JSON.stringify(pageErrors)}`);
    }
  } finally {
    cdp.close();
  }
}

main().catch((err) => {
  console.error(err?.stack || String(err));
  process.exit(1);
});
