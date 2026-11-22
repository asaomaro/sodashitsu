import { expect, type Page, type WebSocketRoute } from '@playwright/test';
import { spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { chmod, readFile, writeFile } from 'node:fs/promises';
import { createInterface } from 'node:readline';
import { dirname, join } from 'node:path';
import { activePane, binary, command, create, frames, input, login, output, root, status, test } from './harness';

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

async function installReports(directory: string, beginName = 'begin-notice.sh', nextName = 'next-notice.sh') {
  const cli = process.env.SODA_TEST_SODACTL_BIN ?? join(dirname(binary), 'sodactl');
  const session_id = 'native-notification-browser-fixture';
  const begin = { hook_event_name: 'SessionStart', source: 'startup', session_id };
  const waiting = { hook_event_name: 'Notification', notification_type: 'idle_prompt', session_id };
  const report = (value: object) => `printf '%s' ${shell(JSON.stringify(value))} | ${shell(cli)} agent report-hook --engine claude\n`;
  for (const [name, contents] of [
    [beginName, report(begin) + report(waiting) + 'echo BEGIN-NOTICE-REPORTED\n'],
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
    const aReport = randomUUID(), bReport = randomUUID();
    await installReports(fixture.aDirectory, aReport + '.sh');
    await installReports(fixture.bDirectory, bReport + '.sh');
    const run = (target: 'A' | 'B', script: string) => child.stdin.write(JSON.stringify({ action: 'run', target, script }) + '\n');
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
    const peer = await isolated.newPage();
    await peer.goto(fixture.url);
    await peer.getByLabel('ログイントークン').fill(fixture.token);
    await peer.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(peer.locator('.connection')).toHaveText('接続済み');
    run('A', aReport);
    run('B', bReport);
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
