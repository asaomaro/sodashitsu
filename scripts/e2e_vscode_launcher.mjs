#!/usr/bin/env node
/**
 * Real-machine E2E verification for the self-contained VSCode sharing tab flow:
 * 1. Click "VSCodeを起動・接続" (zero manual CLI) -> Windows Code.exe launches with
 *    files.simpleDialog.enable=true, window.dialogStyle=custom, window.titleBarStyle=custom,
 *    and streams live frames into <canvas>.
 * 2. Close the browser tab without clicking disconnect -> Code.exe stays running.
 * 3. Reopen the VSCode sharing tab -> running VSCode appears in selectable list ->
 *    click "選択したVSCodeに接続" -> reconnects and renders frames.
 * 4. Click "切断（VSCode終了）" -> Code.exe (vscode-cdp-profile) terminates cleanly.
 */
import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";

const require = createRequire(new URL("../web/package.json", import.meta.url));
const { chromium } = require("@playwright/test");

const REPO = "/workspaces/sodashitsu-rust";
const SODA = path.join(REPO, "target/release/soda");
const PWSH = "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe";
const CHROMIUM_EXEC = "/home/asaomaro/.cache/ms-playwright/chromium-1224/chrome-linux64/chrome";

function runPwsh(script) {
  return execFileSync(
    PWSH,
    ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script],
    { stdio: ["ignore", "pipe", "pipe"], encoding: "utf8", timeout: 15000 }
  ).trim();
}

function countManagedCodeProcs() {
  const out = runPwsh(
    `(Get-CimInstance Win32_Process -Filter "Name='Code.exe'" | Where-Object { $_.CommandLine -like '*vscode-cdp-profile*' } | Measure-Object).Count`
  );
  return Number.parseInt(out, 10) || 0;
}

function killTestCodeProcs() {
  try {
    runPwsh(
      `Get-CimInstance Win32_Process -Filter "Name='Code.exe'" | Where-Object { $_.CommandLine -like '*vscode-cdp-profile*' -or $_.CommandLine -like '*soda-vscode-cdp-test*' } | ForEach-Object { & taskkill.exe /T /F /PID $_.ProcessId 2>$null | Out-Null }`
    );
  } catch {}
}

async function waitFor(fn, timeoutMs, label) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    const res = await fn();
    if (res) return res;
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error(`Timeout waiting for ${label} (${timeoutMs}ms)`);
}

async function openVscodeTab(context, baseUrl, token) {
  const page = await context.newPage();
  await page.setViewportSize({ width: 1280, height: 800 });
  const errors = [];
  page.on("pageerror", (e) => errors.push(`pageerror: ${e.message}`));
  await page.goto(`${baseUrl.replace("127.0.0.1", "localhost")}/`, { waitUntil: "domcontentloaded" });
  const tokenInput = page.locator('input[type="password"], input[type="text"]').first();
  if (await tokenInput.waitFor({ state: "visible", timeout: 5000 }).then(() => true).catch(() => false)) {
    await tokenInput.fill(token);
    await page.locator('button[type="submit"], button:has-text("ログイン")').first().click();
  }
  await page.locator('button[data-sidebar-act="menu"][aria-label="メニュー"]').waitFor({ state: "visible", timeout: 15000 });
  const connBtn = page.locator('button[aria-label="接続ビューを追加・選択"]').first();
  await connBtn.waitFor({ state: "visible", timeout: 10000 });
  await connBtn.click();
  const vscodeItem = page.locator('[role="menuitem"]:has-text("VSCode")').first();
  await vscodeItem.waitFor({ state: "visible", timeout: 5000 });
  await vscodeItem.click();
  await page.locator("[data-desktop-cdp]").waitFor({ state: "visible", timeout: 10000 });
  return { page, errors };
}

async function main() {
  const results = [];
  const pass = (name, detail = "") => {
    console.log(`PASS: ${name}${detail ? ` (${detail})` : ""}`);
    results.push({ name, ok: true, detail });
  };

  // Clean up any leftover test VSCode processes first
  killTestCodeProcs();
  await new Promise((r) => setTimeout(r, 1000));

  const stateDir = fs.mkdtempSync(path.join(os.tmpdir(), "soda-vscode-launcher-e2e-"));
  fs.writeFileSync(
    path.join(stateDir, "vscode-sharing.json"),
    JSON.stringify({
      schema_version: 1,
      permissions: { enabled: true, allowInput: true, allowFit: true },
    }),
    { mode: 0o600 }
  );

  const server = spawn(SODA, ["serve", "--state-dir", stateDir, "--listen", "127.0.0.1:0"], {
    stdio: ["ignore", "pipe", "pipe"],
  });
  let serverLog = "";
  let baseUrl = "";
  let token = "";
  const parseChunk = (d) => {
    const text = d.toString("utf8");
    serverLog += text;
    for (const line of text.split(/\r?\n/)) {
      if (!line.trim()) continue;
      try {
        const obj = JSON.parse(line);
        if (obj.event === "token_created" && typeof obj.token === "string") token = obj.token;
        if (obj.event === "ready" && typeof obj.url === "string") baseUrl = obj.url;
      } catch {}
    }
  };
  server.stdout.on("data", parseChunk);
  server.stderr.on("data", parseChunk);

  let browser;
  try {
    await waitFor(async () => (baseUrl && token ? true : null), 10000, `isolated soda server (${serverLog.slice(0, 300)})`);
    pass("isolated server ready", baseUrl);

    browser = await chromium.launch({ headless: true });
    const context = await browser.newContext();

    // 1. Open VSCode tab & click "VSCodeを起動・接続"
    const { page: p1, errors: err1 } = await openVscodeTab(context, baseUrl, token);
    const launchBtn = p1.getByRole("button", { name: "VSCodeを起動・接続" });
    await launchBtn.waitFor({ state: "visible", timeout: 10000 });
    await waitFor(() => launchBtn.isEnabled(), 5000, "launch button enabled");
    pass("launcher button visible and enabled");

    await launchBtn.click();

    // Wait for real VSCode frames on canvas
    const frame1 = await waitFor(async () => {
      const info = await p1.evaluate(() => {
        const c = document.querySelector("[data-desktop-cdp] canvas");
        if (!c) return null;
        return { frame: Number(c.dataset.frame || 0), w: c.width, h: c.height };
      });
      return info && info.frame >= 1 && info.w > 100 && info.h > 100 ? info : null;
    }, 35000, "first VSCode frame after 1-click launch");
    pass("1-click launch & live VSCode render", `${frame1.w}x${frame1.h} frame=${frame1.frame}`);

    // Verify User/settings.json has files.simpleDialog.enable = true
    const settingsJson = runPwsh(
      `Get-Content -Raw -Encoding UTF8 (Join-Path $env:LOCALAPPDATA 'Sodashitsu\\vscode-cdp-profile\\User\\settings.json')`
    );
    const settings = JSON.parse(settingsJson);
    if (
      settings["files.simpleDialog.enable"] !== true ||
      settings["window.dialogStyle"] !== "custom" ||
      settings["window.titleBarStyle"] !== "custom"
    ) {
      throw new Error(`Unexpected VSCode settings.json: ${settingsJson}`);
    }
    pass("VSCode simpleDialog & custom dialog settings applied");

    // 2. Close tab WITHOUT clicking disconnect -> VSCode must stay alive
    await p1.close();
    await new Promise((r) => setTimeout(r, 1500));
    const procsAfterTabClose = countManagedCodeProcs();
    if (procsAfterTabClose < 1) {
      throw new Error(`Expected VSCode to stay running after tab close, got count=${procsAfterTabClose}`);
    }
    pass("closing tab keeps VSCode alive", `Code.exe count=${procsAfterTabClose}`);

    // 3. Reopen VSCode tab -> connectable list shows running VSCode -> 1-click reconnect
    const { page: p2, errors: err2 } = await openVscodeTab(context, baseUrl, token);
    const select = p2.locator('select[aria-label="接続可能なVSCode"]');
    await select.waitFor({ state: "visible", timeout: 10000 });
    const options = await select.locator("option").allTextContents();
    if (options.length < 1) {
      throw new Error("Expected at least 1 running VSCode in selectable list");
    }
    pass("reopened tab lists running VSCode", options.join(" | "));

    const connectBtn = p2.getByRole("button", { name: "選択したVSCodeに接続" });
    await connectBtn.click();

    const frame2 = await waitFor(async () => {
      const info = await p2.evaluate(() => {
        const c = document.querySelector("[data-desktop-cdp] canvas");
        if (!c) return null;
        return { frame: Number(c.dataset.frame || 0), w: c.width, h: c.height };
      });
      return info && info.frame >= 1 && info.w > 100 && info.h > 100 ? info : null;
    }, 20000, "first VSCode frame after reconnect");
    pass("1-click reconnect from list", `${frame2.w}x${frame2.h} frame=${frame2.frame}`);

    // 4. Click "切断（VSCode終了）" -> VSCode must terminate
    const stopBtn = p2.getByRole("button", { name: /切断（VSCode終了）|共有を停止/ }).first();
    await stopBtn.waitFor({ state: "visible", timeout: 5000 });
    await stopBtn.click();

    await waitFor(async () => countManagedCodeProcs() === 0, 15000, "VSCode termination after explicit disconnect");
    pass("explicit disconnect terminates dedicated VSCode", "Code.exe count=0");

    // 5. Re-launch VSCode, then exit VSCode directly from the Windows side ->
    //    sharing tab must automatically end sharing and return to ready state!
    const launchBtn2 = p2.getByRole("button", { name: "VSCodeを起動・接続" });
    await launchBtn2.waitFor({ state: "visible", timeout: 10000 });
    await waitFor(() => launchBtn2.isEnabled(), 5000, "launch button re-enabled after disconnect");
    await launchBtn2.click();

    const frame3 = await waitFor(async () => {
      const info = await p2.evaluate(() => {
        const root = document.querySelector("[data-desktop-cdp]");
        const c = document.querySelector("[data-desktop-cdp] canvas");
        if (!root?.classList.contains("connected") || !c) return null;
        return { frame: Number(c.dataset.frame || 0), w: c.width, h: c.height };
      });
      return info && info.frame >= 1 && info.w > 100 && info.h > 100 ? info : null;
    }, 35000, "VSCode frame before external close");

    // Close VSCode directly from Windows side (simulating user clicking VSCode's X button)
    killTestCodeProcs();
    await waitFor(async () => countManagedCodeProcs() === 0, 10000, "VSCode exited externally");

    let lastState = null;
    await waitFor(async () => {
      const state = await p2.evaluate(() => {
        const root = document.querySelector("[data-desktop-cdp]");
        const status = document.querySelector("[data-desktop-cdp] .cdp-status")?.textContent?.trim() ?? "";
        const btn = Array.from(document.querySelectorAll("[data-desktop-cdp] button")).find(
          (b) => b.textContent?.trim() === "VSCodeを起動・接続"
        );
        return {
          connected: root?.classList.contains("connected") ?? false,
          canRelaunch: !!btn && !btn.disabled,
          status,
        };
      });
      lastState = state;
      return !state.connected && state.canRelaunch;
    }, 15000, `sharing ends automatically when VSCode exits externally`).catch((e) => {
      const bridgeCount = runPwsh(`(Get-CimInstance Win32_Process -Filter "Name='sodactl.exe'" | Measure-Object).Count`);
      const anyCode = runPwsh(`(Get-Process Code -ErrorAction SilentlyContinue | Measure-Object).Count`);
      const port9222 = runPwsh(`(Get-NetTCPConnection -LocalPort 9222 -ErrorAction SilentlyContinue | Select-Object -ExpandProperty State) -join ','`);
      throw new Error(`${e.message}; lastState=${JSON.stringify(lastState)}; sodactl.exe=${bridgeCount}; anyCode=${anyCode}; port9222=${port9222}`);
    });
    pass("VSCode-side exit automatically ends sharing and restores ready state", `was ${frame3.w}x${frame3.h}`);

    if (err1.length || err2.length) {
      throw new Error(`Browser pageerrors: ${[...err1, ...err2].join("; ")}`);
    }
    console.log(`\nALL ${results.length}/${results.length} CHECKS PASSED!`);
  } finally {
    if (browser) await browser.close().catch(() => {});
    server.kill("SIGTERM");
    killTestCodeProcs();
    fs.rmSync(stateDir, { recursive: true, force: true });
  }
}

main().catch((e) => {
  console.error("E2E FAILED:", e);
  killTestCodeProcs();
  process.exit(1);
});
