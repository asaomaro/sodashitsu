import { randomUUID } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, type Page, type WebSocketRoute } from '@playwright/test';
import { create, frames, input, login, root, state, test, type Harness } from './harness';

const sodactl = process.env.SODA_TEST_SODACTL_BIN ?? join(root, 'target/release/sodactl');
const shell = (value: string) => "'" + value.replaceAll("'", "'\\''") + "'";
const questionDialog = (page: Page) => page.getByRole('dialog', { name: 'ペインからの質問' });

async function launch(page: Page, soda: Harness, title: string, timeout = 8000, delayed = false) {
  const id = randomUUID();
  const form = join(soda.directory, id + '.json');
  const result = join(soda.directory, id + '.result');
  const ready = join(soda.directory, id + '.go');
  const runner = join(soda.directory, id + '.sh');
  const pid = join(soda.directory, id + '.pid');
  await writeFile(form, JSON.stringify({
    title, intro: '一行目\n二行目',
    questions: [
      { id: 'note', type: 'text', label: '回答メモ', required: true },
      { id: 'optional', type: 'text', label: '任意のメモ', required: false },
      { id: 'one', type: 'single', label: '任意の選択', required: false, options: [{ value: 'work', label: '作業' }] },
      { id: 'many', type: 'multi', label: '採用する項目', required: true,
        options: [{ value: 'one', label: '項目 A' }, { value: 'two', label: '項目 B' }] },
    ],
  }), { mode: 0o600 });
  const code = [
    '#!/bin/sh',
    ...(delayed ? [`while [ ! -f ${shell(ready)} ]; do /bin/sleep .02; done`] : []),
    `printf '%s' "$$" > ${shell(pid)}`,
    `exec ${shell(sodactl)} ask --timeout ${timeout} < ${shell(form)} > ${shell(result)}`,
  ].join('\n');
  await writeFile(runner, code, { mode: 0o700 });
  await input(page).pressSequentially(shell(runner));
  await input(page).press('Enter');
  return {
    async pid() { return Number(await readFile(pid, 'utf8')); },
    async begin() { await writeFile(ready, '', { mode: 0o600 }); },
    async result() {
      try { return JSON.parse(await readFile(result, 'utf8')); } catch { return null; }
    },
  };
}

async function waitRegistration(wire: ReturnType<typeof frames>) {
  await expect.poll(() => wire.sent.some(frame => frame.method === 'question_subscribe' &&
    wire.received.some(reply => reply.id === frame.id && 'result' in reply))).toBe(true);
}

test('actual CLI receives optional, multi and IME responses with terminal input isolated', async ({ page, context, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const pane = (await state(page, soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id;
  const run = await launch(page, soda, '<b>表示だけ</b>');
  const dialog = questionDialog(page);
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole('heading', { name: '<b>表示だけ</b>' })).toBeVisible();
  await expect(dialog.locator('h3 b')).toHaveCount(0);
  await expect(dialog.locator('[data-question-origin]')).toContainText(pane.slice(0, 8));
  await expect(dialog.getByRole('heading', { name: 'ペインからの質問' })).toBeFocused();
  const answer = dialog.getByRole('button', { name: '回答を送る' });
  await answer.click();
  await expect(dialog.getByRole('alert')).toContainText('必須の回答');
  expect(await run.result()).toBeNull();
  const note = dialog.getByRole('textbox', { name: '回答メモ' });
  await note.focus();
  const cdp = await context.newCDPSession(page);
  await cdp.send('Input.imeSetComposition', { text: '仮', selectionStart: 1, selectionEnd: 1 });
  await expect(answer).toBeDisabled();
  await note.evaluate(element => element.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, isComposing: true })));
  expect(await run.result()).toBeNull();
  await cdp.send('Input.insertText', { text: '日本語' });
  await note.press('Enter');
  await note.pressSequentially('line2');
  const optional = dialog.getByRole('textbox', { name: '任意のメモ' });
  await optional.fill('入力したあと消す');
  await optional.fill('');
  await dialog.getByLabel('項目 A').check();
  await dialog.getByLabel('項目 B').check();
  await answer.click();
  await expect.poll(run.result).toEqual({ status: 'answered', answers: { note: '日本語\nline2', many: ['one', 'two'] } });
  await expect(dialog).not.toBeVisible();
  await expect(input(page)).toBeFocused();
  expect(wire.bytes().toString('utf8')).not.toContain('line2');
  expect(wire.sent.filter(frame => frame.method === 'question_respond')).toHaveLength(1);
});

test('an existing dialog stays, closing leaves the question pending, and explicit cancel reaches CLI', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const run = await launch(page, soda, '後で確認', 12000, true);
  const rename = page.getByRole('button', { name: 'ペイン名を変更' });
  await rename.click();
  const field = page.getByRole('textbox', { name: '新しい名前' });
  await field.fill('入力中');
  await run.begin();
  await expect(page.locator('[data-question-opener]')).toHaveText('質問 (1)');
  await expect(questionDialog(page)).not.toBeVisible();
  await expect(field).toBeFocused();
  await expect(field).toHaveValue('入力中');
  await page.keyboard.press('Escape');
  const dialog = questionDialog(page);
  await expect(dialog.getByRole('heading', { name: '後で確認' })).toBeVisible();
  await dialog.getByRole('button', { name: '閉じる', exact: true }).click();
  await expect(dialog).not.toBeVisible();
  expect(await run.result()).toBeNull();
  await page.getByRole('button', { name: '質問 (1)', exact: true }).click();
  await expect(dialog.getByRole('heading', { name: '後で確認' })).toBeVisible();
  await dialog.getByRole('button', { name: '質問を取り消す' }).click();
  await expect.poll(run.result).toEqual({ status: 'cancelled', reason: 'screen_cancelled' });
  await expect(dialog).not.toBeVisible();
});

test('another browser can resolve a question, then reconnect restores one pending form without replay', async ({ page, context, soda }) => {
  const wire = frames(page);
  let route: WebSocketRoute | null = null;
  await page.routeWebSocket('**/api/v1/ws', socket => {
    route = socket;
    const server = socket.connectToServer();
    socket.onMessage(message => server.send(message));
    server.onMessage(message => socket.send(message));
  });
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const other = await context.newPage();
  const otherWire = frames(other);
  await other.goto(soda.url);
  await expect(other.locator('.connection')).toHaveText('接続済み');
  await waitRegistration(otherWire);

  const first = await launch(page, soda, '別画面で完了');
  await expect(questionDialog(page).getByRole('heading', { name: '別画面で完了' })).toBeVisible();
  const otherDialog = questionDialog(other);
  await expect(otherDialog.getByRole('heading', { name: '別画面で完了' })).toBeVisible();
  await otherDialog.getByRole('button', { name: '質問を取り消す' }).click();
  await expect.poll(first.result).toEqual({ status: 'cancelled', reason: 'screen_cancelled' });
  await expect(questionDialog(page)).not.toBeVisible();

  const second = await launch(page, soda, '再接続する質問');
  await expect(questionDialog(page).getByRole('heading', { name: '再接続する質問' })).toBeVisible();
  await questionDialog(page).getByRole('textbox', { name: '回答メモ' }).fill('再送しない');
  await (route as WebSocketRoute | null)?.close({ code: 1013, reason: 'isolated disconnect' });
  await expect.poll(() => wire.sent.filter(frame => frame.method === 'question_subscribe').length).toBe(2);
  await expect(questionDialog(page).getByRole('textbox', { name: '回答メモ' })).toHaveValue('');
  expect(wire.sent.filter(frame => frame.method === 'question_respond')).toHaveLength(0);
  await questionDialog(page).getByRole('button', { name: '質問を取り消す' }).click();
  await expect.poll(second.result).toEqual({ status: 'cancelled', reason: 'screen_cancelled' });
  await expect(otherDialog).not.toBeVisible();
});

test('actual time limit and caller withdrawal remove the form from the current browser', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const expired = await launch(page, soda, '時間切れ', 2200);
  const dialog = questionDialog(page);
  await expect(dialog.getByRole('heading', { name: '時間切れ' })).toBeVisible();
  await expect.poll(expired.result).toEqual({ status: 'timeout' });
  await expect(dialog).not.toBeVisible();
  await expect(input(page)).toBeFocused();
  const withdrawn = await launch(page, soda, '呼出元から撤回');
  await expect(dialog.getByRole('heading', { name: '呼出元から撤回' })).toBeVisible();
  process.kill(await withdrawn.pid(), 'SIGTERM');
  await expect(dialog).not.toBeVisible();
  await expect(input(page)).toBeFocused();
  expect(wire.sent.filter(frame => frame.method === 'question_respond')).toHaveLength(0);
  expect(await withdrawn.result()).toBeNull();
});

test('actual CLI returns no screen when the browser does not register', async ({ page, soda }) => {
  const wire = frames(page);
  let declined = 0;
  await page.routeWebSocket('**/api/v1/ws', socket => {
    const server = socket.connectToServer();
    socket.onMessage(message => {
      const packet = JSON.parse(String(message));
      if (packet.method === 'question_subscribe') {
        declined++;
        socket.send(JSON.stringify({ id: packet.id, error: { code: 'unavailable' } }));
      } else server.send(message);
    });
    server.onMessage(message => socket.send(message));
  });
  await login(page, soda);
  await create(page, soda);
  await expect.poll(() => declined).toBe(1);
  const run = await launch(page, soda, '表示されない質問');
  await expect.poll(run.result).toEqual({ status: 'unavailable', reason: 'no_screen' });
  await expect(questionDialog(page)).not.toBeVisible();
  await expect(page.locator('[data-question-opener]')).toHaveCount(0);
  expect(wire.sent.filter(frame => frame.method === 'question_read')).toHaveLength(0);
});
