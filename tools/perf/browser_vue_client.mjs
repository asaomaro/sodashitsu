#!/usr/bin/env node
/**
 * Fixed headless Chromium Vue client for T11.02.wsl-full product-total perf runs.
 * Logs into SODA_URL with SODA_TOKEN, waits for .xterm-screen, prints:
 *   ready <chromium_pid>
 * On stdin line "wait-marker <TEXT>", waits until <TEXT> appears in the terminal
 * DOM/WS stream and prints "marker-ok". Exits cleanly on stdin EOF or "quit".
 */
import { createRequire } from 'node:module';
import readline from 'node:readline';

const require = createRequire(new URL('../../web/package.json', import.meta.url));
const { chromium } = require('@playwright/test');

const url = process.env.SODA_URL;
const token = process.env.SODA_TOKEN;
const executablePath = process.env.SODA_CHROMIUM_BIN || undefined;
if (!url || !token) {
  console.error('SODA_URL and SODA_TOKEN are required');
  process.exit(2);
}

const browser = await chromium.launch({
  headless: true,
  ...(executablePath ? { executablePath } : {}),
});

const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
const page = await context.newPage();
const pageErrors = [];
const wsTexts = [];
let wantedMarker = null;
let wantedResolve = null;
page.on('pageerror', err => pageErrors.push(String(err)));
page.on('websocket', ws => {
  ws.on('framereceived', frame => {
    const text = typeof frame.payload === 'string'
      ? frame.payload
      : Buffer.isBuffer(frame.payload)
        ? frame.payload.toString('utf8')
        : '';
    if (!text) return;
    if (wantedMarker && text.includes(wantedMarker)) {
      const r = wantedResolve;
      wantedMarker = null;
      wantedResolve = null;
      if (r) r(true);
    }
    if (text.length < 262144) {
      wsTexts.push(text);
      if (wsTexts.length > 600) wsTexts.splice(0, wsTexts.length - 300);
    }
  });
});

await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 25000 });
const tokenInput = page.locator('input[type="password"], input[name="token"]').first();
await tokenInput.waitFor({ state: 'visible', timeout: 20000 });
await tokenInput.fill(token);
await page.locator('button[type="submit"]').first().click();
await page.locator('.xterm-screen').first().waitFor({ state: 'visible', timeout: 25000 });
await page.waitForTimeout(800);

process.stdout.write('ready\n');

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on('line', async line => {
  const trimmed = line.trim();
  if (trimmed === 'quit') {
    rl.close();
    return;
  }
  if (trimmed.startsWith('wait-marker ')) {
    const marker = trimmed.slice('wait-marker '.length);
    let found = wsTexts.some(t => t.includes(marker));
    if (!found) {
      found = await new Promise(resolve => {
        const timer = setTimeout(() => {
          wantedMarker = null;
          wantedResolve = null;
          resolve(false);
        }, 25000);
        wantedMarker = marker;
        wantedResolve = ok => {
          clearTimeout(timer);
          resolve(ok);
        };
      });
    }
    process.stdout.write(found && pageErrors.length === 0 ? 'marker-ok\n' : `marker-fail errors=${pageErrors.length}\n`);
  }
});

rl.on('close', async () => {
  await browser.close().catch(() => {});
  process.exit(pageErrors.length === 0 ? 0 : 1);
});
