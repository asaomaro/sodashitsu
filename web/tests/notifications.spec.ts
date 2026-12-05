import { chromium, expect, type Page, type WebSocketRoute } from '@playwright/test';
import { execFile, spawn } from 'node:child_process';
import { promisify } from 'node:util';
import { randomUUID } from 'node:crypto';
import { chmod, readFile, writeFile } from 'node:fs/promises';
import { createInterface } from 'node:readline';
import { dirname, join } from 'node:path';
import { activePane, binary, command, create, frames, input, login, output, root, state, status, tabTo, test, type Harness } from './harness';

// Chromium's full headless browser delivers Notification show events.
test.use({ channel: 'chromium' });

const shell = (value: string) => "'" + value.replaceAll("'", "'\\''") + "'";
const selectedPane = async (page: Page) => {
  const id = await activePane(page).getAttribute('data-pane-id');
  if (!id) throw new Error('no current browser pane');
  return id;
};
const dialog = (page: Page) => page.getByRole('dialog', { name: '通知', exact: true });
const liveRow = (page: Page) => dialog(page).locator('[data-notice-id]');
const history = (page: Page) => dialog(page).getByRole('region', { name: '先送りした通知' });
const close = (page: Page) => dialog(page).getByRole('button', { name: '閉じる', exact: true });
const open = (page: Page) => page.locator('[data-notification-opener]').click();

async function installReports(directory: string, beginName = 'begin-notice.sh', nextName = 'next-notice.sh', repeat = false) {
  const cli = process.env.SODA_TEST_SODACTL_BIN ?? join(dirname(binary), 'sodactl');
  const session_id = 'native-notification-browser-fixture';
  const begin = { hook_event_name: 'SessionStart', source: 'startup', session_id };
  const waiting = { hook_event_name: 'Notification', notification_type: 'idle_prompt', session_id };
  const report = (value: object) => `printf '%s' ${shell(JSON.stringify(value))} | ${shell(cli)} agent report-hook --engine claude\n`;
  const wait = report(waiting);
  for (const [name, contents] of [
    [beginName, report(begin) + wait + (repeat ? wait : '') + 'echo BEGIN-NOTICE-REPORTED\n'],
    [nextName, report(waiting) + 'echo NEXT-NOTICE-REPORTED\n'],
  ]) {
    const path = join(directory, name!);
    await writeFile(path, '#!/bin/sh\nset -eu\n' + contents);
    await chmod(path, 0o700);
  }
}

interface Packet {
  id?: number;
  method?: string;
  event?: string;
  watch_id?: string;
  notices?: { notice_id: string }[];
  params?: { notice_id?: string; watch_id?: string; status?: string; workspace_id?: string; pane_id?: string; run_id?: string };
  error?: { code?: string };
  result?: { record?: { notice_id: string; status: string }; notices?: { notice_id: string; status: string }[] };
}

function asPacket(message: string | Buffer): Packet | null {
  if (typeof message !== 'string') return null;
  try { return JSON.parse(message) as Packet; }
  catch { return null; }
}

async function holdDecision(page: Page, direction: 'request' | 'response' = 'response', status = 'deferred') {
  let held: { route: WebSocketRoute; frame: string } | null = null;
  let reconnect: { route: WebSocketRoute; frame: string } | null = null;
  let previousLive: { route: WebSocketRoute; frame: string } | null = null;
  let waitForReconnect = false;
  let expected: number | null = null;
  let armed = true;
  let requests = 0;
  await page.routeWebSocket(/\/api\/v1\/ws$/, route => {
    const server = route.connectToServer();
    route.onMessage(frame => {
      const packet = asPacket(frame);
      if (packet?.method === 'notification_update') requests++;
      if (armed && packet?.method === 'notification_update' && packet.params?.status === status) {
        armed = false;
        if (direction === 'request' && typeof frame === 'string') {
          held = { route: server, frame };
          return;
        }
        expected = packet.id ?? null;
      }
      server.send(frame);
    });
    server.onMessage(frame => {
      const packet = asPacket(frame);
      if (!previousLive && typeof frame === 'string' && packet?.event === 'notification_live_changed' && packet.notices?.length) {
        previousLive = { route, frame };
      }
      if (waitForReconnect && typeof frame === 'string' && packet?.event === 'welcome') {
        reconnect = { route, frame };
      } else if (typeof frame === 'string' && expected !== null && packet?.id === expected) {
        expected = null;
        held = { route, frame };
      } else route.send(frame);
    });
  });
  return {
    waiting: () => held !== null,
    requests: () => requests,
    replayLive() {
      if (!previousLive) throw new Error('no old live payload');
      previousLive.route.send(previousLive.frame);
    },
    cut() {
      if (!held || direction !== 'response') throw new Error('no held server receipt');
      waitForReconnect = true;
      held.route.close({ code: 1011, reason: 'private transport interruption' });
      held = null;
    },
    reconnecting: () => reconnect !== null,
    resume() {
      if (!reconnect) throw new Error('no replacement browser socket');
      waitForReconnect = false;
      reconnect.route.send(reconnect.frame);
      reconnect = null;
    },
    release() {
      if (!held) throw new Error('no held decision reply');
      held.route.send(held.frame);
      held = null;
    },
  };
}

test('served Vue shares a durable decision and cannot revive it from an older browser reply', async ({ browser, soda, page }) => {
  await installReports(soda.project);
  const receipt = await holdDecision(page);
  const primary = frames(page);
  await login(page, soda);
  await create(page, soda);
  const pane = await selectedPane(page);
  const initialRun = (await status(page, soda, pane)).run_id;

  const secondary = await browser.newContext();
  try {
    const other = await secondary.newPage();
    const resolvedReceipt = await holdDecision(other, 'response', 'resolved');
    const otherWire = frames(other);
    await login(other, soda);
    expect(await selectedPane(other)).toBe(pane);
    await command(page, './begin-notice.sh', 'BEGIN-NOTICE-REPORTED');
    await open(page);
    await open(other);
    await expect(liveRow(page)).toHaveCount(1);
    await expect(liveRow(other)).toHaveCount(1);
    const identity = await liveRow(page).getAttribute('data-notice-id');
    if (!identity) throw new Error('browser did not receive the current notice');
    await expect(liveRow(other)).toHaveAttribute('data-notice-id', identity);

    await dialog(page).getByRole('button', { name: '先送り', exact: true }).click();
    await expect.poll(receipt.waiting).toBe(true);
    await expect(history(other).locator('[data-notice-id]')).toHaveAttribute('data-notice-id', identity);
    const movePane = history(other).locator('[data-notice-id] button').first();
    await movePane.click();
    await expect(dialog(other)).not.toBeVisible();
    expect(await selectedPane(other)).toBe(pane);
    await open(other);
    await history(other).getByRole('button', { name: '対応済み', exact: true }).click();
    await expect.poll(resolvedReceipt.waiting).toBe(true);
    await expect(liveRow(other)).toHaveCount(0);
    await expect(liveRow(page)).toHaveCount(0);
    receipt.release();
    await expect(dialog(page).getByText('判断を保存中…')).toHaveCount(0);
    await expect(liveRow(page)).toHaveCount(0);
    const watch = primary.sent.find(frame => frame.method === 'notification_live_subscribe') as Packet | undefined;
    expect(watch?.params?.workspace_id).toBeTruthy();
    for (const [wire, status] of [[primary, 'deferred'], [otherWire, 'resolved']] as const) {
      const request = wire.sent.find(frame => frame.method === 'notification_update') as Packet | undefined;
      expect(request?.params).toMatchObject({ workspace_id: watch?.params?.workspace_id, pane_id: pane, run_id: initialRun, notice_id: identity, status });
    }
    const beforeReconnect = otherWire.received.length, sentBeforeReconnect = otherWire.sent.length;
    await expect(dialog(other).getByText('判断を保存中…')).toBeVisible();
    resolvedReceipt.cut();
    await expect(other.locator('.connection')).toHaveText('再接続中');
    await expect(dialog(other).getByText('判断を保存中…')).toHaveCount(0);
    await expect.poll(resolvedReceipt.reconnecting).toBe(true);
    resolvedReceipt.resume();
    await expect(other.locator('.connection')).toHaveText('接続済み');
    await expect(liveRow(other)).toHaveCount(0);
    await expect.poll(() => {
      const fresh = otherWire.sent.slice(sentBeforeReconnect).find(frame => frame.method === 'notification_subscribe');
      const reply = otherWire.received.slice(beforeReconnect).find(frame => frame.id === fresh?.id) as Packet | undefined;
      return reply?.result?.notices?.find(notice => notice.notice_id === identity)?.status;
    }).toBe('resolved');
    expect(resolvedReceipt.requests()).toBe(1);

    await close(page).click();
    await command(page, './next-notice.sh', 'NEXT-NOTICE-REPORTED');
    expect((await status(page, soda, pane)).run_id).toBe(initialRun);
    await open(page);
    await expect(liveRow(page)).toHaveCount(1);
    await expect(liveRow(page)).not.toHaveAttribute('data-notice-id', identity);

    await soda.stop();
    await soda.start();
    const restarted = await browser.newContext();
    try {
      const fresh = await restarted.newPage();
      const wire = frames(fresh);
      await login(fresh, soda);
      await open(fresh);
      await expect(dialog(fresh).getByText('対応を待っている通知はありません。')).toBeVisible();
      await expect.poll(() => {
        const subscribe = wire.sent.find(frame => frame.method === 'notification_subscribe');
        const reply = wire.received.find(frame => frame.id === subscribe?.id) as Packet | undefined;
        return reply?.result?.notices?.find(notice => notice.notice_id === identity)?.status;
      }).toBe('resolved');
    } finally {
      await restarted.close();
    }
  } finally {
    await secondary.close();
  }
});

interface MachineFixture {
  url: string;
  token: string;
  machine: string;
  workspace: string;
  aPane: string;
  bPane: string;
  aDirectory: string;
  bDirectory: string;
}

test('served Vue switches notification authority across the real OpenSSH scope', async ({ page, browser }) => {
  test.setTimeout(100_000);
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_question_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', PYTHONDONTWRITEBYTECODE: '1' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  child.stdin.on('error', () => {});
  let diagnostic = '';
  child.stderr.on('data', (chunk: Buffer) => { diagnostic = (diagnostic + String(chunk)).slice(-4096); });
  const lines = createInterface({ input: child.stdout });
  const finished = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  const ready = new Promise<MachineFixture>((resolve, reject) => {
    lines.once('line', line => {
      try { resolve(JSON.parse(line) as MachineFixture); }
      catch { reject(new Error('invalid machine notification fixture')); }
    });
    child.once('exit', () => reject(new Error('machine notification fixture exited')));
    child.once('error', () => reject(new Error('machine notification fixture could not start')));
  });
  const isolated = await browser.newContext();
  let complete = false;
  try {
    const fixture = await ready;
    const asset = await fetch(fixture.url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
    expect(asset.ok && Buffer.from(await asset.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js')))).toBe(true);
    const aReport = randomUUID(), bReport = randomUUID(), freshReport = randomUUID();
    await installReports(fixture.aDirectory, aReport + '.sh');
    await installReports(fixture.bDirectory, bReport + '.sh', freshReport + '.sh');
    await observeBrowserNotifications(page);
    const run = (target: 'A' | 'B', script: string, pane?: string, run?: string) =>
      child.stdin.write(JSON.stringify({ action: 'run', target, script, pane, run }) + '\n');
    let firstLocalSocket = false, localSocketClosed = false;
    page.on('websocket', socket => {
      if (firstLocalSocket || new URL(socket.url()).pathname !== '/api/v1/ws') return;
      firstLocalSocket = true;
      socket.on('close', () => { localSocketClosed = true; });
    });
    const receipt = await holdDecision(page);
    const machineWire: { connections: number; sent: Packet[]; received: Packet[] } = {
      connections: 0, sent: [], received: [],
    };
    page.on('websocket', stream => {
      if (!new URL(stream.url()).pathname.includes('/machine-channels/')) return;
      machineWire.connections++;
      stream.on('framesent', ({ payload }) => { const packet = asPacket(payload); if (packet) machineWire.sent.push(packet); });
      stream.on('framereceived', ({ payload }) => { const packet = asPacket(payload); if (packet) machineWire.received.push(packet); });
    });
    await page.goto(fixture.url);
    await page.getByLabel('ログイントークン').fill(fixture.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator('.connection')).toHaveText('接続済み');
    expect(await selectedPane(page)).toBe(fixture.aPane);
    await expect(page.getByRole('button', { name: '連携グラフ', exact: true })).toBeEnabled();
    const peer = await isolated.newPage();
    await peer.goto(fixture.url);
    await peer.getByLabel('ログイントークン').fill(fixture.token);
    await peer.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(peer.locator('.connection')).toHaveText('接続済み');
    await enableDesktop(page);
    await setForeground(page, false);
    await open(page);
    await expect(dialog(page).getByText('対応を待っている通知はありません。')).toBeVisible();
    await close(page).click();
    run('A', aReport);
    run('B', bReport);
    await expect(toasts(page)).toHaveCount(1);
    await expect.poll(async () => (await popupInfo(page)).length).toBe(1);
    await page.evaluate(() => window.waitingNoticeProbe.capture(0));
    await open(page);
    await expect(liveRow(page)).toHaveCount(1);
    const first = await liveRow(page).getAttribute('data-notice-id');
    if (!first) throw new Error('missing local notification');
    await dialog(page).getByRole('button', { name: '先送り', exact: true }).click();
    await expect.poll(receipt.waiting).toBe(true);
    await close(page).click();
    await open(peer);
    await expect(history(peer).locator('[data-notice-id]')).toHaveAttribute('data-notice-id', first);

    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    await page.locator('[data-machine-picker]').click();
    await expect(picker.getByLabel('接続先', { exact: true }).locator('option', { hasText: 'private native B' })).toBeEnabled();
    await picker.getByLabel('接続先', { exact: true }).selectOption(fixture.machine);
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    await expect(workspaces.locator(`option[value="${fixture.workspace}"]`)).toHaveCount(1);
    await workspaces.selectOption(fixture.workspace);
    await picker.getByRole('button', { name: '切り替える', exact: true }).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
    await expect(page.getByRole('button', { name: '連携グラフ', exact: true })).toHaveCount(0);
    expect(machineWire.sent.some(frame => frame.method === 'graph_links_get' || frame.method === 'graph_links_update')).toBe(false);
    await expect(output(page)).toContainText('BEGIN-NOTICE-REPORTED');
    await open(page);
    await expect(liveRow(page)).toHaveCount(1);
    const remote = await liveRow(page).getAttribute('data-notice-id');
    expect(remote).toBeTruthy();
    expect(remote).not.toBe(first);
    expect(machineWire.connections).toBeGreaterThanOrEqual(1);
    expect(machineWire.sent.some(frame => frame.method === 'notification_live_subscribe'
      && frame.params?.workspace_id === fixture.workspace)).toBe(true);
    receipt.release();
    await expect(liveRow(page)).toHaveAttribute('data-notice-id', remote!);
    await dialog(page).getByRole('button', { name: '対応済み', exact: true }).click();
    await expect.poll(() => {
      const sent = machineWire.sent.find(frame => frame.method === 'notification_update'
        && frame.params?.notice_id === remote);
      if (!sent) return 'missing request';
      const response = machineWire.received.find(frame => frame.id === sent.id && (frame.result || frame.error));
      return response?.result?.record?.status ?? response?.error?.code ?? 'missing response';
    }).toBe('resolved');
    await expect(liveRow(page)).toHaveCount(0);
    await expect(history(peer).locator('[data-notice-id]')).toHaveAttribute('data-notice-id', first);
    await close(page).click();
    await expect(toasts(page)).toHaveCount(0);
    await expect.poll(async () => (await popupInfo(page))[0].closes).toBe(1);
    const add = page.getByRole('button', { name: '＋ タブ追加' });
    await add.click();
    const addDialog = page.getByRole('dialog', { name: 'タブを追加' });
    await addDialog.getByLabel('作業フォルダ（絶対パス）').fill(fixture.bDirectory);
    await addDialog.getByLabel('起動するプログラム').fill('/bin/sh');
    await addDialog.getByRole('button', { name: '作成して起動', exact: true }).click();
    await expect.poll(() => selectedPane(page)).not.toBe(fixture.bPane);
    const bAlternate = await selectedPane(page);
    await expect(input(page)).toBeFocused();
    const subscription = machineWire.sent.find(frame => frame.method === 'pane_subscribe' && frame.params?.pane_id === bAlternate);
    const bAlternateRun = subscription?.params?.run_id;
    if (!bAlternateRun) throw new Error('missing real B alternate run');
    await page.locator('.workspace-list').getByText(fixture.bPane.slice(0, 8), { exact: true }).click();
    await expect(activePane(page)).toHaveAttribute('data-pane-id', fixture.bPane);
    run('B', bReport, bAlternate, bAlternateRun);
    await expect(toasts(page)).toHaveCount(1);
    const current = await toasts(page).getAttribute('data-notification-toast');
    expect(current).not.toBe(first);
    expect(current).not.toBe(remote);
    await expect.poll(async () => (await popupInfo(page))[1]).toMatchObject({
      tag: `sodashitsu:${fixture.machine}:${bAlternate}`, closes: 0,
    });
    await expect.poll(() => localSocketClosed).toBe(true);
    receipt.replayLive();
    await page.evaluate(() => window.waitingNoticeProbe.click(0));
    expect(await page.evaluate(() => window.waitingNoticeProbe.restore)).toBe(0);
    await expect(toasts(page)).toHaveAttribute('data-notification-toast', current!);
    expect((await popupInfo(page))[1].closes).toBe(0);
    await page.evaluate(() => window.waitingNoticeProbe.click(1));
    await expect.poll(() => page.evaluate(() => window.waitingNoticeProbe.restore)).toBe(1);
    await expect(toasts(page)).toHaveCount(0);
    await expect(input(page)).toBeFocused();
    expect(await selectedPane(page)).toBe(bAlternate);
    run('B', freshReport, bAlternate, bAlternateRun);
    await expect(toasts(page)).toHaveCount(1);
    await expect.poll(async () => (await popupInfo(page))[2]?.closes).toBe(0);
    child.stdin.write('{"action":"disconnect"}\n');
    await expect(toasts(page)).toHaveCount(0);
    await expect.poll(async () => (await popupInfo(page))[2].closes).toBe(1);
    complete = true;
  } finally {
    await isolated.close();
    await page.close();
    if (child.exitCode === null) child.stdin.end('{"action":"stop"}\n');
    const timer = setTimeout(() => child.kill(), 20_000);
    try {
      const code = await finished;
      if (complete) expect(code, diagnostic.split('\n').filter(line => /AssertionError|TimeoutExpired|^\s+ssh\.stop_a/.test(line)).join('\n')).toBe(0);
    } finally {
      clearTimeout(timer);
    }
  }
});

test('served Vue rejects a buffered decision after the same pane starts a replacement run', async ({ page, browser, soda }) => {
  await installReports(soda.project);
  const held = await holdDecision(page, 'request');
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  const pane = await selectedPane(page);
  const before = (await status(page, soda, pane)).run_id;
  const second = await browser.newContext();
  try {
    const operator = await second.newPage();
    await login(operator, soda);
    await command(page, './begin-notice.sh', 'BEGIN-NOTICE-REPORTED');
    await open(page);
    await expect(liveRow(page)).toHaveCount(1);
    const identity = await liveRow(page).getAttribute('data-notice-id');
    await dialog(page).getByRole('button', { name: '先送り', exact: true }).click();
    await expect.poll(held.waiting).toBe(true);
    await operator.getByRole('button', { name: '停止', exact: true }).click();
    await operator.getByRole('button', { name: '停止する', exact: true }).click();
    const start = operator.getByRole('button', { name: '起動', exact: true });
    await expect(start).toBeEnabled();
    await start.click();
    await expect.poll(async () => (await status(operator, soda, pane)).run_id).not.toBe(before);
    await expect(liveRow(page)).toHaveCount(0);
    held.release();
    await expect(dialog(page).getByRole('alert')).toHaveText('通知の対象が変わりました。');
    await expect(history(page)).toHaveCount(0);
    const request = wire.sent.find(frame => frame.method === 'notification_update') as Packet | undefined;
    expect(request?.params?.notice_id).toBe(identity);
    expect(wire.received.some(frame => frame.id === request?.id && 'error' in frame)).toBe(true);
  } finally {
    await second.close();
  }
});

test('served Vue ignores an old live event when selecting the same workspace again', async ({ page, soda }) => {
  await installReports(soda.project);
  const wire = frames(page);
  let armed = false;
  let withheld: { route: WebSocketRoute; frame: string; watch: string } | null = null;
  await page.routeWebSocket(/\/api\/v1\/ws$/, route => {
    const server = route.connectToServer();
    server.onMessage(frame => {
      const packet = asPacket(frame);
      if (armed && typeof frame === 'string' && packet?.event === 'notification_live_changed'
          && packet.watch_id && packet.notices?.length === 0) {
        armed = false;
        withheld = { route, frame, watch: packet.watch_id };
      } else route.send(frame);
    });
  });
  await login(page, soda);
  await create(page, soda);
  const firstPane = await selectedPane(page);
  await command(page, './begin-notice.sh', 'BEGIN-NOTICE-REPORTED');
  await open(page);
  const firstNotice = await liveRow(page).getAttribute('data-notice-id');
  if (!firstNotice) throw new Error('missing live notice');
  await close(page).click();
  armed = true;
  await input(page).press('Enter');
  await expect.poll(() => withheld !== null).toBe(true);

  await page.locator('.create-workspace').click();
  await page.getByLabel('作業フォルダ（絶対パス）').fill(soda.project);
  await page.getByLabel('起動するプログラム').fill('/bin/sh');
  await page.getByRole('button', { name: '作成して起動' }).click();
  await expect.poll(() => selectedPane(page)).not.toBe(firstPane);
  await expect(input(page)).toBeFocused();
  await command(page, './begin-notice.sh', 'BEGIN-NOTICE-REPORTED');
  await open(page);
  const otherNotice = await liveRow(page).getAttribute('data-notice-id');
  expect(otherNotice).not.toBe(firstNotice);
  await close(page).click();
  await page.locator('.workspace-list').getByText(firstPane.slice(0, 8), { exact: true }).click();
  await expect.poll(() => selectedPane(page)).toBe(firstPane);
  await expect(input(page)).toBeFocused();
  await command(page, './next-notice.sh', 'NEXT-NOTICE-REPORTED');
  await open(page);
  const currentNotice = await liveRow(page).getAttribute('data-notice-id');
  expect(currentNotice).not.toBe(firstNotice);
  expect(currentNotice).not.toBe(otherNotice);
  const old = withheld as { route: WebSocketRoute; frame: string; watch: string } | null;
  if (!old) throw new Error('missing obsolete watch event');
  old.route.send(old.frame);
  await expect.poll(() => wire.received.some(frame =>
    frame.event === 'notification_live_changed' && frame.watch_id === old.watch
      && Array.isArray(frame.notices) && frame.notices.length === 0)).toBe(true);
  await expect(liveRow(page)).toHaveAttribute('data-notice-id', currentNotice!);
});

test('served Vue never replays a held decision into a newly authenticated connection', async ({ page, browser, soda }) => {
  await installReports(soda.project);
  const held = await holdDecision(page, 'request');
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await command(page, './begin-notice.sh', 'BEGIN-NOTICE-REPORTED');
  await open(page);
  await expect(liveRow(page)).toHaveCount(1);
  const identity = await liveRow(page).getAttribute('data-notice-id');
  await dialog(page).getByRole('button', { name: '先送り', exact: true }).click();
  await expect.poll(held.waiting).toBe(true);
  await expect(dialog(page).getByText('判断を保存中…')).toBeVisible();

  const second = await browser.newContext();
  try {
    const observer = await second.newPage();
    await login(observer, soda);
    const result = await page.request.post(soda.url + '/api/v1/logout');
    expect(result.status()).toBe(200);
    await expect(page.getByLabel('ログイントークン')).toBeVisible();
    await expect(dialog(page).getByText('判断を保存中…')).toHaveCount(0);
    await page.getByLabel('ログイントークン').fill(soda.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator('.connection')).toHaveText('接続済み');
    if (!(await dialog(page).isVisible())) await open(page);
    await expect(liveRow(page)).toHaveAttribute('data-notice-id', identity!);
    await expect(history(page)).toHaveCount(0);
    expect(held.requests()).toBe(1);
    expect(wire.sent.filter(frame => frame.method === 'notification_update')).toHaveLength(0);
    await open(observer);
    await expect(liveRow(observer)).toHaveAttribute('data-notice-id', identity!);
    await expect(history(observer)).toHaveCount(0);
  } finally {
    await second.close();
  }
});

test('served Vue keeps the same connection after an old notification subscription times out', async ({ page, soda }) => {
  await page.clock.install();
  const wire = frames(page);
  let oldId: number | undefined;
  let held: { socket: WebSocketRoute; frame: string } | null = null;
  let connections = 0, closes = 0;
  page.on('websocket', socket => {
    if (new URL(socket.url()).pathname !== '/api/v1/ws') return;
    connections++;
    socket.on('close', () => closes++);
  });
  await page.routeWebSocket(/\/api\/v1\/ws$/, socket => {
    const server = socket.connectToServer();
    socket.onMessage(frame => {
      const packet = asPacket(frame);
      if (oldId === undefined && packet?.method === 'notification_live_subscribe') oldId = packet.id;
      server.send(frame);
    });
    server.onMessage(frame => {
      if (typeof frame === 'string' && oldId !== undefined && asPacket(frame)?.id === oldId) held = { socket, frame };
      else socket.send(frame);
    });
  });
  await login(page, soda);
  await create(page, soda);
  const first = await selectedPane(page);
  await expect.poll(() => held !== null).toBe(true);
  await page.locator('.create-workspace').click();
  await page.getByLabel('作業フォルダ（絶対パス）').fill(soda.project);
  await page.getByLabel('起動するプログラム').fill('/bin/sh');
  await page.getByRole('button', { name: '作成して起動' }).click();
  await expect.poll(() => selectedPane(page)).not.toBe(first);
  await open(page);
  await expect(dialog(page).getByText('対応を待っている通知はありません。')).toBeVisible();
  expect(connections).toBe(1);
  await page.clock.fastForward(5100);
  await expect(page.locator('.connection')).toHaveText('接続済み');
  expect(closes).toBe(0);
  const obsolete = held as { socket: WebSocketRoute; frame: string } | null;
  if (!obsolete) throw new Error('old subscription response was not held');
  obsolete.socket.send(obsolete.frame);
  await expect.poll(() => wire.received.some(frame => frame.id === oldId && frame.result)).toBe(true);
  await expect(page.locator('.connection')).toHaveText('接続済み');
  await expect(dialog(page).getByText('対応を待っている通知はありません。')).toBeVisible();
  expect(closes).toBe(0);
  expect(connections).toBe(1);
});

interface BrowserNotice {
  title: string;
  body: string;
  tag: string;
  closes: number;
  shown: boolean;
  click?: Notification['onclick'];
}

declare global {
  interface Window {
    waitingNoticeProbe: {
      foreground: boolean;
      ask: boolean;
      requests: boolean[];
      restore: number;
      notices: BrowserNotice[];
      watches: string[];
      capture(index: number): void;
      click(index: number): void;
    };
  }
}

async function observeBrowserNotifications(page: Page, unsupported = false) {
  await page.addInitScript(({ unsupported }) => {
    // Keep Chromium's actual constructor and permission. The headless process
    // has no desktop tray, so observe the handles and replay the click callback.
    const probe: Window['waitingNoticeProbe'] = {
      foreground: true, ask: false, requests: [], restore: 0, notices: [], watches: [], capture() {}, click() {},
    };
    window.waitingNoticeProbe = probe;
    const NativeSocket = window.WebSocket;
    window.WebSocket = class extends NativeSocket {
      constructor(url: string | URL, protocols?: string | string[]) {
        super(url, protocols);
        this.addEventListener('message', ({ data }) => {
          if (typeof data !== 'string' || !data.includes('notification_live_changed')) return;
          const packet = JSON.parse(data);
          if (packet.event === 'notification_live_changed') probe.watches.push(packet.watch_id);
        });
      }
    };
    Object.defineProperty(document, 'hasFocus', { value: () => probe.foreground });
    const focus = window.focus.bind(window);
    window.focus = () => { probe.restore++; focus(); };
    if (unsupported) {
      Object.defineProperty(window, 'Notification', { value: undefined, configurable: true });
      return;
    }
    const Native = window.Notification;
    const objects: Notification[] = [];
    window.Notification = class extends Native {
      static get permission(): NotificationPermission { return probe.ask ? 'default' : Native.permission; }
      static async requestPermission(callback?: NotificationPermissionCallback): Promise<NotificationPermission> {
        probe.requests.push(navigator.userActivation.isActive);
        probe.ask = false;
        return Native.requestPermission(callback);
      }
      constructor(title: string, options?: NotificationOptions) {
        super(title, options);
        objects.push(this);
        const row = { title, body: this.body, tag: this.tag, closes: 0, shown: false };
        this.addEventListener('show', () => { row.shown = true; }, { once: true });
        probe.notices.push(row);
      }
      close() {
        probe.notices[objects.indexOf(this)].closes++;
        super.close();
      }
    };
    probe.capture = index => { probe.notices[index].click = objects[index].onclick; };
    probe.click = index => {
      const notice = objects[index];
      (probe.notices[index].click ?? notice.onclick)?.call(notice, new Event('click'));
    };
  }, { unsupported });
}

const toasts = (page: Page) => page.locator('[data-notification-toast]');
const popupInfo = (page: Page) => page.evaluate(() =>
  window.waitingNoticeProbe.notices.map(({ title, body, tag, closes }) => ({ title, body, tag, closes })));
const setForeground = (page: Page, foreground: boolean) =>
  page.evaluate(value => { window.waitingNoticeProbe.foreground = value; }, foreground);

async function enableDesktop(page: Page) {
  await page.context().grantPermissions(['notifications'], { origin: new URL(page.url()).origin });
  await page.evaluate(() => { window.waitingNoticeProbe.ask = true; });
  await open(page);
  const allow = dialog(page).getByRole('button', { name: 'OS通知を許可' });
  await tabTo(page, allow);
  await page.keyboard.press('Enter');
  await expect(dialog(page).getByRole('checkbox', { name: 'OS通知' })).toBeChecked();
  expect(await page.evaluate(() => window.waitingNoticeProbe.requests)).toEqual([true]);
  await close(page).click();
}

interface WaitingIdentity {
  workspace_id: string;
  pane_id: string;
  run_id: string;
  notice_id: string;
}

function notificationsInBrowser(wire: ReturnType<typeof frames>, pane: string, from = 0): WaitingIdentity | undefined {
  return wire.received.slice(from).flatMap(frame => {
    if (frame.event === 'notification_live_changed' && Array.isArray(frame.notices)) return frame.notices as WaitingIdentity[];
    return [];
  }).reverse().find(row => row.pane_id === pane);
}

async function insertTab(page: Page, soda: Harness, workspace: string) {
  const response = await page.request.post(soda.url + '/api/v1/workspace-operations', {
    data: { op: 'add_tab', workspace_id: workspace, cwd: soda.project, shell: '/bin/sh' },
  });
  expect(response.status()).toBe(200);
  return await response.json() as { tab_id: string; pane_id: string };
}

async function runInPane(page: Page, soda: Harness, wire: ReturnType<typeof frames>, pane: string, script: string) {
  const run = await status(page, soda, pane);
  const connection = wire.received.filter(frame => frame.event === 'welcome').at(-1)?.connection_id;
  expect(typeof connection).toBe('string');
  const response = await page.request.post(soda.url + `/api/v1/panes/${pane}/input`, {
    data: Buffer.from(script + '\n'),
    headers: { 'Content-Type': 'application/octet-stream', 'Soda-Connection-Id': String(connection), 'Soda-Run-Id': run.run_id! },
  });
  expect(response.status()).toBe(202);
  return run.run_id;
}

test('served Vue delivers new waiting reports according to pane visibility and browser permission', async ({ page, soda }) => {
  test.setTimeout(70_000);
  await installReports(soda.project, undefined, undefined, true);
  await observeBrowserNotifications(page);
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  const first = await selectedPane(page);
  await command(page, './begin-notice.sh', 'BEGIN-NOTICE-REPORTED');
  await expect.poll(() => notificationsInBrowser(wire, first)?.notice_id).toBeTruthy();
  const initial = notificationsInBrowser(wire, first)!;
  await expect(toasts(page)).toHaveCount(0);
  const second = await insertTab(page, soda, initial.workspace_id);
  await expect(page.locator(`#tab-${second.tab_id}`)).toBeVisible();

  // OS notification tags can be shared by contexts of one Chromium process.
  const peerBrowser = await chromium.launch({ channel: 'chromium' });
  try {
    const peerContext = await peerBrowser.newContext();
    const peer = await peerContext.newPage();
    await observeBrowserNotifications(peer);
    await login(peer, soda);
    await open(peer);
    await expect(liveRow(peer)).toHaveAttribute('data-notice-id', initial.notice_id);
    await expect(toasts(peer)).toHaveCount(0);
    await close(peer).click();
    await enableDesktop(peer);
    await setForeground(peer, false);
    const unsupported = await peerContext.newPage();
    const unsupportedWire = frames(unsupported);
    await observeBrowserNotifications(unsupported, true);
    await unsupported.goto(soda.url);
    await expect(unsupported.locator('.connection')).toHaveText('接続済み');
    await open(unsupported);
    await expect(dialog(unsupported).getByText('このブラウザーではOS通知を利用できません。')).toBeVisible();
    await close(unsupported).click();
    await setForeground(unsupported, false);
    await expect.poll(() => {
      const request = unsupportedWire.sent.find(frame => frame.method === 'notification_live_subscribe');
      return !!request && unsupportedWire.received.some(frame => frame.id === request.id && frame.result);
    }).toBe(true);
    await enableDesktop(page);
    await input(page).focus();
    const run = await runInPane(page, soda, wire, second.pane_id, './begin-notice.sh');
    await expect(toasts(page)).toHaveCount(1);
    const hidden = notificationsInBrowser(wire, second.pane_id)!;
    expect(hidden).toMatchObject({ workspace_id: initial.workspace_id, pane_id: second.pane_id, run_id: run });
    await expect(toasts(page)).toHaveAttribute('data-notification-toast', hidden.notice_id);
    await expect(toasts(peer)).toHaveAttribute('data-notification-toast', hidden.notice_id);
    await expect(toasts(unsupported)).toHaveAttribute('data-notification-toast', hidden.notice_id);
    expect(await popupInfo(unsupported)).toEqual([]);
    await expect(input(page)).toBeFocused();
    expect(await popupInfo(page)).toEqual([]);
    await page.keyboard.press('Control+Shift+m');
    await tabTo(page, toasts(page).getByRole('button', { name: '閉じる', exact: true }));
    await page.keyboard.press('Enter');
    await expect(toasts(page)).toHaveCount(0);
    await expect(page.locator('[data-notification-opener]')).toBeFocused();
    await open(page);
    await expect(dialog(page).locator(`[data-notice-id="${hidden.notice_id}"]`)).toBeVisible();
    await close(page).click();

    await setForeground(page, false);
    const start = wire.received.length;
    await runInPane(page, soda, wire, second.pane_id, './next-notice.sh');
    await expect.poll(() => notificationsInBrowser(wire, second.pane_id, start)?.notice_id).not.toBe(hidden.notice_id);
    await expect(toasts(page)).toHaveCount(1);
    const current = await toasts(page).getAttribute('data-notification-toast');
    await expect.poll(() => page.evaluate(() => window.waitingNoticeProbe.notices[0]?.shown)).toBe(true);
    await expect.poll(() => popupInfo(page)).toEqual([{
      title: 'ペインで入力を待っています', body: await toasts(page).locator('p').innerText().then(value => value.split('\n').at(-1)),
      tag: `sodashitsu:local:${second.pane_id}`, closes: 0,
    }]);
    await expect(toasts(peer)).toHaveAttribute('data-notification-toast', current!);
    await expect.poll(() => page.evaluate(() => window.waitingNoticeProbe.notices[0]?.shown)).toBe(true);
    await expect.poll(() => peer.evaluate(() => window.waitingNoticeProbe.notices[1]?.shown)).toBe(true);
    await open(peer);
    await dialog(peer).locator(`[data-notice-id="${current}"]`).getByRole('button', { name: '先送り' }).click();
    await expect(toasts(page)).toHaveCount(0);
    await expect(toasts(peer)).toHaveCount(0);
    await expect.poll(async () => (await popupInfo(page))[0].closes).toBe(1);
    await expect.poll(async () => (await popupInfo(peer))[1].closes).toBe(1);
    await close(peer).click();

    await runInPane(page, soda, wire, second.pane_id, './next-notice.sh');
    await expect(toasts(page)).toHaveCount(1);
    await expect.poll(async () => (await popupInfo(page)).length).toBe(2);
    await expect.poll(() => peer.evaluate(() => window.waitingNoticeProbe.notices[2]?.shown)).toBe(true);
    const resolved = await toasts(page).getAttribute('data-notification-toast');
    await expect(toasts(peer)).toHaveAttribute('data-notification-toast', resolved!);
    await open(peer);
    await dialog(peer).locator(`[data-notice-id="${resolved}"]`).getByRole('button', { name: '対応済み' }).click();
    await expect(toasts(page)).toHaveCount(0);
    await expect(toasts(peer)).toHaveCount(0);
    await expect.poll(async () => (await popupInfo(page))[1].closes).toBe(1);
    await expect.poll(async () => (await popupInfo(peer))[2].closes).toBe(1);
    await close(peer).click();

    await runInPane(page, soda, wire, second.pane_id, './next-notice.sh');
    await expect(toasts(page)).toHaveCount(1);
    await expect.poll(async () => (await popupInfo(page)).length).toBe(3);
    await page.context().clearPermissions();
    await page.context().grantPermissions(['geolocation'], { origin: new URL(page.url()).origin });
    await page.evaluate(() => window.dispatchEvent(new Event('focus')));
    await expect.poll(async () => (await popupInfo(page))[2].closes).toBe(1);
    await expect(toasts(page)).toHaveCount(1);
    await open(page);
    await expect(dialog(page).getByText('ブラウザーで拒否されています。')).toBeVisible();
    await close(page).click();
    const denied = wire.received.length;
    await runInPane(page, soda, wire, second.pane_id, './next-notice.sh');
    await expect.poll(() => notificationsInBrowser(wire, second.pane_id, denied)?.notice_id).toBeTruthy();
    await expect(toasts(page)).toHaveAttribute('data-notification-toast', notificationsInBrowser(wire, second.pane_id, denied)!.notice_id);
    expect(await popupInfo(page)).toHaveLength(3);
    await tabTo(page, toasts(page).getByRole('button', { name: 'ペインを開く', exact: true }));
    await page.keyboard.press('Enter');
    await expect(activePane(page)).toHaveAttribute('data-pane-id', second.pane_id);
    await expect(input(page)).toBeFocused();
    await expect(toasts(page)).toHaveCount(0);

    const next = wire.received.length;
    await runInPane(page, soda, wire, second.pane_id, './next-notice.sh');
    await expect.poll(() => notificationsInBrowser(wire, second.pane_id, next)?.notice_id).toBeTruthy();
    const both = notificationsInBrowser(wire, second.pane_id, next)!.notice_id;
    await expect(toasts(page)).toHaveAttribute('data-notification-toast', both);
    await expect(toasts(peer)).toHaveAttribute('data-notification-toast', both);
    await open(peer);
    await dialog(peer).locator(`[data-notice-id="${both}"]`).getByRole('button', { name: '対応済み' }).click();
    await expect(toasts(page)).toHaveCount(0);
    await expect(toasts(peer)).toHaveCount(0);
  } finally {
    await peerBrowser.close();
  }
});

test('served Vue caps both waiting-notification routes and isolates an old watch on the same socket', async ({ page, soda }) => {
  test.setTimeout(70_000);
  await installReports(soda.project);
  const wire = frames(page);
  let holdDrop = false, dropped: { route: WebSocketRoute; frame: string } | null = null;
  let holdPane: string | undefined, pendingFrame: { route: WebSocketRoute; frame: string; watch: string } | null = null;
  await page.routeWebSocket(/\/api\/v1\/ws$/, route => {
    const server = route.connectToServer();
    server.onMessage(frame => {
      const packet = asPacket(frame);
      const rows = packet?.notices as WaitingIdentity[] | undefined;
      if (holdDrop && packet?.event === 'notification_live_changed' && rows?.length === 0 && typeof frame === 'string') {
        dropped = { route, frame };
      } else if (holdPane && packet?.event === 'notification_live_changed' && packet.watch_id
        && rows?.some(row => row.pane_id === holdPane) && typeof frame === 'string') {
        pendingFrame = { route, frame, watch: packet.watch_id };
        holdPane = undefined;
      } else route.send(frame);
    });
  });
  await observeBrowserNotifications(page);
  await login(page, soda);
  await create(page, soda);
  const first = await selectedPane(page);
  await enableDesktop(page);
  await setForeground(page, false);
  await open(page);
  await expect(dialog(page).getByText('対応を待っている通知はありません。')).toBeVisible();
  await close(page).click();
  const currentWatch = wire.sent.find(frame => frame.method === 'notification_live_subscribe') as Packet | undefined;
  const workspace = currentWatch?.params?.workspace_id;
  if (!workspace) throw new Error('active notification watch missing');
  const panes = [first];
  for (let i = 0; i < 9; i++) panes.push((await insertTab(page, soda, workspace)).pane_id);

  // A bounded quiet interval observes the browser socket without disturbing its heartbeat.
  const quiet = wire.sent.length;
  await new Promise(resolve => setTimeout(resolve, 6500));
  expect(wire.sent.slice(quiet).filter(frame => String(frame.method).startsWith('notification_'))).toEqual([]);
  const ids: string[] = [];
  for (const pane of panes.slice(0, 9)) {
    await runInPane(page, soda, wire, pane, './begin-notice.sh');
    await expect.poll(() => notificationsInBrowser(wire, pane)?.notice_id).toBeTruthy();
    ids.push(notificationsInBrowser(wire, pane)!.notice_id);
    await expect(toasts(page).last()).toHaveAttribute('data-notification-toast', ids.at(-1)!);
  }
  await expect.poll(() => toasts(page).evaluateAll(rows => rows.map(row => (row as HTMLElement).dataset.notificationToast))).toEqual(ids.slice(1));
  await expect.poll(async () => (await popupInfo(page)).map(row => row.closes)).toEqual([1, 0, 0, 0, 0, 0, 0, 0, 0]);

  const sameOrigin = await page.context().newPage();
  try {
    await sameOrigin.goto(soda.url);
    await expect(sameOrigin.locator('.connection')).toHaveText('接続済み');
    await open(sameOrigin);
    const desktop = dialog(sameOrigin).getByRole('checkbox', { name: 'OS通知' });
    await expect(desktop).toBeChecked();
    await desktop.uncheck();
    await expect.poll(async () => (await popupInfo(page)).map(row => row.closes)).toEqual(Array(9).fill(1));
    await expect(toasts(page)).toHaveCount(8);
    await desktop.check();
    await expect.poll(() => popupInfo(page).then(rows => rows.length)).toBe(9);
  } finally {
    await sameOrigin.close();
  }

  const start = wire.received.length;
  await runInPane(page, soda, wire, panes[8], './next-notice.sh');
  await expect.poll(() => notificationsInBrowser(wire, panes[8], start)?.notice_id).toBeTruthy();
  await expect.poll(async () => (await popupInfo(page)).length).toBe(10);
  await page.evaluate(() => window.waitingNoticeProbe.capture(9));
  holdPane = panes[9];
  await runInPane(page, soda, wire, panes[9], './begin-notice.sh');
  await expect.poll(() => pendingFrame !== null).toBe(true);

  await page.locator('.create-workspace').click();
  await page.getByLabel('作業フォルダ（絶対パス）').fill(soda.project);
  await page.getByLabel('起動するプログラム').fill('/bin/sh');
  await page.getByRole('button', { name: '作成して起動' }).click();
  await expect.poll(() => selectedPane(page)).not.toBe(first);
  const replacement = await selectedPane(page);
  await open(page);
  await expect(dialog(page).getByText('対応を待っている通知はありません。')).toBeVisible();
  await close(page).click();
  await expect(toasts(page)).toHaveCount(0);
  await expect.poll(async () => (await popupInfo(page))[9].closes).toBe(1);
  await runInPane(page, soda, wire, replacement, './begin-notice.sh');
  await expect(toasts(page)).toHaveCount(1);
  await expect.poll(async () => (await popupInfo(page)).length).toBe(11);
  const replacementNotice = await toasts(page).getAttribute('data-notification-toast');
  const buffered = pendingFrame as { route: WebSocketRoute; frame: string; watch: string } | null;
  if (!buffered) throw new Error('old live notification was not held');
  const countBuffered = () => page.evaluate(watch => window.waitingNoticeProbe.watches.filter(seen => seen === watch).length, buffered.watch);
  const beforeReplay = await countBuffered();
  buffered.route.send(buffered.frame);
  await expect.poll(countBuffered).toBe(beforeReplay + 1);
  await page.evaluate(() => window.waitingNoticeProbe.click(9));
  await expect(toasts(page)).toHaveAttribute('data-notification-toast', replacementNotice!);
  expect(await selectedPane(page)).toBe(replacement);
  expect(await page.evaluate(() => window.waitingNoticeProbe.restore)).toBe(0);
  expect(wire.received.filter(frame => frame.event === 'welcome')).toHaveLength(1);
  expect((await popupInfo(page))[10].closes).toBe(0);

  const replacementTarget = notificationsInBrowser(wire, replacement)!;
  const other = await insertTab(page, soda, replacementTarget.workspace_id);
  await page.locator(`#tab-${other.tab_id}`).click();
  await expect(activePane(page)).toHaveAttribute('data-pane-id', other.pane_id);
  await expect.poll(() => wire.sent.some(frame => frame.method === 'pane_unsubscribe' && (frame.params as Packet['params'])?.pane_id === replacement)).toBe(true);
  holdDrop = true;
  const connection = wire.received.find(frame => frame.event === 'welcome')?.connection_id;
  const stop = await page.request.post(soda.url + `/api/v1/panes/${replacement}/stop`, {
    headers: { 'Soda-Connection-Id': String(connection), 'Soda-Run-Id': replacementTarget.run_id },
  });
  expect(stop.status()).toBe(200);
  const started = await page.request.post(soda.url + `/api/v1/panes/${replacement}/start`);
  expect(started.status()).toBe(200);
  expect((await status(page, soda, replacement)).run_id).not.toBe(replacementTarget.run_id);
  await expect.poll(() => dropped !== null).toBe(true);
  await expect(toasts(page)).toHaveAttribute('data-notification-toast', replacementNotice!);
  let checkedStatus = false;
  page.on('response', response => {
    if (response.url().endsWith(`/api/v1/panes/${replacement}/status`) && response.ok()) checkedStatus = true;
  });
  await page.evaluate(() => window.waitingNoticeProbe.click(10));
  await expect.poll(() => checkedStatus).toBe(true);
  expect(await page.evaluate(() => window.waitingNoticeProbe.restore)).toBe(0);
  await expect(activePane(page)).toHaveAttribute('data-pane-id', other.pane_id);
  const pendingRemoval = dropped as { route: WebSocketRoute; frame: string } | null;
  if (!pendingRemoval) throw new Error('old waiting removal was not held');
  holdDrop = false;
  pendingRemoval.route.send(pendingRemoval.frame);
  await expect(toasts(page)).toHaveCount(0);
  await expect.poll(async () => (await popupInfo(page))[10].closes).toBe(1);
});

test('served Vue restores deferred history without redelivery after reload', async ({ page, soda }) => {
  await installReports(soda.project);
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  const first = await selectedPane(page);
  const watch = wire.sent.find(frame => frame.method === 'notification_live_subscribe') as Packet;
  const other = await insertTab(page, soda, watch.params!.workspace_id!);
  await runInPane(page, soda, wire, other.pane_id, './begin-notice.sh');
  await expect(toasts(page)).toHaveAttribute('data-pane-id', other.pane_id);
  const id = await toasts(page).getAttribute('data-notification-toast');
  await toasts(page).getByRole('button', { name: '閉じる' }).click();
  await expect(toasts(page)).toHaveCount(0);
  await expect(page.locator('[data-notification-opener]')).toBeFocused();
  await open(page);
  await expect(history(page).locator('[data-notice-id]')).toHaveAttribute('data-notice-id', id!);
  await close(page).click();
  await expect(page.locator('[data-notification-opener]')).toBeFocused();
  const stored = await page.evaluate(() => localStorage.getItem('sodashitsu:notification-history:v1'));
  expect(stored).toContain(id);
  expect(await selectedPane(page)).toBe(first);
  await page.reload();
  await expect(page.locator('.connection')).toHaveText('接続済み');
  await open(page);
  await expect(history(page).locator('[data-notice-id]')).toHaveAttribute('data-notice-id', id!);
  await expect(toasts(page)).toHaveCount(0);
  await close(page).click();
  await expect(page.locator('[data-notification-opener]')).toBeFocused();
});

for (const invalidate of [true, false]) {
  test(`served Vue ${invalidate ? 'rejects an invalidated' : 'opens the current'} notice after final confirmation with another tab zoomed`, async ({ page, soda }) => {
    await installReports(soda.project);
    const wire = frames(page);
    let expected: number | undefined, held: { route: WebSocketRoute; frame: string } | undefined;
    await page.routeWebSocket(/\/api\/v1\/ws$/, route => {
      const server = route.connectToServer();
      route.onMessage(frame => {
        const packet = asPacket(frame);
        if (packet?.method === 'notification_confirm_open') expected = packet.id;
        server.send(frame);
      });
      server.onMessage(frame => {
        const packet = asPacket(frame);
        if (expected !== undefined && packet?.id === expected && typeof frame === 'string') {
          held = { route, frame }; expected = undefined;
        } else route.send(frame);
      });
    });
    await login(page, soda);
    await create(page, soda);
    const first = await selectedPane(page);
    const watch = wire.sent.find(frame => frame.method === 'notification_live_subscribe') as Packet;
    const other = await insertTab(page, soda, watch.params!.workspace_id!);
    const edit = async (data: object) => {
      const response = await page.request.post(soda.url + '/api/v1/workspace-operations', { data });
      expect(response.status()).toBe(200);
      return response.json();
    };
    const target = await edit({ op: 'split_pane', pane_id: other.pane_id, direction: 'right', ratio: 0.5, cwd: soda.project, shell: '/bin/sh' });
    await edit({ op: 'zoom_pane', pane_id: other.pane_id, enabled: true });
    const run = await runInPane(page, soda, wire, target.pane_id, './begin-notice.sh');
    await expect(toasts(page)).toHaveAttribute('data-pane-id', target.pane_id);
    const original = await toasts(page).getAttribute('data-notification-toast');
    const edits: object[] = [];
    page.on('request', request => {
      if (request.url().endsWith('/api/v1/workspace-operations')) edits.push(request.postDataJSON());
    });
    await input(page).focus();
    const sent = wire.sent.length;
    await toasts(page).getByRole('button', { name: 'ペインを開く' }).click();
    await expect.poll(() => held !== undefined).toBe(true);
    expect(await selectedPane(page)).toBe(first);
    expect(wire.sent.slice(sent).filter(frame => frame.method === 'notification_update')).toHaveLength(0);
    if (invalidate) {
      await runInPane(page, soda, wire, target.pane_id, './next-notice.sh');
      await expect.poll(() => notificationsInBrowser(wire, target.pane_id)?.notice_id).not.toBe(original);
    }
    const receipt = held!;
    receipt.route.send(receipt.frame);
    if (invalidate) {
      await expect(toasts(page)).not.toHaveAttribute('data-notification-toast', original!);
      await expect(activePane(page)).toHaveAttribute('data-pane-id', first);
      expect(wire.sent.slice(sent).filter(frame => frame.method === 'notification_update' || frame.method === 'pane_input')).toHaveLength(0);
    } else {
      await expect(activePane(page)).toHaveAttribute('data-pane-id', target.pane_id);
      await expect(input(page)).toBeFocused();
      await expect.poll(() => wire.sent.slice(sent).filter(frame => frame.method === 'notification_update').length).toBe(1);
      await command(page, 'echo EXACT-RUN-INPUT', 'EXACT-RUN-INPUT');
      expect((await status(page, soda, target.pane_id)).run_id).toBe(run);
    }
    expect(edits).toEqual([]);
    const snapshot = await state(page, soda);
    expect(snapshot.snapshot.workspaces.flatMap(workspace => workspace.tabs).find(tab => tab.id === other.tab_id)?.zoomed_pane_id).toBe(other.pane_id);
  });
}

test('served Vue decisions update the native GTK notification window', async ({ soda, page }) => {
  const desktop = process.env.SODA_TEST_NATIVE_DESKTOP;
  test.skip(!desktop, 'requires the isolated native GTK and AT-SPI runner');
  const executable = desktop!;
  const python = process.env.SODA_TEST_GUI_PYTHON ?? '/usr/bin/python3';
  const probe = promisify(execFile);
  const accessibility = join(root, 'scripts/smoke_desktop_notice_browser.py');
  await installReports(soda.project);
  await login(page, soda);
  await create(page, soda);
  const pane = await selectedPane(page);
  const selected = (await state(page, soda)).snapshot.focus;
  const run = (await status(page, soda, pane)).run_id;
  if (!selected || selected.pane_id !== pane || !run) throw new Error('missing real pane selection');
  const session = (await page.context().cookies(soda.url)).find(cookie => cookie.name === 'soda_rust_session');
  if (!session) throw new Error('missing authenticated browser session');
  const child = spawn(executable, ['notices', '--url', soda.url, '--workspace', selected.workspace_id], {
    env: { ...process.env, SODA_SESSION: session.value },
    stdio: ['ignore', 'ignore', 'ignore'],
  });
  const ended = new Promise<number | null>((resolveEnd, reject) => {
    child.once('exit', resolveEnd);
    child.once('error', reject);
  });
  void ended.catch(() => {});
  const pid = child.pid;
  if (!pid) throw new Error('native process did not start');
  const row = `ペイン ${pane.slice(0, 8)}  実行 ${run.slice(0, 8)}`;
  const title = '操舵室の待機通知';
  const observed = async () => {
    const { stdout } = await probe(python, [accessibility, '--probe', String(pid)], { timeout: 3000 });
    const names: string[] = JSON.parse(stdout);
    return names.filter(name => name === title || name === row || /^(入力待ち|先送り) \d+件$/.test(name)).sort();
  };
  const waitFor = (waiting: number, deferred: number, present: boolean) => expect.poll(observed).toEqual([
    title, `入力待ち ${waiting}件`, `先送り ${deferred}件`, ...(present ? [row] : []),
  ].sort());
  const invoke = (action: string) => probe(python, [
    accessibility, '--probe', String(pid), '--invoke', `${action} ${pane.slice(0, 8)} ${run.slice(0, 8)}`,
  ], { timeout: 10_000 });

  try {
    await waitFor(0, 0, false);
    await command(page, './begin-notice.sh', 'BEGIN-NOTICE-REPORTED');
    await open(page);
    await expect(liveRow(page)).toHaveCount(1);
    await waitFor(1, 0, true);
    const first = await liveRow(page).getAttribute('data-notice-id');

    await liveRow(page).getByRole('button', { name: '先送り', exact: true }).click();
    await expect(history(page).locator('[data-notice-id]')).toHaveCount(1);
    await waitFor(0, 1, true);

    await history(page).getByRole('button', { name: '対応済み', exact: true }).click();
    await expect(liveRow(page)).toHaveCount(0);
    await waitFor(0, 0, false);
    await close(page).click();
    await command(page, './next-notice.sh', 'NEXT-NOTICE-REPORTED');
    await open(page);
    await expect(liveRow(page)).toHaveCount(1);
    await waitFor(1, 0, true);
    const second = await liveRow(page).getAttribute('data-notice-id');
    expect(second).toBeTruthy();
    expect(second).not.toBe(first);

    await invoke('先送り');
    await expect(history(page).locator('[data-notice-id]')).toHaveAttribute('data-notice-id', second!);
    await waitFor(0, 1, true);
    await invoke('対応済み');
    await expect(liveRow(page)).toHaveCount(0);
    await expect(history(page).locator('[data-notice-id]')).toHaveCount(0);
    await waitFor(0, 0, false);
    const persisted = JSON.parse(await readFile(join(soda.directory, 'state', 'notifications.json'), 'utf8'));
    expect(persisted.notices).toMatchObject([
      { workspace_id: selected.workspace_id, pane_id: pane, run_id: run, notice_id: first, status: 'resolved' },
      { workspace_id: selected.workspace_id, pane_id: pane, run_id: run, notice_id: second, status: 'resolved' },
    ]);
    await probe(python, [accessibility, '--probe', String(pid), '--close'], { timeout: 3000 });
    await expect.poll(() => child.exitCode).toBe(0);
    expect((await status(page, soda, pane)).run_id).toBe(run);
  } finally {
    if (child.exitCode === null && child.signalCode === null) child.kill('SIGTERM');
    await ended;
  }
});

test('served Vue updates a late summary after one fallback OS notification', async ({ page, soda }) => {
  test.setTimeout(60000);
  if (process.env.SODA_TEST_ASSET_OVERRIDE) await page.route('**/assets/app.js', async route => route.fulfill({ contentType: 'application/javascript', body: await readFile(join(root, 'web/dist/assets/app.js')) }));
  await installReports(soda.project);
  await observeBrowserNotifications(page);
  let release = false, requests = 0;
  await page.routeWebSocket(/\/api\/v1\/ws$/, route => {
    const server = route.connectToServer();
    route.onMessage(frame => {
      const packet = asPacket(frame);
      if (packet?.method === 'agent_summary_settings_get' && packet.id) {
        route.send(JSON.stringify({ id: packet.id, result: { revision: '00000000-0000-4000-8000-000000000002', settings: { kind: 'claude', model: '', effort: '', notification_summary: true, auto_update: false } } }));
      } else if (packet?.method === 'agent_conversation_source_watch' && packet.id && packet.params) {
        route.send(JSON.stringify({ id: packet.id, result: { subscription_id: (packet.params as Record<string, unknown>).subscription_id, source: { kind: 'claude', session_id: 'fixture' } } }));
      } else if (packet?.method === 'notification_summary' && packet.id && packet.params) {
        requests++;
        const actual = wire.received.flatMap(frame => Array.isArray(frame.notices) ? frame.notices as Record<string, unknown>[] : []).find(row => row.notice_id === packet.params?.notice_id);
        route.send(JSON.stringify({ id: packet.id, result: { ...packet.params, ...actual, kind: 'waiting', agent_id: '00000000-0000-4000-8000-000000000001', revision: '00000000-0000-4000-8000-000000000002', status: release ? 'ready' : 'summarizing', ...(release ? { headline: '遅れて届いた要約' } : {}) } }));
      } else server.send(frame);
    });
    server.onMessage(frame => route.send(frame));
  });
  const wire = frames(page);
  await login(page, soda); await create(page, soda);
  const first = await selectedPane(page);
  await command(page, './begin-notice.sh', 'BEGIN-NOTICE-REPORTED');
  await expect.poll(() => notificationsInBrowser(wire, first)?.notice_id).toBeTruthy();
  const initial = notificationsInBrowser(wire, first)!;
  const second = await insertTab(page, soda, initial.workspace_id);
  await enableDesktop(page); await setForeground(page, false);
  await runInPane(page, soda, wire, second.pane_id, './begin-notice.sh');
  await expect(toasts(page)).toHaveCount(1);
  await expect.poll(() => requests).toBeGreaterThan(0);
  await expect.poll(async () => (await popupInfo(page)).length, { timeout: 20000 }).toBe(1);
  release = true;
  await expect(toasts(page)).toContainText('遅れて届いた要約');
  expect(await popupInfo(page)).toHaveLength(1);
  await open(page);
  await expect(dialog(page)).toContainText('遅れて届いた要約');
  expect(await page.evaluate(() => localStorage.getItem('sodashitsu:notification-history:v1') ?? '')).not.toContain('遅れて届いた要約');
});
