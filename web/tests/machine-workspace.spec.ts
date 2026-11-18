import { test, expect } from '@playwright/test';
import { spawn } from 'node:child_process';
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
}

test('the served Vue workspace sends terminal input through the selected machine scope', async ({ page }) => {
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_web_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  child.stderr.resume();
  child.stdin.on('error', () => {});
  const reader = createInterface({ input: child.stdout });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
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
    const sockets: { path: string; input: Buffer[] }[] = [];
    page.on('websocket', websocket => {
      const entry = { path: new URL(websocket.url()).pathname, input: [] as Buffer[] };
      sockets.push(entry);
      websocket.on('framesent', frame => {
        try {
          const value = JSON.parse(String(frame.payload));
          if (value.method === 'pane_input') entry.input.push(Buffer.from(value.params.data_base64, 'base64url'));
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
      await expect(workspaces.locator(`option[value="${ready.workspace}"]`)).toHaveCount(1);
      await workspaces.selectOption(ready.workspace);
      await apply.press('Enter');
      await expect(picker.getByRole('button', { name: '戻る', exact: true })).toBeFocused();
      await expect(picker.getByText('現在の画面の未保存の変更を破棄します。')).toBeVisible();
    };
    await chooseB();
    await page.keyboard.press('Enter');
    await expect(machines).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(editor).toHaveValue('private local draft');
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
    expect(Buffer.concat(scoped[0]!.input).toString()).toContain('REMOTE_%s');

    const host = await page.locator('.terminal-host').elementHandle();
    expect(host).not.toBeNull();
    child.stdin.write('disconnect\n');
    await expect.poll(() => sockets.filter(socket => socket.path === scoped[0]!.path).length,
      { timeout: 18_000 }).toBeGreaterThan(1);
    await expect(page.locator('.connection')).toHaveText('接続済み');
    await expect.poll(() => page.evaluate(element => document.querySelector('.terminal-host') === element, host)).toBe(true);
    await expect(input(page)).toHaveAttribute('tabindex', '0');
    await input(page).click();
    await input(page).pressSequentially("printf 'RESUMED_%s\\n' 'TERMINAL'", { delay: 5 });
    await input(page).press('Enter');
    await expect(output(page)).toContainText('RESUMED_TERMINAL');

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

    await pickerOpener.click();
    await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
    await machines.selectOption(ready.machine);
    await apply.press('Enter');
    await picker.getByRole('button', { name: '結果確認を保留して切り替える' }).press('Enter');
    await expect(pickerOpener).toHaveText(/private native B/);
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
    const added = manager.getByRole('button', { name: '接続先を追加' });
    await expect(added).toBeEnabled();
    await page.keyboard.press('Shift+Tab');
    await expect(manager.getByRole('button', { name: '削除', exact: true })).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(manager.getByRole('button', { name: '閉じる', exact: true })).toBeFocused();
    const beforeManagerInput = sockets.reduce((count, socket) => count + socket.input.length, 0);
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
    await manager.getByRole('button', { name: '閉じる', exact: true }).click();
    await expect(pickerOpener).toHaveText(/private native B/);
    await expect(page.getByRole('button', { name: 'このPCへ戻る', exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'このPCへ戻る', exact: true }).click();
    await apply.press('Enter');
    await expect(page.getByRole('heading', { name: 'local duplicate UUID fixture' })).toBeVisible();

    await pickerOpener.click();
    await expect(machines.getByRole('option', { name: 'private managed B updated' })).toBeEnabled();
    await machines.selectOption(managed.id);
    await apply.press('Enter');
    await expect(pickerOpener).toHaveText(/private managed B updated/);
    await managementOpener.press('Space');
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
      const explicit = results.locator('li').filter({ hasText: commands.at(-1)!.operation_id });
      await explicit.getByRole('button', { name: '状態を確認' }).click();
      await expect.poll(() => lookedUp).toEqual([commands.at(-1)?.operation_id]);
      await added.press('Space');
      await name.fill('new draft while the old request settles');
      const delivered = page.waitForResponse(response => response.url().endsWith('/api/v1/machines/operation'));
      releaseLookup();
      await (await delivered).finished();
      await expect(name).toHaveValue('new draft while the old request settles');
      await expect(name).toBeFocused();
      await expect(pickerOpener).toHaveText(/private managed B updated/);
      await back.press('Enter');
      await expect(explicit.getByRole('status')).toHaveText('完了');
      await explicit.getByRole('button', { name: '状態を確認' }).click();
    } finally { releaseLookup(); }
    await expect(pickerOpener).toHaveText(/このPC/);
    await expect(page.getByRole('heading', { name: 'local duplicate UUID fixture' })).toBeVisible();
    expect(commands.map(entry => entry.change.kind)).toEqual(['add', 'disable', 'disable']);
  } finally {
    reader.close();
    child.stdin.end('stop\n');
    const timeout = setTimeout(() => child.kill('SIGTERM'), 15_000);
    const status = await exited;
    clearTimeout(timeout);
    expect(status, 'private A/B browser fixture stopped cleanly').toBe(0);
  }
});
