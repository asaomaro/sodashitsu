import assert from "node:assert/strict";
import { randomBytes, randomUUID } from "node:crypto";
import { request as httpRequest } from "node:http";
import { createInterface } from "node:readline";
import { chromium } from "@playwright/test";

const managementOrigin = process.env.SODA_PREVIEW_BROWSER_ORIGIN;
const publicSpace = managementOrigin && new URL(managementOrigin).host;
const browser = await chromium.launch(publicSpace ? { args: [`--ip-address-space-overrides=${publicSpace}=public`] } : {});
const context = await browser.newContext();
const views = new Map();
const trace = [];

async function open({ key, management, endpoint, session, navigation }) {
  if (session) {
    const separator = session.indexOf("=");
    await context.addCookies([{
      name: session.slice(0, separator),
      value: session.slice(separator + 1),
      url: management,
      httpOnly: true,
      sameSite: "Strict",
    }]);
  }
  const page = await context.newPage();
  // Use a real management response so Chromium classifies the parent as loopback.
  // The authenticated Vue view is exercised in the browser integration work.
  const parent = new URL("/api/v1/state", management).href;
  const actualParent = await page.goto(parent, { timeout: 5000 });
  assert.equal(actualParent?.status(), 200);
  trace.push("parent loaded");
  page.on("response", response => {
    const route = new URL(response.url());
    if (route.origin === endpoint.origin) trace.push(`response ${route.pathname} ${response.status()}`);
  });
  page.on("requestfailed", request => {
    const route = new URL(request.url());
    if (route.origin === endpoint.origin) trace.push(`failed ${route.pathname} ${request.failure()?.errorText}`);
  });
  page.on("pageerror", error => trace.push(`browser exception ${error.name}`));
  let authorized = false;
  let fragmentRemoved = false;
  let bootstrap = false;
  const issuedTicket = new URL(endpoint.url).hash.slice(1);
  const authorization = page.waitForResponse(response => {
    const target = new URL(response.url());
    if (target.origin !== endpoint.origin || target.pathname !== "/.soda-preview/authorize") return false;
    const request = response.request();
    const sentFrom = new URL(request.frame().url());
    fragmentRemoved = !sentFrom.hash;
    authorized = target.search === "" && request.method() === "POST" && request.postData() === issuedTicket;
    return true;
  }, { timeout: 8000 });
  page.on("request", request => {
    const target = new URL(request.url());
    if (target.origin === endpoint.origin) trace.push(`request ${request.method()} ${target.pathname}`);
    if (target.origin === endpoint.origin && target.pathname === "/.soda-preview/bootstrap") {
      bootstrap = request.method() === "GET" && !target.search && !request.headers()["referer"];
      trace.push(`bootstrap metadata clean=${bootstrap}`);
    }
  });
  await page.evaluate(({ url, origin, navigation }) => {
    const iframe = document.createElement("iframe");
    iframe.sandbox = "allow-scripts allow-same-origin allow-forms allow-downloads";
    iframe.allow = `local-network-access ${origin}; local-network ${origin}; loopback-network ${origin}`;
    iframe.referrerPolicy = "no-referrer";
    const authorized = event => {
      if (event.origin !== origin || event.source !== iframe.contentWindow
          || event.data?.type !== "soda-preview-authorized") return;
      window.removeEventListener("message", authorized);
      iframe.contentWindow.postMessage({ type: "soda-preview-navigate", navigation_id: navigation }, origin);
    };
    window.addEventListener("message", authorized);
    iframe.src = url;
    document.body.append(iframe);
  }, { ...endpoint, navigation });
  const reply = await authorization;
  const headers = await reply.request().allHeaders();
  trace.push(`authorization metadata origin=${headers.origin === endpoint.origin} body=${authorized} fragment-cleared=${fragmentRemoved}`);
  assert.equal(reply.status(), 204);
  assert(authorized && bootstrap && fragmentRemoved && headers.origin === endpoint.origin, "browser did not clear the fragment and make the expected local authorization");
  trace.push("authorization checks passed");
  const cookie = (await reply.headerValues("set-cookie"))[0] ?? "";
  assert(/^__Host-soda-preview=[\w-]+; Path=\/; HttpOnly; Secure; SameSite=None; Max-Age=\d+$/.test(cookie));
  trace.push("authorization cookie attributes checked");
  await page.frameLocator("iframe").locator("[data-preview-app]").waitFor({ timeout: 10000 });
  const frame = page.frames().find(frame => frame.url() === `${endpoint.origin}/`);
  assert(frame, "browser did not navigate to the app without the bootstrap fragment");
  const cookies = await context.cookies(endpoint.origin);
  const access = cookies.find(cookie => cookie.name === "__Host-soda-preview");
  assert(access?.secure && access.httpOnly && access.sameSite === "None");
  assert(cookies.some(cookie => cookie.name === "session" && cookie.value === "fixture"));
  const parentCookies = await context.cookies(management);
  assert(parentCookies.some(cookie => cookie.name === "soda_rust_session"));
  assert(!cookies.some(cookie => cookie.name === "soda_rust_session"));
  assert(!parentCookies.some(cookie => cookie.name === "__Host-soda-preview"));
  views.set(key, { page, frame, origin: endpoint.origin });
}

async function post({ key }) {
  const { frame, page } = views.get(key);
  const response = page.waitForResponse(value => value.url() === `${new URL(frame.url()).origin}/echo?fixture=1`);
  const echo = await frame.evaluate(async () => {
    const response = await fetch("/echo?fixture=1", {
      method: "POST", headers: { "X-Preview-Test": "fixture" }, body: "native preview",
    });
    return [response.status, response.headers.get("X-Preview-Response"), await response.text()];
  });
  assert.deepEqual(echo, [200, "fixture", "native preview"]);
  const cookies = await (await response).headerValues("set-cookie");
  assert.deepEqual(cookies, ["session=fixture; Path=/"]);
}

async function sse({ key, action, expected }) {
  const observed = await views.get(key).frame.evaluate(async ({ action }) => {
    if (action === "start") {
      const response = await fetch("/events");
      if (response.headers.get("Content-Type") !== "text/event-stream") throw Error("wrong event type");
      window.fixtureEvents = { reader: response.body.getReader(), decoder: new TextDecoder(), buffer: "" };
    }
    const events = window.fixtureEvents;
    while (!events.buffer.includes("\n\n")) {
      let part;
      try { part = await events.reader.read(); }
      catch (error) {
        if (action === "closed") return null;
        throw error;
      }
      if (part.done) return null;
      events.buffer += events.decoder.decode(part.value, { stream: true });
    }
    const end = events.buffer.indexOf("\n\n") + 2;
    const text = events.buffer.slice(0, end);
    events.buffer = events.buffer.slice(end);
    return text;
  }, { action });
  assert.equal(observed, action === "closed" ? null : expected);
}

async function ws({ key, action, message, binary }) {
  const { frame } = views.get(key);
  const observed = await frame.evaluate(async ({ action, message, binary }) => {
    if (action === "start") {
      const socket = new WebSocket(`ws://${location.host}/hmr?fixture=1`, ["first", "selected"]);
      socket.binaryType = "arraybuffer";
      window.fixtureWebSocket = socket;
      window.fixtureWebSocketClosed = new Promise(resolve => {
        socket.addEventListener("close", ({ code }) => resolve(code), { once: true });
      });
      await new Promise((resolve, reject) => {
        socket.addEventListener("open", resolve, { once: true });
        socket.addEventListener("error", () => reject(Error("app WebSocket failed")), { once: true });
      });
      return socket.protocol;
    }
    if (action === "closed") return window.fixtureWebSocketClosed;
    const socket = window.fixtureWebSocket;
    if (action === "send") {
      socket.send(binary ? new Uint8Array(message) : message);
      return;
    }
    if (socket.readyState !== WebSocket.OPEN) throw Error("app WebSocket is closed");
    return await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(Error("app WebSocket echo timed out")), 5000);
      socket.addEventListener("message", ({ data }) => {
        clearTimeout(timer);
        resolve(typeof data === "string" ? data : Array.from(new Uint8Array(data)));
      }, { once: true });
      socket.send(binary ? new Uint8Array(message) : message);
    });
  }, { action, message, binary });
  if (action === "start") assert.equal(observed, "selected");
  if (action === "echo") assert.deepEqual(observed, message);
  if (action === "closed") assert.equal(typeof observed, "number");
}

async function pressure({ key, count = 5, transmit = true }) {
  const { frame } = views.get(key);
  await frame.evaluate(async ({ count, transmit }) => {
    window.fixturePressure ??= [];
    const start = index => new Promise((resolve, reject) => {
      const socket = new WebSocket(`ws://${location.host}/hmr?fixture=1&pressure=${index}`, ["first", "selected"]);
      window.fixturePressure.push(socket);
      const timer = setTimeout(() => reject(Error(`pressure socket ${index} timed out`)), 4000);
      const ready = () => {
        clearTimeout(timer);
        resolve();
      };
      socket.addEventListener("open", () => {
        if (transmit) socket.send("pressure");
        else ready();
      });
      socket.addEventListener("message", ({ data }) => {
        if (data !== "pressure") { reject(Error("wrong app response")); return; }
        ready();
        if (socket.readyState === WebSocket.OPEN) socket.send("pressure");
      });
      socket.addEventListener("error", () => {
        clearTimeout(timer);
        reject(Error("pressure socket closed early"));
      }, { once: true });
    });
    if (transmit) {
      await Promise.all(Array.from({ length: count }, (_, index) => start(index)));
    } else {
      for (let index = 0; index < count; index++) await start(index);
    }
  }, { count, transmit });
}

async function denyOtherOrigin({ key, management }) {
  const { origin } = views.get(key);
  const endpoint = new URL(origin);
  const cookies = await context.cookies(origin);
  const credential = cookies.find(cookie => cookie.name === "__Host-soda-preview");
  assert(credential);
  const base = {
    Host: endpoint.host,
    Origin: new URL(management).origin,
    Cookie: `${credential.name}=${credential.value}`,
  };
  const probes = [
    ["POST", "/echo?fixture=1", { "Content-Type": "text/plain", "Content-Length": "0" }],
    ["GET", "/hmr?fixture=1", {
      Connection: "Upgrade",
      Upgrade: "websocket",
      "Sec-WebSocket-Version": "13",
      "Sec-WebSocket-Key": randomBytes(16).toString("base64"),
    }],
  ];
  for (const [method, path, headers] of probes) {
    const result = await new Promise((resolve, reject) => {
      const request = httpRequest({
        hostname: "127.0.0.1", port: endpoint.port, method, path,
        headers: { ...base, ...headers }, timeout: 3000,
      }, response => {
        response.on("error", reject);
        response.on("end", () => resolve([response.statusCode, "set-cookie" in response.headers]));
        response.resume();
      });
      request.on("upgrade", (_, socket) => {
        socket.destroy();
        reject(Error("cross-origin application upgraded"));
      });
      request.on("timeout", () => request.destroy(Error("local probe timed out")));
      request.on("error", reject);
      request.end();
    });
    assert.deepEqual(result, [403, false]);
  }
}

async function vuePermit({ key, management, session, machine, workspace, pane, permission = 'granted', automatic = false,
                           helperMode, keyboard = false, clock = false, holdDisplayClose = false }) {
  const currentContext = permission === 'denied' ? await browser.newContext() : context;
  if (session) {
    const separator = session.indexOf('=');
    await currentContext.addCookies([{
      name: session.slice(0, separator), value: session.slice(separator + 1), url: management, httpOnly: true, sameSite: 'Strict',
    }]);
  }
  const page = await currentContext.newPage();
  if (publicSpace) {
    const devtools = await currentContext.newCDPSession(page);
    const { targetInfo } = await devtools.send('Target.getTargetInfo');
    await devtools.send('Browser.setPermission', {
      permission: { name: 'loopback-network' }, setting: permission, origin: management,
      browserContextId: targetInfo.browserContextId,
    });
    trace.push('set loopback permission');
  }
  const messages = [], responses = [], network = [], managementSockets = [];
  const confirmation = { mode: helperMode };
  if (helperMode) await interceptHelperConfirmation(page, confirmation);
  if (clock) await page.clock.install();
  if (holdDisplayClose) await interceptPreviewClose(page, confirmation);
  let sequence = 0;
  page.on('response', response => {
    const url = new URL(response.url());
    if (url.hostname.endsWith('.localhost')) network.push({ at: ++sequence, origin: url.origin, path: url.pathname,
      method: response.request().method(), status: response.status() });
  });
  page.on('requestfailed', request => {
    const url = new URL(request.url());
    if (url.hostname.endsWith('.localhost')) network.push({ at: ++sequence, origin: url.origin,
      path: url.pathname, error: request.failure()?.errorText });
  });
  page.on('websocket', socket => {
    const pathname = new URL(socket.url()).pathname;
    if (pathname !== '/api/v1/ws' && !pathname.startsWith('/api/v1/machine-channels/')) return;
    managementSockets.push(socket);
    const methods = new Map();
    socket.on('framesent', ({ payload }) => {
      if (typeof payload !== 'string') return;
      const request = JSON.parse(payload);
      if (!request.method?.startsWith('preview_') && request.method !== 'pane_input') return;
      const observed = { ...request, socket, at: ++sequence };
      methods.set(request.id, observed);
      messages.push(observed);
    });
    socket.on('framereceived', ({ payload }) => {
      if (typeof payload !== 'string') return;
      const reply = JSON.parse(payload), request = methods.get(reply.id);
      if (!request) return;
      methods.delete(reply.id);
      const { method } = request, at = ++sequence;
      if (method === 'preview_offer_get') {
        if (reply.result?.origin) responses.push({ method, origin: reply.result.origin, request, at });
      } else responses.push({ method, ...reply, request, at });
    });
  });
  await page.goto(management, { timeout: 8000 });
  trace.push('management loaded');
  if (publicSpace) {
    const state = await page.evaluate(async () => (await navigator.permissions.query({ name: 'loopback-network' })).state);
    assert.equal(state, permission);
    trace.push('loopback permission confirmed');
  }
  if (machine) {
    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    await page.locator('[data-machine-picker]').click();
    await picker.getByLabel('接続先', { exact: true }).selectOption(machine);
    await picker.getByLabel('ワークスペース', { exact: true }).selectOption(workspace);
    await picker.getByRole('button', { name: '切り替える', exact: true }).click();
  } else {
    await selectPane(page, pane);
  }
  await page.locator(`.pane-surface[data-pane-id="${pane}"][data-active=true]`).waitFor({ timeout: 8000 });
  const panel = page.getByRole('region', { name: 'Webプレビューの表示許可' });
  const opener = page.getByRole('button', { name: 'Webプレビュー', exact: true });
  if (keyboard) {
    await browserUntil(() => opener.isEnabled(), 'the preview opener did not become enabled');
    await opener.focus();
  }
  await activate(page, opener, keyboard);
  trace.push('preview opened');
  const permit = panel.getByRole('button', {
    name: automatic ? 'このペインでの表示を許可' : '表示を許可して手動で接続',
  });
  await activate(page, permit, keyboard);
  trace.push('preview permission requested');
  const viewer = await panel.locator('[data-preview-viewer-id]').innerText({ timeout: 5000 });
  assert(/^[0-9a-f-]{36}$/.test(viewer));
  views.set(key, { page, panel, messages, responses, network, managementSockets, confirmation, viewer });
  return { viewer };
}

async function activate(page, button, keyboard = false) {
  if (!keyboard) {
    await button.click({ timeout: 8000 });
    return;
  }
  await page.bringToFront();
  await button.waitFor({ timeout: 8000 });
  const terminalHasFocus = await page.evaluate(() =>
    document.activeElement?.getAttribute('aria-label') === '端末への入力');
  if (terminalHasFocus) await page.keyboard.press('Control+Shift+M');
  for (let tab = 0; tab < 40; tab++) {
    if (await button.evaluate(node => node === document.activeElement)) {
      await page.keyboard.press('Enter');
      return;
    }
    await page.keyboard.press('Tab');
  }
  trace.push('Tab did not reach preview control');
  assert.fail('the preview action was not reachable by Tab');
}

async function interceptHelperConfirmation(page, confirmation) {
  let refused = 0;
  const limit = ['hold', 'reconnect', 'deny'].includes(confirmation.mode) ? 2 : 1;
  await page.routeWebSocket('**/api/v1/ws', socket => {
    const upstream = socket.connectToServer();
    upstream.onMessage(raw => {
      const frame = typeof raw === 'string' ? JSON.parse(raw) : {};
      if (frame.id === 4_000_000_017) {
        confirmation.externalStop = frame.result;
        return;
      }
      if (frame.event === 'machines_changed' && frame.kind === 'catalog' && frame.catalog) {
        confirmation.catalogSocket = socket;
      }
      socket.send(raw);
    });
    socket.onMessage(raw => {
      const frame = typeof raw === 'string' ? JSON.parse(raw) : {};
      if (frame.method === 'preview_helper_start') {
        confirmation.operator = socket;
        confirmation.stopManaged = () => upstream.send(JSON.stringify({
          id: 4_000_000_017, method: 'preview_helper_stop', params: frame.params,
        }));
      }
      if (confirmation.mode !== 'observe' && refused < limit && frame.method === 'preview_helper_start' && !frame.params?.proof) {
        refused++;
        confirmation.refused = refused;
        socket.send(JSON.stringify({
          id: frame.id, error: { code: confirmation.mode === 'capacity' ? 'capacity' : 'authentication_required' },
        }));
      } else upstream.send(raw);
    });
  });
  if (!['foreign', 'hold', 'reconnect', 'deny'].includes(confirmation.mode)) return;
  await page.addInitScript(() => {
    window.previewProbeWitness = 0;
    window.addEventListener('message', event => {
      if (event.data?.type !== 'soda-preview-helper-probe') return;
      window.previewProbeWitness++;
      const sibling = document.getElementById('fixture-foreign-helper-window');
      if (sibling && event.source === sibling.contentWindow) window.previewOldProof = {
        origin: event.origin, data: event.data, source: event.source,
      };
    });
  });
  await page.route(/^http:\/\/p[0-9a-f]{32}\.localhost:\d+\/probe$/, async route => {
    const url = route.request().url();
    if (confirmation.mode === 'deny' && !confirmation.url) {
      confirmation.url = url;
      await route.abort('accessdenied');
      return;
    }
    if (!confirmation.url || (confirmation.mode === 'reconnect' && confirmation.url !== url)) {
      confirmation.url = url;
      await new Promise(resolve => { confirmation.release = resolve; });
    }
    await route.continue().catch(() => {});
  });
}

async function interceptPreviewClose(page, confirmation) {
  await page.routeWebSocket('**/api/v1/machine-channels/**', socket => {
    const upstream = socket.connectToServer();
    let heldId;
    socket.onMessage(raw => {
      const frame = typeof raw === 'string' ? JSON.parse(raw) : {};
      if (confirmation.holdClose && frame.method === 'preview_view_close') heldId = frame.id;
      upstream.send(raw);
    });
    upstream.onMessage(raw => {
      const frame = typeof raw === 'string' ? JSON.parse(raw) : {};
      if (heldId !== undefined && frame.id === heldId) {
        heldId = undefined;
        confirmation.holdClose = false;
        confirmation.releaseClose = () => socket.send(raw);
      } else socket.send(raw);
    });
  });
}

async function vueTimeoutProof({ key }) {
  const { page, panel, confirmation, messages, responses } = views.get(key);
  await page.locator('[data-preview-helper-probe]').waitFor({ state: 'attached' });
  await browserUntil(() => confirmation.release, 'the loopback response did not reach the test pause');
  // Advance the monotonic check while leaving the browser's timeout callback unrun.
  await page.evaluate(() => {
    const clock = performance.now.bind(performance);
    Object.defineProperty(performance, 'now', { configurable: true, value: () => clock() + 26_000 });
  });
  confirmation.release();
  await panel.locator('[data-preview-helper-failure]').filter({ hasText: 'ブラウザーでPCを確認できませんでした。' })
    .waitFor({ timeout: 9000 });
  await page.evaluate(() => { delete performance.now; });
  assert.equal(messages.filter(row => row.method === 'preview_helper_start' && row.params.proof).length, 0);
  assert.equal(await page.locator('[data-preview-helper-probe]').count(), 0);
  await browserUntil(() => responses.some(row => row.method === 'preview_helper_stop' && row.result),
    'the expired proof did not release its listener');
  const oldOrigin = new URL(confirmation.url).origin;
  return { origin: oldOrigin };
}

async function vueRetryProof({ key, machine, keyboard }) {
  const { panel, page, messages, network, viewer, confirmation } = views.get(key);
  await activate(page, panel.getByRole('button', { name: 'ヘルパーの自動起動を再試行' }), keyboard);
  await panel.getByText('ヘルパー接続中', { exact: false }).waitFor({ timeout: 9000 });
  const attempts = messages.filter(row => row.method === 'preview_helper_start');
  assert.equal(confirmation.refused, 2);
  assert.equal(attempts.length, 1);
  assert.equal(attempts.filter(row => row.params.proof).length, 1);
  assert(attempts.every(row => row.params.viewer_id === viewer && row.params.remote.machine_id === machine));
  assert(network.some(row => row.path === '/probe' && row.origin !== new URL(confirmation.url).origin &&
    row.status === 200), 'the retry did not receive a different loopback confirmation response');
  assert.equal(await page.locator('[data-preview-helper-probe]').count(), 0);
}

async function vueOperatorDrop({ key }) {
  const view = views.get(key), { page, panel, confirmation, messages, managementSockets, viewer } = view;
  const old = confirmation.operator;
  const display = managementSockets.findLast(socket => new URL(socket.url()).pathname.startsWith('/api/v1/machine-channels/'));
  assert(old && display && !display.isClosed());
  old.close({ code: 1012 });
  await panel.locator('[data-preview-helper-failure]').waitFor({ timeout: 8000 });
  assert(await panel.isVisible());
  assert.equal(await panel.locator('[data-preview-viewer-id]').count(), 0);
  assert(!display.isClosed(), 'replacing the A operator closed the B display socket');
  await browserUntil(() => confirmation.catalogSocket && confirmation.catalogSocket !== old,
    'the new operator did not receive the current machine catalog', 9000);
  const retry = panel.getByRole('button', { name: 'ヘルパーの自動起動を再試行' });
  await retry.click();
  await panel.getByText('ヘルパー接続中', { exact: false }).waitFor({ timeout: 9000 });
  const renewed = await panel.locator('[data-preview-viewer-id]').innerText();
  assert.notEqual(renewed, viewer);
  assert(!display.isClosed() && page.frames().length > 0);
  assert.equal(messages.filter(row => row.method === 'preview_watch' && row.socket === display &&
    row.params.binding).length, 2);
  assert.equal(messages.filter(row => row.method === 'preview_helper_start' && row.params.viewer_id === renewed).length, 1);
  view.viewer = renewed;
  return { viewer: renewed };
}

async function vueLostHelper({ key }) {
  const { page, panel, confirmation, messages, responses, viewer } = views.get(key);
  assert(confirmation.stopManaged);
  const start = messages.length;
  confirmation.stopManaged();
  await browserUntil(() => confirmation.externalStop, 'the managed helper did not stop');
  trace.push('managed helper stopped');
  await page.clock.fastForward(30_010);
  await browserUntil(() => responses.some(row => row.method === 'preview_watch' &&
    messages.indexOf(row.request) >= start && row.result?.viewer_id === viewer && row.result?.helper_connected === false),
  'the renewal did not observe the disconnected helper');
  trace.push('renewal observed the same viewer with no helper');
  await panel.getByText('ヘルパーの接続が切れました。', { exact: true }).waitFor({ timeout: 4000 });
  await panel.getByRole('button', { name: '表示を許可して手動で接続', exact: true }).waitFor();
  await activate(page, panel.getByRole('button', { name: 'ヘルパーの自動起動を再試行' }), true);
  await panel.getByText('ヘルパー接続中').waitFor({ timeout: 9000 });
  assert.equal(await panel.locator('[data-preview-viewer-id]').innerText(), viewer);
  assert.equal(messages.filter(row => row.method === 'preview_helper_bind').length, 1);
  assert.equal(messages.filter(row => row.method === 'preview_helper_start' && row.params.viewer_id === viewer).length, 2);
}

async function vuePanelClose({ key, keyboard }) {
  const { page, panel, messages, responses, viewer } = views.get(key);
  if (keyboard) {
    await page.bringToFront();
    const terminal = page.locator('.pane-surface[data-active=true]').getByLabel('端末への入力', { exact: true });
    await terminal.focus();
  }
  await activate(page, panel.getByRole('button', { name: '閉じる', exact: true }), keyboard);
  await panel.waitFor({ state: 'detached' });
  await browserUntil(() => messages.some(row => row.method === 'preview_unwatch' &&
    row.params.expected_viewer === viewer && responses.some(reply => reply.request === row && reply.result?.removed === true)),
    'closing the preview did not unwatch its exact permission');
  assert(await page.getByRole('button', { name: 'Webプレビュー', exact: true }).evaluate(
    node => document.activeElement === node), 'focus did not return to the preview button');
}

async function vuePreviewInput({ key }) {
  const { page, panel, messages } = views.get(key);
  const control = panel.getByRole('button', { name: 'プレビューを閉じる', exact: true });
  await control.focus();
  const before = messages.length;
  await page.keyboard.press('ArrowDown');
  await page.keyboard.type('PREVIEW_ONLY');
  await control.hover();
  await page.mouse.wheel(0, 50);
  assert(await control.evaluate(node => node === document.activeElement));
  assert(messages.slice(before).every(row => row.method !== 'pane_input'));
}

async function vueAppText({ key, text }) {
  const { frame } = views.get(key);
  assert(frame);
  assert.equal(await frame.locator('[data-preview-app]').textContent(), text);
}

async function vueForeignHelperProof({ key, keepPaused = false }) {
  const { page, panel, confirmation, messages, managementSockets } = views.get(key);
  const expected = page.locator('[data-preview-helper-probe]');
  await expected.waitFor({ state: 'attached' });
  await browserUntil(() => confirmation.release, 'the genuine loopback request was not paused');
  const src = await expected.getAttribute('src');
  assert.equal(src, confirmation.url);
  await page.evaluate(src => {
    const windowPeer = document.createElement('iframe');
    const origin = new URL(src).origin;
    windowPeer.id = 'fixture-foreign-helper-window';
    windowPeer.hidden = true;
    windowPeer.setAttribute('sandbox', 'allow-scripts allow-same-origin');
    windowPeer.allow = `local-network-access ${origin}; local-network ${origin}; loopback-network ${origin}`;
    windowPeer.src = src;
    document.body.append(windowPeer);
  }, src);
  await browserUntil(() => page.evaluate(() => window.previewProbeWitness > 0),
    'the browser did not receive the genuine contents from the other iframe');
  assert.equal(messages.filter(row => row.method === 'preview_helper_start' && row.params?.proof).length, 0);
  assert(!await panel.getByText('ヘルパー接続中', { exact: false }).isVisible());
  if (keepPaused) {
    confirmation.oldDisplay = managementSockets.findLast(socket =>
      new URL(socket.url()).pathname.startsWith('/api/v1/machine-channels/'));
    assert(confirmation.oldDisplay && !confirmation.oldDisplay.isClosed());
    assert(await page.evaluate(() => !!window.previewOldProof));
    return { origin: new URL(src).origin };
  }
  await page.locator('#fixture-foreign-helper-window').evaluate(node => node.remove());
  confirmation.release();
}

async function vueReconnectedProof({ key, pane, oldOrigin }) {
  const view = views.get(key), { page, panel, confirmation, managementSockets, messages } = view;
  const { oldDisplay } = confirmation;
  await panel.waitFor({ state: 'detached', timeout: 8000 });
  trace.push('old preview detached');
  await page.locator('[data-preview-helper-probe]').waitFor({ state: 'detached', timeout: 3000 });
  await browserUntil(() => oldDisplay.isClosed(), 'the old machine display socket did not close', 3000);
  trace.push('old machine socket closed');
  confirmation.release();
  await page.locator(`.pane-surface[data-pane-id="${pane}"][data-active=true]`).waitFor({ timeout: 9000 });
  await browserUntil(() => managementSockets.some(socket => socket !== oldDisplay && !socket.isClosed() &&
    new URL(socket.url()).pathname.startsWith('/api/v1/machine-channels/')),
  'the browser did not bind a replacement display socket', 9000);
  await page.getByRole('button', { name: 'Webプレビュー', exact: true }).click({ timeout: 8000 });
  trace.push('replacement preview opened');
  await panel.getByRole('button', { name: 'このペインでの表示を許可', exact: true }).click();
  const fresh = await panel.locator('[data-preview-viewer-id]').innerText({ timeout: 5000 });
  assert.notEqual(fresh, view.viewer);
  await browserUntil(() => new URL(confirmation.url).origin !== oldOrigin, 'the new run did not request confirmation');
  await page.locator('[data-preview-helper-probe]').waitFor({ state: 'attached' });
  await page.evaluate(() => {
    const old = window.previewOldProof;
    delete window.previewOldProof;
    window.dispatchEvent(new MessageEvent('message', old));
    document.getElementById('fixture-foreign-helper-window').remove();
  });
  trace.push('old proof delivered after fresh permission');
  assert.equal(messages.filter(row => row.method === 'preview_helper_start' && row.params.proof).length, 0);
  assert(!await panel.getByText('ヘルパー接続中').isVisible());
  confirmation.release();
  await panel.getByText('ヘルパー接続中').waitFor({ timeout: 9000 });
  const starts = messages.filter(row => row.method === 'preview_helper_start');
  assert.equal(confirmation.refused, 2);
  assert.equal(starts.length, 1);
  assert(starts[0].params.proof && starts[0].params.viewer_id === fresh);
  view.viewer = fresh;
}

async function vueDeniedHelperProof({ key, pending = false }) {
  const { panel, page, confirmation, messages, network } = views.get(key);
  await browserUntil(() => network.some(row => row.path === '/probe' && row.error?.includes('ACCESS_DENIED')),
    'the browser did not refuse loopback confirmation');
  const locator = page.locator('[data-preview-helper-probe]');
  if (pending) {
    assert.equal(await locator.count(), 1);
    assert.equal(await locator.getAttribute('tabindex'), '-1');
    assert(!await locator.evaluate(node => document.activeElement === node));
    return;
  }
  await panel.locator('[data-preview-helper-failure]').filter({ hasText: 'ブラウザーでPCを確認できませんでした。' })
    .waitFor({ timeout: 30_000 });
  assert.equal(await locator.count(), 0);
  assert.equal(messages.filter(row => row.method === 'preview_helper_start' && row.params.proof).length, 0);
  return { origin: new URL(confirmation.url).origin };
}

async function vueHelperConnected({ key, proof = false, machine }) {
  const { page, panel, messages, viewer, confirmation } = views.get(key);
  await panel.getByText('ヘルパー接続中', { exact: false }).waitFor({ timeout: 10_000 });
  const starts = messages.filter(row => row.method === 'preview_helper_start');
  assert.equal(confirmation.refused ?? 0, proof ? 1 : 0);
  assert.equal(starts.length, 1);
  assert(starts.every(row => row.params.viewer_id === viewer &&
    new URL(row.socket.url()).pathname === '/api/v1/ws'));
  assert.equal(starts.at(-1)?.params.remote?.machine_id, machine);
  assert.equal(starts.filter(row => row.params.proof).length, proof ? 1 : 0);
  assert.equal(await page.locator('[data-preview-helper-probe]').count(), 0);
}

async function vueSwitchHelper({ key, management, machine, keyboard }) {
  const { page, panel, messages, responses, viewer } = views.get(key);
  await panel.locator('[data-preview-helper-failure]').waitFor({ timeout: 9000 });
  assert.equal(messages.filter(row => row.method === 'preview_helper_probe').length, 0);
  await activate(page, panel.getByRole('button', { name: '表示を許可して手動で接続', exact: true }), keyboard);
  const commands = panel.locator('[data-preview-helper-command]');
  await commands.waitFor();
  const next = await panel.locator('[data-preview-viewer-id]').innerText();
  assert.notEqual(next, viewer);
  const command = await commands.innerText();
  assert(command.includes(`--url '${management}' --viewer ${next}`));
  assert(command.includes(`--machine ${machine}`));
  const original = messages.find(row => row.method === 'preview_watch' && row.params.binding);
  const removed = messages.find(row => row.method === 'preview_unwatch' && row.params.expected_viewer === viewer);
  const replacement = messages.find(row => row.method === 'preview_watch' && row.params.view_id !== original?.params.view_id);
  assert(original && removed && replacement && removed.at < replacement.at);
  assert.equal(replacement.params.binding, undefined);
  assert(responses.some(reply => reply.request === removed && reply.result?.removed === true && reply.at < replacement.at));
  assert.equal(await page.locator('[data-preview-helper-probe]').count(), 0);
  return { viewer: next };
}

async function vueRegister({ key, name, port }) {
  const { panel } = views.get(key);
  await panel.getByLabel('アプリ名').fill(name);
  await panel.getByLabel('ポート').fill(String(port));
  await panel.getByRole('button', { name: 'アプリを登録' }).click();
  await panel.getByRole('listitem').filter({ hasText: name }).getByRole('button', { name: '開く', exact: true }).waitFor();
}

async function vueTrack({ key }) {
  const view = views.get(key);
  view.actionsFrom = view.messages.length;
  view.networkFrom = view.network.length;
}

async function vueClick({ key, name, keyboard }) {
  await vueTrack({ key });
  const { page, panel } = views.get(key);
  const check = panel.getByRole('button', { name: '接続を確認', exact: true });
  if (await check.isVisible()) await check.click();
  const selected = panel.getByRole('listitem').filter({ hasText: name }).getByRole('button', { name: '開く', exact: true });
  await activate(page, selected, keyboard);
}

async function vueReady({ key }) {
  const { panel, messages, responses, network, actionsFrom, networkFrom } = views.get(key);
  const current = () => messages.slice(actionsFrom);
  await browserUntil(() => responses.some(row => row.method === 'preview_view_accept' &&
    row.result?.status === 'view_opened' && current().includes(row.request)), 'the current preview was not accepted', 12_000);
  await panel.getByText('プレビュー表示中', { exact: true }).waitFor({ timeout: 12000 });
  const accepted = current().filter(message => message.method === 'preview_view_accept');
  assert.equal(accepted.length, 1);
  const request = accepted[0];
  const { origin } = responses.find(row => row.method === 'preview_offer_get' && row.request.params.request_id === request.params.request_id);
  const node = panel.locator(`iframe[src^="${origin}/"]`);
  await node.waitFor({ state: 'visible', timeout: 5000 });
  await node.contentFrame().locator('[data-preview-app]').waitFor({ timeout: 5000 });
  const appFrame = await node.elementHandle();
  const frame = await appFrame.contentFrame();
  assert(frame && new URL(frame.url()).pathname === '/' && !new URL(frame.url()).hash);
  assert.equal(new URL(frame.url()).origin, origin);
  const navigated = network.slice(networkFrom).filter(row => row.origin === origin);
  const authorized = navigated.find(row => row.path === '/.soda-preview/authorize' && row.method === 'POST' && row.status === 204);
  const document = navigated.find(row => row.path === '/' && row.method === 'GET' && row.status === 200);
  const checked = messages.filter(message => message.method === 'preview_view_readiness' &&
    message.socket === request.socket && message.params.viewer_id === request.params.viewer_id &&
    message.params.request_id === request.params.request_id);
  assert(checked.length >= 2);
  assert(checked.every(message => message.params.navigation_id === checked[0].params.navigation_id));
  const read = responses.find(reply => checked.includes(reply.request) && reply.result?.read === true);
  const receipt = responses.find(reply => reply.request === request && reply.result?.status === 'view_opened');
  assert(authorized && document && read && receipt);
  assert(authorized.at < checked[0].at && checked[0].at < document.at && document.at < read.at && read.at < request.at && request.at < receipt.at);
  Object.assign(views.get(key), { frame, origin });
  return { request_id: request.params.request_id, status: receipt.result.status };
}

async function vueKeepFrame({ key, saved }) {
  views.set(saved, { frame: views.get(key).frame });
}

async function vueChooseDisplay({ key, saved, request, text = 'fixture app' }) {
  const view = views.get(key), { frame } = views.get(saved);
  if (request) await view.panel.getByLabel('表示するアプリ').selectOption(request);
  assert(view.page.frames().includes(frame), 'the selected display replaced its original iframe');
  const node = await frame.frameElement();
  await node.waitForElementState('visible', { timeout: 5000 });
  assert.equal(await frame.locator('[data-preview-app]').textContent(), text);
  view.frame = frame;
}

async function vueOpen(details) {
  await vueClick(details);
  await vueReady(details);
}

async function browserUntil(observe, message, time = 7000) {
  const deadline = performance.now() + time;
  while (!await observe()) {
    assert(performance.now() < deadline, message);
    await new Promise(resolve => setTimeout(resolve, 40));
  }
}

async function vueHeld({ key }) {
  const { panel, messages, network, actionsFrom, networkFrom } = views.get(key);
  await browserUntil(() => network.slice(networkFrom).some(row => row.method === 'POST' && row.status === 204 &&
    row.path === '/.soda-preview/authorize'), 'authorization never reached Chromium');
  assert.equal(await panel.getByText('プレビューを開いています…', { exact: true }).count(), 1);
  assert(messages.slice(actionsFrom).every(row => row.method !== 'preview_view_accept'));
}

async function vueIncomplete({ key, headOnly = false }) {
  const { messages, responses, network, actionsFrom, networkFrom } = views.get(key);
  await browserUntil(() => network.slice(networkFrom).some(row => row.path === '/' && row.status === 200),
    'Chromium did not receive the incomplete response headers');
  trace.push('received 200 response headers');
  if (headOnly) return;
  await browserUntil(() => {
    const current = network.slice(networkFrom);
    return current.some(row => row.path === '/' && row.status === 200 &&
      current.some(failed => failed.path === row.path && failed.origin === row.origin && failed.error));
  }, 'Chromium did not observe the interrupted document');
  trace.push('Chromium observed a failed document');
  const current = () => messages.slice(actionsFrom);
  await browserUntil(() => responses.some(row => row.method === 'preview_view_readiness' && current().includes(row.request) &&
    row.result?.read === false), 'no management read remained false');
  assert(current().every(row => row.method !== 'preview_view_accept'));
}

async function vuePendingRemoved({ key, remaining = 0 }) {
  const { page, panel, messages, actionsFrom } = views.get(key);
  await browserUntil(async () => await panel.locator('iframe').count() === remaining, 'retired preview iframe remains attached', 9000);
  assert(messages.slice(actionsFrom).every(row => row.method !== 'preview_view_accept'));
  await page.locator('#fixture-other-window').waitFor({ state: 'detached' });
}

async function vueSelect({ key, pane, visible }) {
  const { page, panel } = views.get(key);
  await selectPane(page, pane);
  assert.equal(await panel.isVisible(), visible);
}

async function vueRevoke({ key }) {
  const { panel } = views.get(key);
  await panel.getByRole('button', { name: '許可を取り消す', exact: true }).click();
  await panel.getByRole('button', { name: 'このペインでの表示を許可' }).waitFor();
}

async function vueNoOffer({ key }) {
  const { messages, responses } = views.get(key);
  const from = messages.length;
  await browserUntil(() => responses.some(row => row.method === 'preview_offer_list' &&
    messages.slice(from).includes(row.request) && row.result?.offers.length === 0),
    'the permitted view did not observe an empty offer list');
  assert(messages.every(row => !['preview_offer_get', 'preview_view_readiness', 'preview_view_accept'].includes(row.method)));
}

async function vueHiddenRead({ key }) {
  const { page, panel, messages, network, actionsFrom, networkFrom } = views.get(key);
  await browserUntil(() => network.slice(networkFrom).some(row => row.path === '/' && row.status === 200),
    'the hidden pane has no completed document response');
  const document = page.locator('iframe.preview-frame').contentFrame().locator('[data-preview-app]');
  await document.waitFor({ state: 'attached', timeout: 5000 });
  await document.evaluate(() => new Promise(resolve => {
    if (window.document.readyState === 'complete') resolve();
    else window.addEventListener('load', resolve, { once: true });
  }));
  await new Promise(resolve => setTimeout(resolve, 900));
  assert(!await panel.isVisible());
  assert(messages.slice(actionsFrom).every(row => row.method !== 'preview_view_accept'));
}

async function vuePolicyBlocked({ key }) {
  const { panel, messages, responses, network, actionsFrom, networkFrom } = views.get(key);
  await browserUntil(() => network.slice(networkFrom).some(row => row.path === '/' && row.error === 'net::ERR_BLOCKED_BY_RESPONSE'),
    'Chromium did not block the upstream frame-ancestors policy');
  assert(network.slice(networkFrom).some(row => row.path === '/' && row.status === 200));
  const current = () => messages.slice(actionsFrom);
  const checks = () => responses.filter(row => row.method === 'preview_view_readiness' && current().includes(row.request));
  await browserUntil(() => checks().length >= 2, 'the blocked iframe did not reach a management read');
  await panel.getByText('プレビューアプリの応答を確認できませんでした。', { exact: true }).waitFor({ timeout: 27_000 });
  assert(checks().every(reply => reply.result?.read === false));
  assert(current().every(row => row.method !== 'preview_view_accept'));
  assert.equal(await panel.locator('iframe').count(), 0);
  const first = checks()[0].request;
  await browserUntil(() => current().some(row => row.method === 'preview_view_close' && row.socket === first.socket &&
    row.params.request_id === first.params.request_id && row.params.viewer_id === first.params.viewer_id),
    'the failed view did not close the same request');
}

async function vueTrapBootstrap({ key }) {
  const view = views.get(key);
  const route = url => url.hostname.endsWith('.localhost') && url.pathname === '/.soda-preview/bootstrap';
  view.trap = new Promise(resolve => {
    view.trapReady = view.page.route(route, intercepted => {
      resolve(intercepted);
    }, { times: 1 });
  });
  await view.trapReady;
}

async function vueBootstrapPaused({ key, frames = 1 }) {
  const { trap, panel } = views.get(key);
  await Promise.race([
    trap, new Promise((_, reject) => setTimeout(() => reject(new Error('bootstrap was not held')), 7000)),
  ]);
  assert.equal(await panel.locator('iframe').count(), frames);
}

async function vueAbortBootstrap({ key }) {
  const { trap, panel } = views.get(key);
  const intercepted = await trap;
  try {
    await intercepted.abort();
  } catch (error) {
    const { origin } = new URL(intercepted.request().url());
    if (await panel.locator(`iframe[src^="${origin}/"]`).count()) throw error;
  }
}

async function vueForeignSignals({ key }) {
  const { page, panel, messages, responses, actionsFrom, trap } = views.get(key);
  const intercepted = await Promise.race([
    trap, new Promise((_, reject) => setTimeout(() => reject(new Error('bootstrap was not held')), 7000)),
  ]);
  try {
    const { origin } = responses.findLast(row => row.method === 'preview_offer_get');
    await panel.locator('iframe').evaluate((node, origin) => {
      const data = { type: 'soda-preview-authorized' };
      window.dispatchEvent(new MessageEvent('message', { data, origin, source: window }));
      window.dispatchEvent(new MessageEvent('message', { data, origin: 'https://incorrect.example', source: node.contentWindow }));
    }, origin);
    const from = messages.length;
    await panel.getByRole('button', { name: '一覧を更新' }).click();
    await browserUntil(() => messages.slice(from).some(row => row.method === 'preview_list' &&
      responses.some(reply => reply.id === row.id && reply.method === row.method && reply.result?.apps)), 'management socket did not settle the next operation');
    assert(messages.slice(actionsFrom).every(row => row.method !== 'preview_view_readiness' && row.method !== 'preview_view_accept'));
  } finally {
    await intercepted.continue();
  }
}

async function vueBroken({ key }) {
  const { page, messages, responses, network, actionsFrom, networkFrom } = views.get(key);
  try {
    await browserUntil(() => network.slice(networkFrom).some(row => row.path === '/' && row.status === 502), 'app failure never reached Chromium');
  } catch (error) {
    trace.push(...network.slice(networkFrom).map(row => [row.path, row.status ?? row.error]));
    throw error;
  }
  trace.push('502 observed on the current iframe');
  const { origin } = responses.findLast(row => row.method === 'preview_offer_get');
  const currentNavigation = messages.slice(actionsFrom).find(row => row.method === 'preview_view_readiness').params.navigation_id;
  const otherNavigation = randomUUID();
  assert.notEqual(otherNavigation, currentNavigation);
  const siblingRead = page.waitForRequest(request => request.url() === `${origin}/` && request.frame().url().includes(otherNavigation));
  await page.evaluate(({ origin, otherNavigation }) => {
    const extra = document.createElement('iframe');
    extra.id = 'fixture-other-window';
    extra.allow = `loopback-network ${origin}`;
    extra.referrerPolicy = 'no-referrer';
    const browserAuthorized = event => {
      if (event.source !== extra.contentWindow || event.origin !== origin || event.data?.type !== 'soda-preview-authorized') return;
      window.removeEventListener('message', browserAuthorized);
      extra.contentWindow.postMessage({ type: 'soda-preview-navigate', navigation_id: otherNavigation }, origin);
    };
    window.addEventListener('message', browserAuthorized);
    extra.src = `${origin}/.soda-preview/bootstrap`;
    document.body.append(extra);
  }, { origin, otherNavigation });
  await page.frameLocator('#fixture-other-window').locator('[data-preview-app]').waitFor();
  const siblingHeaders = await (await siblingRead).allHeaders();
  assert.equal(siblingHeaders.referer, `${origin}/.soda-preview/bootstrap?navigation=${otherNavigation}`);
  assert.equal(siblingHeaders['sec-fetch-dest'], 'iframe');
  return { navigation: otherNavigation };
}

async function vueStillWaiting({ key }) {
  const { page, panel, messages, responses, actionsFrom } = views.get(key);
  const read = messages.slice(actionsFrom).findLast(row => row.method === 'preview_view_readiness');
  assert(read);
  await browserUntil(() => messages.slice(actionsFrom).some(row => row.method === 'preview_view_readiness' && row.id > read.id &&
    responses.some(reply => reply.request === row && reply.result?.read === false)),
    'a later read should still be false after the other window loaded');
  assert(!await panel.locator('iframe').isVisible());
  assert(messages.slice(actionsFrom).every(row => row.method !== 'preview_view_accept'));
  await page.locator('#fixture-other-window').evaluate(element => element.remove());
}

async function vueClose({ key, prepared = false, ready = false, remaining = 0, request, keyboard, holdReply }) {
  const { page, panel, messages, responses, actionsFrom, confirmation } = views.get(key);
  if (prepared) await browserUntil(() => responses.some(row => row.method === 'preview_prepare' && row.result?.request_id &&
    messages.slice(actionsFrom).some(request => request.id === row.id && request.method === row.method)), 'prepare did not finish');
  const method = prepared ? 'preview_cancel_prepare' : 'preview_view_close';
  const from = messages.length;
  const button = panel.getByRole('button', { name: ready ? 'プレビューを閉じる' : '開くのを取り消す', exact: true });
  if (holdReply) confirmation.holdClose = true;
  await activate(page, button, keyboard);
  const permission = panel.getByRole('button', { name: '許可を取り消す' });
  const registration = panel.getByLabel('アプリ名');
  if (holdReply) {
    await browserUntil(() => confirmation.releaseClose, 'the physical browser close reply was not withheld');
    trace.push('display close reply withheld');
    assert(await permission.evaluate(node => document.activeElement === node), 'focus did not return before the close reply');
    await registration.focus();
    confirmation.releaseClose();
  }
  await browserUntil(() => messages.slice(from).some(row => row.method === method && (!request || row.params.request_id === request) &&
    responses.some(reply => reply.request === row && reply.result?.removed)), 'preview close was not confirmed');
  assert.equal(await panel.locator('iframe').count(), remaining);
  if (keyboard && ready) {
    const focused = holdReply ? registration : permission;
    assert(await focused.evaluate(node => document.activeElement === node), 'closing the display moved focus after the reply');
  }
}

async function vueHide({ key, visible, pane, text = 'fixture app' }) {
  const { page, panel, frame } = views.get(key);
  await selectPane(page, pane);
  assert.equal(await panel.isVisible(), visible);
  assert(page.frames().includes(frame), 'original iframe was detached while switching panes');
  assert.equal(await frame.locator('[data-preview-app]').textContent(), text);
}

async function selectPane(page, pane) {
  const menu = page.locator('.workspace-list button', { has: page.locator('small', { hasText: pane.slice(0, 8) }) });
  await menu.waitFor({ timeout: 8000 });
  if ((await menu.getAttribute('aria-current')) !== 'true') await menu.click();
  await page.locator(`.pane-surface[data-pane-id="${pane}"][data-active=true]`).waitFor({ timeout: 8000 });
}

async function vueRemoved({ key }) {
  const { page, frame } = views.get(key);
  await browserUntil(() => !page.frames().includes(frame), 'retired preview iframe remains attached', 9_000);
}

async function vueRevokeWhileSwitching({ key, originalPane, otherPane }) {
  const { page, frame, responses } = views.get(key);
  const deadline = performance.now() + 8500;
  while (page.frames().includes(frame)) {
    assert(performance.now() < deadline, 'switching panes extended the revoked preview indefinitely');
    await selectPane(page, originalPane);
    await selectPane(page, otherPane);
  }
  assert(responses.some(row => row.method === 'preview_offer_list' && row.result?.offers.length === 0));
}

async function vuePty({ key, marker, target }) {
  const view = views.get(key), { page, messages, managementSockets } = view;
  await page.bringToFront();
  const socket = managementSockets.find(item => new URL(item.url()).pathname === '/api/v1/ws');
  assert(socket && !socket.isClosed());
  if (view.ptySocket) assert.equal(socket, view.ptySocket);
  view.ptySocket = socket;
  const pane = page.locator(`.pane-surface[data-pane-id="${target.pane_id}"][data-active=true]`);
  await pane.locator('.terminal-host[aria-busy=false]').waitFor({ timeout: 6000 });
  const input = pane.getByLabel('端末への入力', { exact: true });
  const start = messages.length;
  trace.push('typing in the selected pane');
  await input.pressSequentially(`printf '%s%s\\n' '${marker.slice(0, 7)}' '${marker.slice(7)}'`, { delay: 10 });
  await input.press('Enter');
  trace.push('typed and sent Enter');
  await browserUntil(() => messages.slice(start).some(row => row.method === 'pane_input' &&
    row.params.pane_id === target.pane_id && row.params.run_id === target.run_id), 'no PTY input was sent');
  trace.push('target PTY received input frames');
  // The accessible xterm rows must contain the shell's result. The typed
  // command deliberately contains the two parts of the marker separately.
  await pane.locator('.xterm-accessibility-tree').getByText(marker, { exact: true }).waitFor({ timeout: 7000 });
}

async function vueDenied({ key }) {
  const { panel, messages, responses, network, actionsFrom, networkFrom } = views.get(key);
  await browserUntil(() => network.slice(networkFrom).some(row => row.path === '/.soda-preview/bootstrap' && /LOCAL_NETWORK/i.test(row.error)),
    'Chromium did not block the preview iframe');
  await panel.getByText('プレビューに接続できませんでした。ブラウザーのローカルネットワークへのアクセス権限を確認してください。',
    { exact: true }).waitFor({ timeout: 28_000 });
  await browserUntil(() => responses.some(row => row.method === 'preview_view_close' ||
    row.method === 'preview_cancel_prepare'), 'permission failure did not settle its offer');
  assert(messages.slice(actionsFrom).every(row => row.method !== 'preview_view_readiness' && row.method !== 'preview_view_accept'));
  assert(network.slice(networkFrom).every(row => row.path !== '/.soda-preview/authorize'));
  assert.equal(await panel.locator('iframe').count(), 0);
}

const actions = { open, post, sse, ws, pressure, denyOtherOrigin, vuePermit, vueRegister, vueOpen,
  vueTrack, vueClick, vueReady, vueKeepFrame, vueChooseDisplay, vueHeld, vueIncomplete, vuePendingRemoved, vueSelect, vueRevoke, vueNoOffer, vueHiddenRead, vuePolicyBlocked, vueTrapBootstrap, vueBootstrapPaused, vueAbortBootstrap, vueForeignSignals, vueBroken, vueStillWaiting, vueClose, vueHide, vueRemoved, vueRevokeWhileSwitching,
  vuePty, vueDenied, vueForeignHelperProof, vueHelperConnected, vueSwitchHelper, vueOperatorDrop, vuePanelClose, vueAppText, vuePreviewInput,
  vueTimeoutProof, vueRetryProof, vueReconnectedProof, vueDeniedHelperProof, vueLostHelper };

try {
  for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
    const { operation, ...args } = JSON.parse(line);
    try {
      trace.length = 0;
      const payload = await actions[operation](args);
      console.log(JSON.stringify({ ok: true, ...payload }));
    } catch (error) {
      // Playwright includes navigation URLs and network metadata in its messages.
      // Those locations can contain the bootstrap fragment.
      if (error.name === 'AssertionError' && error.message === 'switching panes extended the revoked preview indefinitely') {
        trace.push(error.message);
      }
      console.log(JSON.stringify({ ok: false, operation, type: error.name, trace }));
      process.exitCode = 1;
      break;
    }
  }
} finally {
  await browser.close();
}
