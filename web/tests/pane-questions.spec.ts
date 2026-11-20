import { randomUUID } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, type Page, type WebSocketRoute } from '@playwright/test';
import { create, frames, input, login, root, state, test, type Harness } from './harness';

const sodactl = process.env.SODA_TEST_SODACTL_BIN ?? join(root, 'target/release/sodactl');
const shell = (value: string) => "'" + value.replaceAll("'", "'\\''") + "'";
const questionDialog = (page: Page) => page.getByRole('dialog', { name: 'ペインからの質問' });

async function launch(page: Page, soda: Harness, title: string, timeout = 8000, delayed = false, questions?: unknown[]) {
  const id = randomUUID();
  const form = join(soda.directory, id + '.json');
  const result = join(soda.directory, id + '.result');
  const ready = join(soda.directory, id + '.go');
  const runner = join(soda.directory, id + '.sh');
  const pid = join(soda.directory, id + '.pid');
  await writeFile(form, JSON.stringify({
    title, intro: '一行目\n二行目',
    questions: questions ?? [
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

test('conditional draft, focus and server rejection are observed through the actual CLI and browser', async ({ page, soda }) => {
  const fields = [
    { id: 'early', type: 'text', label: '後続ID', required: true, show_if: { mode: 'api' } },
    { id: 'mode', type: 'single', label: '方式', required: true,
      options: [{ value: 'api', label: 'API' }, { value: 'file', label: 'File' }] },
    { id: 'tags', type: 'multi', label: '区分', required: true,
      options: [{ value: 'code', label: 'コード' }, { value: 'docs', label: '文書' }] },
    { id: 'detail', type: 'edit', label: '詳細', required: true, text: '初期値', show_if: { mode: 'api', tags: ['code', 'docs'] } },
    { id: 'follow', type: 'text', label: '追加メモ', required: true, show_if: { detail: '続ける' } },
  ];
  for (const show_if of [{ unknown: 'api' }, { mode: 1 }]) {
    const result = spawnSync(sodactl, ['ask'], {
      input: JSON.stringify({ title: 'invalid', questions: [{ ...fields[0], show_if }, fields[1]] }),
      encoding: 'utf8',
      timeout: 3000,
    });
    expect(result.status).toBe(2);
    expect(result.stderr).toContain('invalid pane question definition');
  }

  let invalidAnswer: 'omitRequired' | 'addHidden' | null = null;
  const originalAnswers: unknown[] = [];
  const wire = frames(page);
  await page.routeWebSocket('**/api/v1/ws', socket => {
    const server = socket.connectToServer();
    socket.onMessage(message => {
      if (invalidAnswer && typeof message === 'string') {
        const frame = JSON.parse(message);
        if (frame.method === 'question_respond') {
          originalAnswers.push(structuredClone(frame.params.answers));
          if (invalidAnswer === 'addHidden') frame.params.answers.detail = 'hidden answer';
          else delete frame.params.answers.detail;
          invalidAnswer = null;
          server.send(JSON.stringify(frame));
          return;
        }
      }
      server.send(message);
    });
    server.onMessage(message => socket.send(message));
  });
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const run = await launch(page, soda, '条件付き質問', 25000, false, fields);
  const dialog = questionDialog(page);
  const heading = dialog.getByRole('heading', { name: 'ペインからの質問' });
  const mode = dialog.getByRole('combobox', { name: '方式' });
  const detail = dialog.getByRole('textbox', { name: '詳細' });
  const follow = dialog.getByRole('textbox', { name: '追加メモ' });
  const answer = dialog.getByRole('button', { name: '回答を送る' });
  await expect(heading).toBeFocused();
  await mode.selectOption('api');
  await expect(detail).toHaveCount(0);
  await dialog.getByLabel('文書').check();
  await expect(dialog.getByRole('textbox', { name: '後続ID' })).toHaveCount(0);
  await expect(detail).toHaveValue('初期値');
  await detail.fill('続ける\n');
  await expect(follow).toBeVisible();
  await follow.fill('下書き');
  await mode.evaluate(element => {
    const control = element as HTMLSelectElement;
    control.value = 'file';
    control.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await expect(heading).toBeFocused();
  await expect(follow).toHaveCount(0);
  await mode.selectOption('api');
  await expect(follow).toHaveValue('下書き');
  await dialog.getByRole('button', { name: '閉じる', exact: true }).click();
  await expect(dialog).not.toBeVisible();
  expect(await run.result()).toBeNull();
  await page.getByRole('button', { name: '質問 (1)', exact: true }).click();
  await mode.selectOption('api');
  await dialog.getByLabel('文書').check();
  await expect(detail).toHaveValue('初期値');
  await expect(follow).toHaveCount(0);
  invalidAnswer = 'omitRequired';
  await answer.click();
  await expect(dialog.getByRole('alert')).toContainText('必須の回答');
  expect(originalAnswers[0]).toEqual({ mode: 'api', tags: ['docs'], detail: '初期値' });
  expect(await run.result()).toBeNull();
  await detail.fill('破棄する下書き');
  await mode.selectOption('file');
  invalidAnswer = 'addHidden';
  await answer.click();
  await expect(dialog.getByRole('alert')).toContainText('必須の回答');
  expect(originalAnswers[1]).toEqual({ mode: 'file', tags: ['docs'] });
  const rejected = wire.sent.filter(frame => frame.method === 'question_respond');
  expect(rejected).toHaveLength(2);
  for (const frame of rejected) {
    expect(wire.received).toContainEqual(expect.objectContaining({
      id: frame.id, error: expect.objectContaining({ code: 'invalid_request' }),
    }));
  }
  expect(await run.result()).toBeNull();
  await answer.click();
  await expect.poll(run.result).toEqual({ status: 'answered', answers: { mode: 'file', tags: ['docs'] } });
  await expect(page.getByRole('button', { name: '＋ 新規作成', exact: true })).toBeFocused();
  expect(wire.bytes().toString('utf8')).not.toContain('破棄する下書き');
});

test('choice groups and code previews preserve literal text and the actual CLI answer', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const code = '@@ -1 +1 @@\n-以前\n+<strong>変更後</strong>\n';
  const longCode = '+行\n-行\n'.repeat(6000);
  const run = await launch(page, soda, '変更の比較', 12000, false, [
    { id: 'plan', label: '変更案', type: 'single', required: false, options: [
      { value: 'diff', label: '差分', group: '比較', code, lang: 'diff' },
      { value: 'long', label: '長い案', group: '比較', code: longCode, lang: 'diff' },
    ] },
    { id: 'snippet', label: '確認箇所', type: 'multi', required: true, preview: 'inline',
      options: [{ value: 'sample', label: '見本', code: '<img src=invalid>' }] },
  ]);
  const dialog = questionDialog(page);
  await expect(dialog.getByRole('group', { name: '比較' })).toBeVisible();
  const preview = dialog.getByRole('complementary', { name: '選択肢のプレビュー' });
  await expect.poll(() => preview.locator('code').textContent()).toBe(code);
  await expect(preview.locator('code .hunk')).toContainText('@@');
  await expect(preview.locator('code .deletion')).toContainText('-以前');
  await expect(preview.locator('code .addition')).toContainText('+<strong>変更後</strong>');
  await expect(dialog.locator('code strong, code img')).toHaveCount(0);
  await expect(dialog.locator('code').filter({ hasText: '<img src=invalid>' })).toBeVisible();
  await dialog.getByRole('radio', { name: '長い案' }).focus();
  await expect.poll(() => preview.locator('code').textContent()).toBe(longCode);
  await expect.poll(() => preview.locator('code span').count()).toBeLessThanOrEqual(256);
  await page.keyboard.press('Tab');
  await expect(preview.locator('pre')).toBeFocused();
  await expect.poll(() => preview.locator('code').textContent()).toBe(longCode);
  await dialog.getByRole('radio', { name: '差分' }).check();
  await dialog.getByRole('checkbox', { name: '見本' }).check();
  await dialog.getByRole('button', { name: '回答を送る' }).click();
  await expect.poll(run.result).toEqual({ status: 'answered', answers: { plan: 'diff', snippet: ['sample'] } });
});

test('actual CLI receives edited text, a dragged and keyboard-adjusted order, and per-row choices', async ({ page, context, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const choices = [
    { value: 'a', label: '候補 A' }, { value: 'b', label: '候補 B' }, { value: 'c', label: '候補 C' },
  ];
  const run = await launch(page, soda, '担当の決定', 20000, false, [
    { id: 'draft', type: 'edit', label: '文面', required: true, text: '<b>初期文</b>', rows: 5 },
    { id: 'clear', type: 'edit', label: '任意の文面', required: false, text: '削除する', rows: 1, mono: false },
    { id: 'retained', type: 'edit', label: '変更不要の文面', required: false, text: 'そのまま', rows: 2, mono: false },
    { id: 'priority', type: 'rank', label: '優先順', required: true, options: choices, default: ['b', 'c', 'a'] },
    {
      id: 'assignment', type: 'table', label: '行の担当', required: true,
      options: choices.slice(0, 2), default: 'a', row_label: '作業', pick_label: '担当',
      rows: [{ value: 'top', label: '一行目', default: 'b' }, { value: '__proto__', label: '二行目' }],
    },
    {
      id: 'large', type: 'table', label: '詳細の担当', required: true,
      options: [...choices, { value: 'd', label: '候補 D' }, { value: 'e', label: '候補 E' }, { value: 'f', label: '候補 F' }],
      rows: [{ value: 'detail', label: '詳細行' }],
    },
  ]);
  const dialog = questionDialog(page);
  await expect(dialog.getByRole('heading', { name: '担当の決定' })).toBeVisible();
  const edit = dialog.getByRole('textbox', { name: '文面', exact: true });
  await expect(edit).toHaveValue('<b>初期文</b>');
  await expect(edit).toHaveAttribute('rows', '5');
  const oneLine = dialog.getByRole('textbox', { name: '任意の文面' });
  const twoLines = dialog.getByRole('textbox', { name: '変更不要の文面' });
  expect(await oneLine.evaluate(element => element.clientHeight))
    .toBeLessThan(await twoLines.evaluate(element => element.clientHeight));
  await expect(edit).toHaveCSS('font-family', 'ui-monospace, monospace');
  const groupFont = await oneLine.evaluate(element => getComputedStyle(element.closest('fieldset')!).fontFamily);
  await expect(oneLine).toHaveCSS('font-family', groupFont);
  const submit = dialog.getByRole('button', { name: '回答を送る' });
  await edit.fill('');
  await submit.click();
  await expect(dialog.getByRole('alert')).toContainText('必須の回答');
  await edit.focus();
  const cdp = await context.newCDPSession(page);
  await cdp.send('Input.imeSetComposition', { text: '仮', selectionStart: 1, selectionEnd: 1 });
  await expect(submit).toBeDisabled();
  await cdp.send('Input.insertText', { text: '編集済み' });
  await edit.press('Enter');
  await edit.pressSequentially('EDITED_INPUT_ONLY  ');
  await oneLine.fill('');
  const list = dialog.getByRole('list', { name: '優先順' });
  const names = list.locator('li .pane-question-rank-item > span');
  await expect(names).toHaveText(['候補 B', '候補 C', '候補 A']);
  const move = list.getByRole('button', { name: '候補 A を上へ' });
  await move.focus();
  await move.press('Enter');
  await expect(names).toHaveText(['候補 B', '候補 A', '候補 C']);
  await expect(move).toBeFocused();
  const items = list.getByRole('listitem');
  await items.nth(0).dragTo(items.nth(2));
  await expect(names).toHaveText(['候補 A', '候補 C', '候補 B']);
  const table = dialog.getByRole('table', { name: '行の担当' });
  await expect(table.getByRole('columnheader', { name: '作業' })).toBeVisible();
  await expect(table.getByRole('radio', { name: '一行目 – 候補 B' })).toBeChecked();
  await expect(table.getByRole('radio', { name: '二行目 – 候補 A' })).toBeChecked();
  await table.getByRole('radio', { name: '一行目 – 候補 A' }).check();
  await table.getByRole('radio', { name: '二行目 – 候補 B' }).check();
  const select = dialog.getByRole('combobox', { name: '詳細行' });
  await expect(select).toHaveValue('a');
  await select.selectOption('f');
  await submit.click();
  await expect.poll(run.result).toEqual({
    status: 'answered', edited: ['draft', 'clear'],
    answers: {
      draft: '編集済み\nEDITED_INPUT_ONLY', clear: '', retained: 'そのまま', priority: ['a', 'c', 'b'],
      assignment: { top: 'a', ['__proto__']: 'b' }, large: { detail: 'f' },
    },
  });
  await expect(dialog).not.toBeVisible();
  await expect(input(page)).toBeFocused();
  expect(wire.bytes().toString('utf8')).not.toContain('EDITED_INPUT_ONLY');
  expect(wire.sent.filter(frame => frame.method === 'question_respond')).toHaveLength(1);
});

test('actual CLI and Chromium handle a full Unicode edit through the production WebSocket', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const initial = '🗾'.repeat(10_000);
  const changed = '📃'.repeat(10_000);
  const run = await launch(page, soda, '長い文面', 20_000, false, [
    { id: 'edit', type: 'edit', label: '長い原稿', required: true, text: initial },
    { id: 'context', type: 'text', label: '補足', required: true },
  ]);
  const dialog = questionDialog(page);
  const edit = dialog.getByRole('textbox', { name: '長い原稿' });
  await expect(edit).toHaveValue(initial);
  await edit.fill(changed + '。');
  await dialog.getByRole('textbox', { name: '補足' }).fill('補足する');
  const submit = dialog.getByRole('button', { name: '回答を送る' });
  await submit.click();
  await expect(dialog.getByRole('alert')).toContainText('入力の長さ');
  expect(await run.result()).toBeNull();
  await edit.fill(changed);
  await submit.click();
  await expect.poll(run.result).toEqual({
    status: 'answered', edited: ['edit'], answers: { edit: changed, context: '補足する' },
  });
  await expect(dialog).not.toBeVisible();
  await expect(input(page)).toBeFocused();
  expect(wire.sent.filter(frame => frame.method === 'question_respond')).toHaveLength(1);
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
