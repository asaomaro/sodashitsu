import assert from 'node:assert/strict';
import { appendFile, readFile, unlink, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import process from 'node:process';
import { chromium, expect } from '@playwright/test';

let request = '';
for await (const chunk of process.stdin) request += chunk;
const fixture = JSON.parse(request);
const browser = await chromium.launch();
try {
  const context = await browser.newContext();
  const [name, value] = fixture.cookie.split('=');
  await context.addCookies([{ name, value, url: fixture.url, httpOnly: true, sameSite: 'Strict' }]);
  await context.grantPermissions(['clipboard-read', 'clipboard-write'], { origin: fixture.url });
  const page = await context.newPage();
  await page.clock.install();
  const messages = [], received = [];
  page.on('websocket', socket => {
    const path = new URL(socket.url()).pathname;
    if (path !== '/api/v1/ws' && !path.startsWith('/api/v1/machine-channels/')) return;
    for (const [eventName, list] of [['framesent', messages], ['framereceived', received]]) {
      socket.on(eventName, ({ payload }) => {
        if (typeof payload === 'string') list.push({ socket, ...JSON.parse(payload) });
      });
    }
  });
  await page.goto(fixture.url);
  const opener = page.getByRole('button', { name: '会話の要約', exact: true });
  const dialog = page.getByRole('dialog', { name: '会話の要約' });
  const body = dialog.getByRole('textbox', { name: '保存済みの要約' });
  const selectPane = async pane => {
    await page.locator('.workspace-list button', { has: page.locator('small', { hasText: pane.slice(0, 8) }) }).click();
    await expect(page.locator('.pane-surface[data-pane-id="' + pane + '"][data-active=true]')).toBeVisible();
  };
  const close = async () => {
    await page.keyboard.press('Escape');
    await expect(dialog).not.toBeVisible();
    await expect(opener).toBeFocused();
  };
  const open = async () => {
    await opener.click();
    await expect(dialog.getByRole('heading', { name: '会話の要約' })).toBeFocused();
    await expect(dialog.getByText(fixture.session, { exact: false })).toBeVisible();
  };
  const invocationRows = async directory => {
    try {
      return (await readFile(join(directory, 'invocations'), 'utf8')).trim().split('\n').map(row => JSON.parse(row));
    } catch (error) {
      if (error.code === 'ENOENT') return [];
      throw error;
    }
  };
  const mode = (directory, kind) => writeFile(join(directory, 'mode'), kind);
  const waitForProcesses = async directory => {
    let pids;
    await expect.poll(async () => {
      try { pids = JSON.parse(await readFile(join(directory, 'processes'), 'utf8')); }
      catch (error) { if (error.code !== 'ENOENT') throw error; }
      return pids?.length;
    }).toBe(2);
    return pids;
  };
  const checkGone = async pids => expect.poll(async () => {
    const live = await Promise.all(pids.map(async pid => {
      try { return !/^\) [ZX]/.test((await readFile(`/proc/${pid}/stat`, 'utf8')).match(/\) [A-Z]/)?.[0] ?? ''); }
      catch (error) { if (error.code === 'ENOENT') return false; throw error; }
    }));
    return live;
  }).toEqual([false, false]);

  // A initially has no stored summary and opening the dialog issues reads only.
  await selectPane(fixture.aTarget.pane_id);
  await open();
  await expect(dialog.getByRole('button', { name: '要約を作成' })).toBeEnabled();
  assert.deepEqual(await invocationRows(fixture.a), []);
  await assert.rejects(readFile(join(fixture.a, 'model-queries')), { code: 'ENOENT' });
  await page.keyboard.press('Tab');
  await expect(dialog.getByRole('button', { name: '閉じる' })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(dialog.getByRole('button', { name: '要約を作成' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(body).toHaveValue('要約結果 A 1');
  const aRow = (await invocationRows(fixture.a))[0];
  assert(aRow.prompt.includes(fixture.textA) && !aRow.prompt.includes(fixture.textB));
  await close();

  await mode(fixture.a, 'hang');
  const hangA = async () => {
    try { await unlink(join(fixture.a, 'processes')); }
    catch (error) { if (error.code !== 'ENOENT') throw error; }
    await open();
    await expect(body).toHaveValue('要約結果 A 1');
    await dialog.getByRole('button', { name: '履歴から再作成' }).click();
    return waitForProcesses(fixture.a);
  };
  const retiringOnClose = await hangA();
  await close();
  await checkGone(retiringOnClose);

  const retiringOnPane = await hangA();
  await selectPane(fixture.spare);
  await expect(dialog).not.toBeVisible();
  await checkGone(retiringOnPane);
  await selectPane(fixture.aTarget.pane_id);

  // Selecting B retires A without requiring the user to close the summary first.
  const retiringOnMachine = await hangA();
  await page.locator('[data-machine-picker]').click();
  const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
  await picker.getByLabel('接続先', { exact: true }).selectOption(fixture.machine);
  await picker.getByLabel('ワークスペース', { exact: true }).selectOption(fixture.bTarget.workspace_id);
  await picker.getByRole('button', { name: '切り替える', exact: true }).click();
  const bPane = page.locator(`.pane-surface[data-pane-id="${fixture.bTarget.pane_id}"][data-active=true]`);
  await expect(bPane).toBeVisible();
  await expect(dialog).not.toBeVisible();
  await checkGone(retiringOnMachine);
  await open();
  assert.equal(await body.count(), 0);
  assert.deepEqual(await invocationRows(fixture.b), []);
  await assert.rejects(readFile(join(fixture.b, 'model-queries')), { code: 'ENOENT' });

  await dialog.getByRole('button', { name: 'モデル設定' }).click();
  await expect(dialog.getByText('この機器のCLIから取得', { exact: false })).toBeVisible();
  await expect(dialog.locator('datalist option')).toHaveAttribute('value', 'fixture-model-B');
  assert.equal((await readFile(join(fixture.b, 'model-queries'), 'utf8')).trim(), 'initialize');
  const inputBefore = messages.filter(row => row.method === 'pane_input').length;
  await page.evaluate(() => navigator.clipboard.writeText('fixture-model-B'));
  const model = dialog.getByLabel('モデル', { exact: true });
  await model.focus();
  await model.press('Control+v');
  await expect(model).toHaveValue('fixture-model-B');
  await dialog.getByLabel('推論', { exact: true }).selectOption('medium');
  await dialog.getByRole('button', { name: '設定を保存' }).click();
  await expect(dialog.getByText('設定を保存しました。')).toBeVisible();
  await dialog.getByRole('button', { name: '要約を作成' }).click();
  await expect(body).toHaveValue('要約結果 B 1');
  await body.focus();
  await body.press('Control+a');
  await body.press('Control+c');
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe('要約結果 B 1');
  await body.hover();
  await page.mouse.wheel(0, 100);
  assert.equal(messages.filter(row => row.method === 'pane_input').length, inputBefore);

  const added = 'CURRENT_B_ADDED_MESSAGE';
  await appendFile(fixture.bRecord, JSON.stringify({ sessionId: fixture.session,
    message: { role: 'user', content: added } }) + '\n');
  await dialog.getByRole('button', { name: '保存済みを読み直す' }).click();
  await expect(dialog.getByText('要約の後に新しい会話があります。')).toBeVisible();
  await expect(dialog.getByText('会話の一部を省いた要約です。')).toBeVisible();
  await dialog.getByRole('button', { name: '要約を更新' }).click();
  await expect(body).toHaveValue('要約結果 B 2');
  let rows = await invocationRows(fixture.b);
  assert(rows[0].prompt.includes(fixture.textB) && !rows[0].prompt.includes(fixture.textA));
  assert(rows[1].prompt.includes(added) && !rows[1].prompt.includes(fixture.textB));
  assert(rows[1].prompt.includes('要約結果 B 1'));
  assert(rows[1].args.includes('fixture-model-B'));

  await mode(fixture.b, 'denied');
  await dialog.getByRole('button', { name: '履歴から再作成' }).click();
  await expect(dialog.getByRole('alert')).toBeVisible();
  await expect(body).toHaveValue('要約結果 B 2');
  await mode(fixture.b, 'numbered-origin');
  await dialog.getByRole('button', { name: '履歴から再作成' }).click();
  await expect(body).toHaveValue('要約結果 B 4');
  rows = await invocationRows(fixture.b);
  assert(rows[3].prompt.includes(added) && rows[3].prompt.includes(fixture.textB));
  assert(!rows[3].prompt.includes(fixture.textA));

  // A held native process can be cancelled while ping still uses its original socket.
  await mode(fixture.b, 'hang');
  await dialog.getByRole('button', { name: '履歴から再作成' }).click();
  const pids = await waitForProcesses(fixture.b);
  const generating = messages.findLast(row => row.method === 'agent_summary');
  assert(generating);
  const beforePing = messages.length;
  await page.clock.fastForward(20_005);
  await expect.poll(() => messages.slice(beforePing).some(row => row.method === 'ping' &&
    row.socket === generating.socket && received.some(reply =>
      reply.socket === row.socket && reply.id === row.id && reply.result?.pong))).toBe(true);
  await dialog.getByRole('button', { name: '要約を中止' }).click();
  await expect(dialog.getByRole('alert')).toHaveText('要約を取り消しました。');
  await expect(body).toHaveValue('要約結果 B 4');
  await checkGone(pids);
  assert(messages.some(row => row.socket === generating.socket && row.method === 'agent_summary_cancel' &&
    row.params.request_id === generating.id));

  await close();
  const terminal = bPane.getByRole('textbox', { name: '端末への入力' });
  await terminal.pressSequentially("printf '%s%s\\n' 'SUMMARY_' 'TERMINAL_OK'");
  await terminal.press('Enter');
  await expect(bPane.locator('.xterm-accessibility-tree').getByText('SUMMARY_TERMINAL_OK', { exact: true })).toBeVisible();

  // Retire a second running job with a physical cut before opening a fresh B scope.
  await unlink(join(fixture.b, 'processes'));
  await open();
  await expect(body).toHaveValue('要約結果 B 4');
  await dialog.getByRole('button', { name: '履歴から再作成' }).click();
  const retired = await waitForProcesses(fixture.b);
  await writeFile(fixture.cut, 'disconnect');
  await expect(dialog).not.toBeVisible({ timeout: 12_000 });
  await checkGone(retired);
  await expect(opener).toBeEnabled({ timeout: 15_000 });
  await open();
  await expect(body).toHaveValue('要約結果 B 4');
  await expect(dialog.getByText('fixture-model-B · medium', { exact: false })).toBeVisible();
  assert.equal((await invocationRows(fixture.b)).length, 6);

  await unlink(join(fixture.b, 'processes'));
  await dialog.getByRole('button', { name: '履歴から再作成' }).click();
  const changedReport = await waitForProcesses(fixture.b);
  await writeFile(fixture.report, 'replace current source');
  await expect(dialog.getByText(fixture.nextSession, { exact: false })).toBeVisible();
  await expect(body).not.toBeVisible();
  await checkGone(changedReport);
  assert.equal((await invocationRows(fixture.b)).length, 7);
  await close();
  console.log('summary Vue smoke: A/B model metadata, delta and rebuild, clipboard, cancellation on close, pane, machine, SSH and source renewal');
} finally {
  await browser.close();
}
