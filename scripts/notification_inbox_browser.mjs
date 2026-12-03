// A real served Vue client, controlled only over private inherited pipes.
import { chromium } from '../web/node_modules/@playwright/test/index.mjs';
import { createInterface } from 'node:readline';

const lines = createInterface({ input: process.stdin, crlfDelay: Infinity });
const input = lines[Symbol.asyncIterator]();
const config = JSON.parse((await input.next()).value);
const browser = await chromium.launch({ headless: true });
const context = await browser.newContext();
const page = await context.newPage();
const sent = [], received = [];
page.on('websocket', ws => {
  ws.on('framesent', event => { try { sent.push(JSON.parse(String(event.payload))); } catch {} });
  ws.on('framereceived', event => { try { received.push(JSON.parse(String(event.payload))); } catch {} });
});
await page.goto(config.url);
await page.getByLabel('ログイントークン').fill(config.token);
await page.getByRole('button', { name: 'ログイン', exact: true }).click();
await page.locator('.connection').getByText('接続済み').waitFor();
await page.locator('[data-notification-opener]').click();
const dialog = page.getByRole('dialog', { name: '通知', exact: true });
const history = dialog.getByRole('region', { name: '先送りした通知' });
const live = dialog.locator('[data-notice-id]');
const row = id => dialog.locator(`[data-notice-id="${id}"]`);
const deferred = id => history.locator(`[data-notice-id="${id}"]`);
process.stdout.write(JSON.stringify({ ready: true }) + '\n');
try {
  for await (const line of input) {
    const request = JSON.parse(line);
    try {
      if (request.action === 'live') await row(request.id).waitFor({ state: 'visible' });
      if (request.action === 'deferred') await deferred(request.id).waitFor({ state: 'visible' });
      if (request.action === 'absent') await row(request.id).waitFor({ state: 'detached' });
      if (request.action === 'defer') await row(request.id).getByRole('button', { name: '先送り', exact: true }).click();
      if (request.action === 'resolve') await deferred(request.id).getByRole('button', { name: '対応済み', exact: true }).click();
      if (request.action === 'close') break;
      const ownWatch = sent.some(packet => packet.method === 'notification_live_subscribe');
      const ownData = received.some(packet => JSON.stringify(packet).includes(request.id));
      process.stdout.write(JSON.stringify({ ok: true, ownWatch, ownData, rows: await live.count() }) + '\n');
    } catch (error) {
      process.stdout.write(JSON.stringify({ ok: false, error: String(error) }) + '\n');
    }
  }
} finally {
  lines.close();
  process.stdin.destroy();
  await context.close();
  await browser.close();
}
