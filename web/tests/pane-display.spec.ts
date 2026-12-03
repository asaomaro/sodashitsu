import { randomUUID } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, type Page, type WebSocketRoute } from '@playwright/test';
import { submitPolicy } from './display-policy';
import { create, frames, input, login, root, state, status, test, type Harness } from './harness';

const sodactl = process.env.SODA_TEST_SODACTL_BIN ?? join(root, 'target/release/sodactl');
const shell = (value: string) => "'" + value.replaceAll("'", "'\\''") + "'";
const surface = (page: Page, title: string) => page.getByRole('region', { name: title, exact: true });

async function invoke(page: Page, soda: Harness, ...args: string[]) {
  const prefix = join(soda.directory, randomUUID());
  const runner = prefix + '.sh';
  const receipt = prefix + '.json';
  // Run the real CLI as a descendant of the PTY's ordinary shell. Background
  // reads leave that same run available for the next CLI or a Browser gesture.
  await writeFile(runner, [
    '#!/bin/sh',
    [sodactl, 'display', ...args].map(shell).join(' ') + ' > ' + shell(prefix + '.out') + ' 2> ' + shell(prefix + '.err'),
    'code=$?',
    'printf "%s\\n" "$code" > ' + shell(prefix + '.tmp'),
    '/bin/mv ' + shell(prefix + '.tmp') + ' ' + shell(receipt),
  ].join('\n') + '\n', { mode: 0o700 });
  await input(page).click();
  await input(page).pressSequentially(shell(runner) + ' &');
  await input(page).press('Enter');
  return async () => {
    let code: string;
    try {
      code = (await readFile(receipt, 'utf8')).trim();
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === 'ENOENT') return null;
      throw error;
    }
    const success = code === '0';
    return { code: Number(code), value: JSON.parse(await readFile(prefix + (success ? '.out' : '.err'), 'utf8')) };
  };
}

async function preference(page: Page, enabled: boolean) {
  await page.getByRole('button', { name: '表示設定', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: '表示設定', exact: true });
  await expect(dialog.getByRole('checkbox')).toBeVisible();
  await dialog.getByRole('checkbox').setChecked(enabled);
  await dialog.getByRole('button', { name: '確認へ進む' }).click();
  await submitPolicy(dialog, enabled);
  await dialog.getByRole('button', { name: '閉じる', exact: true }).click();
}

test('the served Vue uses the current local display version for actions, reconnect, close and expiry', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const wire = frames(page);
  let opened = 0;
  let disconnected = 0;
  page.on('websocket', socket => {
    opened++;
    socket.on('close', () => disconnected++);
  });
  await login(page, soda);
  await create(page, soda);
  const pane = (await state(page, soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id;
  const markdown = await invoke(page, soda, 'set', 'local', '--title', 'ペインの進捗', '--format', 'markdown', '--text',
    '# 報告\n\n**準備完了**');
  const panel = surface(page, 'ペインの進捗');
  const area = panel.frameLocator('iframe');
  await expect(area.getByRole('heading', { name: '報告' })).toBeVisible();
  await expect(area.locator('strong')).toHaveText('準備完了');
  await expect.poll(markdown).toMatchObject({ code: 0 });
  const first = await invoke(page, soda, 'set', 'local', '--title', 'ペインの進捗', '--format', 'html', '--text',
    '<form data-soda-action="save"><label>回答<input name="answer"></label><button>送信</button></form>',
    '--wait', '--timeout-ms', '15000');
  await expect(panel.locator('.display-owner')).toContainText('ペイン');
  await expect(area.getByRole('textbox', { name: '回答' })).toBeVisible();
  await area.getByRole('textbox', { name: '回答' }).fill('一つ目');
  await area.getByRole('button', { name: '送信' }).click();
  await expect.poll(first).toMatchObject({
    code: 0, value: { status: 'event', event: { type: 'display.action', name: 'local', pane_id: pane, action: 'save', data: { answer: '一つ目' } } },
  });
  const initial = (await first())!.value;
  const replacement = await invoke(page, soda, 'set', 'local', '--title', 'ペインの進捗', '--format', 'html', '--text',
    '<p>新しい版</p><button data-soda-action="next">続ける</button>');
  await expect(area.getByText('新しい版', { exact: true })).toBeVisible();
  await expect.poll(replacement).toMatchObject({ code: 0, value: { display: { id: initial.event.id } } });
  const updated = (await replacement())!.value.display;
  expect(updated.version).not.toBe(initial.event.version);
  await expect(panel).toHaveAttribute('data-display-id', updated.id);
  await expect.poll(() => wire.received.some(event => event.event === 'displays_changed'
    && (event.displays as { id: string; version: string }[]).some(item => item.id === updated.id && item.version === updated.version))).toBe(true);

  const beforeReconnect = { opened, disconnected, sent: wire.sent.length, received: wire.received.length };
  await page.getByRole('button', { name: '再接続', exact: true }).click();
  await expect.poll(() => opened > beforeReconnect.opened && disconnected > beforeReconnect.disconnected).toBe(true);
  await expect(page.locator('.connection')).toHaveText('接続済み');
  await expect.poll(() => {
    const requests = wire.sent.slice(beforeReconnect.sent).filter(frame => frame.method === 'display_subscribe');
    const frames = wire.received.slice(beforeReconnect.received);
    return requests.some(request => {
      const reply = frames.find(frame => frame.id === request.id);
      const result = reply?.result as { subscription?: string } | undefined;
      return result?.subscription && frames.some(frame => frame.event === 'displays_changed'
        && frame.subscription === result.subscription && (frame.displays as { id: string; version: string }[])
          .some(item => item.id === updated.id && item.version === updated.version));
    });
  }).toBe(true);
  await expect(area.getByText('新しい版', { exact: true })).toBeVisible();
  await expect(area.getByRole('textbox', { name: '回答' })).toHaveCount(0);
  const next = await invoke(page, soda, 'wait', 'local', '--after', String(initial.cursor), '--timeout-ms', '10000');
  await area.getByRole('button', { name: '続ける' }).click();
  await expect.poll(next).toMatchObject({ code: 0, value: {
    status: 'event', cursor: initial.cursor + 1, event: { type: 'display.action', version: updated.version, action: 'next' },
  } });

  const closed = await invoke(page, soda, 'wait', 'local', '--after', String(initial.cursor + 1), '--timeout-ms', '10000');
  await panel.getByRole('button', { name: '表示を閉じる', exact: true }).click();
  await expect(panel).toHaveCount(0);
  await expect.poll(closed).toMatchObject({ code: 0, value: {
    status: 'event', event: { type: 'display.closed', version: updated.version, reason: 'dismissed' },
  } });

  const expired = await invoke(page, soda, 'set', 'ttl', '--kind', 'band', '--title', '期限付き', '--text', '期限まで表示',
    '--ttl-ms', '4500', '--wait', '--timeout-ms', '12000');
  const band = surface(page, '期限付き');
  await expect(band.frameLocator('iframe').getByText('期限まで表示', { exact: true })).toBeVisible();
  const id = await band.getAttribute('data-display-id');
  const published = wire.received.flatMap(frame => frame.event === 'displays_changed'
    ? frame.displays as { id: string; version: string }[] : []).find(item => item.id === id);
  expect(published?.version).toBeTruthy();
  await expect(band).toHaveCount(0);
  await expect.poll(expired).toMatchObject({ code: 0, value: {
    status: 'event', event: { type: 'display.closed', id, version: published!.version, reason: 'ttl' },
  } });

  const live = await invoke(page, soda, 'set', 'run-life', '--title', '端末が動作中', '--text', '現在の実行だけ');
  await expect.poll(live).toMatchObject({ code: 0 });
  const old = (await live())!.value.display as { pane_id: string; id: string; version: string; owner: { run_id: string } };
  const untilExit = surface(page, '端末が動作中');
  await expect(untilExit.frameLocator('iframe').getByText('現在の実行だけ')).toBeVisible();
  await input(page).focus();
  await input(page).pressSequentially('exit');
  await input(page).press('Enter');
  await expect(untilExit).toHaveCount(0);
  await page.getByRole('button', { name: '起動', exact: true }).click();
  await expect(input(page)).toBeFocused();
  const run = await status(page, soda, pane);
  expect(run.run_id).toBeTruthy();
  expect(run.run_id).not.toBe(old.owner.run_id);

  const connections = wire.received.filter(event => event.event === 'welcome').length;
  await page.getByRole('button', { name: '再接続', exact: true }).click();
  await expect.poll(() => wire.received.filter(event => event.event === 'welcome').length).toBeGreaterThan(connections);
  await expect(page.locator('.connection')).toHaveText('接続済み');
  const { connection_id } = wire.received.filter(event => event.event === 'welcome').at(-1)!;
  const current = await invoke(page, soda, 'set', 'run-life', '--title', '新しい実行', '--format', 'html', '--text',
    '<button data-soda-action="current">現行の操作</button>', '--wait', '--timeout-ms', '12000');
  const newAction = surface(page, '新しい実行').frameLocator('iframe').getByRole('button', { name: '現行の操作' });
  await expect(newAction).toBeVisible();
  // Use the Browser's current connection and ordinary login to attempt the
  // exact saved target. The new CLI wait must receive only the real new click.
  const rejection = await page.evaluate(async ({ connection, target, operation }) => {
    const response = await fetch('/api/v1/displays/action', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Soda-Connection-Id': connection },
      body: JSON.stringify({ ...target, operation_id: operation, action: 'stale' }),
    });
    return response.status;
  }, { connection: String(connection_id), target: { pane_id: old.pane_id, id: old.id, version: old.version }, operation: randomUUID() });
  expect(rejection).toBe(404);
  await newAction.click();
  await expect.poll(current).toMatchObject({ code: 0, value: { status: 'event', cursor: 1, event: { action: 'current' } } });
  expect((await current())!.value.event.id).not.toBe(old.id);
});

test('the normal display settings control script data in a real iframe alongside a static local display', async ({ page, soda }) => {
  test.setTimeout(50_000);
  await page.setViewportSize({ width: 1500, height: 1100 });
  const wire = frames(page);
  let holdMessage: string | undefined;
  let releaseAck: (() => void) | undefined;
  const initialJson = '{"maximum":18446744073709551615}';
  const deferredJson = '{"maximum":42}';
  await page.routeWebSocket('**/api/v1/ws', (socket: WebSocketRoute) => {
    const server = socket.connectToServer();
    socket.onMessage(message => {
      const packet = JSON.parse(String(message));
      if (holdMessage && packet.method === 'display_ack' && packet.params?.message_id === holdMessage) {
        releaseAck = () => server.send(message);
      } else {
        server.send(message);
      }
    });
    server.onMessage(message => {
      const packet = JSON.parse(String(message));
      if (packet.event === 'display_message' && packet.data_json === initialJson) {
        holdMessage = packet.message_id;
      }
      socket.send(message);
    });
  });
  const node = process.env.SODA_TEST_NODE ?? process.execPath;
  await writeFile(join(soda.directory, 'state', 'extensions.json'), JSON.stringify({
    schema_version: 1,
    extensions: [{
      id: 'display-fixture',
      execution: { kind: 'javascript', script: join(root, 'packages/extension-sdk/examples/display.mjs'), args: [], node },
      allow: ['script-html'],
    }],
  }), { mode: 0o600 });
  await login(page, soda);
  expect((await page.request.post(soda.url + '/api/v1/extensions/reload')).status()).toBe(200);
  await create(page, soda);
  const extension = surface(page, 'Node SDK status');
  await expect(extension.frameLocator('iframe').getByText('Node SDK count 0')).toBeVisible();
  const collision = await invoke(page, soda, 'set', 'sdk-panel', '--text', '他の作者の表示');
  await expect.poll(collision).toMatchObject({ code: 1, value: { error: { message: 'conflict' } } });
  const script = '<p id="value">データ待ち</p><script>window.addEventListener("message", e => {document.querySelector("#value").textContent = String(e.data.maximum) + " / " + typeof e.data.maximum;});</script>';
  const staticResult = await invoke(page, soda, 'set', 'status', '--title', '静的な帯', '--kind', 'band', '--text', '動作中');
  await expect.poll(staticResult).toMatchObject({ code: 0 });
  const forbidden = await invoke(page, soda, 'set', 'script', '--title', 'ペインのスクリプト', '--format', 'script-html', '--text', script);
  await expect.poll(forbidden).toMatchObject({ code: 1, value: { error: { message: 'unauthorized' } } });
  const panel = surface(page, 'ペインのスクリプト');
  await expect(panel).toHaveCount(0);
  await preference(page, true);
  const install = await invoke(page, soda, 'set', 'script', '--title', 'ペインのスクリプト', '--format', 'script-html', '--text', script);
  const data = panel.frameLocator('iframe').locator('#value');
  await expect(data).toHaveText('データ待ち');
  await expect.poll(install).toMatchObject({ code: 0 });
  const installed = (await install())!.value;
  // Confirm the actual Browser registered this exact frame before sending.
  await expect.poll(() => wire.sent.some(frame => {
    const request = frame.params as { id?: string; version?: string; state?: string } | undefined;
    return frame.method === 'display_frame' && request !== undefined && request.id === installed.display.id
      && request.version === installed.display.version && request.state === 'ready'
      && wire.received.some(reply => reply.id === frame.id && 'result' in reply);
  })).toBe(true);
  const send = await invoke(page, soda, 'send', 'script', '--json', initialJson);
  await expect.poll(send).toMatchObject({ code: 0, value: { queued: 1 } });
  await expect(data).toHaveText('18446744073709551615 / bigint');
  await expect.poll(() => wire.received.some(event => event.event === 'display_message'
    && event.id === installed.display.id && event.version === installed.display.version
    && event.data_json === initialJson)).toBe(true);
  await expect.poll(() => releaseAck !== undefined).toBe(true);
  // The Browser received the first message. Holding only its ACK keeps the
  // second accepted message in the server's actual subscription queue.
  const pending = await invoke(page, soda, 'send', 'script', '--json', deferredJson);
  await expect.poll(pending).toMatchObject({ code: 0, value: { queued: 1 } });
  await preference(page, false);
  releaseAck!();
  await expect(panel).toHaveCount(0);
  await expect(surface(page, '静的な帯').frameLocator('iframe').getByText('動作中', { exact: true })).toBeVisible();
  const staticUpdate = await invoke(page, soda, 'set', 'status', '--title', '静的な帯', '--kind', 'band', '--text', '継続中');
  await expect.poll(staticUpdate).toMatchObject({ code: 0 });
  await expect(surface(page, '静的な帯').frameLocator('iframe').getByText('継続中', { exact: true })).toBeVisible();
  expect(wire.received.some(event => event.event === 'display_message'
    && event.version === installed.display.version && event.data_json === deferredJson)).toBe(false);
  await expect(extension.frameLocator('iframe').getByText('Node SDK count 0')).toBeVisible();
  const closed = await invoke(page, soda, 'wait', 'script', '--after', String(installed.cursor), '--timeout-ms', '1000');
  await expect.poll(closed).toMatchObject({ code: 0, value: {
    status: 'event', event: { type: 'display.closed', version: installed.display.version, reason: 'script_disabled' },
  } });
  const refused = await invoke(page, soda, 'send', 'script', '--json', '{}');
  await expect.poll(refused).toMatchObject({ code: 1, value: { error: { message: 'unauthorized' } } });
});

test('real pane author layout survives updates and reload while gestures preserve the current PTY', async ({ page, soda }) => {
  test.setTimeout(60_000);
  await page.setViewportSize({ width: 1500, height: 1000 });
  const wire = frames(page);
  await login(page, soda); await create(page, soda);
  const pane = (await state(page, soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id;
  const run = (await status(page, soda, pane)).run_id;
  const first = await invoke(page, soda, 'set', 'layout-first', '--dock', 'left', '--title', '配置一', '--text', '最初');
  await expect.poll(first).toMatchObject({ code: 0, value: { display: { dock: 'left' } } });
  const firstId = (await first())!.value.display.id;
  const second = await invoke(page, soda, 'set', 'layout-second', '--dock', 'left', '--title', '配置二', '--text', '二番');
  await expect.poll(second).toMatchObject({ code: 0 });
  const secondId = (await second())!.value.display.id;
  const band = await invoke(page, soda, 'set', 'layout-band', '--kind', 'band', '--edge', 'bottom', '--title', '配置帯', '--text', '帯');
  await expect.poll(band).toMatchObject({ code: 0, value: { display: { edge: 'bottom' } } });
  const invalid = await invoke(page, soda, 'set', 'invalid', '--kind', 'band', '--dock', 'left', '--text', '不可');
  await expect.poll(invalid).toMatchObject({ code: 2 });
  await expect.poll(() => wire.received.some(event => event.event === 'displays_changed' && (() => {
    const rows = event.displays as { id: string }[]; const a = rows.findIndex(row => row.id === firstId), b = rows.findIndex(row => row.id === secondId); return a >= 0 && b > a;
  })())).toBe(true);
  const tray = page.locator('.display-tray');
  await expect(page.locator(`.ordinary-face[data-placement="left"] .display-surface[data-display-id="${firstId}"] iframe`)).toHaveCount(1);
  await tray.getByRole('button', { name: '配置二', exact: true }).click();
  await expect(surface(page, '配置二').frameLocator('iframe').getByText('二番')).toBeVisible();
  await page.getByRole('button', { name: '表示面', exact: true }).click();
  const row = page.locator('.display-layout-menu > div').filter({ hasText: '配置二' });
  await row.getByLabel('場所').selectOption('right');
  await row.getByLabel('側の大きさ').fill('240'); await row.getByLabel('側の大きさ').press('Enter');
  await page.getByRole('button', { name: '表示面', exact: true }).click();
  await expect(page.locator(`.ordinary-face[data-placement="right"] .display-surface[data-display-id="${secondId}"]`)).toBeVisible();
  const update = await invoke(page, soda, 'set', 'layout-second', '--dock', 'left', '--title', '配置二', '--text', '更新');
  await expect.poll(update).toMatchObject({ code: 0, value: { display: { id: secondId, dock: 'left' } } });
  await expect(surface(page, '配置二').frameLocator('iframe').getByText('更新')).toBeVisible();
  await expect(page.locator(`.ordinary-face[data-placement="right"] .display-surface[data-display-id="${secondId}"]`)).toBeVisible();
  await page.reload(); await expect(page.locator('.connection')).toHaveText('接続済み');
  await expect(page.locator(`.ordinary-face[data-placement="right"] .display-surface[data-display-id="${secondId}"]`)).toBeVisible();
  const close = await invoke(page, soda, 'close', 'layout-second'); await expect.poll(close).toMatchObject({ code: 0 });
  const recreate = await invoke(page, soda, 'set', 'layout-second', '--dock', 'left', '--title', '配置二', '--text', '再作成');
  await expect.poll(recreate).toMatchObject({ code: 0 });
  const newId = (await recreate())!.value.display.id; expect(newId).not.toBe(secondId);
  await expect(page.locator(`.ordinary-face[data-placement="right"] .display-surface[data-display-id="${newId}"]`)).toBeVisible();
  const grip = surface(page, '配置二').getByRole('button', { name: '表示面を移動' });
  const from = await grip.boundingBox(), area = await page.locator('.ordinary-layout').boundingBox(); if (!from || !area) throw Error('missing drag geometry');
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2); await page.mouse.down();
  await page.mouse.move(area.x + area.width / 2, area.y + area.height / 2, { steps: 5 }); await page.mouse.up();
  await expect(page.locator(`.ordinary-face[data-placement="float"] .display-surface[data-display-id="${newId}"]`)).toBeVisible();
  const before = wire.bytes().length;
  await page.getByRole('button', { name: '表示面', exact: true }).click();
  await row.getByRole('button', { name: '窓の大きさ', exact: true }).click(); await page.keyboard.press('ArrowLeft'); await page.keyboard.press('Escape');
  expect(wire.bytes().length).toBe(before);
  await page.getByRole('button', { name: '端末に戻る', exact: true }).click();
  await input(page).pressSequentially('stty size'); await input(page).press('Enter');
  await expect(page.locator('.xterm-accessibility-tree')).toContainText(/\d+\s+\d+/);
  const text = await page.locator('.xterm-accessibility-tree').innerText();
  const dimensions = [...text.matchAll(/(?:^|\n)\s*(\d+)\s+(\d+)\s*(?=\n|$)/g)].at(-1);
  expect(dimensions).toBeTruthy(); expect(Number(dimensions![1])).toBeGreaterThanOrEqual(10); expect(Number(dimensions![2])).toBeGreaterThanOrEqual(40);
  expect((await status(page, soda, pane)).run_id).toBe(run);
  await input(page).pressSequentially('exit'); await input(page).press('Enter');
  await expect(surface(page, '配置二')).toHaveCount(0);
  await page.getByRole('button', { name: '起動', exact: true }).click(); await expect(input(page)).toBeFocused();
  expect((await status(page, soda, pane)).run_id).not.toBe(run);
  const newRun = await invoke(page, soda, 'set', 'layout-second', '--dock', 'left', '--title', '配置二', '--text', '新しい作者');
  await expect.poll(newRun).toMatchObject({ code: 0 });
  const nextId = (await newRun())!.value.display.id;
  await expect(page.locator(`.ordinary-face[data-placement="left"] .display-surface[data-display-id="${nextId}"]`)).toBeVisible();
});
