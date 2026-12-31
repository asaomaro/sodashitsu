#!/usr/bin/env node
/**
 * Comprehensive E2E test for basic Sodashitsu workspace/tab/pane/shell lifecycle:
 * 1. Auto-login on 127.0.0.1 without token prompt
 * 2. Initial pane has a live shell and executes typed command (echo SODA_E2E_INIT_OK)
 * 3. Split pane right + split pane down -> 3 panes in tab
 * 4. Add tab -> 2 tabs in workspace
 * 5. Create 2nd workspace via "＋ 新規" -> "workspace" -> 2 workspaces
 * 6. Close/delete ALL workspaces down to 0 workspaces
 * 7. From 0 workspaces, create a new workspace via "＋ 新規" -> "workspace"
 *    and verify its shell executes typed command (echo SODA_E2E_RECREATED_OK)
 */
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";

const require = createRequire(new URL("../web/package.json", import.meta.url));
const { chromium } = require("@playwright/test");

const SODA = path.resolve("target/release/soda");

async function waitForTextInPage(page, needle, timeoutMs = 10000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const text = await page.evaluate(() => document.body.innerText);
    if (text.includes(needle)) return true;
    await page.waitForTimeout(250);
  }
  return false;
}

async function waitForPaneOutput(page, paneId, needle, timeoutMs = 10000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const text = await page.evaluate(() => document.body.innerText);
    if (text.includes(needle)) return true;
    // Also check via terminal screen / canvas aria or history API if available
    const hist = await page.evaluate(async (id) => {
      try {
        const r = await fetch(`/api/v1/panes/${id}/status`);
        return r.ok ? await r.json() : null;
      } catch {
        return null;
      }
    }, paneId);
    if (hist && hist.status === "exited") return false;
    await page.waitForTimeout(250);
  }
  return false;
}

async function getState(page) {
  return page.evaluate(async () => {
    const r = await fetch("/api/v1/state");
    if (!r.ok) throw new Error(`GET /api/v1/state -> ${r.status}`);
    return r.json();
  });
}

async function sendPaneInput(page, paneId, text) {
  const res = await page.evaluate(
    async ({ id, data }) => {
      const r = await fetch(`/api/v1/panes/${id}/input-raw`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ data }),
      });
      return { status: r.status, body: await r.text() };
    },
    { id: paneId, data: text },
  );
  if (res.status !== 200) {
    throw new Error(`input-raw failed (${res.status}): ${res.body}`);
  }
}

async function readPaneHistory(page, paneId) {
  return page.evaluate(async (id) => {
    const r = await fetch(`/api/v1/panes/${id}/history`);
    if (!r.ok) return "";
    const txt = await r.text();
    try {
      const j = JSON.parse(txt);
      return typeof j.text === "string" ? j.text : txt;
    } catch {
      return txt;
    }
  }, paneId);
}

async function verifyShellEcho(page, paneId, marker, markerFile) {
  // Check pane is running
  const st = await page.evaluate(async (id) => (await fetch(`/api/v1/panes/${id}/status`)).json(), paneId);
  if (st.status !== "running") {
    throw new Error(`Pane ${paneId} is not running: ${JSON.stringify(st)}`);
  }
  const canvas = page.locator("canvas:visible").first();
  if ((await canvas.count()) === 0) {
    throw new Error(`No visible terminal canvas for pane ${paneId}`);
  }
  const beforePng = await canvas.screenshot();
  await canvas.click({ force: true });
  await page.waitForTimeout(300);
  await page.keyboard.type(`echo ${marker} > "${markerFile}"`, { delay: 15 });
  await page.keyboard.press("Enter");

  const deadline = Date.now() + 10000;
  while (Date.now() < deadline) {
    if (fs.existsSync(markerFile)) {
      const content = fs.readFileSync(markerFile, "utf8");
      if (content.includes(marker)) {
        await page.waitForTimeout(400);
        const afterPng = await canvas.screenshot();
        if (Buffer.compare(beforePng, afterPng) === 0) {
          throw new Error(`Terminal canvas did not visually update for ${marker}`);
        }
        return true;
      }
    }
    await page.waitForTimeout(250);
  }
  throw new Error(`Shell did not write ${marker} to ${markerFile} within 10s`);
}

async function main() {
  const urlArgIdx = process.argv.indexOf("--url");
  let baseUrl = urlArgIdx >= 0 ? process.argv[urlArgIdx + 1] : null;
  let proc = null;
  let dir = null;

  if (!baseUrl) {
    dir = fs.mkdtempSync(path.join(os.tmpdir(), "soda-e2e-lifecycle-"));
    proc = spawn(SODA, ["serve", "--host", "127.0.0.1", "--port", "0", "--state-dir", dir], {
      stdio: ["ignore", "pipe", "pipe"],
    });
    const port = await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("timeout waiting for soda")), 15000);
      const onData = (buf) => {
        const m = buf.toString().match(/http:\/\/127\.0\.0\.1:(\d+)/);
        if (m) {
          clearTimeout(timer);
          resolve(Number(m[1]));
        }
      };
      proc.stdout.on("data", onData);
      proc.stderr.on("data", onData);
      proc.on("exit", (c) => reject(new Error(`soda exited early: ${c}`)));
    });
    baseUrl = `http://127.0.0.1:${port}`;
  }

  const browser = await chromium.launch({ headless: true });
  const ctx = await browser.newContext({ viewport: { width: 1400, height: 900 } });
  const page = await ctx.newPage();
  const pageErrors = [];
  page.on("pageerror", (e) => pageErrors.push(e.message));

  try {
    // 1. Open and auto-login
    await page.goto(baseUrl, { waitUntil: "domcontentloaded" });
    await page.waitForTimeout(2500);
    const body1 = await page.evaluate(() => document.body.innerText);
    if (body1.includes("操舵室にログイン")) {
      throw new Error("FAIL [1]: Login screen was shown on 127.0.0.1");
    }
    console.log("PASS [1]: Auto-login on loopback succeeded");

    // 2. Verify initial workspace/pane and live shell echo
    const st1 = await getState(page);
    if (st1.snapshot.workspaces.length !== 1) {
      throw new Error(`FAIL [2]: Expected 1 initial workspace, got ${st1.snapshot.workspaces.length}`);
    }
    const initPaneId = st1.snapshot.workspaces[0].tabs[0].panes[0].id;
    const initMarkerFile = path.join(os.tmpdir(), `soda-e2e-init-${Date.now()}.txt`);
    try {
      await verifyShellEcho(page, initPaneId, "SODA_E2E_INIT_OK", initMarkerFile);
    } finally {
      fs.rmSync(initMarkerFile, { force: true });
    }
    console.log("PASS [2]: Initial pane shell is live, executes command, and renders canvas output");

    // 3. Split pane right and down
    await page.locator('button[title="右へ分割"]:visible').first().click();
    await page.waitForTimeout(1200);
    await page.locator('button[title="下へ分割"]:visible').first().click();
    await page.waitForTimeout(1200);
    const stSplit = await getState(page);
    const paneCount = stSplit.snapshot.workspaces[0].tabs[0].panes.length;
    if (paneCount !== 3) {
      throw new Error(`FAIL [3]: Expected 3 panes after splits, got ${paneCount}`);
    }
    console.log("PASS [3]: Split right + split down -> 3 panes");

    // 4. Add a new tab
    await page.locator('button[aria-label="新しいタブ"]:visible').first().click();
    await page.waitForTimeout(400);
    const tabConfirm = page.locator('button[type="submit"]:visible, button:visible').filter({ hasText: /^作成$|^追加$|^OK$/ }).first();
    if ((await tabConfirm.count()) > 0) {
      await tabConfirm.click();
    }
    await page.waitForTimeout(1200);
    const stTab = await getState(page);
    if (stTab.snapshot.workspaces[0].tabs.length < 2) {
      throw new Error(`FAIL [4]: Expected >=2 tabs, got ${stTab.snapshot.workspaces[0].tabs.length}`);
    }
    console.log("PASS [4]: Add new tab ->", stTab.snapshot.workspaces[0].tabs.length, "tabs");

    // 5. Create a second workspace via "＋ 新規" -> "workspace"
    await page.locator('button[title="新規"]:visible').click();
    await page.waitForTimeout(300);
    await page.locator("li:visible").filter({ hasText: /^workspace$/i }).first().click();
    await page.waitForTimeout(1500);
    const stWs2 = await getState(page);
    if (stWs2.snapshot.workspaces.length !== 2) {
      throw new Error(`FAIL [5]: Expected 2 workspaces, got ${stWs2.snapshot.workspaces.length}`);
    }
    console.log("PASS [5]: Create 2nd workspace via UI -> 2 workspaces");

    // 6. Delete ALL workspaces down to 0
    for (const ws of stWs2.snapshot.workspaces) {
      const del = await page.evaluate(async (id) => {
        const r = await fetch(`/api/v1/workspaces/${id}`, { method: "DELETE" });
        return r.status;
      }, ws.id);
      if (del !== 200) throw new Error(`FAIL [6]: DELETE workspace ${ws.id} -> ${del}`);
    }
    await page.waitForTimeout(1500);
    const stZero = await getState(page);
    if (stZero.snapshot.workspaces.length !== 0) {
      throw new Error(`FAIL [6]: Expected 0 workspaces, got ${stZero.snapshot.workspaces.length}`);
    }
    console.log("PASS [6]: Deleted all workspaces -> 0 workspaces");

    // 7. Create a new workspace from 0 workspaces via UI ("＋ 新規" -> "workspace")
    //    and verify "pane" is disabled while workspaces == 0.
    await page.locator('button[title="新規"]:visible').click();
    await page.waitForTimeout(300);
    const paneItemZero = page.locator("li:visible").filter({ hasText: /^pane/i }).first();
    const paneDisabledZero = await paneItemZero.getAttribute("aria-disabled");
    if (paneDisabledZero !== "true") {
      throw new Error(`FAIL [7]: Expected "pane" menu item to be disabled at 0 workspaces, got aria-disabled=${paneDisabledZero}`);
    }
    console.log("PASS [7a]: 'pane' item in '＋ 新規' menu is disabled at 0 workspaces");
    await page.locator("li:visible").filter({ hasText: /^workspace$/i }).first().click();
    await page.waitForTimeout(2000);
    const stRecreated = await getState(page);
    if (stRecreated.snapshot.workspaces.length !== 1) {
      const bodyNow = await page.evaluate(() => document.body.innerText);
      throw new Error(`FAIL [7]: Could not create workspace from 0! body=${bodyNow.slice(0, 300)}`);
    }
    const newPaneId = stRecreated.snapshot.workspaces[0].tabs[0].panes[0].id;
    const recreatedMarkerFile = path.join(os.tmpdir(), `soda-e2e-recreated-${Date.now()}.txt`);
    try {
      await verifyShellEcho(page, newPaneId, "SODA_E2E_RECREATED_OK", recreatedMarkerFile);
    } finally {
      fs.rmSync(recreatedMarkerFile, { force: true });
    }
    console.log("PASS [7]: Recreated workspace from 0 via UI, shell executes command, and renders canvas");

    // 8. Also test closing the LAST pane via UI close button -> 0 workspaces -> re-add via UI
    await page.locator('button[title="閉じる"]:visible').first().click();
    await page.waitForTimeout(500);
    const confirmBtn = page.locator("button:visible").filter({ hasText: /^閉じる$/ }).first();
    if ((await confirmBtn.count()) > 0) {
      await confirmBtn.click();
    }
    await page.waitForTimeout(1500);
    const stZeroUi = await getState(page);
    if (stZeroUi.snapshot.workspaces.length !== 0) {
      throw new Error(`FAIL [8]: Expected 0 workspaces after UI close, got ${stZeroUi.snapshot.workspaces.length}`);
    }
    await page.locator('button[title="新規"]:visible').click();
    await page.waitForTimeout(300);
    await page.locator("li:visible").filter({ hasText: /^workspace$/i }).first().click();
    await page.waitForTimeout(2000);
    const stRecreatedUi = await getState(page);
    if (stRecreatedUi.snapshot.workspaces.length !== 1) {
      throw new Error("FAIL [8]: Could not recreate workspace after UI close to 0!");
    }
    console.log("PASS [8]: UI close last pane -> 0 workspaces -> UI recreate succeeded");

    if (pageErrors.length > 0) {
      throw new Error(`Page errors detected: ${pageErrors.join("; ")}`);
    }
    console.log("ALL 8 E2E CHECKS PASSED!");
  } finally {
    await browser.close();
    if (proc) {
      proc.kill("SIGTERM");
      await new Promise((r) => setTimeout(r, 400));
    }
    if (dir) {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
