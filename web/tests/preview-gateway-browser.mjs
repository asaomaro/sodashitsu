import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { request as httpRequest } from "node:http";
import { createInterface } from "node:readline";
import { chromium } from "@playwright/test";

const browser = await chromium.launch();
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
      const part = await events.reader.read();
      if (part.done) return null;
      events.buffer += events.decoder.decode(part.value, { stream: true });
    }
    const end = events.buffer.indexOf("\n\n") + 2;
    const text = events.buffer.slice(0, end);
    events.buffer = events.buffer.slice(end);
    return text;
  }, { action });
  assert.equal(observed, expected);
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
    return await new Promise((resolve, reject) => {
      socket.addEventListener("message", ({ data }) => {
        resolve(typeof data === "string" ? data : Array.from(new Uint8Array(data)));
      }, { once: true });
      socket.addEventListener("error", () => reject(Error("app WebSocket ended")), { once: true });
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

const actions = { open, post, sse, ws, pressure, denyOtherOrigin };

try {
  for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
    const { operation, ...args } = JSON.parse(line);
    try {
      trace.length = 0;
      await actions[operation](args);
      console.log(JSON.stringify({ ok: true }));
    } catch (error) {
      // Playwright includes navigation URLs and network metadata in its messages.
      // Those locations can contain the bootstrap fragment.
      console.log(JSON.stringify({ ok: false, operation, type: error.name, trace }));
      process.exitCode = 1;
      break;
    }
  }
} finally {
  await browser.close();
}
