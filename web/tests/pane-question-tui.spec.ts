import { test as base, expect, type Page, type WebSocketRoute } from '@playwright/test';
import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { chmod, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { binary, create, frames, input, login, output, root, state, status, type Harness } from './harness';
import { questionPng as png, questionWav as wav } from './fixtures/question-media';

// This is the same isolated server/embedded asset check as harness, with its state
// at the location used by no-argument soda. Both PTYs attach to this server.
const test = base.extend<{ soda: Harness }>({ soda: async ({}, use) => {
  const directory = await mkdtemp(join(tmpdir(), 'soda-question-tui-'));
  await chmod(directory, 0o700);
  const project = join(directory, 'project');
  await mkdir(project, { mode: 0o700 });
  const env: NodeJS.ProcessEnv = { ...process.env, HOME: directory, XDG_STATE_HOME: directory };
  delete env.SODA_TOKEN; delete env.SODA_SESSION;
  const child = spawn(binary, ['serve', '--state-dir', join(directory, 'sodashitsu-rust'), '--listen', '127.0.0.1:0'],
    { env, cwd: directory, stdio: ['pipe', 'pipe', 'pipe'] });
  let token = '';
  createInterface({ input: child.stderr }).on('line', line => {
    try { const record = JSON.parse(line); if (record.event === 'token_created') token = record.token; } catch { /* private diagnostics */ }
  });
  const url = await new Promise<string>((resolve, reject) => {
    const timer = setTimeout(() => reject(Error('server readiness timeout')), 8000);
    createInterface({ input: child.stdout }).on('line', line => {
      const record = JSON.parse(line);
      if (record.event === 'ready') { clearTimeout(timer); resolve(record.url); }
    });
    child.once('error', reject); child.once('exit', () => reject(Error('server exited')));
  });
  const response = await fetch(url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
  if (!response.ok ||
    !Buffer.from(await response.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js'))))
    throw Error('embedded browser asset differs from current compiled web/dist');
  await expect.poll(() => token.length).toBeGreaterThan(0);
  const soda: Harness = { directory, project, url, token, start: async () => { throw Error('not restartable'); }, stop: async () => {} };
  try { await use(soda); } finally {
    if (child.exitCode === null) { const ended = new Promise<void>(resolve => child.once('exit', () => resolve())); child.kill('SIGTERM'); await ended; }
    await rm(directory, { recursive: true, force: true });
  }
} });

class Terminals {
  private readonly child: ChildProcessWithoutNullStreams;
  private readonly lines: AsyncIterator<string>;
  private stderr = '';
  private readonly ended: Promise<void>;
  constructor(directory: string) {
    this.child = spawn('python3', [join(root, 'scripts/smoke_terminal_question_browser.py'), binary, directory], { stdio: 'pipe' });
    this.lines = createInterface({ input: this.child.stdout })[Symbol.asyncIterator]();
    this.child.stderr.on('data', (chunk: Buffer) => { this.stderr = (this.stderr + chunk.toString()).slice(-12000); });
    this.ended = new Promise(resolve => this.child.once('close', () => resolve()));
  }
  async next() {
    const line = await Promise.race([this.lines.next(), new Promise<never>((_, reject) => setTimeout(() => reject(Error('PTY bridge timeout; stderr: ' + this.stderr)), 22000))]);
    if (line.done) throw Error('PTY bridge exited; stderr: ' + this.stderr);
    const message = JSON.parse(line.value);
    if (message.error) throw Error(message.error + '\nPTY diagnostics: ' + JSON.stringify(message.diagnostics) + '\nstderr: ' + this.stderr);
    return message;
  }
  async ready() { expect((await this.next()).ready).toBe(true); }
  async request(command: string, terminal = 0, extra: Record<string, unknown> = {}) {
    this.child.stdin.write(JSON.stringify({ command, terminal, ...extra }) + '\n');
    return (await this.next()).result;
  }
  async wait(text: string, terminal: number, after = 0): Promise<number> { return this.request('wait', terminal, { text, after }); }
  async write(text: string, terminal: number) { await this.request('write', terminal, { data: Buffer.from(text).toString('base64') }); }
  async screen(terminal: number): Promise<string> { return (await this.request('screen', terminal) as string[]).join('\n'); }
  async close() {
    try { if (this.child.exitCode === null) await this.request('close'); }
    finally {
      this.child.stdin.end();
      await Promise.race([this.ended, new Promise<void>(resolve => setTimeout(resolve, 2000))]);
      if (this.child.exitCode === null && this.child.signalCode === null) {
        this.child.kill('SIGTERM');
        await Promise.race([this.ended, new Promise<void>(resolve => setTimeout(resolve, 2000))]);
        if (this.child.exitCode === null && this.child.signalCode === null) this.child.kill('SIGKILL');
      }
    }
  }
}

const shell = (s: string) => "'" + s.replaceAll("'", "'\\''") + "'";
const dialog = (page: Page) => page.getByRole('dialog', { name: 'ペインからの質問' });
async function launch(page: Page, soda: Harness, form: unknown) {
  const stem = join(soda.directory, randomUUID());
  await writeFile(stem + '.json', JSON.stringify(form), { mode: 0o600 });
  const cli = process.env.SODA_TEST_SODACTL_BIN ?? join(root, 'target/release/sodactl');
  const command = `${shell(cli)} ask --timeout 30000 < ${shell(stem + '.json')} > ${shell(stem + '.tmp')}; printf '%s' $? > ${shell(stem + '.status')}; mv ${shell(stem + '.tmp')} ${shell(stem + '.result')}`;
  await input(page).pressSequentially(command);
  await input(page).press('Enter');
  return async () => {
    try { return { status: Number(await readFile(stem + '.status', 'utf8')), value: JSON.parse(await readFile(stem + '.result', 'utf8')) }; } catch { return null; }
  };
}

test('browser and two default TUIs share questions and discard resolved drafts', async ({ page, soda }) => {
  const wire = frames(page);
  let holdResponse = false;
  type HeldResponse = { message: string; server: WebSocketRoute; packet: { id: string; params: { id: string; run_id: string; answers: unknown } } };
  let held: HeldResponse | null = null;
  const incoming: Record<string, unknown>[] = [];
  await page.routeWebSocket('**/api/v1/ws', browser => {
    const server = browser.connectToServer();
    browser.onMessage(message => {
      if (holdResponse && typeof message === 'string') {
        const packet = JSON.parse(message);
        if (packet.method === 'question_respond') {
          holdResponse = false;
          held = { message, server, packet };
          return;
        }
      }
      server.send(message);
    });
    server.onMessage(message => {
      if (typeof message === 'string') { try { incoming.push(JSON.parse(message)); } catch { /* binary frames are not question replies */ } }
      browser.send(message);
    });
  });
  await login(page, soda);
  await create(page, soda);
  await input(page).pressSequentially('printf PANE_READY'); await input(page).press('Enter');
  await expect(output(page)).toContainText('PANE_READY');
  const pane = (await state(page, soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id;
  const runId = (await status(page, soda, pane)).run_id;
  const terminals = new Terminals(soda.directory);
  try {
    await terminals.ready();
    for (const index of [0, 1]) await terminals.wait('PANE_READY', index);
    const fixture = JSON.parse(await readFile(join(root, 'fixtures/questions/text-form.json'), 'utf8'));
    const first = await launch(page, soda, fixture.form);
    await expect(dialog(page).getByRole('heading', { name: fixture.form.title })).toBeVisible();
    const positions = [await terminals.wait('Six kinds', 0), await terminals.wait('Six kinds', 1)];
    await terminals.write('\t', 0);
    await expect.poll(() => terminals.screen(0)).toContain('> Comment (optional):');
    await terminals.write('OLD_TUI_DRAFT', 0);
    await expect.poll(() => terminals.screen(0)).toContain('OLD_TUI_DRAFT');
    await expect(dialog(page).getByLabel('Mode', { exact: true })).toHaveValue('a');
    await expect(dialog(page).getByLabel('A').first()).toBeVisible();
    await expect(dialog(page).getByLabel('Edit', { exact: true })).toHaveValue('before\n');
    await expect(dialog(page).getByRole('list', { name: 'Rank' }).locator('li .pane-question-rank-item > span')).toHaveText(['B', 'A']);
    await expect(dialog(page).getByRole('radio', { name: 'Row 1 – B' })).toBeChecked();
    await dialog(page).locator('[data-question-field="mode"]').getByLabel('その他', { exact: true }).check();
    await dialog(page).getByLabel('Mode その他').fill(' custom ');
    await expect(dialog(page).getByLabel('Text', { exact: true })).toHaveValue('hello');
    await dialog(page).locator('[data-question-field="targets"]').getByLabel('その他', { exact: true }).check();
    await dialog(page).getByLabel('Targets その他').fill(' extra ');
    await dialog(page).getByLabel('Targets コメント').fill(' comment ');
    await dialog(page).getByLabel('備考', { exact: true }).fill(' note ');
    await dialog(page).getByLabel('Edit', { exact: true }).fill('changed  \n');
    await dialog(page).getByRole('button', { name: '回答を送る' }).click();
    await expect.poll(first).toEqual({ status: 0, value: fixture.outcome });
    const responses = wire.sent.filter(frame => frame.method === 'question_respond');
    expect(responses).toHaveLength(1);
    const params = responses[0]!.params as { id: string; run_id: string };
    expect(params.id).toMatch(/^[0-9a-f-]{36}$/); expect(params.run_id).toBe(runId);
    expect(wire.sent.some(frame => frame.method === 'question_read' &&
      (frame.params as { id: string }).id === params.id)).toBe(true);
    expect(JSON.stringify(wire.received)).toContain(params.id);
    expect(JSON.stringify(wire.received)).toContain(params.run_id);
    for (const index of [0, 1]) await expect.poll(() => terminals.screen(index)).not.toContain('Six kinds');
    const second = await launch(page, soda, { title: 'NEXT_QUESTION', questions: [{ id: 'note', type: 'text', label: 'New note', required: false }] });
    await expect(dialog(page).getByRole('heading', { name: 'NEXT_QUESTION' })).toBeVisible();
    for (const index of [0, 1]) { await terminals.wait('NEXT_QUESTION', index, positions[index]); expect(await terminals.screen(index)).not.toContain('OLD_TUI_DRAFT'); }
    await terminals.write('\x1b', 0);
    await expect.poll(second).toEqual({ status: 0, value: { status: 'cancelled', reason: 'screen_cancelled' } });
    await expect(dialog(page)).not.toBeVisible();
    for (const index of [0, 1]) await expect.poll(() => terminals.screen(index)).not.toContain('NEXT_QUESTION');
    expect(wire.sent.filter(frame => frame.method === 'question_respond')).toHaveLength(1);
    expect((await state(page, soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id).toBe(pane);

    // Hold the real browser's sent request at the transport boundary, then let
    // a real TUI answer the same ID before forwarding that stale request.
    const race = await launch(page, soda, { title: 'RACE_QUESTION', questions: [
      { id: 'answer', type: 'text', label: 'Race answer', required: true, default: 'from-tui' },
    ] });
    await expect(dialog(page).getByRole('heading', { name: 'RACE_QUESTION' })).toBeVisible();
    for (const index of [0, 1]) {
      await terminals.wait('RACE_QUESTION', index);
      await expect.poll(() => terminals.screen(index)).toContain('from-tui');
    }
    await dialog(page).getByLabel('Race answer').fill('from-browser');
    holdResponse = true;
    await dialog(page).getByRole('button', { name: '回答を送る' }).click();
    await expect.poll(() => held !== null).toBe(true);
    const delayed = held as unknown as HeldResponse;
    expect(delayed.packet.params.run_id).toBe(runId);
    expect(delayed.packet.params.answers).toEqual({ answer: 'from-browser' });
    expect(incoming.some(frame => JSON.stringify(frame).includes(delayed.packet.params.id))).toBe(true);
    await terminals.write('\x13', 0);
    await expect.poll(race).toEqual({ status: 0, value: { status: 'answered', answers: { answer: 'from-tui' } } });
    delayed.server.send(delayed.message);
    await expect.poll(() => incoming.find(frame => frame.id === delayed.packet.id)).toMatchObject({
      id: delayed.packet.id, error: { code: 'not_found' },
    });
    await expect(dialog(page)).not.toBeVisible();
    for (const index of [0, 1]) await expect.poll(() => terminals.screen(index)).not.toContain('RACE_QUESTION');
    const afterRace = await launch(page, soda, { title: 'AFTER_RACE', questions: [
      { id: 'answer', type: 'text', label: 'Next answer', required: true, default: 'fresh' },
    ] });
    await expect(dialog(page).getByRole('heading', { name: 'AFTER_RACE' })).toBeVisible();
    for (const index of [0, 1]) {
      await terminals.wait('AFTER_RACE', index);
      const visible = await terminals.screen(index);
      expect(visible).toContain('fresh');
      expect(visible).not.toContain('from-tui');
      expect(visible).not.toContain('from-browser');
    }
    await dialog(page).getByRole('button', { name: '回答を送る' }).click();
    await expect.poll(afterRace).toEqual({ status: 0, value: { status: 'answered', answers: { answer: 'fresh' } } });
    await expect(dialog(page)).not.toBeVisible();
    for (const index of [0, 1]) await expect.poll(() => terminals.screen(index)).not.toContain('AFTER_RACE');

    await writeFile(join(soda.project, 'question.png'), png);
    await writeFile(join(soda.project, 'question.wav'), wav());
    await writeFile(join(soda.project, 'question.html'), '<h1>Artifact content</h1>');
    const fullForm = { title: 'FULL_ONLY_MEDIA', view: { file: 'question.html', title: 'Artifact' }, questions: [
      { id: 'pick', type: 'single', label: 'Picture', required: true, preview: 'inline', options: [
        { value: 'yes', label: 'Preview', image: './question.png', audio: './question.wav' },
      ] },
    ] };
    const full = await launch(page, soda, fullForm);
    await expect(dialog(page).getByRole('heading', { name: 'FULL_ONLY_MEDIA' })).toBeVisible();
    await expect.poll(() => dialog(page).getByRole('img', { name: 'Preview' }).evaluate(el => (el as HTMLImageElement).naturalWidth)).toBe(1);
    await expect(dialog(page).locator('audio[aria-label="Preview の音声"]')).toHaveAttribute('src', /^blob:/);
    await expect(dialog(page).frameLocator('iframe').getByRole('heading', { name: 'Artifact content' })).toBeVisible();
    for (const index of [0, 1]) { const visible = await terminals.screen(index); expect(visible).not.toContain('FULL_ONLY_MEDIA'); expect(visible).toContain(pane.slice(0, 8)); }
    await dialog(page).getByRole('radio', { name: 'Preview' }).check();
    await dialog(page).getByRole('button', { name: '回答を送る' }).click();
    await expect.poll(full).toEqual({ status: 0, value: { status: 'answered', answers: { pick: 'yes' } } });
    await expect(dialog(page)).not.toBeVisible();
    const cancelled = await launch(page, soda, { ...fullForm, title: 'FULL_MEDIA_CANCEL' });
    await expect(dialog(page).getByRole('heading', { name: 'FULL_MEDIA_CANCEL' })).toBeVisible();
    await expect.poll(() => dialog(page).getByRole('img', { name: 'Preview' }).evaluate(el => (el as HTMLImageElement).naturalWidth)).toBe(1);
    for (const index of [0, 1]) expect(await terminals.screen(index)).not.toContain('FULL_MEDIA_CANCEL');
    await dialog(page).getByRole('button', { name: '質問を取り消す' }).click();
    await expect.poll(cancelled).toEqual({ status: 0, value: { status: 'cancelled', reason: 'screen_cancelled' } });
  } finally { await terminals.close(); }
});
