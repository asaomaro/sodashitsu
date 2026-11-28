'use strict';
const { chromium, expect } = require('../web/node_modules/@playwright/test');
const fs = require('node:fs');
const path = require('node:path');
const cfg = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const marker = name => path.join(cfg.dir, name);
const mark = name => fs.writeFileSync(marker(name), 'ok', {mode: 0o600});
const wait = async name => {
  for (let i = 0; i < 600; ++i) {
    if (fs.existsSync(marker(name))) return;
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  throw Error('timed out waiting for ' + name);
};
(async () => {
  const browser = await chromium.launch({channel: 'chromium', headless: true, args: ['--no-sandbox']});
  try {
    const page = await browser.newPage();
    const browserErrors = [];
    page.on('pageerror', error => browserErrors.push('pageerror: ' + error.message));
    page.on('console', msg => { if (msg.type() === 'error' || msg.text().startsWith('SUMTRACE')) browserErrors.push('console: ' + msg.text()); });
    const sent = [];
    const trace = []; const tracked = new Map();
    const syncIds = new Set();
    const synced = new Set();
    await page.routeWebSocket(/\/api\/v1\/ws$/, route => {
      const server = route.connectToServer();
      route.onMessage(frame => {
        const packet = JSON.parse(String(frame));
        if (['agent_summary_settings_get', 'agent_conversation_source_watch', 'agent_conversation_source_unwatch', 'notification_summary'].includes(packet.method)) { tracked.set(packet.id, packet.method); trace.push({method:packet.method,id:packet.id, subscription_id:packet.params?.subscription_id}); }
        if (['notification_live_subscribe', 'notification_subscribe'].includes(packet.method)) syncIds.add(packet.id);
        if (packet.method === 'notification_summary') {
          sent.push(packet.params);
          fs.writeFileSync(marker('web-requests.json'), JSON.stringify(sent), {mode: 0o600});
        }
        server.send(frame);
      });
      server.onMessage(frame => {
        try {
          const packet = JSON.parse(String(frame));
          if (packet.event === 'agent_conversation_source_changed') trace.push({event:packet.event, subscription_id:packet.subscription_id});
          if (tracked.has(packet.id)) trace.push({method:tracked.get(packet.id),id:packet.id,error:packet.error?.code, revision:packet.result?.revision, enabled:packet.result?.settings?.notification_summary, status:packet.result?.status, source:packet.result?.source, subscription_id:packet.result?.subscription_id});
          if (syncIds.has(packet.id) && packet.result) synced.add(packet.id);
        } catch (_) { /* binary or unrelated frame */ }
        route.send(frame);
      });
    });
    const asset = await fetch(cfg.url + '/assets/app.js');
    const served = Buffer.from(await asset.arrayBuffer());
    const local = fs.readFileSync(path.join(__dirname, '../web/dist/assets/app.js'));
    if (!asset.ok || !served.equals(local) || !served.includes(Buffer.from('notification_summary'))) throw Error('served Web asset differs from current dist or lacks notification summary');
    await page.goto(cfg.url);
    await page.getByLabel('ログイントークン').fill(cfg.token);
    await page.getByRole('button', {name:'ログイン', exact:true}).click();
    await expect(page.locator('.connection')).toHaveText('接続済み');
    const response = await page.request.post(cfg.url + '/api/v1/workspace-operations', {
      data: {op:'add_tab', workspace_id:cfg.target.workspace_id, cwd:cfg.dir, shell:'/bin/sh'},
    });
    if (!response.ok()) throw Error('add_tab failed');
    const other = await response.json();
    await page.locator('#tab-' + other.tab_id).click();
    await expect(page.locator('.pane-surface[data-active=true]')).toHaveAttribute('data-pane-id', other.pane_id);
    // Fence initial live synchronization before the real actor reports.
    await expect.poll(() => synced.size >= 2, {timeout:15000}).toBe(true);
    mark('browser-ready');
    await wait('notice.json');
    const notice = JSON.parse(fs.readFileSync(marker('notice.json'), 'utf8'));
    const toast = page.locator(`[data-notification-toast="${notice.notice_id}"][data-pane-id="${cfg.target.pane_id}"]`);
    await expect(toast).toHaveCount(1, {timeout:30000});
    await expect.poll(() => sent.some(item => ['workspace_id','pane_id','run_id'].every(k => item[k] === cfg.target[k]) && item.notice_id === notice.notice_id), {timeout:30000}).toBe(true).catch(error => { console.error('sanitized WS trace', JSON.stringify(trace), 'browser errors', JSON.stringify(browserErrors)); throw error; });
    mark('browser-requested');
    await expect(toast).toContainText(cfg.headline, {timeout:30000});
    mark('browser-passed');
    console.log('Chromium exact notification toast displays the generated headline and requested exact target');
    await wait('finish');
  } finally { await browser.close(); }
})().catch(error => { console.error(error.stack); process.exitCode = 1; });
