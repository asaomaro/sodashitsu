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

    await page.locator('[data-machine-picker]').click();
    await expect(page.getByLabel('接続先', { exact: true }).locator('option', { hasText: 'private native B' })).toBeEnabled();
    await page.getByLabel('接続先', { exact: true }).selectOption(ready.machine);
    await page.getByRole('button', { name: '切り替える', exact: true }).click();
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
  } finally {
    reader.close();
    child.stdin.end('stop\n');
    const timeout = setTimeout(() => child.kill('SIGTERM'), 15_000);
    const status = await exited;
    clearTimeout(timeout);
    expect(status, 'private A/B browser fixture stopped cleanly').toBe(0);
  }
});
