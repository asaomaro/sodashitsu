const { chromium, expect } = require('../web/node_modules/@playwright/test');
const fs = require('node:fs');
const path = require('node:path');

const cfg = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const mark = name => fs.writeFileSync(path.join(cfg.dir, name), 'ok', { mode: 0o600 });

async function wait(name) {
  for (let i = 0; i < 600; i++) {
    if (fs.existsSync(path.join(cfg.dir, name))) return;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw Error('timed out: ' + name);
}

(async () => {
  const browser = await chromium.launch({ channel: 'chromium', headless: true, args: ['--no-sandbox'] });
  try {
    const page = await browser.newPage();
    const sent = [];
    let expected, expectedNotice, held;
    await page.routeWebSocket(/\/api\/v1\/ws$/, route => {
      const server = route.connectToServer();
      route.onMessage(frame => {
        const packet = JSON.parse(String(frame));
        sent.push(packet);
        if (packet.method === 'notification_confirm_open') {
          if (['workspace_id', 'pane_id', 'run_id'].some(key => packet.params[key] !== cfg.target[key])) {
            throw Error('confirmation target mismatch');
          }
          expected = packet.id;
          expectedNotice = packet.params.notice_id;
        }
        server.send(frame);
      });
      server.onMessage(frame => {
        let packet;
        try {
          packet = JSON.parse(String(frame));
        } catch {
          route.send(frame);
          return;
        }
        if (expected !== undefined && packet.id === expected && typeof frame === 'string') {
          if (packet.error || !packet.result?.notice || packet.result.notice.notice_id !== expectedNotice ||
              packet.result.notice.kind !== 'completed') {
            throw Error('confirmation did not return the exact notice');
          }
          held = { route, frame };
          expected = undefined;
        } else {
          route.send(frame);
        }
      });
    });

    const asset = await fetch(cfg.url + '/assets/app.js');
    if (!asset.ok || !Buffer.from(await asset.arrayBuffer()).equals(
      fs.readFileSync(path.join(__dirname, '../web/dist/assets/app.js')),
    )) {
      throw Error('served Web asset differs from web/dist');
    }
    await page.goto(cfg.url);
    await page.getByLabel('ログイントークン').fill(cfg.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator('.connection')).toHaveText('接続済み');

    const response = await page.request.post(cfg.url + '/api/v1/workspace-operations', {
      data: { op: 'add_tab', workspace_id: cfg.target.workspace_id, cwd: cfg.dir, shell: '/bin/sh' },
    });
    if (!response.ok()) throw Error('add tab failed');
    const other = await response.json();
    await page.locator('#tab-' + other.tab_id).click();
    const active = page.locator('.pane-surface[data-active=true]');
    await expect(active).toHaveAttribute('data-pane-id', other.pane_id);
    const input = active.getByLabel('端末への入力', { exact: true });
    await input.focus();
    mark('ready');

    const toast = page.locator('[data-notification-toast][data-pane-id="' + cfg.target.pane_id + '"]');
    await expect(toast).toHaveCount(1, { timeout: 30000 });
    const start = sent.length;
    await toast.getByRole('button', { name: 'ペインを開く' }).click();
    await expect.poll(() => !!held, { timeout: 10000 }).toBe(true);
    if (!sent.slice(start).some(packet => packet.method === 'pane_subscribe' &&
      packet.params?.pane_id === cfg.target.pane_id && packet.params?.run_id === cfg.target.run_id)) {
      throw Error('missing exact provisional subscription');
    }
    await expect(active).toHaveAttribute('data-pane-id', other.pane_id);
    mark('held');

    await wait('retired');
    await expect(toast).toHaveCount(0);
    await input.focus();
    await expect(input).toBeFocused();
    held.route.send(held.frame);
    await page.waitForTimeout(1000);
    await expect(active).toHaveAttribute('data-pane-id', other.pane_id);
    await expect(input).toBeFocused();
    if (sent.slice(start).some(packet => packet.method === 'notification_update' || packet.method === 'pane_input')) {
      throw Error('stale reply sent decision or input');
    }
    mark('passed');
    console.log('ok real Codex Completed retired before stale confirmation; no selection, focus, input or decision');
  } finally {
    await browser.close();
  }
})().catch(error => {
  console.error(error.stack);
  process.exitCode = 1;
});
