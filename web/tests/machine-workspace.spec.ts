import { test, expect, type WebSocketRoute } from '@playwright/test';
import { spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { binary, input, output, root } from './harness';

interface Ready {
  url: string;
  token: string;
  machine: string;
  pane: string;
  workspace: string;
  stateDir: string;
  remoteProject: string;
  localProject: string;
  otherPane: string;
  otherWorkspace: string;
}

interface DelayState {
  hold: boolean;
  digestCount: number;
  releaseDigest?: () => void;
  digestFinished: boolean;
  delayedSockets: (() => void)[];
}
type FixturePage = typeof globalThis & { fixtureDelay: DelayState };

test('the served Vue workspace sends terminal input through the selected machine scope', async ({ page }) => {
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_web_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  const diagnostics: Buffer[] = [];
  let diagnosticBytes = 0;
  child.stderr.on('data', (chunk: Buffer) => {
    const available = 16_384 - diagnosticBytes;
    if (available > 0) {
      const part = chunk.subarray(0, available);
      diagnostics.push(part);
      diagnosticBytes += part.length;
    }
  });
  child.stdin.on('error', () => {});
  const reader = createInterface({ input: child.stdout });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  let failed = false;
  try {
    const ready = await new Promise<Ready>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('private A/B browser fixture did not start')), 30_000);
      reader.once('line', line => {
        clearTimeout(timer);
        try { resolve(JSON.parse(line) as Ready); } catch { reject(new Error('invalid private fixture ready event')); }
      });
      void exited.then(() => {
        clearTimeout(timer);
        reject(new Error('private A/B browser fixture exited before ready'));
      });
    });
    for (const asset of ['app.js', 'app.css']) {
      const [response, expected] = await Promise.all([
        fetch(ready.url + '/assets/' + asset, { signal: AbortSignal.timeout(8000) }),
        readFile(join(root, 'web/dist/assets', asset)),
      ]);
      expect(response.ok).toBe(true);
      expect(Buffer.from(await response.arrayBuffer()).equals(expected)).toBe(true);
    }
    const sockets: { path: string; physical: string | null; input: Buffer[]; limitMethods: string[] }[] = [];
    await page.addInitScript(() => {
      const delay: DelayState = {
        hold: false, digestCount: 0, digestFinished: false, delayedSockets: [],
      };
      (globalThis as FixturePage).fixtureDelay = delay;
      const originalDigest = crypto.subtle.digest.bind(crypto.subtle);
      Object.defineProperty(crypto.subtle, 'digest', {
        value: async (algorithm: AlgorithmIdentifier, input: BufferSource) => {
          const isHeld = delay.hold && new TextDecoder().decode(input).includes('Content from server B.') &&
            ++delay.digestCount === 2;
          if (isHeld) await new Promise<void>(resolve => { delay.releaseDigest = resolve; });
          const result = await originalDigest(algorithm, input);
          if (isHeld) delay.digestFinished = true;
          return result;
        },
      });
      for (const name of ['onclose', 'onerror']) {
        const property = Object.getOwnPropertyDescriptor(WebSocket.prototype, name)!;
        Object.defineProperty(WebSocket.prototype, name, {
          ...property,
          set(this: WebSocket, listener: ((event: Event) => void) | null) {
            if (!listener || !this.url.includes('/api/v1/machine-channels/')) {
              property.set!.call(this, listener);
              return;
            }
            property.set!.call(this, (event: Event) => {
              if (delay.hold) delay.delayedSockets.push(() => listener.call(this, event));
              else listener.call(this, event);
            });
          },
        });
      }
    });
    let localWire: WebSocketRoute | undefined;
    let connections = 0, machineSubscriptions = 0;
    let retiredFork: { operation_id: string; workspace_id: string; pane_id: string; run_id: string; notice: 'waiting' | 'skipped' } | undefined;
    let forkNoticeReads = 0;
    let releaseMachineRetry: (() => void) | undefined;
    const limitRegistrations = new Map<WebSocketRoute, string>();
    await page.routeWebSocket('**/api/v1/ws', route => {
      localWire = route;
      connections++;
      const server = route.connectToServer();
      let limitRequest: number | undefined;
      route.onMessage(message => {
        const packet = JSON.parse(String(message));
        if (retiredFork && typeof packet.method === 'string' && packet.method.startsWith('agent_fork_')) {
          const { operation_id, notice, ...child } = retiredFork;
          const git = { repo_root: ready.localProject, repo_name: 'local-project', suggested_branch: 'worktree/notice',
            dirty_count: 0, branch_exists: null, target_occupied: null, target_path: null, checkout_revision: null };
          const preview = { status: 'available', engine: 'claude', session_head: 'aabbcc11', preview_id: child.run_id };
          const target = `${ready.localProject}/browser-notice`;
          switch (packet.method) {
            case 'agent_fork_preview': route.send(JSON.stringify({ id: packet.id, result: preview })); return;
            case 'agent_fork_worktree_preview': {
              if (packet.params.branch) Object.assign(git, { branch_exists: false, target_occupied: false,
                target_path: target, checkout_revision: 'A'.repeat(43) });
              const { engine: _engine, ...worktreePreview } = preview;
              route.send(JSON.stringify({ id: packet.id, result: { ...worktreePreview, git, first_notice_available: packet.params.branch ? true : null } })); return;
            }
            case 'agent_fork_worktree_start':
              expect(packet.params.first_notice).toBe(true);
              route.send(JSON.stringify({ id: packet.id, result: { status: 'checkout_created', operation_id,
                worktree_path: target, fork: { status: 'launched', operation_id, child } } })); return;
            case 'agent_fork_status':
              route.send(JSON.stringify({ id: packet.id, result: { status: notice === 'waiting' ? 'ready' : 'detected', operation_id, child } })); return;
            case 'agent_fork_notice_status':
              forkNoticeReads++;
              route.send(JSON.stringify({ id: packet.id, result: { status: notice, operation_id, child,
                ...(notice === 'skipped' ? { reason: 'unsafe_path' } : {}) } })); return;
          }
        }
        if (packet.method === 'graph_limit_watch') limitRequest = packet.id;
        if (packet.method === 'machines_subscribe') {
          machineSubscriptions++;
          if (machineSubscriptions === 1) {
            route.send(JSON.stringify({ id: packet.id, error: { code: 'busy' } }));
            return;
          }
          if (machineSubscriptions === 2) {
            releaseMachineRetry = () => server.send(message);
            return;
          }
        }
        server.send(message);
      });
      server.onMessage(message => {
        const packet = JSON.parse(String(message));
        if (limitRequest !== undefined && packet.id === limitRequest && typeof packet.result?.subscription_id === 'string') {
          limitRegistrations.set(route, packet.result.subscription_id);
        }
        route.send(message);
      });
    });
    const requests: { path: string; connection: string | undefined }[] = [];
    page.on('request', request => {
      const path = new URL(request.url()).pathname;
      if (request.method() === 'POST') requests.push({ path, connection: request.headers()['soda-machine-connection-id'] });
    });
    page.on('websocket', websocket => {
      const url = new URL(websocket.url());
      const match = url.pathname.match(/^(\/api\/v1\/machine-channels\/[a-f0-9-]+\/ws)\/([a-f0-9-]{36})$/);
      const entry = { path: match?.[1] ?? url.pathname, physical: match?.[2] ?? null, input: [] as Buffer[], limitMethods: [] as string[] };
      sockets.push(entry);
      websocket.on('framesent', frame => {
        try {
          const value = JSON.parse(String(frame.payload));
          if (value.method === 'pane_input') entry.input.push(Buffer.from(value.params.data_base64, 'base64url'));
          if (typeof value.method === 'string' && value.method.startsWith('graph_limit_')) entry.limitMethods.push(value.method);
        } catch { /* all assertions use validated application frames */ }
      });
    });
    await page.goto(ready.url);
    await page.getByLabel('ログイントークン').fill(ready.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator('.connection')).toHaveText('接続済み');
    await expect(page.getByRole('heading', { name: 'local duplicate UUID fixture' })).toBeVisible();

    const pickerOpener = page.locator('[data-machine-picker]');
    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    const machines = picker.getByLabel('接続先', { exact: true });
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    const apply = picker.getByRole('button', { name: '切り替える', exact: true });
    await pickerOpener.press('Space');
    await expect(machines).toBeFocused();
    await expect(picker.getByText('接続先の一覧を取得できませんでした。')).toBeVisible();
    await expect.poll(() => typeof releaseMachineRetry).toBe('function');
    releaseMachineRetry!();
    await expect(machines.getByRole('option', { name: 'private native B' })).toBeEnabled();
    expect(machineSubscriptions).toBe(2);
    expect(connections).toBe(1);
    await page.keyboard.press('Shift+Tab');
    await expect(apply).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(machines).toBeFocused();
    await machines.evaluate(element => element.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true })));
    await page.keyboard.press('Escape');
    await expect(picker).toBeVisible();
    await machines.evaluate(element => element.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true })));
    await page.keyboard.press('Escape');
    await expect(picker).toHaveCount(0);
    await expect(pickerOpener).toBeFocused();

    await page.getByRole('button', { name: 'ファイル', exact: true }).click();
    const files = page.getByRole('dialog', { name: 'プロジェクトのファイル' });
    const editor = files.getByRole('textbox', { name: 'ファイル本文' });
    await files.getByRole('button', { name: 'ファイル: draft.txt' }).click();
    await editor.fill('private local draft');
    const fromFiles = files.getByRole('button', { name: '接続先を切り替える' });
    const chooseB = async () => {
      await fromFiles.click();
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(ready.machine);
      const workspaceOption = workspaces.locator(`option[value="${ready.workspace}"]`);
      await expect(workspaceOption).toHaveCount(1);
      const target = (await workspaceOption.textContent())!.trim();
      await workspaces.selectOption(ready.workspace);
      await apply.press('Enter');
      await expect(picker.getByRole('button', { name: '戻る', exact: true })).toBeFocused();
      await expect(picker.getByText('現在の画面の未保存の変更を破棄します。')).toBeVisible();
      await expect(picker.getByText(`移動先 private native B · ${target}`)).toBeVisible();
    };
    await chooseB();
    await page.keyboard.press('Enter');
    await expect(machines).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(editor).toHaveValue('private local draft');

    const siblingStatus = ready.url + `/api/v1/panes/${ready.otherPane}/status`;
    let releaseSelection!: () => void;
    const holdSelection = new Promise<void>(resolve => { releaseSelection = resolve; });
    let readingSibling = false;
    await page.route(siblingStatus, async route => {
      readingSibling = true;
      await holdSelection;
      await route.continue().catch(() => {});
    });
    try {
      await fromFiles.click();
      await workspaces.selectOption(ready.otherWorkspace);
      await apply.press('Enter');
      await picker.getByRole('button', { name: '未保存を破棄して切り替える' }).press('Enter');
      await expect.poll(() => readingSibling).toBe(true);
      expect(localWire).toBeDefined();
      await localWire!.close({ code: 1013, reason: 'isolated selection loss' });
      await expect(picker.getByRole('alert')).toHaveText('ワークスペースを開けませんでした。一覧を確認してください。');
    } finally {
      releaseSelection();
      await page.unroute(siblingStatus);
    }
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
    await expect(editor).toHaveValue('private local draft');
    await expect(files.getByText(`ワークスペース: local duplicate UUID fixture · プロジェクト: ${ready.localProject}`)).toBeVisible();
    await expect(page.locator('.workspace-group button').filter({ hasText: ready.pane.slice(0, 8) })).toHaveAttribute('aria-current', 'true');
    await expect(page.locator('.connection')).toHaveText('接続済み');

    await expect.poll(() => localWire && limitRegistrations.get(localWire)).toEqual(expect.any(String));
    const formerWire = localWire!, formerLimit = limitRegistrations.get(formerWire)!;
    await chooseB();
    await picker.getByRole('button', { name: '未保存を破棄して切り替える' }).press('Enter');
    await expect(page.locator('[data-machine-picker]')).toHaveText(/private native B/);
    await expect(page.locator('.connection')).toHaveText('接続済み');
    await expect(page.getByRole('heading', { name: 'local duplicate UUID fixture' })).toHaveCount(0);
    await expect(page.locator(`.pane-surface[data-pane-id="${ready.pane}"]`)).toBeVisible();
    await expect(page.getByRole('button', { name: '拡張機能', exact: true })).toHaveCount(0);
    const terminal = input(page);
    await terminal.click();
    await terminal.pressSequentially("printf 'REMOTE_%s\\n' 'WORKSPACE'", { delay: 5 });
    await terminal.press('Enter');
    await expect(output(page)).toContainText('REMOTE_WORKSPACE');
    expect(sockets.filter(socket => socket.path === '/api/v1/ws').flatMap(socket => socket.input)).toHaveLength(0);
    const scoped = sockets.filter(socket => /^\/api\/v1\/machine-channels\/[a-f0-9-]+\/ws$/.test(socket.path));
    expect(scoped).toHaveLength(1);
    expect(scoped[0]!.physical).toMatch(/^[a-f0-9-]{36}$/);
    expect(Buffer.concat(scoped[0]!.input).toString()).toContain('REMOTE_%s');
    expect(scoped[0]!.limitMethods).toEqual([]);
    await expect.poll(() => localWire !== formerWire && localWire && limitRegistrations.get(localWire)).toEqual(expect.any(String));
    const monitor = localWire!, currentLimit = limitRegistrations.get(monitor)!;
    expect(currentLimit).not.toBe(formerLimit);
    const currentLine = randomUUID(), oldLine = randomUUID();
    monitor.send(JSON.stringify({ event: 'graph_limit_reached', subscription_id: formerLimit, link_id: oldLine, limit: 10 }));
    monitor.send(JSON.stringify({ event: 'graph_limit_reached', subscription_id: currentLimit, link_id: currentLine, limit: 1 }));
    const toast = page.locator('[data-graph-limit-notice]');
    await expect(toast).toHaveAttribute('data-graph-limit-notice', currentLine);
    await expect(toast).toHaveText('連携の線（' + currentLine.slice(0, 8) + '）が上限の 1 回に達したので止めました。');
    await expect(terminal).toBeFocused();
    const prefix = scoped[0]!.path.slice(0, -3);
    const mark = requests.length;
    await page.getByRole('button', { name: 'ファイル', exact: true }).click();
    await files.getByRole('button', { name: 'ファイル: draft.txt' }).click();
    await expect(editor).toHaveAttribute('readonly', '');
    await expect(editor).toHaveValue('shared-name file from B\nremote comparison text\n');
    await expect(files.getByText('このファイルは読取専用です。')).toBeVisible();
    await expect(files.getByRole('button', { name: '保存', exact: true })).toHaveCount(0);
    await editor.press('Control+s');
    await editor.pressSequentially('cannot change B');
    await expect(editor).toHaveValue('shared-name file from B\nremote comparison text\n');
    await files.getByLabel('検索方法').selectOption('text');
    await files.getByLabel('検索語').fill('remote comparison');
    await files.getByRole('button', { name: '検索', exact: true }).press('Enter');
    await expect(files.getByRole('button', { name: 'draft.txt:2' })).toBeVisible();
    await files.getByRole('button', { name: 'draft.txt:2' }).click();
    await expect.poll(() => editor.evaluate(element => (element as HTMLTextAreaElement).selectionStart)).toBe(24);
    await files.getByRole('button', { name: '閉じる', exact: true }).click();
    await expect(page.locator('[data-files-opener]')).toBeFocused();

    await page.getByRole('button', { name: '規約・スキル', exact: true }).click();
    const work = page.getByRole('dialog', { name: '規約・スキルの参照' });
    await work.getByRole('button', { name: /remote-bridge/ }).click();
    await expect(work.getByLabel('参照本文')).toHaveValue(/Content from server B/);
    await work.getByRole('button', { name: '閉じる', exact: true }).click();
    await expect(page.locator('[data-work-opener]')).toBeFocused();
    await page.getByRole('button', { name: '担当情報', exact: true }).click();
    const agent = page.getByRole('dialog', { name: '担当情報' });
    await expect(agent.getByLabel('確認結果')).toBeVisible();
    await expect(agent.getByLabel('確認結果')).toHaveAttribute('readonly', '');
    await expect(agent.getByText(new RegExp(ready.pane))).toBeVisible();
    await agent.getByRole('button', { name: '閉じる', exact: true }).click();

    const toolRequests = requests.slice(mark).filter(request => /\/api\/v1\/(files|work|agents)\//.test(request.path));
    expect(new Set(toolRequests.map(request => request.path.slice(prefix.length)))).toEqual(new Set([
      '/api/v1/files/scope', '/api/v1/files/list', '/api/v1/files/read', '/api/v1/files/search',
      '/api/v1/work/inspect', '/api/v1/work/read', '/api/v1/agents/observe',
    ]));
    expect(toolRequests.every(request => request.path.startsWith(prefix) && request.connection === scoped[0]!.physical)).toBe(true);

    const host = await page.locator('.terminal-host').elementHandle();
    expect(host).not.toBeNull();
    let releaseOpening!: () => void;
    const holdOpening = new Promise<void>(resolve => { releaseOpening = resolve; });
    const openScope = ready.url + '/api/v1/machines/open';
    await page.route(openScope, async route => { await holdOpening; await route.continue().catch(() => {}); });
    try {
      await page.evaluate(() => { (globalThis as FixturePage).fixtureDelay.hold = true; });
      await page.getByRole('button', { name: '規約・スキル', exact: true }).click();
      await work.getByRole('button', { name: /remote-bridge/ }).click();
      await expect.poll(() => page.evaluate(() => typeof (globalThis as FixturePage).fixtureDelay.releaseDigest)).toBe('function');
      child.stdin.write('disconnect\n');
      await expect(page.locator('button').filter({ hasText: /^このPCへ戻る$/ })).toBeVisible({ timeout: 18000 });
      await page.evaluate(() => (globalThis as FixturePage).fixtureDelay.releaseDigest?.());
      await expect.poll(() => page.evaluate(() => (globalThis as FixturePage).fixtureDelay.digestFinished)).toBe(true);
      await page.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => resolve())));
      await expect(work.getByLabel('参照本文')).toHaveCount(0);
      await work.getByRole('button', { name: '閉じる', exact: true }).click();
    } finally {
      releaseOpening();
      await page.unroute(openScope);
      await page.evaluate(() => {
        const state = (globalThis as FixturePage).fixtureDelay;
        state.releaseDigest?.();
        state.hold = false;
        for (const socketEvent of state.delayedSockets.splice(0)) socketEvent();
      });
    }
    await expect.poll(() => sockets.filter(socket => socket.path === scoped[0]!.path).length,
      { timeout: 18_000 }).toBeGreaterThan(1);
    await expect(page.locator('.connection')).toHaveText('接続済み');
    const resumed = sockets.filter(socket => socket.path === scoped[0]!.path).at(-1)!;
    expect(resumed.physical).toMatch(/^[a-f0-9-]{36}$/);
    expect(resumed.physical).not.toBe(scoped[0]!.physical);
    const staleUpgrade = await page.request.get(ready.url + scoped[0]!.path + '/' + scoped[0]!.physical, {
      headers: {
        Origin: ready.url, Connection: 'Upgrade', Upgrade: 'websocket',
        'Sec-WebSocket-Version': '13', 'Sec-WebSocket-Key': 'MDEyMzQ1Njc4OWFiY2RlZg==', 'Sec-WebSocket-Protocol': 'soda.v1',
      },
      timeout: 4000,
    });
    expect(staleUpgrade.status()).toBe(409);
    expect(await staleUpgrade.json()).toEqual({ error: { code: 'machine_changed' } });
    await expect.poll(() => page.evaluate(element => document.querySelector('.terminal-host') === element, host)).toBe(true);
    await expect(input(page)).toHaveAttribute('tabindex', '0');
    await input(page).click();
    await input(page).pressSequentially("printf 'RESUMED_%s\\n' 'TERMINAL'", { delay: 5 });
    await input(page).press('Enter');
    await expect(output(page)).toContainText('RESUMED_TERMINAL');

    const resizeMark = requests.length;
    const resized = page.waitForResponse(response =>
      new URL(response.url()).pathname === prefix + `/api/v1/panes/${ready.pane}/resize`);
    await page.setViewportSize({ width: 1080, height: 720 });
    await expect.poll(() => requests.slice(resizeMark).some(request =>
      request.path === prefix + `/api/v1/panes/${ready.pane}/resize` && request.connection === resumed.physical)).toBe(true);
    expect(await (await resized).json()).toEqual({ resized: true });
    await page.setViewportSize({ width: 1280, height: 820 });
    await page.getByRole('button', { name: '＋ 新規作成', exact: true }).click();
    const create = page.getByRole('dialog', { name: 'ワークスペースを作成' });
    const creationPath = ready.url + prefix + '/api/v1/workspaces';
    const uncertainNotice = '操作結果を確認できませんでした。一覧や出力を確認してください。自動では再送していません。';
    const relayFailures = [
      { status: 503, body: { error: { code: 'machine_unavailable' } }, note: '接続できませんでした。' },
      { status: 502, body: { error: { code: 'machine_outcome_unknown' } }, note: uncertainNotice },
      { status: 409, body: { error: { code: 'machine_outcome_unknown' } }, note: uncertainNotice },
      { status: 201, body: {}, note: uncertainNotice },
    ];
    let failureRequests = 0;
    await page.route(creationPath, route => {
      const failure = relayFailures[failureRequests++];
      if (!failure) throw new Error('workspace mutation was retried automatically');
      return route.fulfill({ status: failure.status, json: failure.body });
    });
    try {
      for (const failure of relayFailures) {
        await create.getByLabel('作業フォルダ（絶対パス）').fill(ready.remoteProject);
        await create.getByRole('button', { name: '作成して起動' }).click();
        await expect(create.getByRole('alert')).toHaveText(failure.note);
      }
      expect(failureRequests).toBe(relayFailures.length);
    } finally {
      await page.unroute(creationPath);
    }
    await create.getByRole('button', { name: '取り消し', exact: true }).click();
    await page.getByRole('button', { name: '＋ 新規作成', exact: true }).click();
    await create.getByLabel('作業フォルダ（絶対パス）').fill(ready.remoteProject);
    const created = page.waitForResponse(response => new URL(response.url()).pathname === prefix + '/api/v1/workspaces');
    await create.getByRole('button', { name: '作成して起動' }).click();
    const createdResponse = await created;
    expect(createdResponse.status()).toBe(201);
    const newPane = (await createdResponse.json()).pane_id;
    await expect(page.locator(`.pane-surface[data-pane-id="${newPane}"]`)).toBeVisible();
    const createdGroup = page.locator('.workspace-group').filter({ has: page.getByRole('heading', { name: ready.remoteProject }) });
    await expect(createdGroup.getByRole('button')).toHaveAttribute('aria-current', 'true');
    await page.getByRole('button', { name: '停止', exact: true }).click();
    const stop = page.getByRole('dialog', { name: '端末を停止しますか？' });
    const stopped = page.waitForResponse(response => new URL(response.url()).pathname === prefix + `/api/v1/panes/${newPane}/stop`);
    await stop.getByRole('button', { name: '停止する', exact: true }).click();
    expect(await (await stopped).json()).toMatchObject({ stopped: true, exit: {
      leader_reaped: true, io_drained: true, timed_out: false, group_signal_error: false,
    } });
    await expect(stop).toBeHidden();
    await page.getByRole('button', { name: '起動', exact: true }).click();
    await expect(page.getByRole('button', { name: '停止', exact: true })).toBeEnabled();
    await page.getByRole('button', { name: 'ファイル', exact: true }).click();
    await expect(files.getByText('接続先のワークスペースにプロジェクトフォルダが設定されていません。')).toBeVisible();
    await expect(files.getByText(/「アプリ\/ビュー」/)).toHaveCount(0);
    await files.getByRole('button', { name: '閉じる', exact: true }).click();
    await page.locator('.workspace-group button').filter({ hasText: ready.pane.slice(0, 8) }).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${ready.pane}"]`)).toBeVisible();

    const oldPeer = await page.locator('.workspace-main').elementHandle();
    expect(oldPeer).not.toBeNull();
    const beforePeerLoss = sockets.filter(socket => socket.path === scoped[0]!.path).length;
    child.stdin.write('restart-peer\n');
    const returnA = page.getByRole('button', { name: 'このPCへ戻る', exact: true });
    await expect(returnA).toBeVisible({ timeout: 18000 });
    await expect(pickerOpener).toHaveText(/private native B/);
    await expect(input(page).and(page.locator('[tabindex="0"]'))).toHaveCount(0);
    await expect.poll(() => page.evaluate(element => document.querySelector('.workspace-main') === element, oldPeer)).toBe(true);
    await pickerOpener.click();
    await expect(machines.locator(`option[value="${ready.machine}"]`)).toBeEnabled({ timeout: 24000 });
    await expect(workspaces).toHaveValue('');
    await expect(workspaces.locator(`option[value="${ready.workspace}"]`)).toHaveCount(0);
    await expect(apply).toBeEnabled();
    expect(sockets.filter(socket => socket.path === scoped[0]!.path)).toHaveLength(beforePeerLoss);
    await apply.press('Enter');
    await expect(page.locator('.connection')).toHaveText('接続済み');
    await expect.poll(() => sockets.some(socket => socket.path !== scoped[0]!.path && socket.path.startsWith('/api/v1/machine-channels/'))).toBe(true);
    await expect(page.getByRole('heading', { name: 'local duplicate UUID fixture' })).toHaveCount(0);
    expect(await page.evaluate(element => document.querySelector('.workspace-main') === element, oldPeer)).toBe(false);
    await createdGroup.getByRole('button').click();
    await expect(page.getByRole('button', { name: 'タブを閉じる', exact: true })).toBeEnabled();
    await page.locator('.workspace-group button').filter({ hasText: ready.otherPane.slice(0, 8) }).click();
    await expect(page.getByText('アプリや追加ビューを含むため、閉じる操作は接続先の操舵室で行ってください。')).toBeVisible();
    await expect(page.getByRole('button', { name: 'タブを閉じる', exact: true })).toBeDisabled();
    await expect(page.getByRole('button', { name: 'ペインを閉じる', exact: true })).toBeDisabled();
    await expect(page.locator('.app-view-host')).toHaveCount(0);

    await page.locator('[data-machine-picker]').click();
    await page.getByLabel('接続先', { exact: true }).selectOption('');
    await page.getByRole('button', { name: '切り替える', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'local duplicate UUID fixture' })).toBeVisible();

    const saveRequests: string[] = [];
    await page.route('**/api/v1/files/save', async route => {
      const { document_id: id } = route.request().postDataJSON();
      saveRequests.push(id);
      const accepted = await route.fetch({ maxRetries: 0 });
      expect(accepted.status()).toBe(200);
      // The server receives the actual request. Only the response is lost to the browser.
      await route.abort('connectionreset');
    });
    await expect(page.locator('.connection')).toHaveText('接続済み');
    await page.getByRole('button', { name: 'ファイル', exact: true }).click();
    await files.getByRole('button', { name: 'ファイル: receipt.txt' }).click();
    await editor.fill('private receipt intentionally saved');
    await files.getByRole('button', { name: '保存', exact: true }).click();
    await expect(files.getByRole('status').filter({ hasText: '結果不明' })).toBeVisible();
    await files.getByRole('button', { name: '閉じる', exact: true }).click();
    await files.getByRole('button', { name: '確認して続行' }).click();
    await expect(files).toHaveCount(0);

    const sibling = page.locator('.workspace-group').filter({ has: page.getByRole('heading', { name: 'local sibling fixture' }) });
    await sibling.getByRole('button').click();
    await expect(picker.getByRole('button', { name: '戻る', exact: true })).toBeFocused();
    await expect(picker.getByText('確認できていない操作は、元の接続先と操作IDを保持します。')).toBeVisible();
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
    await expect(sibling.getByRole('button')).not.toHaveAttribute('aria-current', 'true');

    // Control which fork result finishes first. The PC transition still
    // replaces the live WorkspaceSession over the real OpenSSH fixture.
    const startForkBeforeSwitch = async (notice: 'waiting' | 'skipped') => {
      await expect(page.locator('.connection')).toHaveText('接続済み');
      const startLocalPane = page.locator('.terminal-toolbar').getByRole('button', { name: '起動', exact: true });
      const stopLocalPane = page.locator('.terminal-toolbar').getByRole('button', { name: '停止', exact: true });
      await expect(startLocalPane.or(stopLocalPane)).toBeEnabled();
      if (await startLocalPane.count() !== 0) await startLocalPane.click();
      const before = forkNoticeReads;
      retiredFork = { operation_id: randomUUID(), workspace_id: randomUUID(), pane_id: randomUUID(), run_id: randomUUID(), notice };
      const fork = page.getByRole('dialog', { name: '会話を分岐', exact: true });
      await page.locator('[data-fork-opener]').click();
      await expect(fork.locator('[data-fork-stage]')).toHaveAttribute('data-fork-stage', 'available');
      await fork.getByRole('radio', { name: '新しいworktree' }).check();
      await expect(fork.locator('[data-fork-stage]')).toHaveAttribute('data-fork-stage', 'worktree_available');
      await fork.getByRole('checkbox', { name: /^最初の知らせを送る/ }).check();
      await fork.locator('[data-fork-confirm]').click();
      await expect(fork.locator('[data-fork-stage]')).toHaveAttribute('data-fork-stage', notice === 'waiting' ? 'ready' : 'detected');
      await expect(fork.locator('[data-fork-notice]')).toHaveAttribute('data-fork-notice', notice);
      await expect.poll(() => forkNoticeReads).toBeGreaterThan(before);
      await fork.getByRole('button', { name: '閉じる', exact: true }).click();
    };
    const dismissForkResult = async (text: string) => {
      const result = page.locator('.notice').filter({ hasText: text });
      await expect(result).toHaveCount(1);
      await result.getByRole('button', { name: 'メッセージを閉じる' }).click();
      await expect(result).toHaveCount(0);
      retiredFork = undefined;
    };
    await startForkBeforeSwitch('waiting');

    await pickerOpener.click();
    await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
    await machines.selectOption(ready.machine);
    await apply.press('Enter');
    await picker.getByRole('button', { name: '結果確認を保留して切り替える' }).press('Enter');
    await expect(pickerOpener).toHaveText(/private native B/);
    await dismissForkResult('このPCで最初の知らせの状態を確認できませんでした。');
    await pickerOpener.click();
    await picker.getByText('確認を保留した操作', { exact: true }).click();
    expect(saveRequests).toHaveLength(1);
    await expect(picker.getByText(`このPC · ${saveRequests[0]}`, { exact: true })).toBeVisible();
    await expect(picker.getByText('private receipt intentionally saved')).toHaveCount(0);
    await expect(picker.getByText('receipt.txt')).toHaveCount(0);
    await picker.getByRole('button', { name: '閉じる', exact: true }).press('Enter');

    const managementOpener = page.locator('[data-machine-manager]');
    const manager = page.getByRole('dialog', { name: '接続先の管理' });
    const commands: { change: { kind: string }; operation_id: string }[] = [];
    await page.route('**/api/v1/machines/change', async route => {
      const intent = route.request().postDataJSON();
      commands.push(intent);
      if (intent.change.kind !== 'add') { await route.continue(); return; }
      const accepted = await route.fetch({ maxRetries: 0 });
      expect(accepted.status()).toBe(202);
      await route.abort('connectionreset');
    });
    await managementOpener.press('Space');
    await expect(manager.getByRole('heading', { name: '接続先の管理' })).toBeFocused();
    const beforeManagerInput = sockets.reduce((count, socket) => count + socket.input.length, 0);
    await manager.hover();
    await page.mouse.wheel(0, 180);
    await expect(manager.getByRole('heading', { name: '接続先の管理' })).toBeFocused();
    const added = manager.getByRole('button', { name: '接続先を追加' });
    await expect(added).toBeEnabled();
    await page.keyboard.press('Shift+Tab');
    await expect(manager.getByRole('button', { name: '削除', exact: true })).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(manager.getByRole('button', { name: '閉じる', exact: true })).toBeFocused();
    await added.press('Space');
    const name = manager.getByLabel('接続先の名前');
    await expect(name).toBeFocused();
    await name.pressSequentially('private managed B');
    await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: ready.url });
    await page.evaluate(() => navigator.clipboard.writeText('fixture-alt'));
    const sshTarget = manager.getByLabel('SSHの接続先');
    await sshTarget.press('Control+v');
    await expect(sshTarget).toHaveValue('fixture-alt');
    await manager.getByLabel('接続先の状態フォルダ').fill(ready.stateDir);
    await name.evaluate(element => element.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true })));
    await name.press('Escape');
    await expect(name).toBeVisible();
    await name.evaluate(element => element.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true })));
    const preview = manager.getByRole('button', { name: '確認へ進む' });
    await preview.press('Enter');
    const back = manager.getByRole('button', { name: '戻る', exact: true });
    await expect(back).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(name).toBeFocused();
    expect(commands).toHaveLength(0);
    await preview.press('Enter');
    await manager.getByRole('button', { name: '接続して登録' }).press('Enter');
    const results = manager.getByRole('region', { name: '接続先の操作結果' });
    await expect(results.getByRole('status').filter({ hasText: '結果不明' })).toBeVisible();
    await expect(results.getByText(commands[0]!.operation_id, { exact: true })).toBeVisible();
    await manager.getByRole('button', { name: '閉じる', exact: true }).click();
    await expect(managementOpener).toBeFocused();
    await managementOpener.press('Space');
    await expect(results.getByText(commands[0]!.operation_id, { exact: true })).toBeVisible();
    const refresh = results.getByRole('button', { name: '状態を確認', exact: true });
    await expect.poll(async () => {
      const status = await results.getByRole('status').textContent();
      if (status !== '完了' && await refresh.isEnabled()) await refresh.click();
      return status;
    }).toBe('完了');
    await expect(manager.getByRole('heading', { name: 'private managed B' })).toBeVisible();
    expect(commands.map(entry => entry.change.kind)).toEqual(['add']);
    expect(sockets.reduce((count, socket) => count + socket.input.length, 0)).toBe(beforeManagerInput);

    await manager.getByRole('group', { name: 'private native B の操作' }).getByRole('button', { name: '名前を変更' }).click();
    await name.fill('must never be saved');
    await preview.press('Enter');
    await expect(back).toBeFocused();
    const catalogResponse = await page.request.get(ready.url + '/api/v1/machines');
    expect(catalogResponse.ok()).toBe(true);
    const current = await catalogResponse.json();
    const managed = current.machines.find((value: { label: string }) => value.label === 'private managed B');
    const otherActor = await page.request.post(ready.url + '/api/v1/machines/change', {
      headers: { Origin: ready.url },
      data: {
        runtime_id: current.runtime_id, expected_revision: current.revision, operation_id: crypto.randomUUID(),
        change: { kind: 'rename', machine_id: managed.id, label: 'private managed B updated' },
      },
    });
    expect(otherActor.status()).toBe(202);
    await expect(manager.getByRole('status').filter({ hasText: '一覧が更新されました' })).toBeVisible();
    await expect(manager.getByRole('button', { name: '名前を変更', exact: true })).toBeDisabled();
    await manager.locator('form').evaluate(form => (form as HTMLFormElement).requestSubmit());
    expect(commands.map(entry => entry.change.kind)).toEqual(['add']);
    await back.press('Enter');

    await manager.getByRole('group', { name: 'private native B の操作' }).getByRole('button', { name: '無効化' }).click();
    await expect(back).toBeFocused();
    const returnAfterReceipt = manager.getByLabel('状態確認で完了を確認したらこのPCへ戻る');
    await expect(returnAfterReceipt).not.toBeChecked();
    await manager.getByRole('button', { name: '無効化', exact: true }).press('Enter');
    await expect(manager.getByRole('group', { name: 'private native B の操作' }).getByRole('button', { name: '有効化' })).toBeVisible();
    const firstDisable = results.locator('li').filter({ hasText: commands.at(-1)!.operation_id });
    const firstLookup = firstDisable.getByRole('button', { name: '状態を確認' });
    await expect.poll(async () => {
      const status = await firstDisable.getByRole('status').textContent();
      if (status !== '完了' && await firstLookup.isEnabled()) await firstLookup.click();
      return status;
    }).toBe('完了');
    await manager.getByRole('button', { name: '閉じる', exact: true }).click();
    await expect(pickerOpener).toHaveText(/private native B/);
    await expect(page.getByRole('button', { name: 'このPCへ戻る', exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'このPCへ戻る', exact: true }).click();
    await apply.press('Enter');
    await expect(page.getByRole('heading', { name: 'local duplicate UUID fixture' })).toBeVisible();

    await startForkBeforeSwitch('skipped');
    await pickerOpener.click();
    await expect(machines.getByRole('option', { name: 'private managed B updated' })).toBeEnabled();
    await machines.selectOption(managed.id);
    await apply.press('Enter');
    await expect(pickerOpener).toHaveText(/private managed B updated/);
    await expect(picker).toHaveCount(0);
    await dismissForkResult('このPCで最初の知らせは送りませんでした（パスに通知できない文字があるか、長すぎます）。');
    await expect(managementOpener).toBeEnabled();
    await managementOpener.press('Space');
    await expect(manager).toBeVisible();
    const managedActions = manager.getByRole('group', { name: 'private managed B updated の操作' });
    await managedActions.getByRole('button', { name: '無効化' }).click();
    await expect(back).toBeFocused();
    await returnAfterReceipt.check();
    let releaseLookup!: () => void;
    const holdLookup = new Promise<void>(resolve => { releaseLookup = resolve; });
    const lookedUp: string[] = [];
    await page.route('**/api/v1/machines/operation', async route => {
      lookedUp.push(route.request().postDataJSON().operation_id);
      const response = await route.fetch({ maxRetries: 0 });
      await holdLookup;
      await route.fulfill({ response });
    });
    try {
      await manager.getByRole('button', { name: '無効化', exact: true }).press('Enter');
      await expect(managedActions.getByRole('button', { name: '有効化' })).toBeVisible();
      await manager.getByRole('button', { name: '閉じる', exact: true }).click();
      await expect(manager).toHaveCount(0);
      await expect(pickerOpener).toHaveText(/private managed B updated/);
      expect(lookedUp).toEqual([]);
      await managementOpener.press('Space');
      const disableId = commands.at(-1)!.operation_id;
      const explicit = results.locator('li').filter({ hasText: disableId });
      await explicit.getByRole('button', { name: '状態を確認' }).click();
      await expect.poll(() => lookedUp).toEqual([disableId]);
      await manager.getByRole('group', { name: 'private native B の操作' }).getByRole('button', { name: '名前を変更' }).click();
      await name.fill('new draft while the old request settles');
      const delivered = page.waitForResponse(response => response.url().endsWith('/api/v1/machines/operation'));
      releaseLookup();
      await (await delivered).finished();
      await expect(name).toHaveValue('new draft while the old request settles');
      await expect(name).toBeFocused();
      await expect(pickerOpener).toHaveText(/private managed B updated/);
      await preview.press('Enter');
      await manager.getByRole('button', { name: '名前を変更', exact: true }).press('Enter');
      await expect(results.getByText('名前を変更 · new draft while the old request settles')).toBeVisible();
      await expect(pickerOpener).toHaveText(/private managed B updated/);
      await expect(explicit.getByRole('status')).toHaveText('完了');
      await explicit.getByRole('button', { name: '状態を確認' }).click();
    } finally { releaseLookup(); }
    await expect(pickerOpener).toHaveText(/このPC/);
    await expect(page.getByRole('heading', { name: 'local duplicate UUID fixture' })).toBeVisible();
    expect(commands.map(entry => entry.change.kind)).toEqual(['add', 'disable', 'disable', 'rename']);
  } catch (error) {
    failed = true;
    throw error;
  } finally {
    reader.close();
    child.stdin.end('stop\n');
    const timeout = setTimeout(() => child.kill('SIGTERM'), 15_000);
    const status = await exited;
    clearTimeout(timeout);
    const detail = Buffer.concat(diagnostics).toString();
    if (status !== 0 && detail) await test.info().attach('private-fixture-diagnostics', { body: detail, contentType: 'text/plain' });
    if (!failed) expect(status, 'private A/B browser fixture stopped cleanly').toBe(0);
  }
});
