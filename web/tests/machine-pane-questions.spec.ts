import { expect, test, type Page, type WebSocketRoute } from '@playwright/test';
import { spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { binary, input, output, root, tabTo } from './harness';
import { questionPng, questionWav } from './fixtures/question-media';

interface Ready {
  url: string;
  token: string;
  machine: string;
  workspace: string;
  aPane: string;
  bPane: string;
  aDirectory: string;
  bDirectory: string;
}

interface Packet {
  id?: number;
  event?: string;
  method?: string;
  params?: unknown;
  result?: unknown;
  error?: { code: string };
}

interface QuestionSummary {
  id: string;
  origin: { pane_id: string; run_id: string };
}

interface QuestionRead {
  question: QuestionSummary;
  form: { title: string };
}

function packet(message: string | Buffer): Packet {
  return JSON.parse(String(message)) as Packet;
}

const questionDialog = (page: Page) => page.getByRole('dialog', { name: 'ペインからの質問' });
const questionHeading = (page: Page, name: string) => questionDialog(page).getByRole('heading', { name, exact: true });
const editor = (page: Page, name: string) => questionDialog(page).getByRole('textbox', { name, exact: true });
const submit = (page: Page) => questionDialog(page).getByRole('button', { name: '回答を送る', exact: true });
const cancel = (page: Page) => questionDialog(page).getByRole('button', { name: '質問を取り消す' });
const close = (page: Page) => questionDialog(page).getByRole('button', { name: '閉じる', exact: true });
const shell = (value: string) => "'" + value.replaceAll("'", "'\\''") + "'";
const fields = [
  { id: 'draft', type: 'edit', label: '文面', required: true, text: '', rows: 3 },
  { id: 'notes', type: 'edit', label: '補足', required: true, text: '', rows: 3 },
];

function trace(page: Page) {
  const connections: { url: string; remote: boolean; closed: boolean; sent: Packet[]; received: Packet[] }[] = [];
  page.on('websocket', wire => {
    const connection = {
      url: wire.url(), remote: new URL(wire.url()).pathname.includes('/machine-channels/'),
      closed: false, sent: [] as Packet[], received: [] as Packet[],
    };
    connections.push(connection);
    const record = (list: Packet[], payload: string | Buffer) => {
      try { list.push(packet(payload)); } catch { /* binary terminal frame */ }
    };
    wire.on('framesent', event => record(connection.sent, event.payload));
    wire.on('framereceived', event => record(connection.received, event.payload));
    wire.on('close', () => { connection.closed = true; });
  });
  return {
    registrations: (remote: boolean) => connections.filter(wire => wire.remote === remote).filter(wire =>
      wire.sent.some(frame => frame.method === 'question_subscribe' &&
        wire.received.some(reply => reply.id === frame.id && 'result' in reply))).length,
    sent: (method: string) => connections.flatMap(wire => wire.sent).filter(frame => frame.method === method),
    replies: (remote: boolean, ...methods: string[]) => connections.filter(wire => wire.remote === remote).flatMap(wire => {
      const ids = new Set(wire.sent.filter(frame => frame.method && methods.includes(frame.method)).map(frame => frame.id));
      return wire.received.filter(frame => frame.id !== undefined && ids.has(frame.id));
    }),
    currentRemote: () => connections.filter(wire => wire.remote).at(-1),
  };
}

function displayedQuestion(wire: ReturnType<typeof trace>, remote: boolean, title: string): QuestionSummary {
  const results = wire.replies(remote, 'question_read').map(reply => reply.result as QuestionRead | undefined);
  const read = results.find(value => value?.form?.title === title);
  expect(read).toBeDefined();
  return read!.question;
}

function listedQuestions(wire: ReturnType<typeof trace>, remote: boolean): QuestionSummary[] {
  return wire.replies(remote, 'question_subscribe', 'question_list').flatMap(reply =>
    (reply.result as { questions: QuestionSummary[] } | undefined)?.questions ?? []);
}

function padFrame(frame: string, size: number): string {
  return frame + ' '.repeat(size - Buffer.byteLength(frame));
}

async function assertOversizedFramesClose(page: Page, url: string, frames: string[]): Promise<void> {
  for (const raw of frames) {
    await page.evaluate(({ url, raw }) => new Promise<void>((resolve, reject) => {
      const socket = new WebSocket(url, 'soda.v1');
      let sent = false;
      const timeout = setTimeout(() => {
        socket.close();
        reject(new Error('oversized frame kept its connection open'));
      }, 4000);
      socket.onmessage = event => {
        if (sent || typeof event.data !== 'string' || JSON.parse(event.data).event !== 'welcome') {
          clearTimeout(timeout);
          reject(new Error('oversized frame received a reply'));
          socket.close();
          return;
        }
        sent = true;
        socket.send(raw);
      };
      socket.onclose = () => {
        clearTimeout(timeout);
        if (sent) resolve();
        else reject(new Error('scoped probe was not admitted before sending its frame'));
      };
    }), { url, raw });
  }
}

test('served Vue keeps pane questions with the selected actual SSH machine', async ({ browser }) => {
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_question_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  let diagnostics = '';
  child.stderr.on('data', chunk => { diagnostics = (diagnostics + String(chunk)).slice(-16_384); });
  child.stdin.on('error', () => {});
  const lines = createInterface({ input: child.stdout });
  const ready = new Promise<Ready>((resolve, reject) => {
    lines.once('line', line => {
      try { resolve(JSON.parse(line) as Ready); } catch { reject(new Error('invalid private fixture readiness')); }
    });
    child.once('exit', () => reject(new Error('private machine fixture exited before readiness')));
    child.once('error', reject);
  });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  const command = (value: object) => child.stdin.write(JSON.stringify(value) + '\n');
  const aContext = await browser.newContext();
  const bContext = await browser.newContext();
  let complete = false;
  try {
    const fixture = await ready;
    for (const asset of ['app.js', 'app.css']) {
      const [served, saved] = await Promise.all([
        fetch(fixture.url + '/assets/' + asset, { signal: AbortSignal.timeout(8000) }),
        readFile(join(root, 'web/dist/assets', asset)),
      ]);
      expect(served.ok).toBe(true);
      expect(Buffer.from(await served.arrayBuffer()).equals(saved)).toBe(true);
    }
    const sodactl = process.env.SODA_TEST_SODACTL_BIN ?? join(root, 'target/release/sodactl');
    async function launch(target: 'A' | 'B', title: string, timeout = 15_000,
      questions: unknown[] = fields, view?: unknown) {
      const id = randomUUID();
      const directory = target === 'A' ? fixture.aDirectory : fixture.bDirectory;
      const form = join(directory, id + '.json');
      const result = join(directory, id + '.result');
      const temporary = result + '.tmp';
      const pid = join(directory, id + '.pid');
      await writeFile(form, JSON.stringify({ title, questions, ...(view === undefined ? {} : { view }) }), { mode: 0o600 });
      await writeFile(join(directory, id + '.sh'), [
        '#!/bin/sh',
        `test -z "\${SODA_TOKEN+x}\${SODA_SESSION+x}" || exit 90`,
        `${shell(sodactl)} ask --timeout ${timeout} < ${shell(form)} > ${shell(temporary)} &`,
        `pid=$!; printf '%s' "$pid" > ${shell(pid)}`,
        `wait "$pid"; code=$?; if [ "$code" -eq 0 ]; then /bin/mv ${shell(temporary)} ${shell(result)}; fi`,
      ].join('\n'), { mode: 0o700 });
      command({ action: 'run', target, script: id });
      return {
        async result() {
          try { return JSON.parse(await readFile(result, 'utf8')); } catch { return null; }
        },
        async pid() {
          try { return Number(await readFile(pid, 'utf8')); } catch { return 0; }
        },
      };
    }
    async function login(page: Page) {
      await page.goto(fixture.url);
      await page.getByLabel('ログイントークン').fill(fixture.token);
      await page.getByRole('button', { name: 'ログイン', exact: true }).click();
      await expect(page.locator('.connection')).toHaveText('接続済み');
      await expect(page.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    }
    const aPage = await aContext.newPage();
    const bPage = await bContext.newPage();
    const aWire = trace(aPage), bWire = trace(bPage);
    const foreignMediaID = 4_000_000_004;
    let localServer: WebSocketRoute | undefined;
    let foreignMediaReply: Packet | undefined;
    await aPage.routeWebSocket('**/api/v1/ws', socket => {
      const server = socket.connectToServer();
      localServer = server;
      server.onMessage(message => {
        const value = typeof message === 'string' ? packet(message) : {};
        if (value.id === foreignMediaID) foreignMediaReply = value;
        else socket.send(message);
      });
    });
    let dropReceipt = false;
    let receiptID: number | undefined;
    let sentAnswer: unknown;
    let scopedServer: WebSocketRoute | undefined;
    const replayID = 4_000_000_001;
    const largeAnswerID = 4_000_000_002;
    const longFieldID = 4_000_000_003;
    const probeIDs = new Set([replayID, largeAnswerID, longFieldID]);
    const probeReplies = new Map<number, Packet>();
    const answersFromVue = () => bWire.sent('question_respond').filter(packet =>
      packet.id !== undefined && !probeIDs.has(packet.id));
    await bPage.routeWebSocket(url => url.pathname.includes('/api/v1/machine-channels/'), socket => {
      const server = socket.connectToServer();
      scopedServer = server;
      socket.onMessage(message => {
        const value = typeof message === 'string' ? packet(message) : {};
        if (dropReceipt && value.method === 'question_respond') {
          receiptID = value.id;
          sentAnswer = value.params;
        }
        server.send(message);
      });
      server.onMessage(message => {
        const value = typeof message === 'string' ? packet(message) : {};
        if (dropReceipt && value.id !== undefined && value.id === receiptID) {
          expect(value.result).toEqual({ accepted: true });
          dropReceipt = false;
          void socket.close({ code: 1013, reason: 'isolated question receipt dropped' });
          return;
        }
        if (value.id !== undefined && probeIDs.has(value.id)) {
          probeReplies.set(value.id, value);
          return;
        }
        socket.send(message);
      });
    });
    await login(aPage);
    await login(bPage);
    await expect.poll(() => aWire.registrations(false)).toBe(1);
    const picker = bPage.getByRole('dialog', { name: '接続先を切り替える' });
    const machines = picker.getByLabel('接続先', { exact: true });
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    const openRemoteChoice = async () => {
      await bPage.locator('[data-machine-picker]').click();
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(fixture.machine);
      await expect(workspaces.locator(`option[value="${fixture.workspace}"]`)).toHaveCount(1);
    };
    const apply = () => picker.getByRole('button', { name: '切り替える', exact: true }).click();
    const chooseRemote = async () => {
      await openRemoteChoice();
      await workspaces.selectOption(fixture.workspace);
      await apply();
      await expect(bPage.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
    };
    const chooseLocal = async () => {
      await bPage.locator('[data-machine-picker]').click();
      await machines.selectOption('');
      await apply();
      await expect(bPage.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    };
    await openRemoteChoice();
    const beforeSelection = await launch('B', 'Bを選ぶ前');
    await expect.poll(beforeSelection.result).toEqual({ status: 'unavailable', reason: 'no_screen' });
    await workspaces.selectOption(fixture.workspace);
    await apply();
    await expect(bPage.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
    await expect.poll(() => bWire.registrations(true)).toBe(1);
    await expect(input(bPage)).toHaveAttribute('tabindex', '0');
    await input(bPage).focus();
    await expect(input(bPage)).toBeFocused();

    const aQuestion = await launch('A', 'Aだけの質問');
    const image = Buffer.concat([questionPng, Buffer.alloc(512 * 1024)]);
    await writeFile(join(fixture.bDirectory, 'b-only.png'), image);
    await writeFile(join(fixture.bDirectory, 'b-only.wav'), questionWav());
    await writeFile(join(fixture.bDirectory, 'b-only.md'), '# 接続先だけの成果物\n\n`Bの文面`\n');
    const remoteFields = [
      ...fields,
      { id: 'preview', type: 'multi', label: '接続先の確認', required: false, options: [
        { value: 'b', label: 'Bの画像と音声', image: './b-only.png', audio: './b-only.wav' },
      ] },
    ];
    const remoteView = { file: './b-only.md', title: 'Bの成果物' };
    const bQuestion = await launch('B', 'Bだけの質問', 30_000, remoteFields, remoteView);
    await aPage.bringToFront();
    await expect(questionHeading(aPage, 'Aだけの質問')).toBeVisible();
    await bPage.bringToFront();
    await expect(questionHeading(bPage, 'Bだけの質問')).toBeVisible();
    await expect(questionHeading(aPage, 'Bだけの質問')).toHaveCount(0);
    await expect(questionHeading(bPage, 'Aだけの質問')).toHaveCount(0);
    const aOrigin = displayedQuestion(aWire, false, 'Aだけの質問');
    const bOrigin = displayedQuestion(bWire, true, 'Bだけの質問');
    expect(aOrigin.id).not.toBe(bOrigin.id);
    expect(aOrigin.origin.pane_id).toBe(fixture.aPane);
    expect(bOrigin.origin.pane_id).toBe(fixture.bPane);
    expect(aOrigin.origin.run_id).not.toBe(bOrigin.origin.run_id);
    await expect(questionDialog(aPage).locator('[data-question-origin]')).toContainText(fixture.aPane.slice(0, 8));
    await expect(questionDialog(bPage).locator('[data-question-origin]')).toContainText(fixture.bPane.slice(0, 8));
    const bImage = questionDialog(bPage).getByRole('img', { name: 'Bの画像と音声' });
    await expect(bImage).toHaveAttribute('src', /^blob:/);
    await expect.poll(() => bImage.evaluate(node => (node as HTMLImageElement).naturalWidth)).toBe(1);
    const bView = questionDialog(bPage).frameLocator('iframe');
    await expect(bView.getByRole('heading', { name: '接続先だけの成果物' })).toBeVisible();
    const bMedia = bWire.replies(true, 'question_media_read')
      .map(frame => frame.result as { question_id: string; run_id: string; media_id: number; offset: number });
    expect(bMedia.filter(item => item.media_id === 0).map(item => item.offset)).toEqual([0, 512 * 1024]);
    expect(new Set(bMedia.map(item => item.media_id)).size).toBe(3);
    expect(bMedia.every(item => item.question_id === bOrigin.id && item.run_id === bOrigin.origin.run_id)).toBe(true);
    expect(JSON.stringify(bWire.replies(true, 'question_read'))).not.toMatch(/b-only\.(?:png|wav|md)/);
    expect(aWire.sent('question_media_read')).toHaveLength(0);
    localServer!.send(JSON.stringify({ id: foreignMediaID, method: 'question_media_read', params: {
      question_id: bOrigin.id, run_id: bOrigin.origin.run_id, media_id: 0, offset: 0,
    } }));
    await expect.poll(() => foreignMediaReply?.error?.code).toBe('not_found');
    expect(foreignMediaReply).not.toHaveProperty('result');
    const clip = questionDialog(bPage).locator('audio[aria-label="Bの画像と音声 の音声"]');
    await expect(clip).toHaveAttribute('src', /^blob:/);
    await tabTo(bPage, clip);
    await bPage.keyboard.press('Space');
    await expect.poll(() => clip.evaluate(node => (node as HTMLAudioElement).currentTime)).toBeGreaterThan(0);
    expect(await clip.evaluate(node => (node as HTMLAudioElement).paused)).toBe(false);
    await bPage.keyboard.press('Space');
    await expect.poll(() => clip.evaluate(node => (node as HTMLAudioElement).paused)).toBe(true);
    expect(await bQuestion.result()).toBeNull();
    const aList = listedQuestions(aWire, false), bList = listedQuestions(bWire, true);
    expect(aList).toContainEqual(aOrigin);
    expect(bList).toContainEqual(bOrigin);
    expect(aList.some(row => row.id === bOrigin.id || row.origin.run_id === bOrigin.origin.run_id)).toBe(false);
    expect(bList.some(row => row.id === aOrigin.id || row.origin.run_id === aOrigin.origin.run_id)).toBe(false);
    await cancel(aPage).click();
    await expect.poll(aQuestion.result).toEqual({ status: 'cancelled', reason: 'screen_cancelled' });

    const answerFrame = (id: number, answers: { draft: string; notes: string }) => JSON.stringify({
      id, method: 'question_respond',
      params: { id: bOrigin.id, run_id: bOrigin.origin.run_id, action: 'answer', answers },
    });
    const oversizedAnswer = { draft: '操'.repeat(8_000), notes: '舵'.repeat(8_000) };
    oversizedAnswer.notes += 'x'.repeat(49_153 - Buffer.byteLength(JSON.stringify(oversizedAnswer)));
    expect(Buffer.byteLength(JSON.stringify(oversizedAnswer))).toBe(49_153);
    const totalOver = answerFrame(largeAnswerID, oversizedAnswer);
    expect(Buffer.byteLength(totalOver)).toBeLessThanOrEqual(49_408);
    scopedServer!.send(totalOver);
    await expect.poll(() => probeReplies.get(largeAnswerID)?.error?.code).toBe('invalid_request');
    scopedServer!.send(answerFrame(longFieldID, { draft: 'x'.repeat(10_001), notes: 'valid' }));
    await expect.poll(() => probeReplies.get(longFieldID)?.error?.code).toBe('invalid_request');

    const paneInput = JSON.stringify({ id: 1, method: 'pane_input', params: {
      pane_id: fixture.bPane, run_id: bOrigin.origin.run_id,
      data_base64: Buffer.from('UNEXPECTED_TERMINAL_INPUT\n').toString('base64url'),
    } });
    const oversizedFrames = [padFrame(totalOver, 49_409), padFrame(paneInput, 16_385),
      padFrame('{"id":1,"method":"state_read"}', 16_385)];
    expect(oversizedFrames.map(frame => Buffer.byteLength(frame))).toEqual([49_409, 16_385, 16_385]);
    const probePage = await bContext.newPage();
    try {
      // This fixed asset establishes A's origin and uses the same real
      // browser login, without another Vue workspace or question screen.
      await probePage.goto(fixture.url + '/licenses/web.txt');
      await assertOversizedFramesClose(probePage, bWire.currentRemote()!.url, oversizedFrames);
    } finally {
      await probePage.close();
    }
    await bPage.bringToFront();
    await expect(questionHeading(bPage, 'Bだけの質問')).toBeVisible();
    expect(await bQuestion.result()).toBeNull();
    await expect(output(bPage)).not.toContainText('UNEXPECTED_TERMINAL_INPUT');

    const answer = { draft: '操'.repeat(5_000), notes: '舵'.repeat(5_000) };
    await editor(bPage, '文面').fill(answer.draft);
    await editor(bPage, '補足').fill(answer.notes);
    await submit(bPage).click();
    await expect.poll(bQuestion.result).toEqual({ status: 'answered', answers: answer, edited: ['draft', 'notes'] });
    await expect(questionDialog(bPage)).not.toBeVisible();
    await expect(input(bPage)).toBeFocused();
    expect(bWire.sent('pane_input')).toHaveLength(0);
    await expect(output(bPage)).not.toContainText('操操操操');
    expect(answersFromVue()).toHaveLength(1);

    const pending = await launch('B', 'SSH切断後にも残る', 30_000, remoteFields, remoteView);
    await expect(questionHeading(bPage, 'SSH切断後にも残る')).toBeVisible();
    await expect(bImage).toHaveAttribute('src', /^blob:/);
    const beforeReconnect = (await bImage.getAttribute('src'))!;
    await editor(bPage, '文面').fill('未送信の下書き');
    command({ action: 'disconnect' });
    await expect.poll(() => bWire.registrations(true), { timeout: 20_000 }).toBe(2);
    await expect(editor(bPage, '文面')).toHaveValue('');
    await expect(bImage).toHaveAttribute('src', /^blob:/);
    expect(await bImage.getAttribute('src')).not.toBe(beforeReconnect);
    const priorImageLoads = await bPage.evaluate(url => new Promise(resolve => {
      const probe = new Image();
      probe.onload = () => resolve(true);
      probe.onerror = () => resolve(false);
      probe.src = url;
    }), beforeReconnect);
    expect(priorImageLoads).toBe(false);
    await expect(bView.getByRole('heading', { name: '接続先だけの成果物' })).toBeVisible();
    expect(await pending.result()).toBeNull();
    await editor(bPage, '文面').fill('復旧後の回答');
    await editor(bPage, '補足').fill('現在の接続');
    await submit(bPage).click();
    await expect.poll(pending.result).toEqual({ status: 'answered', answers: { draft: '復旧後の回答', notes: '現在の接続' }, edited: ['draft', 'notes'] });
    await expect(questionDialog(bPage)).not.toBeVisible();

    const committed = await launch('B', '回答確定後に画面の応答を落とす', 30_000);
    await expect(questionHeading(bPage, '回答確定後に画面の応答を落とす')).toBeVisible();
    dropReceipt = true;
    await editor(bPage, '文面').fill('確定');
    await editor(bPage, '補足').fill('一回のみ');
    await submit(bPage).click();
    await expect.poll(committed.result).toEqual({ status: 'answered', answers: { draft: '確定', notes: '一回のみ' }, edited: ['draft', 'notes'] });
    await expect.poll(() => bWire.registrations(true), { timeout: 15_000 }).toBe(3);
    await expect(questionDialog(bPage)).not.toBeVisible();
    expect(answersFromVue()).toHaveLength(3);
    expect(sentAnswer).toBeDefined();
    scopedServer!.send(JSON.stringify({ id: replayID, method: 'question_respond', params: sentAnswer }));
    await expect.poll(() => probeReplies.get(replayID)).toMatchObject({ error: { code: 'not_found' } });

    const afterLogout = await launch('B', 'AをログアウトしてもBに残る', 30_000);
    await expect(questionHeading(bPage, 'AをログアウトしてもBに残る')).toBeVisible();
    const oldQuestion = displayedQuestion(bWire, true, 'AをログアウトしてもBに残る');
    expect(oldQuestion.origin.pane_id).toBe(fixture.bPane);
    expect(listedQuestions(bWire, true)).toContainEqual(oldQuestion);
    const oldSocket = bWire.currentRemote()!;
    const oldCookie = (await bContext.cookies(fixture.url)).map(cookie => `${cookie.name}=${cookie.value}`).join('; ');
    expect(oldCookie.length).toBeGreaterThan(0);
    const loggedOut = await bPage.request.post(fixture.url + '/api/v1/logout', { headers: { Origin: fixture.url } });
    expect(await loggedOut.json()).toEqual({ authenticated: false });
    await expect.poll(() => oldSocket.closed).toBe(true);
    await expect(questionDialog(bPage)).not.toBeVisible();
    const stale = await bPage.request.get(fixture.url + new URL(oldSocket.url).pathname, {
      headers: {
        Cookie: oldCookie, Origin: fixture.url, Connection: 'Upgrade', Upgrade: 'websocket',
        'Sec-WebSocket-Version': '13', 'Sec-WebSocket-Key': 'MDEyMzQ1Njc4OWFiY2RlZg==', 'Sec-WebSocket-Protocol': 'soda.v1',
      }, timeout: 4000,
    });
    expect(stale.status()).toBe(401);
    expect(await afterLogout.result()).toBeNull();
    await expect(aPage.locator('.connection')).toHaveText('接続済み');
    await login(bPage);
    await chooseRemote();
    await expect.poll(() => bWire.registrations(true)).toBe(4);
    await expect(questionHeading(bPage, 'AをログアウトしてもBに残る')).toBeVisible();
    expect(listedQuestions(bWire, true)).toContainEqual(oldQuestion);
    const renewedSocket = bWire.currentRemote()!;
    expect(renewedSocket).not.toBe(oldSocket);
    expect(renewedSocket.received.some(reply => (reply.result as QuestionRead | undefined)?.question?.id === oldQuestion.id)).toBe(true);
    await editor(bPage, '文面').fill('再認証した画面');
    await editor(bPage, '補足').fill('同じ質問に一回');
    await submit(bPage).click();
    await expect.poll(afterLogout.result).toEqual({ status: 'answered', answers: { draft: '再認証した画面', notes: '同じ質問に一回' }, edited: ['draft', 'notes'] });
    await expect(questionDialog(bPage)).not.toBeVisible();

    const cancelled = await launch('B', 'Bで取り消す');
    await expect(questionHeading(bPage, 'Bで取り消す')).toBeVisible();
    await cancel(bPage).click();
    await expect.poll(cancelled.result).toEqual({ status: 'cancelled', reason: 'screen_cancelled' });
    await expect(questionDialog(bPage)).not.toBeVisible();

    const expired = await launch('B', 'Bの期限切れ', 2200);
    await expect(questionHeading(bPage, 'Bの期限切れ')).toBeVisible();
    await expect.poll(expired.result).toEqual({ status: 'timeout' });
    await expect(questionDialog(bPage)).not.toBeVisible();
    const withdrawn = await launch('B', 'BのCLIだけを止める');
    await expect(questionHeading(bPage, 'BのCLIだけを止める')).toBeVisible();
    await expect.poll(withdrawn.pid).toBeGreaterThan(0);
    process.kill(await withdrawn.pid(), 'SIGTERM');
    await expect(questionDialog(bPage)).not.toBeVisible();
    expect(await withdrawn.result()).toBeNull();

    const deferred = await launch('B', '接続先を替えても保留', 30_000);
    await expect(questionHeading(bPage, '接続先を替えても保留')).toBeVisible();
    const deferredQuestion = displayedQuestion(bWire, true, '接続先を替えても保留');
    const deferredSocket = bWire.currentRemote()!;
    await editor(bPage, '文面').fill('切替前の未送信値');
    await close(bPage).click();
    await chooseLocal();
    await expect.poll(() => deferredSocket.closed).toBe(true);
    await expect(bPage.locator('[data-question-opener]')).toHaveCount(0);
    expect(await deferred.result()).toBeNull();
    await chooseRemote();
    await expect.poll(() => bWire.registrations(true)).toBe(5);
    await expect(questionHeading(bPage, '接続先を替えても保留')).toBeVisible();
    const resumedQuestions = bWire.currentRemote()!.received.map(reply => (reply.result as QuestionRead | undefined)?.question);
    expect(resumedQuestions).toContainEqual(deferredQuestion);
    await expect(editor(bPage, '文面')).toHaveValue('');
    await editor(bPage, '文面').fill('切替後の回答');
    await editor(bPage, '補足').fill('Bで一回');
    await submit(bPage).click();
    await expect.poll(deferred.result).toEqual({ status: 'answered', answers: { draft: '切替後の回答', notes: 'Bで一回' }, edited: ['draft', 'notes'] });
    await expect(questionDialog(bPage)).not.toBeVisible();

    await chooseLocal();
    command({ action: 'observe-screen-close' });
    await expect.poll(async () => {
      try { await readFile(join(fixture.bDirectory, 'screen-closed')); return true; } catch { return false; }
    }).toBe(true);
    const afterSwitch = await launch('B', 'Bを離れたあと');
    await expect.poll(afterSwitch.result).toEqual({ status: 'unavailable', reason: 'no_screen' });
    await expect(questionDialog(bPage)).not.toBeVisible();
    await chooseRemote();
    await expect.poll(() => bWire.registrations(true)).toBe(6);

    const ended = await launch('B', 'Bの元ペインが終わる');
    await expect(questionHeading(bPage, 'Bの元ペインが終わる')).toBeVisible();
    await expect.poll(ended.pid).toBeGreaterThan(0);
    const awaitedEndPid = await ended.pid();
    await close(bPage).click();
    await bPage.getByRole('button', { name: '停止', exact: true }).click();
    await bPage.getByRole('dialog', { name: '端末を停止しますか？' }).getByRole('button', { name: '停止する', exact: true }).click();
    await expect(bPage.getByRole('button', { name: '起動', exact: true })).toBeEnabled();
    await expect(bPage.locator('[data-question-opener]')).toHaveCount(0);
    const endResult = await ended.result();
    if (endResult !== null) expect(endResult).toEqual({ status: 'cancelled', reason: 'pane_ended' });
    else await expect.poll(async () => {
      try {
        const stat = await readFile(`/proc/${awaitedEndPid}/stat`, 'utf8');
        return stat.slice(stat.lastIndexOf(')') + 2).startsWith('Z');
      } catch (error) {
        return ['ENOENT', 'ESRCH'].includes((error as NodeJS.ErrnoException).code ?? '');
      }
    }).toBe(true);

    complete = true;
  } finally {
    await bContext.close();
    await aContext.close();
    if (complete) command({ action: 'stop' });
    else child.kill('SIGTERM');
    child.stdin.end();
    const code = await exited;
    lines.close();
    if (complete) expect(code, diagnostics).toBe(0);
  }
});
