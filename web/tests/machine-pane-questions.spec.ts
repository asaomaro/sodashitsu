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

test('served Vue owns each preview permission across real pane and SSH lifetimes', async ({ browser }) => {
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_question_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  child.stdin.on('error', () => {});
  child.stderr.resume();
  const lines = createInterface({ input: child.stdout });
  const ready = new Promise<Ready>((resolve, reject) => {
    lines.once('line', line => {
      try { resolve(JSON.parse(line) as Ready); } catch { reject(new Error('invalid private fixture readiness')); }
    });
    child.once('exit', () => reject(new Error('private preview fixture exited before readiness')));
    child.once('error', reject);
  });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  const command = (value: object) => child.stdin.write(JSON.stringify(value) + '\n');
  const context = await browser.newContext();
  let complete = false;
  try {
    const fixture = await ready;
    const asset = await fetch(fixture.url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
    expect(asset.ok).toBe(true);
    expect(Buffer.from(await asset.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js')))).toBe(true);
    const sodactl = process.env.SODA_TEST_SODACTL_BIN ?? join(root, 'target/release/sodactl');
    async function list(target: 'A' | 'B', run?: string) {
      const id = randomUUID();
      const directory = target === 'A' ? fixture.aDirectory : fixture.bDirectory;
      const result = join(directory, id + '.result'), pending = result + '.tmp';
      await writeFile(join(directory, id + '.sh'), [
        '#!/bin/sh',
        'test -z "${SODA_TOKEN+x}${SODA_SESSION+x}" || exit 90',
        `${shell(sodactl)} preview viewers > ${shell(pending)} && /bin/mv ${shell(pending)} ${shell(result)}`,
      ].join('\n'), { mode: 0o700 });
      command({ action: 'run', target, script: id, run });
      let value: { viewers: { id: string }[] } | undefined;
      await expect.poll(async () => {
        try { value = JSON.parse(await readFile(result, 'utf8')); } catch { return false; }
        return !!value;
      }).toBe(true);
      return value!.viewers.map(row => row.id).sort();
    }
    const panel = (page: Page) => page.getByRole('region', { name: 'Webプレビューの表示許可' });
    const opener = (page: Page) => page.getByRole('button', { name: 'Webプレビュー', exact: true });
    const permit = (page: Page) => panel(page).getByRole('button', { name: 'このペインでの表示を許可' });
    async function allow(page: Page) {
      await opener(page).click();
      await panel(page).getByRole('button', { name: '表示を許可して手動で接続' }).click();
      await expect(panel(page).getByRole('status')).toContainText('許可済み');
      return (await panel(page).locator('[data-preview-viewer-id]').innerText()).trim();
    }
    const a = await context.newPage(), peer = await context.newPage(), b = await context.newPage();
    const bWire = trace(b);
    let holdNext = false;
    let holdReply = false;
    let withheld: Packet | undefined;
    let held: { frame: Packet; send: () => void } | undefined;
    let upstream: WebSocketRoute | undefined;
    const outbound: Packet[] = [], inbound: Packet[] = [];
    const expireId = 4_000_000_001;
    await a.routeWebSocket('**/api/v1/ws', socket => {
      const server = socket.connectToServer();
      const ids = new Set<number>();
      socket.onMessage(message => {
        const frame = typeof message === 'string' ? packet(message) : {};
        if (frame.method?.startsWith('preview_') && frame.id !== undefined) {
          ids.add(frame.id);
          outbound.push(frame);
          upstream = server;
        }
        if (holdNext && frame.method === 'preview_watch') {
          holdNext = false;
          held = { frame, send: () => server.send(message) };
        } else server.send(message);
      });
      server.onMessage(message => {
        if (typeof message === 'string') {
          const frame = packet(message);
          if (frame.id === expireId) {
            inbound.push(frame);
            return;
          }
          if (frame.id !== undefined && ids.has(frame.id)) {
            inbound.push(frame);
            if (holdReply) {
              holdReply = false;
              withheld = frame;
              return;
            }
          }
        }
        socket.send(message);
      });
    });
    await a.goto(fixture.url);
    await a.getByLabel('ログイントークン').fill(fixture.token);
    await a.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(a.locator('.connection')).toHaveText('接続済み');
    await peer.goto(fixture.url);
    await b.goto(fixture.url);
    await expect(peer.locator('.connection')).toHaveText('接続済み');
    await expect(b.locator('.connection')).toHaveText('接続済み');
    await a.clock.install();
    await peer.clock.install();
    const first = await allow(a);
    const second = await allow(peer);
    expect(second).not.toBe(first);
    expect(await list('A')).toEqual([first, second].sort());
    expect(await list('B')).toEqual([]);

    await a.clock.fastForward(30_010);
    await expect.poll(() => outbound.filter(frame => frame.method === 'preview_watch').length).toBe(2);
    const refresh = outbound.filter(frame => frame.method === 'preview_watch')[1];
    expect(refresh.params).toMatchObject({ expected_viewer: first });
    await expect.poll(() => inbound.find(frame => frame.id === refresh.id)?.result).toEqual({ viewer_id: first, helper_connected: false });
    await expect(panel(a).locator('[data-preview-viewer-id]')).toHaveText(first);
    expect(await list('A')).toEqual([first, second].sort());

    await panel(peer).getByRole('button', { name: '許可を取り消す' }).click();
    await expect(permit(peer)).toBeEnabled();
    expect(await list('A')).toEqual([first]);
    await panel(peer).getByRole('button', { name: '閉じる' }).click();
    await expect(panel(peer)).not.toBeVisible();

    // Withdraw the real permission from its original socket and let Vue
    // receive the server's error when it attempts the next renewal.
    const original = outbound.find(frame => frame.method === 'preview_watch')!;
    upstream!.send(JSON.stringify({ id: expireId, method: 'preview_unwatch', params: original.params }));
    await expect.poll(() => inbound.find(frame => frame.id === expireId)?.result).toEqual({ removed: true });
    await a.clock.fastForward(30_010);
    await expect(panel(a).getByRole('status')).toHaveText('表示許可の期限が切れました。');
    await expect(permit(a)).toBeEnabled();
    const stoppedAt = outbound.length;
    await a.clock.fastForward(65_000);
    expect(await list('A')).toEqual([]);
    expect(outbound).toHaveLength(stoppedAt);

    await panel(a).getByRole('button', { name: '閉じる' }).click();
    holdNext = true;
    await opener(a).click();
    await permit(a).click();
    await expect.poll(() => held?.frame.id).toBeDefined();
    await panel(a).getByRole('button', { name: '閉じる' }).click();
    await expect(panel(a)).not.toBeVisible();
    expect(await list('A')).toEqual([]);
    held!.send();
    await expect.poll(() => inbound.find(frame => frame.id === held!.frame.id)?.result)
      .toEqual({ viewer_id: expect.any(String), helper_connected: false });
    await expect.poll(() => outbound.find(frame => frame.method === 'preview_unwatch' &&
      JSON.stringify(frame.params) === JSON.stringify(held!.frame.params))?.id).toBeDefined();
    const revoke = outbound.find(frame => frame.method === 'preview_unwatch' &&
      JSON.stringify(frame.params) === JSON.stringify(held!.frame.params))!;
    expect(revoke.id!).toBeGreaterThan(held!.frame.id!);
    await expect.poll(() => inbound.find(frame => frame.id === revoke.id)?.result).toEqual({ removed: true });
    expect(outbound.filter(frame => frame.method === 'preview_helper_start')).toHaveLength(0);
    expect(await list('A')).toEqual([]);
    const closedAt = outbound.length;
    await a.clock.fastForward(65_000);
    expect(await list('A')).toEqual([]);
    expect(outbound).toHaveLength(closedAt);

    const local = await allow(a);
    const picker = b.getByRole('dialog', { name: '接続先を切り替える' });
    const machines = picker.getByLabel('接続先', { exact: true });
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    async function chooseRemote() {
      await b.locator('[data-machine-picker]').click();
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(fixture.machine);
      await expect(workspaces.locator(`option[value="${fixture.workspace}"]`)).toHaveCount(1);
      await workspaces.selectOption(fixture.workspace);
      await picker.getByRole('button', { name: '切り替える', exact: true }).click();
      await expect(b.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
    }
    await chooseRemote();
    const oldID = await allow(b);
    expect(oldID).not.toBe(local);
    expect(await list('B')).toEqual([oldID]);
    expect(await list('A')).toEqual([local]);
    const old = bWire.currentRemote()!;
    command({ action: 'disconnect' });
    await expect.poll(() => old.closed).toBe(true);
    await expect(panel(b)).not.toBeVisible();
    expect(await list('B')).toEqual([]);
    const stale = await b.request.get(fixture.url + new URL(old.url).pathname, {
      headers: {
        Origin: fixture.url, Connection: 'Upgrade', Upgrade: 'websocket',
        'Sec-WebSocket-Version': '13', 'Sec-WebSocket-Key': 'MDEyMzQ1Njc4OWFiY2RlZg==', 'Sec-WebSocket-Protocol': 'soda.v1',
      }, timeout: 4000,
    });
    const retiredCodes: Record<number, string> = {
      401: 'authentication_required', 404: 'machine_not_found', 409: 'machine_changed',
    };
    expect(retiredCodes[stale.status()]).toBeDefined();
    expect(await stale.json()).toEqual({ error: { code: retiredCodes[stale.status()] } });
    await expect(opener(b)).toBeEnabled({ timeout: 15_000 });
    const replacement = bWire.currentRemote()!;
    expect(replacement.url).not.toBe(old.url);
    expect(replacement.received.some(frame => frame.event === 'welcome')).toBe(true);
    await expect(panel(b)).not.toBeVisible();
    expect(await list('B')).toEqual([]);
    expect(replacement.sent.filter(frame => frame.method === 'preview_watch')).toHaveLength(0);
    const current = await allow(b);
    expect(current).not.toBe(oldID);
    const explicit = replacement.sent.filter(frame => frame.method === 'preview_watch');
    expect(explicit).toHaveLength(1);
    expect(explicit[0].params).not.toHaveProperty('expected_viewer');
    expect(replacement.received.find(frame => frame.id === explicit[0].id)?.result).toEqual({ viewer_id: current, helper_connected: false });
    expect(await list('B')).toEqual([current]);
    await expect(panel(a).locator('[data-preview-viewer-id]')).toHaveText(local);
    expect(await list('A')).toEqual([local]);

    await a.getByRole('button', { name: '停止', exact: true }).click();
    await a.getByRole('dialog').getByRole('button', { name: '停止する', exact: true }).click();
    await expect(panel(a)).not.toBeVisible();
    await expect(opener(a)).toBeDisabled();
    await a.getByRole('button', { name: '起動', exact: true }).click();
    await expect(opener(a)).toBeEnabled();
    const restarted = await a.request.get(`${fixture.url}/api/v1/panes/${fixture.aPane}/status`);
    expect(restarted.ok()).toBe(true);
    const { run_id: freshRun } = await restarted.json();
    expect(freshRun).not.toBe((original.params as { run_id: string }).run_id);
    expect(await list('A', freshRun)).toEqual([]);

    holdReply = true;
    await opener(a).click();
    await permit(a).click();
    await expect.poll(() => withheld?.result).toEqual({ viewer_id: expect.any(String), helper_connected: false });
    expect(await list('A', freshRun)).toEqual([(withheld!.result as { viewer_id: string }).viewer_id]);
    const beforeTimeout = outbound.length;
    await a.clock.fastForward(5_010);
    await expect(panel(a)).not.toBeVisible();
    await expect(opener(a)).toBeEnabled();
    expect(await list('A', freshRun)).toEqual([]);
    expect(outbound).toHaveLength(beforeTimeout);
    expect(await list('B')).toEqual([current]);
    complete = true;
  } finally {
    await context.close();
    if (complete) command({ action: 'stop' });
    else child.kill('SIGTERM');
    child.stdin.end();
    const code = await exited;
    lines.close();
    if (complete) expect(code).toBe(0);
  }
});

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
