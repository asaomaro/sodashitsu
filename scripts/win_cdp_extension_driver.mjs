// Windows-native CDP driver for real `soda-desktop-webview.exe` (WebView2) extension lifecycle (T7.14.windows).
// Runs under Windows `node.exe` (v24+, native fetch & WebSocket, zero external deps).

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
    this.childSessions = new Map();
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
        if (msg.method === "Target.attachedToTarget" && msg.params?.sessionId) {
          this.childSessions.set(msg.params.sessionId, msg.params.targetInfo || {});
        } else if (msg.method === "Target.detachedFromTarget" && msg.params?.sessionId) {
          this.childSessions.delete(msg.params.sessionId);
        }
        const list = this.listeners.get(msg.method);
        if (list) for (const fn of list) fn(msg.params, msg.sessionId);
      }
    });
  }
  on(method, fn) {
    if (!this.listeners.has(method)) this.listeners.set(method, []);
    this.listeners.get(method).push(fn);
  }
  async send(method, params = {}, sessionId = undefined) {
    await this.ready;
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      const payload = { id, method, params };
      if (sessionId) payload.sessionId = sessionId;
      this.ws.send(JSON.stringify(payload));
    });
  }
  async eval(expression, sessionId = undefined) {
    const res = await this.send(
      "Runtime.evaluate",
      {
        expression,
        awaitPromise: true,
        returnByValue: true,
      },
      sessionId
    );
    if (res.exceptionDetails) {
      throw new Error(`Eval exception: ${JSON.stringify(res.exceptionDetails)}`);
    }
    return res.result ? res.result.value : undefined;
  }
  async evalAnyTarget(expression) {
    const sessions = [undefined, ...Array.from(this.childSessions.keys())];
    for (const sid of sessions) {
      try {
        const val = await this.eval(expression, sid);
        if (val) return { sessionId: sid || "main", value: val };
      } catch {
        // Child iframe target may detach during re-render or extension disable
      }
    }
    return null;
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

async function hasVisibleButtonAnyTarget(cdp, label) {
  const hit = await cdp.evalAnyTarget(`(() => {
    return Array.from(document.querySelectorAll('button')).some(
      (b) => b.offsetParent !== null && (b.textContent || '').trim() === ${JSON.stringify(label)}
    );
  })()`);
  return Boolean(hit);
}

async function hasTextAnyTarget(cdp, expected) {
  const hit = await cdp.evalAnyTarget(`(() => {
    return (document.body?.innerText || '').includes(${JSON.stringify(expected)});
  })()`);
  return Boolean(hit);
}

async function clickVisibleButtonAnyTarget(cdp, label) {
  const hit = await cdp.evalAnyTarget(`(() => {
    const btn = Array.from(document.querySelectorAll('button')).find(
      (b) => b.offsetParent !== null && (b.textContent || '').trim() === ${JSON.stringify(label)}
    );
    if (!btn) return null;
    btn.scrollIntoView({ block: 'center', inline: 'center' });
    const r = btn.getBoundingClientRect();
    return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  })()`);
  if (!hit || !hit.value) {
    throw new Error(`Visible button not found in any target: ${label}`);
  }
  let x = hit.value.x;
  let y = hit.value.y;
  if (hit.sessionId !== "main") {
    const iframeOffset = await cdp.eval(`(() => {
      const iframes = Array.from(document.querySelectorAll('iframe')).filter((f) => {
        const r = f.getBoundingClientRect();
        return r.width > 0 && r.height > 0;
      });
      if (iframes.length === 0) return null;
      const r = iframes[0].getBoundingClientRect();
      return { x: r.left, y: r.top };
    })()`);
    if (!iframeOffset) {
      throw new Error(`Visible display iframe not found in main document for button: ${label}`);
    }
    x += iframeOffset.x;
    y += iframeOffset.y;
  }
  await cdp.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
  await cdp.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
  await cdp.send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 });
  return hit.sessionId;
}

async function loginAndOpenExtensionApp(cdp, token, title, buttonText) {
  // Confirm login screen is shown and extension button is absent before login (incognito boundary)
  await waitUntil(async () => {
    const hasPw = await cdp.eval(`Boolean(document.querySelector('input[type="password"]'))`);
    if (!hasPw) return false;
    const hasExtBtn = await hasVisibleButtonAnyTarget(cdp, buttonText);
    return !hasExtBtn;
  }, "login screen without extension controls");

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

  let clickedTab = false;
  try {
    await waitUntil(
      async () => {
        // Dismiss onboarding modal if shown
        const skipped = await cdp.eval(`(() => {
          for (const b of document.querySelectorAll('button')) {
            if (b.offsetParent !== null && (b.textContent || '').trim() === 'スキップ') {
              b.click();
              return true;
            }
          }
          return false;
        })()`);
        if (skipped) return false;

        if (await hasVisibleButtonAnyTarget(cdp, buttonText)) {
          return true;
        }

        if (!clickedTab) {
          const opened = await cdp.eval(`(() => {
            if ((document.body?.innerText || '').includes('sdk-app')) return false;
            const candidates = Array.from(document.querySelectorAll('button, [role="tab"]')).filter(
              (el) => el.offsetParent !== null
            );
            for (const el of candidates) {
              const label = ((el.getAttribute('aria-label') || '') + ' ' + (el.textContent || '')).trim();
              if (label.includes(${JSON.stringify(title)}) || label.includes('タブ 2')) {
                el.click();
                return true;
              }
            }
            return false;
          })()`);
          if (opened) clickedTab = true;
        }
        return false;
      },
      `extension app button ${buttonText}`,
      20000,
      200
    );
  } catch (err) {
    const diag = [];
    for (const sid of [undefined, ...Array.from(cdp.childSessions.keys())]) {
      const info = await cdp
        .eval(`({ href: location.href, text: (document.body?.innerText || '').slice(0, 250) })`, sid)
        .catch(() => null);
      if (info) diag.push({ sessionId: sid || "main", ...info });
    }
    throw new Error(`${err.message} | targets=${JSON.stringify(diag)}`);
  }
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
  const title = args.title || "SDK desktop";
  const buttonText = args.button || "増やす";
  const countPrefix = args["count-prefix"] || "SDK app count ";
  const controlPort = args["control-port"] ? Number(args["control-port"]) : null;
  const origin = `http://127.0.0.1:${sodaPort}`;

  const target = await waitForTarget(cdpPort, `${origin}/`);
  const cdp = new CdpClient(target.webSocketDebuggerUrl);
  await cdp.ready;

  const pageErrors = [];
  let capturedActionPayload = null;
  let capturedActionStatus = null;
  let actionRequestId = null;

  cdp.on("Runtime.exceptionThrown", (p) => pageErrors.push(p.exceptionDetails?.text || JSON.stringify(p)));
  cdp.on("Target.attachedToTarget", (p) => {
    if (p?.sessionId) {
      cdp.send("Runtime.enable", {}, p.sessionId).catch(() => {});
    }
  });
  cdp.on("Network.requestWillBeSent", (p) => {
    if (
      p.request?.method === "POST" &&
      typeof p.request?.url === "string" &&
      p.request.url.endsWith("/api/v1/displays/action")
    ) {
      actionRequestId = p.requestId;
      if (typeof p.request.postData === "string") {
        try {
          capturedActionPayload = JSON.parse(p.request.postData);
        } catch {
          capturedActionPayload = p.request.postData;
        }
      }
    }
  });
  cdp.on("Network.responseReceived", (p) => {
    if (actionRequestId && p.requestId === actionRequestId) {
      capturedActionStatus = p.response?.status ?? null;
    }
  });

  await cdp.send("Runtime.enable");
  await cdp.send("Page.enable");
  await cdp.send("Network.enable");
  await cdp.send("Target.setAutoAttach", {
    autoAttach: true,
    waitForDebuggerOnStart: false,
    flatten: true,
  });

  try {
    if (mode === "operate") {
      await loginAndOpenExtensionApp(cdp, token, title, buttonText);

      await waitUntil(() => hasTextAnyTarget(cdp, `${countPrefix}0`), `initial count ${countPrefix}0`);
      await clickVisibleButtonAnyTarget(cdp, buttonText);
      await waitUntil(() => hasTextAnyTarget(cdp, `${countPrefix}1`), `incremented count ${countPrefix}1`);
      await waitUntil(
        () => capturedActionPayload !== null && capturedActionStatus !== null,
        "captured displays/action request"
      );

      if (pageErrors.length > 0) {
        throw new Error(`Page errors observed: ${JSON.stringify(pageErrors)}`);
      }
      console.log(
        JSON.stringify({
          mode,
          pageErrors,
          initialCount: 0,
          afterIncrementCount: 1,
          actionStatus: capturedActionStatus,
          actionPayload: capturedActionPayload,
        })
      );
    } else if (mode === "relogin-and-disable") {
      if (!controlPort) {
        throw new Error("--control-port is required for relogin-and-disable mode");
      }
      await loginAndOpenExtensionApp(cdp, token, title, buttonText);
      await waitUntil(() => hasTextAnyTarget(cdp, `${countPrefix}1`), `persisted count ${countPrefix}1`);

      // Trigger disable on the Python orchestrator while this WebView2 window remains open
      const ctlRes = await fetch(`http://127.0.0.1:${controlPort}/disable`, { method: "POST" });
      if (!ctlRes.ok) {
        const body = await ctlRes.text().catch(() => "");
        throw new Error(`Control /disable failed: HTTP ${ctlRes.status} ${body}`);
      }
      const ctlJson = await ctlRes.json();

      // Verify the open WebView2 UI reflects extension disable ("増やす" disappears across all targets)
      await waitUntil(
        async () => !(await hasVisibleButtonAnyTarget(cdp, buttonText)),
        `button ${buttonText} removed after disable`
      );

      if (pageErrors.length > 0) {
        throw new Error(`Page errors observed: ${JSON.stringify(pageErrors)}`);
      }
      console.log(
        JSON.stringify({
          mode,
          pageErrors,
          requiresRelogin: true,
          persistedCount: 1,
          buttonRemovedAfterDisable: true,
          disableControl: ctlJson,
        })
      );
    } else {
      throw new Error(`Unknown mode: ${mode}`);
    }
  } finally {
    cdp.close();
  }
}

main().catch((err) => {
  console.error(err?.stack || String(err));
  process.exit(1);
});
