import { expect, test, type Locator, type Page, type Route, type WebSocketRoute } from '@playwright/test';
import { spawn } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { binary, root } from './harness';
import { OPERATOR_LAUNCH, OPERATOR_LIST, type OperatorLocation } from '../src/machine-operator';

interface Ready {
  url: string; token: string; machine: string; workspace: string; request: string; marker: string; root: string;
}

async function exerciseReceiptCapacity(page: Page, panel: Locator, workspace: string): Promise<void> {
  const id = (index: number) => `71000000-7000-4000-8000-${String(index + 1).padStart(12, '0')}`;
  let replacement = false;
  const list = (route: Route) => {
    const rows = replacement ? [0, 100] : Array.from({ length: 100 }, (_, index) => index);
    const after = route.request().postDataJSON().after_request_id as string | undefined;
    const upcoming = rows.filter(index => !after || id(index) > after);
    const requests = upcoming.slice(0, 4).map(index => ({ request_id: id(index), workspace_id: workspace,
      pane_id: id(1000), instance_id: id(1001), kind: 'codex', task_file: `task-${index}.md`,
      extension: 'history fixture', state: 'pending', failure: null }));
    return route.fulfill({ json: { requests, next_after_request_id: upcoming.length > 4 ? requests[3].request_id : null } });
  };
  const launch = (route: Route) => {
    const { operation_id, request_id } = route.request().postDataJSON();
    const state = request_id === id(0) ? { state: 'unknown' } : { state: 'failed', failure: 'engine_unavailable' };
    return route.fulfill({ status: 202, json: { operation_id, request_id, ...state } });
  };
  const row = (index: number) => panel.locator(`[data-operator-request="${id(index)}"]`);
  await page.route(`**${OPERATOR_LIST}`, list);
  await page.route(`**${OPERATOR_LAUNCH}`, launch);
  try {
    await panel.getByRole('button', { name: '一覧を更新' }).click();
    for (let index = 0; index < 100; index++) {
      if (index > 0 && index % 4 === 0) await panel.getByRole('button', { name: '続きの依頼' }).click();
      await row(index).getByRole('button', { name: 'このPCで起動' }).click();
      await expect(row(index).getByRole('status')).toHaveText(index === 0
        ? /起動結果を確認できませんでした/ : /指定のCLIを起動できません/);
    }
    replacement = true;
    await panel.getByRole('button', { name: '一覧を更新' }).click();
    const next = row(100).getByRole('button', { name: 'このPCで起動' });
    await expect(next).toBeEnabled();
    await next.click();
    await expect(row(100).getByRole('status')).toHaveText(/指定のCLIを起動できません/);
    await expect(row(0).getByRole('status')).toHaveText(/起動結果を確認できませんでした/);
    await expect(row(0).getByRole('button', { name: 'このPCで起動' })).toHaveCount(0);
  } finally {
    await page.unroute(`**${OPERATOR_LIST}`, list);
    await page.unroute(`**${OPERATOR_LAUNCH}`, launch);
  }
}

test('Chromium approves an SDK request on this PC once and opens the reported local pane', async ({ page }) => {
  const sdk = process.env.SODA_OPERATOR_RUST_EXAMPLE;
  const node = process.env.SODA_OPERATOR_NODE;
  if (!sdk || !node) throw new Error('isolated machine operator SDK binary paths are required');
  const fixture = spawn('/usr/bin/python3', [join(root, 'scripts/machine_operator_web_fixture.py'), binary, sdk, node], {
    cwd: root, env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', PYTHONDONTWRITEBYTECODE: '1',
      SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  const reader = createInterface({ input: fixture.stdout });
  const exited = new Promise<number | null>(resolve => {
    fixture.once('exit', resolve);
    fixture.once('error', () => resolve(null));
  });
  let diagnostics = '';
  fixture.stderr.on('data', data => { if (diagnostics.length < 8192) diagnostics += String(data).slice(0, 8192 - diagnostics.length); });
  fixture.stdin.on('error', () => {});
  try {
    const ready = await new Promise<Ready>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`isolated A/B startup timed out: ${diagnostics}`)), 40_000);
      reader.once('line', line => {
        clearTimeout(timer);
        try { resolve(JSON.parse(line) as Ready); } catch { reject(new Error('invalid isolated A/B ready event')); }
      });
      void exited.then(() => { clearTimeout(timer); reject(new Error(`isolated A/B closed before ready: ${diagnostics}`)); });
    });
    let rootSocket: WebSocketRoute | undefined;
    const rootScreens: string[] = [];
    await page.routeWebSocket('**/api/v1/ws', route => {
      const server = route.connectToServer();
      rootSocket = route;
      server.onMessage(message => {
        if (typeof message === 'string') {
          const packet = JSON.parse(message);
          if (packet.event === 'welcome') rootScreens.push(packet.connection_id);
        }
        route.send(message);
      });
    });
    const approvals: { operation: string; selection: string; screen: string; path: string }[] = [];
    const queried: string[] = [];
    let dropped = false;
    await page.route(`**${OPERATOR_LAUNCH}`, async route => {
      const request = route.request();
      const body = request.postDataJSON();
      if (body.action === 'launch') {
        approvals.push({ operation: body.operation_id, selection: body.workspace_id,
          screen: request.headers()['soda-connection-id'], path: new URL(request.url()).pathname });
        if (!dropped) {
          dropped = true;
          const accepted = await route.fetch({ maxRetries: 0 });
          expect(accepted.status()).toBe(202);
          await route.abort('failed');
          return;
        }
      } else if (body.action === 'status') queried.push(body.operation_id);
      await route.continue();
    });

    await page.goto(ready.url);
    await page.getByLabel('ログイントークン').fill(ready.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    const pickerButton = page.locator('[data-machine-picker]');
    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    const opener = page.getByRole('button', { name: '担当依頼', exact: true });
    await expect(pickerButton).toBeEnabled();
    await expect(opener).toHaveCount(0);
    await pickerButton.click();
    await picker.getByLabel('接続先', { exact: true }).selectOption(ready.machine);
    await picker.getByLabel('ワークスペース', { exact: true }).selectOption(ready.workspace);
    await picker.getByRole('button', { name: '切り替える', exact: true }).click();
    await expect(opener).toBeEnabled();
    const screen = rootScreens.at(-1)!;
    const panel = page.getByRole('dialog', { name: /担当依頼/ });
    const rows = panel.locator('[data-operator-request]');
    const firstPage = page.waitForRequest(request => new URL(request.url()).pathname === OPERATOR_LIST);
    await opener.click();
    const list = await firstPage;
    expect(list.postDataJSON()).toMatchObject({ workspace_id: ready.workspace });
    await expect(rows).toHaveCount(4);
    await panel.getByRole('button', { name: '続きの依頼' }).click();
    await expect(rows).toHaveCount(5);
    await exerciseReceiptCapacity(page, panel, ready.workspace);

    await rootSocket!.close({ code: 1013, reason: 'isolated lost A screen' });
    await expect(panel).toBeHidden();
    await expect(opener).toBeEnabled();
    expect(rootScreens.at(-1)).not.toBe(screen);
    expect(approvals).toHaveLength(0);
    await opener.click();
    await expect(rows).toHaveCount(4);
    const desired = panel.locator(`[data-operator-request="${ready.request}"]`);
    if (!await desired.count()) await panel.getByRole('button', { name: '続きの依頼' }).click();
    await expect(desired.getByText('task.md')).toBeVisible();

    const receipt = page.waitForResponse(async response => {
      if (new URL(response.url()).pathname !== OPERATOR_LAUNCH || response.status() !== 200) return false;
      if (response.request().postDataJSON().action !== 'status') return false;
      return (await response.json()).state === 'launched';
    });
    const launch = desired.getByRole('button', { name: 'このPCで起動' });
    await expect(launch).toBeEnabled();
    await launch.evaluate(button => { (button as HTMLButtonElement).click(); (button as HTMLButtonElement).click(); });
    await expect(desired.getByText('このPCで起動しました。')).toBeVisible();
    const location = (await (await receipt).json()).location as OperatorLocation;
    expect(approvals).toHaveLength(1);
    expect(approvals[0]).toMatchObject({ selection: ready.workspace, screen: rootScreens.at(-1), path: OPERATOR_LAUNCH });
    expect(queried.length).toBeGreaterThan(0);
    expect(queried.every(operation => operation === approvals[0].operation)).toBe(true);
    await expect.poll(async () => {
      try { return (await readFile(ready.marker, 'utf8')).trim().split('\n').map(line => JSON.parse(line)); }
      catch { return []; }
    }).toEqual([expect.objectContaining({ pane: location.pane_id, run: location.run_id, argv: 1, terminal: true })]);

    // Give A a different saved focus before reopening the browser view. The visible
    // selected pane must come from the approved receipt, not A's default focus.
    const distraction = await page.request.post(ready.url + '/api/v1/workspaces', { data: { cwd: ready.root, shell: '/bin/sh' } });
    expect(distraction.status()).toBe(201);
    await desired.getByRole('button', { name: 'このPCのペインを開く' }).click();
    await expect(pickerButton).toHaveText(/このPC/);
    await expect(page.locator(`[data-agent-opener][data-pane-id="${location.pane_id}"]`)).toBeVisible();
    await expect(opener).toHaveCount(0);
  } finally {
    reader.close();
    fixture.stdin.end();
    const stopped = await Promise.race([exited, new Promise<null>(resolve => {
      const timeout = setTimeout(() => { fixture.kill('SIGTERM'); resolve(null); }, 16_000);
      timeout.unref();
      void exited.then(() => clearTimeout(timeout));
    })]);
    expect(stopped, diagnostics).toBe(0);
  }
});
