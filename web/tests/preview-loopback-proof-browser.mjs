import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer } from "node:http";
import { createInterface } from "node:readline";
import { spawn } from "node:child_process";
import { chromium } from "@playwright/test";

async function observe(page, parent, locator, denied) {
  assert.equal((await page.goto(parent, { timeout: 5000 }))?.status(), 200);
  const policy = denied && page.waitForEvent("console", {
    predicate: message => message.type() === "error"
      && message.text().includes("frame-ancestors")
      && message.text().includes(locator.origin),
    timeout: 7000,
  });
  // Evaluate the real parent document's Window messages and iframe load.
  await page.evaluate(({ url, origin, id }) => {
    const iframe = document.createElement("iframe");
    iframe.sandbox = "allow-scripts allow-same-origin";
    iframe.allow = `local-network-access ${origin}; local-network ${origin}; loopback-network ${origin}`;
    iframe.referrerPolicy = "no-referrer";
    iframe.hidden = true;
    window.probeObservation = { matches: 0, loaded: false };
    window.addEventListener("message", event => {
      if (event.source !== iframe.contentWindow || event.origin !== origin
          || event.data?.type !== "soda-preview-helper-probe" || event.data.id !== id) return;
      window.probeObservation.matches++;
      window.probeObservation.proof = { id, secret: event.data.secret };
    });
    iframe.addEventListener("load", () => { window.probeObservation.loaded = true; }, { once: true });
    iframe.src = url;
    document.body.append(iframe);
  }, locator);
  if (denied) {
    await policy;
    await page.waitForFunction(() => window.probeObservation.loaded, null, { timeout: 7000 });
    assert.equal(await page.evaluate(() => window.probeObservation.matches), 0);
    return;
  }
  await page.waitForFunction(() => window.probeObservation.matches === 1, null, { timeout: 7000 });
  const proof = await page.evaluate(() => window.probeObservation.proof);
  assert(typeof proof.secret === "string" && /^[A-Za-z0-9_-]{43}$/.test(proof.secret),
    "missing valid loopback proof encoding");
  return proof;
}

async function nextReport(lines, prefix) {
  let timer;
  try {
    return await Promise.race([
      (async () => {
        for (;;) {
          const { value, done } = await lines.next();
          if (done) throw new Error("Rust fixture closed before its expected report");
          if (!value.startsWith(prefix)) continue;
          try {
            return JSON.parse(value.slice(prefix.length));
          } catch {
            throw new Error("Rust fixture returned an invalid report");
          }
        }
      })(),
      new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error("Rust fixture did not report")), 8000);
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}

const server = createServer((request, response) => {
  response.writeHead(200, { "content-type": "text/html; charset=utf-8" });
  response.end("<!doctype html><title>Preview proof fixture</title><body></body>");
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const port = server.address().port;
const allowed = `http://localhost:${port}`;
const denied = `http://127.0.0.1:${port}`;
let browser;
let child;
try {
  browser = await chromium.launch();
  const context = await browser.newContext();
  child = spawn(process.argv[2], [
    "chromium_loopback_proof_fixture", "--ignored", "--nocapture", "--quiet", "--test-threads=1",
  ], {
    env: { ...process.env, SODA_PROBE_PARENT: allowed },
    stdio: ["pipe", "pipe", "pipe"],
  });
  const ended = once(child, "close");
  let fixtureStdout = "";
  let fixtureStderr = "";
  child.stdout.setEncoding("utf8").on("data", chunk => { fixtureStdout += chunk; });
  child.stderr.setEncoding("utf8").on("data", chunk => { fixtureStderr += chunk; });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  const locator = await nextReport(lines, "PROBE_LOCATOR ");
  assert(Object.keys(locator).sort().join(",") === "id,origin,url"
    && locator.url === `${locator.origin}/probe`, "invalid public locator");

  const deniedPage = await context.newPage();
  await observe(deniedPage, denied, locator, true);
  await deniedPage.close();
  const allowedPage = await context.newPage();
  const proof = await observe(allowedPage, allowed, locator, false);
  const result = nextReport(lines, "PROBE_RESULT ");
  child.stdin.end(JSON.stringify(proof) + "\n");
  const [report, [code, signal]] = await Promise.all([result, ended]);
  assert(!fixtureStdout.includes(proof.secret) && !fixtureStderr.includes(proof.secret),
    "the Rust fixture exposed the proof in process output");
  assert(Object.keys(report).sort().join(",") === "accepted,replay"
    && report.accepted === true && report.replay === false && code === 0 && signal === null,
    "Rust did not report exactly one acceptance");
  console.log("Chromium rejected the other parent and delivered one matching proof; Rust accepted it once.");
} finally {
  if (child?.exitCode === null) child.kill();
  try {
    await browser?.close();
  } finally {
    server.close();
  }
}
