#!/usr/bin/env node
/**
 * Real 2-server E2E test for Reverse Machine Connection (Tailscale / Firewalled PC delegation):
 * 1. Boots Server A (Controller) and Server B (Firewalled Target PC) on ephemeral ports.
 * 2. Opens both in Chromium -> External Connections screen.
 * 3. Server B requests delegation to Server A's URL with label "Office-PC".
 * 4. Server A displays the pending pairing request with an 8-digit code.
 * 5. Server B confirms the 8-digit code -> Server A registers reverse profile & Server B opens
 *    outbound reverse WebSocket tunnel.
 * 6. Server A transitions "Office-PC" to "リバース接続 · 接続済み" (online), opens a scope,
 *    and reads Server B's live state over the reverse multiplexed bridge!
 * 7. Server B clicks "解除" -> Server A cleanly drops back to waiting/offline.
 */
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";

const require = createRequire(new URL("../web/package.json", import.meta.url));
const { chromium } = require("@playwright/test");

const REPO = "/workspaces/sodashitsu-rust";
const SODA = path.join(REPO, "target/release/soda");
const SODA_WIN = path.join(REPO, "target/release/soda.exe");
const TARGET_WIN = process.env.SODA_TARGET_WIN === "1";

async function waitFor(fn, timeoutMs, label) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    const res = await fn();
    if (res) return res;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`Timeout waiting for ${label} (${timeoutMs}ms)`);
}

function startIsolatedSoda(name, isWindows = false) {
  let root, stateDir, proc;
  if (isWindows) {
    const winTag = `soda-win-rev-${Date.now()}`;
    root = `/mnt/c/Users/makku/AppData/Local/Temp/${winTag}`;
    stateDir = `${root}/state`;
    fs.mkdirSync(stateDir, { recursive: true });
    const winStateDir = `C:\\Users\\makku\\AppData\\Local\\Temp\\${winTag}\\state`;
    proc = spawn(SODA_WIN, ["serve", "--state-dir", winStateDir, "--listen", "127.0.0.1:0"], {
      stdio: ["ignore", "pipe", "pipe"],
    });
  } else {
    root = fs.mkdtempSync(path.join(os.tmpdir(), `soda-rev-${name}-`));
    stateDir = path.join(root, "state");
    const homeDir = path.join(root, "home");
    fs.mkdirSync(stateDir, { recursive: true, mode: 0o700 });
    fs.mkdirSync(homeDir, { recursive: true, mode: 0o700 });
    const env = {};
    for (const [k, v] of Object.entries(process.env)) {
      if (!k.startsWith("SODA_") && k !== "DISPLAY" && k !== "WAYLAND_DISPLAY") env[k] = v;
    }
    env.HOME = homeDir;
    env.XDG_CONFIG_HOME = path.join(root, "cfg");
    env.XDG_STATE_HOME = path.join(root, "st");
    env.XDG_DATA_HOME = path.join(root, "dat");

    proc = spawn(SODA, ["serve", "--state-dir", stateDir, "--listen", "127.0.0.1:0"], {
      env,
      stdio: ["ignore", "pipe", "pipe"],
    });
  }
  let log = "";
  let url = "";
  let token = "";
  const parse = (d) => {
    const s = d.toString("utf8");
    log += s;
    for (const line of s.split(/\r?\n/)) {
      if (!line.trim()) continue;
      try {
        const obj = JSON.parse(line);
        if (obj.event === "token_created" && typeof obj.token === "string") token = obj.token;
        if (obj.event === "ready" && typeof obj.url === "string") url = obj.url;
      } catch {}
    }
  };
  proc.stdout.on("data", parse);
  proc.stderr.on("data", parse);
  return {
    proc,
    root,
    ready: () => waitFor(async () => (url && token ? { url, token } : null), 15000, `${name} server ready (${log.slice(0, 200)})`),
  };
}

async function loginAndOpenConnections(context, url, token) {
  const page = await context.newPage();
  await page.setViewportSize({ width: 1280, height: 800 });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.goto(url, { waitUntil: "domcontentloaded" });
  const input = page.locator('input[type="password"], input[type="text"]').first();
  if (await input.waitFor({ state: "visible", timeout: 5000 }).then(() => true).catch(() => false)) {
    await input.fill(token);
    await page.locator('button[type="submit"], button:has-text("ログイン")').first().click();
  }
  await page.locator('button[data-sidebar-act="menu"][aria-label="メニュー"]').waitFor({ state: "visible", timeout: 15000 });
  // Navigate to External Connections ("その他" -> "外部接続" or menu -> "外部接続")
  await page.locator('button[data-sidebar-act="menu"][aria-label="メニュー"]').click();
  const connItem = page.locator('[role="menuitem"]:has-text("外部接続")').first();
  if (await connItem.waitFor({ state: "visible", timeout: 3000 }).then(() => true).catch(() => false)) {
    await connItem.click();
  } else {
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: /その他/ }).first().click();
    await page.locator('[role="menuitem"]:has-text("外部接続"), button:has-text("外部接続")').first().click();
  }
  await page.locator("section.connections-screen").waitFor({ state: "visible", timeout: 10000 });
  return { page, errors };
}

async function main() {
  const results = [];
  const pass = (name, detail = "") => {
    console.log(`PASS: ${name}${detail ? ` (${detail})` : ""}`);
    results.push({ name, ok: true });
  };

  const serverA = startIsolatedSoda("controller", false);
  const serverB = startIsolatedSoda("target", TARGET_WIN);
  let browser;
  try {
    const [a, b] = await Promise.all([serverA.ready(), serverB.ready()]);
    pass("both isolated servers ready", `A=${a.url} B=${b.url}`);

    browser = await chromium.launch({ headless: true });
    const ctxA = await browser.newContext();
    const ctxB = await browser.newContext();

    const { page: pageA, errors: errA } = await loginAndOpenConnections(ctxA, a.url, a.token);
    const { page: pageB, errors: errB } = await loginAndOpenConnections(ctxB, b.url, b.token);
    pass("logged in and opened External Connections on both A & B");

    // 1. Server B requests delegation to Server A
    const urlInput = pageB.locator('section.connections-screen input[placeholder*="soda.example.com"]');
    const labelInput = pageB.locator('section.connections-screen label:has-text("このPCの名前") input');
    await urlInput.fill(TARGET_WIN ? a.url.replace("127.0.0.1", "localhost") : a.url);
    await labelInput.fill("Office-PC");
    await pageB.getByRole("button", { name: "接続を申請" }).click();

    await pageB.locator('input[pattern="[0-9]{8}"]').waitFor({ state: "visible", timeout: 10000 });
    pass("Server B submitted delegation request to Server A");

    // 2. Server A sees the pending request with an 8-digit code
    await pageA.getByRole("button", { name: "更新" }).click();
    const codeEl = pageA.locator("code.pairing-code").first();
    await codeEl.waitFor({ state: "visible", timeout: 10000 });
    const code = (await codeEl.innerText()).trim();
    if (!/^\d{8}$/.test(code)) throw new Error(`Expected 8-digit code, got: ${code}`);
    pass("Server A displayed 8-digit pairing code", code);

    // 3. Server B confirms the 8-digit code
    await pageB.locator('input[pattern="[0-9]{8}"]').fill(code);
    await pageB.getByRole("button", { name: "コードを確認して委譲" }).click();

    // 4. Server A transitions "Office-PC" to "リバース接続 · 接続済み" (online)
    const machineId = await waitFor(async () => {
      await pageA.getByRole("button", { name: "更新" }).click().catch(() => {});
      const info = await pageA.evaluate(() => {
        const art = Array.from(document.querySelectorAll("section.connections-screen article[data-connection-id]")).find(
          (el) => el.textContent?.includes("Office-PC")
        );
        if (!art) return null;
        return {
          id: art.getAttribute("data-connection-id"),
          text: art.textContent?.trim() ?? "",
        };
      });
      return info && info.text.includes("リバース接続") && info.text.includes("接続済み") ? info.id : null;
    }, 15000, "Office-PC online on Server A");
    pass("Server A connected via reverse WebSocket tunnel", `machineId=${machineId}`);

    // 5. Server A opens a scope and fetches Server B's live /api/v1/state through the reverse tunnel!
    const remoteState = await pageA.evaluate(async (mid) => {
      const listResp = await fetch("/api/v1/machines");
      if (!listResp.ok) return { ok: false, step: "list", status: listResp.status };
      const catalog = await listResp.json();
      const row = (catalog.machines || []).find((m) => m.id === mid);
      if (!row) return { ok: false, step: "find", machines: catalog.machines };
      const openResp = await fetch("/api/v1/machines/open", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ machine_id: mid, expected_generation: row.profile_generation }),
      });
      if (!openResp.ok) return { ok: false, step: "open", status: openResp.status };
      const opened = await openResp.json();
      const stateResp = await fetch(
        `/api/v1/machine-channels/${opened.scope_id}/api/v1/state`,
        { headers: { "soda-machine-connection-id": opened.connection_id } }
      );
      if (!stateResp.ok) return { ok: false, step: "state", status: stateResp.status };
      const doc = await stateResp.json();
      return { ok: true, workspaces: doc.workspaces?.length ?? 0 };
    }, machineId);
    if (!remoteState.ok) {
      throw new Error(`Remote state fetch over reverse tunnel failed: ${JSON.stringify(remoteState)}`);
    }
    pass("Server A read Server B live state over reverse mux tunnel", `workspaces=${remoteState.workspaces}`);

    // 6. Server B revokes delegation -> Server A drops from online
    await pageB.getByRole("button", { name: "解除" }).first().click();
    await waitFor(async () => {
      await pageA.getByRole("button", { name: "更新" }).click().catch(() => {});
      const text = await pageA.evaluate((mid) => {
        const art = document.querySelector(`article[data-connection-id="${mid}"]`);
        return art?.textContent?.trim() ?? "";
      }, machineId);
      return !text.includes("接続済み");
    }, 15000, "Server A drops offline after Server B revoke");
    pass("Server B revoke cleanly disconnected reverse tunnel");

    if (errA.length || errB.length) {
      throw new Error(`Browser pageerrors: ${[...errA, ...errB].join("; ")}`);
    }
    console.log(`\nALL ${results.length}/${results.length} CHECKS PASSED!`);
  } finally {
    if (browser) await browser.close().catch(() => {});
    serverA.proc.kill("SIGTERM");
    serverB.proc.kill("SIGTERM");
    fs.rmSync(serverA.root, { recursive: true, force: true });
    fs.rmSync(serverB.root, { recursive: true, force: true });
  }
}

main().catch((e) => {
  console.error("E2E FAILED:", e);
  process.exit(1);
});
