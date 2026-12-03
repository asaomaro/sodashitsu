import { randomUUID } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { mkdir, readFile, symlink, writeFile } from 'node:fs/promises';
import { createServer, type IncomingMessage } from 'node:http';
import type { AddressInfo } from 'node:net';
import { join } from 'node:path';
import { expect, type Page, type WebSocketRoute } from '@playwright/test';
import { create, frames, input, login, root, state, tabTo, test, type Harness } from './harness';
import { questionPng as png, questionWav as wav } from './fixtures/question-media';

const sodactl = process.env.SODA_TEST_SODACTL_BIN ?? join(root, 'target/release/sodactl');
const shell = (value: string) => "'" + value.replaceAll("'", "'\\''") + "'";
const questionDialog = (page: Page) => page.getByRole('dialog', { name: 'ペインからの質問' });

async function openProbeServer(observe: (request: IncomingMessage) => void) {
  const server = createServer((request, reply) => {
    observe(request);
    reply.end('isolated artifact probe');
  });
  await new Promise<void>((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', resolve);
  });
  return {
    url: 'http://127.0.0.1:' + (server.address() as AddressInfo).port,
    close: () => new Promise<void>(resolve => server.close(() => resolve())),
  };
}

async function launch(page: Page, soda: Harness, title: string, timeout = 8000, delayed = false, questions?: unknown[], view?: unknown, formFields?: Record<string, unknown>) {
  const id = randomUUID();
  const form = join(soda.directory, id + '.json');
  const result = join(soda.directory, id + '.result');
  const ready = join(soda.directory, id + '.go');
  const runner = join(soda.directory, id + '.sh');
  const pid = join(soda.directory, id + '.pid');
  await writeFile(form, JSON.stringify({
    title, intro: '一行目\n二行目',
    ...formFields,
    ...(view === undefined ? {} : { view }),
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


test('shared six-kind form sends supplemental draft and preserves hidden inputs', async ({ page, soda }) => {
  const fixture = JSON.parse(await readFile(join(root, 'fixtures/questions/text-form.json'), 'utf8'));
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const run = await launch(page, soda, fixture.form.title, 8000, false, fixture.form.questions, undefined,
    { comments: fixture.form.comments, note: fixture.form.note });
  const dialog = questionDialog(page);
  await expect(dialog).toBeVisible();
  await expect(dialog.getByLabel('Text', { exact: true })).toHaveCount(0);
  await dialog.locator('[data-question-field="mode"]').getByLabel('その他', { exact: true }).check();
  await dialog.getByLabel('Mode その他').fill(' custom ');
  await expect(dialog.getByLabel('Text', { exact: true })).toHaveValue('hello');
  await dialog.getByLabel('Text', { exact: true }).fill('retained');
  await dialog.getByLabel('Mode', { exact: true }).selectOption('a');
  await expect(dialog.getByLabel('Text', { exact: true })).toHaveCount(0);
  await dialog.locator('[data-question-field="mode"]').getByLabel('その他', { exact: true }).check();
  await expect(dialog.getByLabel('Mode その他')).toHaveValue(' custom ');
  await expect(dialog.getByLabel('Text', { exact: true })).toHaveValue('retained');
  await dialog.getByLabel('Text', { exact: true }).fill('hello');
  await dialog.locator('[data-question-field="targets"]').getByLabel('その他', { exact: true }).check();
  await dialog.getByLabel('Targets その他').fill(' extra ');
  await dialog.getByLabel('Targets コメント').fill(' comment ');
  await dialog.getByLabel('備考', { exact: true }).fill(' note ');
  await dialog.getByLabel('Edit', { exact: true }).fill('changed  \n');
  await dialog.getByRole('button', { name: '回答を送る' }).click();
  await expect.poll(run.result).toEqual(fixture.outcome);
  const sent = wire.sent.filter(frame => frame.method === 'question_respond');
  expect(sent).toHaveLength(1);
  expect(sent[0]).toMatchObject({ params: fixture.submission });
});

test('optional single other can be unchecked and submitted without an answer', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const run = await launch(page, soda, '任意の質問', 8000, false, [
    { id: 'choice', type: 'single', label: '選択', required: false, allow_other: true,
      options: [{ value: 'a', label: 'A' }] },
  ]);
  const dialog = questionDialog(page);
  await expect(dialog).toBeVisible();
  const other = dialog.getByLabel('その他', { exact: true });
  await other.check();
  await dialog.getByLabel('選択 その他').fill('自由回答');
  await other.uncheck();
  await expect(dialog.getByLabel('選択 その他')).toHaveCount(0);
  await dialog.getByRole('button', { name: '回答を送る' }).click();
  await expect.poll(run.result).toEqual({ status: 'answered', answers: {} });
  expect(wire.sent.filter(frame => frame.method === 'question_respond')).toHaveLength(1);
  expect(wire.sent.find(frame => frame.method === 'question_respond')).toMatchObject({ params: { answers: {} } });
});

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

test('actual pane files render inline and beside choices, play audio, and retire their Blob URLs', async ({ page, soda }) => {
  const wire = frames(page);
  const urls: string[] = [];
  page.on('request', request => urls.push(request.url()));
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const large = Buffer.concat([png, Buffer.alloc(512 * 1024)]);
  await writeFile(join(soda.project, 'from-pane.png'), large);
  await writeFile(join(soda.project, 'from-pane.wav'), wav());
  const run = await launch(page, soda, '画像と試聴', 18000, false, [
    { id: 'main', type: 'single', label: '案', required: true, preview: 'inline', thumb: 112, options: [
      { value: 'picture', label: '手元の画像', image: './from-pane.png', audio: './from-pane.wav' },
      { value: 'blocked', label: '外部画像', image: 'https://127.0.0.1/private-preview.png' },
    ] },
    { id: 'aside', type: 'multi', label: '別表示', required: false, preview: 'side', options: [
      { value: 'tiny', label: '同梱の画像', image: `data:image/png;base64,${png.toString('base64')}` },
    ] },
  ]);
  const dialog = questionDialog(page);
  const inline = dialog.getByRole('img', { name: '手元の画像' });
  const side = dialog.getByRole('complementary', { name: '選択肢のプレビュー' }).getByRole('img', { name: '同梱の画像' });
  await expect(dialog.getByRole('status')).toContainText('外部画像を 1 件取得');
  for (const image of [inline, side]) {
    await expect(image).toHaveAttribute('src', /^blob:/);
    await expect.poll(() => image.evaluate(element => (element as HTMLImageElement).naturalWidth)).toBe(1);
  }
  expect((await inline.boundingBox())?.height).toBe(112);
  const audio = dialog.locator('audio[aria-label="手元の画像 の音声"]');
  await expect(audio).toHaveAttribute('src', /^blob:/);
  await tabTo(page, audio);
  await page.keyboard.press('Space');
  await expect.poll(() => audio.evaluate(element => (element as HTMLAudioElement).currentTime)).toBeGreaterThan(0);
  expect(await audio.evaluate(element => (element as HTMLAudioElement).paused)).toBe(false);
  await page.keyboard.press('Space');
  await expect.poll(() => audio.evaluate(element => (element as HTMLAudioElement).paused)).toBe(true);
  expect(await run.result()).toBeNull();
  await dialog.getByRole('radio', { name: '手元の画像' }).check();
  expect(urls.some(url => url.includes('private-preview.png'))).toBe(false);
  const observed = wire.sent.filter(frame => frame.method === 'question_media_read')
    .map(frame => frame.params as { media_id: number; offset: number });
  expect(observed.filter(frame => frame.media_id === 0).map(frame => frame.offset)).toEqual([0, 512 * 1024]);
  const detail = wire.received.find(frame => JSON.stringify(frame).includes('画像と試聴'));
  expect(JSON.stringify(detail)).not.toMatch(/from-pane\.(?:png|wav)|private-preview|data:image/);
  const blobUrl = (await inline.getAttribute('src'))!;
  await dialog.getByRole('button', { name: '回答を送る' }).click();
  await expect.poll(run.result).toEqual({ status: 'answered', answers: { main: 'picture' } });
  await expect(dialog).not.toBeVisible();
  expect(await page.evaluate(url => new Promise(resolve => {
    const probe = new Image();
    probe.addEventListener('load', () => resolve(true), { once: true });
    probe.addEventListener('error', () => resolve(false), { once: true });
    probe.src = url;
  }), blobUrl)).toBe(false);
});

test('a late final image chunk from a dismissed question cannot publish a Blob', async ({ page, soda }) => {
  await page.addInitScript(() => {
    const parent = Object.assign(window, { questionBlobs: 0 });
    const make = URL.createObjectURL.bind(URL);
    URL.createObjectURL = value => {
      if (value instanceof Blob && value.type === 'image/png') parent.questionBlobs++;
      return make(value);
    };
  });
  const blobCount = () => page.evaluate(() => (window as Window & { questionBlobs?: number }).questionBlobs);
  const pending = { delayed: null as string | null, route: null as WebSocketRoute | null };
  let hold = true;
  await page.routeWebSocket('**/api/v1/ws', browser => {
    const server = browser.connectToServer();
    pending.route = browser;
    server.onMessage(message => {
      if (hold && typeof message === 'string' && JSON.parse(message).result?.offset === 512 * 1024) {
        pending.delayed = message;
        return;
      }
      browser.send(message);
    });
  });
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const image = Buffer.concat([png, Buffer.alloc(512 * 1024)]);
  await writeFile(join(soda.project, 'slow.png'), image);
  const run = await launch(page, soda, '分割画像', 18000, false, [
    { id: 'plan', type: 'multi', label: '案', required: false, options: [{ value: 'slow', label: '遅い画像', image: 'slow.png' }] },
  ]);
  const dialog = questionDialog(page);
  await expect(dialog.getByText('画像を読み込んでいます。')).toBeVisible();
  await expect.poll(() => pending.delayed !== null).toBe(true);
  await expect(dialog.getByRole('img')).toHaveCount(0);
  expect(await blobCount()).toBe(0);
  await dialog.getByRole('button', { name: '閉じる', exact: true }).click();
  await expect(dialog).not.toBeVisible();
  hold = false;
  pending.route!.send(pending.delayed!);
  const replyId = JSON.parse(pending.delayed!).id;
  await expect.poll(() => wire.received.some(frame => frame.id === replyId)).toBe(true);
  await page.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => resolve())));
  expect(await blobCount()).toBe(0);
  await expect(dialog.getByRole('img')).toHaveCount(0);
  expect(await run.result()).toBeNull();
  await page.getByRole('button', { name: '質問 (1)', exact: true }).click();
  const imageNode = dialog.getByRole('img', { name: '遅い画像' });
  await expect.poll(() => imageNode.evaluate(node => (node as HTMLImageElement).naturalWidth)).toBe(1);
  expect(await blobCount()).toBe(1);
  await dialog.getByRole('button', { name: '質問を取り消す' }).click();
  await expect.poll(run.result).toEqual({ status: 'cancelled', reason: 'screen_cancelled' });
});

test('relative artwork paths retain parent components across symlinks', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const physical = join(soda.project, 'middle');
  const target = join(physical, 'nested');
  await mkdir(target, { recursive: true });
  await symlink(target, join(soda.project, 'link'));
  const svg = (width: number) => `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="1"><rect width="${width}" height="1"/></svg>`;
  await writeFile(join(soda.project, 'art.svg'), svg(2));
  await writeFile(join(physical, 'art.svg'), svg(7));
  const run = await launch(page, soda, 'シンボリックリンク', 12000, false, [
    { id: 'q', type: 'single', label: '案', required: false, options: [
      { value: 'relative', label: '相対パス', image: 'link/../art.svg' },
      { value: 'absolute', label: '絶対パス', image: join(soda.project, 'link') + '/../art.svg' },
    ] },
  ]);
  const dialog = questionDialog(page);
  for (const name of ['相対パス', '絶対パス']) {
    const image = dialog.getByRole('img', { name });
    await expect.poll(() => image.evaluate(node => (node as HTMLImageElement).naturalWidth)).toBe(7);
  }
  await dialog.getByRole('button', { name: '質問を取り消す' }).click();
  await expect.poll(run.result).toEqual({ status: 'cancelled', reason: 'screen_cancelled' });
});

test('artifact tabs render text, images, Markdown and Mermaid and adapt to the viewport', async ({ page, soda }) => {
  const wire = frames(page);
  const requests: string[] = [];
  page.on('request', request => requests.push(request.url()));
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const notesBody = '# 下書き\n\n[安全なリンク](https://example.invalid/read)\n\n<a href="javascript:void(0)">動かさないリンク</a>\n\n```js\nconst a = 1;\n```\n';
  await writeFile(join(soda.project, 'notes.md'), notesBody + '\n追加の行\n\n'.repeat(48));
  await writeFile(join(soda.project, 'graph.md'), '# 処理の流れ\n\n```mermaid\ngraph LR\nA[開始] --> B[完了]\n```\n');
  await writeFile(join(soda.project, 'diagram.png'), png);
  const run = await launch(page, soda, '成果物を読む', 28000, false, [
    { id: 'memo', type: 'text', label: 'メモ', required: true },
  ], [
    { file: './notes.md', title: '説明' }, { file: './graph.md', title: '図' },
    { file: './diagram.png', title: '画像' }, { text: '<b>そのままの文字</b>', title: '文字' },
  ]);
  const dialog = questionDialog(page);
  const artifacts = dialog.getByRole('region', { name: '成果物' });
  const fields = dialog.locator('.pane-question-fields');
  const viewer = () => artifacts.frameLocator('iframe');
  await expect(artifacts.locator('[data-question-artifact-origin]')).toContainText('の成果物');
  await expect(viewer().getByRole('heading', { name: '下書き' })).toBeVisible();
  await expect(viewer().locator('code.language-js')).toHaveText('const a = 1;');
  const safe = viewer().getByRole('link', { name: '安全なリンク' });
  await expect(safe).toHaveAttribute('href', 'https://example.invalid/read');
  await expect(safe).toHaveAttribute('rel', 'noopener noreferrer');
  await expect(viewer().getByText('動かさないリンク', { exact: true })).not.toHaveAttribute('href');
  expect(requests.some(url => url.endsWith('/vendor/mermaid.min.js'))).toBe(false);
  const before = await fields.boundingBox();
  const beside = await artifacts.boundingBox();
  expect(beside!.x).toBeGreaterThanOrEqual(before!.x + before!.width);

  const notes = artifacts.getByRole('tab', { name: '説明' });
  const graph = artifacts.getByRole('tab', { name: '図' });
  const picture = artifacts.getByRole('tab', { name: '画像' });
  const text = artifacts.getByRole('tab', { name: '文字' });
  await notes.focus();
  await notes.press('ArrowRight');
  await expect(graph).toBeFocused();
  await expect(notes).toHaveAttribute('aria-selected', 'true');
  await graph.press('Enter');
  await expect(viewer().getByRole('heading', { name: '処理の流れ' })).toBeVisible();
  await expect(viewer().locator('.mermaid svg')).toBeVisible();
  expect(requests.filter(url => url.endsWith('/vendor/mermaid.min.js'))).toHaveLength(1);
  await graph.press('End');
  await expect(text).toBeFocused();
  await text.press('Space');
  await expect(artifacts.getByRole('tabpanel').locator('pre')).toHaveText('<b>そのままの文字</b>');
  await expect(artifacts.getByRole('tabpanel').locator('pre b')).toHaveCount(0);
  await text.press('ArrowLeft');
  await expect(picture).toBeFocused();
  await picture.press('Enter');
  const image = artifacts.getByRole('img', { name: '画像' });
  await expect.poll(() => image.evaluate(node => (node as HTMLImageElement).naturalWidth)).toBe(1);
  await page.setViewportSize({ width: 767, height: 800 });
  const above = await fields.boundingBox();
  const below = await artifacts.boundingBox();
  expect(below!.y).toBeGreaterThanOrEqual(above!.y + above!.height);

  await artifacts.getByRole('button', { name: '成果物を閉じる' }).click();
  await expect(picture).toBeFocused();
  await expect(artifacts.getByRole('tabpanel')).toHaveCount(0);
  await picture.press('Home');
  await expect(notes).toBeFocused();
  await notes.press('Enter');
  const artifactHeading = viewer().getByRole('heading', { name: '下書き' });
  await expect(artifactHeading).toBeVisible();
  const terminalInput = () => wire.sent.filter(frame => frame.method === 'pane_input').length;
  const beforeQuestionInput = terminalInput();
  await artifactHeading.hover();
  await page.mouse.wheel(0, 230);
  await expect.poll(() => artifactHeading.evaluate(node => node.ownerDocument.defaultView!.scrollY)).toBeGreaterThan(0);

  const memo = dialog.getByRole('textbox', { name: 'メモ' });
  await memo.fill('確認する行\n'.repeat(20));
  await memo.press('Control+Home');
  await memo.hover();
  await page.mouse.wheel(0, 160);
  await expect.poll(() => memo.evaluate(node => node.scrollTop)).toBeGreaterThan(0);
  for (const key of ['ArrowDown', 'ArrowUp', 'ArrowRight', 'ArrowLeft']) await memo.press(key);
  expect(terminalInput()).toBe(beforeQuestionInput);
  expect(await run.result()).toBeNull();
  await memo.fill('確認済み');
  await tabTo(page, dialog.getByRole('button', { name: '回答を送る' }));
  await page.keyboard.press('Space');
  await expect.poll(run.result).toEqual({ status: 'answered', answers: { memo: '確認済み' } });
});

test('HTML artifacts run confined scripts and never turn frame input into an answer', async ({ page, soda }) => {
  const wire = frames(page);
  const outsideRequests: string[] = [];
  const servedProbes: string[] = [];
  const outside = await openProbeServer(request => outsideRequests.push(request.url ?? ''));
  page.on('response', response => {
    if (response.url().includes('artifact-probe')) servedProbes.push(response.url());
  });
  try {
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const html = `<!doctype html>
  <h1>本文が動く</h1>
  <button id="inside">成果物内の操作</button>
  <p id="result"></p>
  <script>
    const status = [];
    for (const [label, action] of [
      ['parent', () => parent.document.title],
      ['cookie', () => document.cookie],
      ['top', () => { parent.location.href = '/artifact-probe-top'; }],
    ]) {
      try { action(); status.push(label + ':open'); }
      catch { status.push(label + ':blocked'); }
    }
    const image = new Image();
    image.onerror = () => { document.body.dataset.image = 'blocked'; };
    image.src = '${outside.url}/artifact-probe-image';
    const form = document.createElement('form');
    form.action = '/artifact-probe-form';
    document.body.append(form);
    form.submit();
    status.push(typeof RTCPeerConnection === 'undefined' ? 'webrtc:blocked' : 'webrtc:open');
    status.push(window.open('${outside.url}/artifact-probe-window') ? 'popup:open' : 'popup:blocked');
    fetch('/api/v1/state?artifact-probe-api').then(() => status.push('fetch:open'), () => status.push('fetch:blocked')).finally(() => {
      document.querySelector('#result').textContent = status.join(' ');
    });
  </script>`;
  await writeFile(join(soda.project, 'interactive.html'), html);
  const run = await launch(page, soda, '隔離したHTML', 24000, false, [
    { id: 'memo', type: 'text', label: 'メモ', required: true },
  ], { file: 'interactive.html', title: '操作付き' });
  const dialog = questionDialog(page);
  const artifact = dialog.getByRole('region', { name: '成果物' });
  const frame = artifact.locator('iframe');
  const content = artifact.frameLocator('iframe');
  await expect(frame).toHaveAttribute('sandbox', 'allow-scripts');
  await expect(frame).toHaveAttribute('referrerpolicy', 'no-referrer');
  await expect(content.getByRole('heading', { name: '本文が動く' })).toBeVisible();
  await expect(content.locator('#result')).toHaveText('parent:blocked cookie:blocked top:blocked webrtc:blocked popup:blocked fetch:blocked');
  await expect(content.locator('body')).toHaveAttribute('data-image', 'blocked');
  expect(outsideRequests).toEqual([]);
  expect(servedProbes).toEqual([]);
  expect(page.url()).toBe(soda.url + '/');

  const inside = content.getByRole('button', { name: '成果物内の操作' });
  await inside.press('Control+Enter');
  await expect(dialog.getByRole('heading', { name: 'ペインからの質問' })).toBeFocused();
  expect(await run.result()).toBeNull();
  expect(wire.sent.filter(item => item.method === 'question_respond')).toHaveLength(0);
  await inside.press('Escape');
  await expect(artifact.getByRole('tab', { name: '操作付き' })).toBeFocused();
  await expect(frame).toHaveCount(0);
  expect(await run.result()).toBeNull();
  await dialog.getByRole('textbox', { name: 'メモ' }).fill('実物を確認');
  await dialog.getByRole('button', { name: '回答を送る' }).click();
  await expect.poll(run.result).toEqual({ status: 'answered', answers: { memo: '実物を確認' } });
  } finally {
    await outside.close();
  }
});

test('artifact navigation retires its one-use document channel before another document can request the body', async ({ page, soda }) => {
  await page.addInitScript(() => {
    if (window !== top) return;
    const parent = Object.assign(window, { artifactRenders: 0 });
    const send = MessagePort.prototype.postMessage;
    MessagePort.prototype.postMessage = function (message: { type?: unknown; source?: unknown } | null,
      options?: StructuredSerializeOptions | Transferable[]) {
      if (message?.type === 'render' && typeof message.source === 'string') parent.artifactRenders++;
      Reflect.apply(send, this, options === undefined ? [message] : [message, options]);
    };
  });
  const renders = () => page.evaluate(() => (window as Window & { artifactRenders?: number }).artifactRenders);
  const externalHeaders: { cookie: boolean; referer: boolean }[] = [];
  const outside = await openProbeServer(request => {
    if (request.url === '/artifact-external-navigation') {
      externalHeaders.push({ cookie: !!request.headers.cookie, referer: !!request.headers.referer });
    }
  });
  try {
    const external = outside.url + '/artifact-external-navigation';
    expect((await fetch(outside.url + '/probe-ready')).ok).toBe(true);
    let externalDenied = false;
    page.on('console', message => {
      if (message.text().includes(outside.url) && message.text().includes('frame-src')) externalDenied = true;
    });
    const wire = frames(page);
    await login(page, soda);
    await create(page, soda);
    await waitRegistration(wire);
    const artifact = `<!doctype html><h1>親から受け取った成果物</h1>
      <button onclick="location.href='${external}'">別オリジンへ</button>
      <button onclick="location.href='/api/v1/state?artifact-navigation'">同じサービスへ</button>
      <button onclick="location.href='/ask-view/html.html?replay'+location.hash">元の受信名で別の文書へ</button>`;
    await writeFile(join(soda.project, 'navigate.html'), artifact);
    const run = await launch(page, soda, '隔離の再読込み', 28000, false, [
      { id: 'memo', type: 'text', label: 'メモ', required: false },
    ], { file: 'navigate.html', title: '操作を試す' });
    const dialog = questionDialog(page);
    const host = dialog.getByRole('region', { name: '成果物' });
    const content = host.frameLocator('iframe');
    const tab = host.getByRole('tab', { name: '操作を試す' });
    const retired = host.getByText('成果物の画面が移動しました。');
    async function reopen(count: number) {
      await host.getByRole('button', { name: '成果物を閉じる' }).click();
      await tab.press('Enter');
      await expect(content.getByRole('heading', { name: '親から受け取った成果物' })).toBeVisible();
      expect(await renders()).toBe(count);
    }

    await expect(content.getByRole('heading', { name: '親から受け取った成果物' })).toBeVisible();
    expect(await renders()).toBe(1);
    await content.getByRole('button', { name: '別オリジンへ' }).click();
    await expect(retired).toBeVisible();
    await expect.poll(() => externalDenied).toBe(true);
    expect(externalHeaders).toEqual([]);
    expect(await renders()).toBe(1);
    await reopen(2);
    const sameService = page.waitForRequest(soda.url + '/api/v1/state?artifact-navigation');
    await content.getByRole('button', { name: '同じサービスへ' }).click();
    const headers = await (await sameService).allHeaders();
    expect(Object.hasOwn(headers, 'cookie')).toBe(false);
    expect(Object.hasOwn(headers, 'referer')).toBe(false);
    await expect(retired).toBeVisible();
    expect(await renders()).toBe(2);
    await reopen(3);
    await content.getByRole('button', { name: '元の受信名で別の文書へ' }).click();
    await expect(retired).toBeVisible();
    await expect(host.locator('iframe')).toHaveCount(0);
    expect(await renders()).toBe(3);
    expect(wire.sent.filter(frame => frame.method === 'question_respond')).toHaveLength(0);
    expect(await run.result()).toBeNull();
    await dialog.getByRole('button', { name: '質問を取り消す' }).click();
    await expect.poll(run.result).toEqual({ status: 'cancelled', reason: 'screen_cancelled' });
  } finally {
    await outside.close();
  }
});

test('an immediate artifact document replacement without retirement never obtains another render', async ({ page, soda }) => {
  await page.addInitScript(() => {
    if (window === window.top) return;
    const send = MessagePort.prototype.postMessage;
    MessagePort.prototype.postMessage = function (message: { type?: unknown } | null,
      options?: StructuredSerializeOptions | Transferable[]) {
      if (message?.type === 'retired' || message?.type === 'document-proof') return;
      Reflect.apply(send, this, options === undefined ? [message] : [message, options]);
    };
  });
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await waitRegistration(wire);
  const artifact = `<!doctype html><h1>遷移前だけの本文</h1>
    <script>location.replace('/ask-view/html.html?immediate' + location.hash);</script>`;
  await writeFile(join(soda.project, 'immediate.html'), artifact);
  const navigation = page.waitForRequest(soda.url + '/ask-view/html.html?immediate');
  const run = await launch(page, soda, 'すぐに移動する成果物', 14000, false, [
    { id: 'memo', type: 'text', label: 'メモ', required: false },
  ], 'immediate.html');
  const dialog = questionDialog(page);
  const sent = await navigation;
  expect(sent.isNavigationRequest()).toBe(true);
  await expect(dialog.getByText('成果物の画面が移動しました。')).toBeVisible();
  await expect(dialog.locator('iframe')).toHaveCount(0);
  expect(wire.sent.filter(frame => frame.method === 'question_respond')).toHaveLength(0);
  expect(await run.result()).toBeNull();
  await dialog.getByRole('button', { name: '質問を取り消す' }).click();
  await expect.poll(run.result).toEqual({ status: 'cancelled', reason: 'screen_cancelled' });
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
