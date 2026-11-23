import assert from "node:assert/strict";
import { mkdir } from "node:fs/promises";
import { createRequire } from "node:module";
import { join } from "node:path";
import { createInterface } from "node:readline";

const [source, url, root, ...geometry] = process.argv.slice(2);
const [count, cols, rows, scrollback, pingSeconds, focusFirst] = geometry.map(Number);
assert.equal(new URL(url).hostname, "127.0.0.1");

const input = createInterface({ input: process.stdin });
const reader = input[Symbol.asyncIterator]();
const token = (await reader.next()).value;
assert.ok(token);
const login = await fetch(url + "/api/login", {
  method: "POST",
  headers: { "content-type": "application/json", origin: url },
  body: JSON.stringify({ token }),
  signal: AbortSignal.timeout(5000),
});
assert.equal(login.status, 204);

const require = createRequire(join(source, "packages/server/package.json"));
const WebSocket = require("ws");
const ws = new WebSocket(url.replace("http:", "ws:") + "/ws", {
  headers: { origin: url, cookie: login.headers.get("set-cookie").split(";")[0] },
  handshakeTimeout: 5000,
});
const pending = new Map();
let serial = 0;

ws.on("message", (data, binary) => {
  if (binary) return;
  const message = JSON.parse(data);
  pending.get(message.id)?.(message);
});

function rpc(method, params) {
  const id = String(++serial);
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error("timeout: " + method));
    }, 5000);
    pending.set(id, (reply) => {
      pending.delete(id);
      clearTimeout(timer);
      if (reply.error) reject(new Error(method + ": " + reply.error.code));
      else resolve(reply.result);
    });
    ws.send(JSON.stringify({ id, method, params }));
  });
}

let keepalive;
try {
  await new Promise((resolve, reject) => {
    ws.once("open", resolve);
    ws.once("error", reject);
  });

  const { snapshot } = await rpc("client.hello", { protocol: 1, kind: "desktop" });
  assert.equal(snapshot.limits.scrollbackLines, scrollback);
  assert.equal(snapshot.panes.length, 1);
  const { workspaceId, tabId, paneId } = snapshot.focus;
  const paneIds = [paneId];
  const stem = String(count).padStart(2, "0");

  async function divide(id, remaining, direction) {
    if (remaining === 1) return;
    const firstCount = Math.floor(remaining / 2);
    const current = join(root, "p" + stem + String(paneIds.length).padStart(2, "0"));
    await mkdir(current);
    const result = await rpc("pane.split", {
      paneId: id,
      direction,
      ratio: firstCount / remaining,
      newCwd: { policy: "path", path: current },
    });
    paneIds.push(result.pane.id);
    const opposite = direction === "right" ? "down" : "right";
    await divide(id, firstCount, opposite);
    await divide(result.pane.id, remaining - firstCount, opposite);
  }

  await divide(paneId, count, "right");
  assert.equal(paneIds.length, count);
  if (focusFirst) {
    await rpc("pane.focus", { paneId });
  }
  await rpc("client.view", {
    workspaceId,
    tabId,
    visible: paneIds.map((id) => ({ paneId: id, cols, rows })),
  });
  if (focusFirst) {
    // Real typing transfers tab size authority to the TUI. The established
    // direct-attachment size contract keeps the inner geometry identical.
    for (const id of paneIds) {
      await rpc("pane.attach", { paneId: id, cols, rows });
    }
  }
  console.log("layout-ready");
  if (pingSeconds) {
    keepalive = setInterval(() => ws.ping(), pingSeconds * 1000);
  }
  await Promise.race([
    reader.next(),
    new Promise((_, reject) => ws.once("close", () => reject(new Error("size owner disconnected")))),
  ]);
} finally {
  clearInterval(keepalive);
  input.close();
  ws.close();
}
