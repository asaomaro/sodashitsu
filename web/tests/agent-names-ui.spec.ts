import {expect, type Page} from '@playwright/test';
import {copyFile, chmod} from 'node:fs/promises';
import {join} from 'node:path';
import {test} from './work-inspection-harness';
import {create, frames, login, state, status, tabTo} from './harness';

// This socket only sets up the real server state. Assertions about visibility
// use the served Vue DOM, not messages received by this fixture socket.
async function setName(page: Page, url: string, target: Record<string, string>) {
  return page.evaluate(({url, target}) => new Promise<unknown>((resolve, reject) => {
    const socket = new WebSocket(url.replace(/^http/, 'ws') + '/api/v1/ws', 'soda.v1');
    const timer = setTimeout(() => { socket.close(); reject(Error('name setup timed out')); }, 5000);
    socket.onmessage = event => {
      const reply = JSON.parse(String(event.data));
      if (reply.event === 'welcome') socket.send(JSON.stringify({id:1, method:'agent_name_set', params:{...target,name:'worker'}}));
      if (reply.id === 1) { clearTimeout(timer); socket.close(); resolve(reply); }
    };
    socket.onerror = () => { clearTimeout(timer); reject(Error('name setup socket failed')); };
  }), {url, target});
}

test('real named observation and graph expire and recover on manual refresh', async ({page,context,soda}) => {
  test.setTimeout(60_000);
  await page.clock.install();
  const wire = frames(page);
  const program = join(soda.project, 'qwen');
  await copyFile('/bin/cat', program); await chmod(program, 0o700);
  await login(page, soda); await create(page, soda, program);
  const document = await state(page, soda), workspace = document.snapshot.workspaces[0]!, pane = workspace.tabs[0]!.panes[0]!;
  const run = (await status(page, soda, pane.id)).run_id!;
  const observation = page.waitForResponse(r => r.url().endsWith('/api/v1/agents/observe') && r.status() === 200);
  const opener = page.getByRole('button', {name:'担当情報',exact:true});
  await opener.focus();
  await page.keyboard.press('Enter');
  const initial = await (await observation).json();
  expect(initial.agent?.kind).toBe('qwen');
  const dialog = page.getByRole('dialog', {name:'担当情報',exact:true});
  await expect(dialog.getByLabel('確認結果')).toHaveValue(/種類: Qwen Code/);
  await expect(dialog.getByRole('heading', {name:'担当情報'})).toBeFocused();
  await expect(dialog.getByLabel('確認結果')).toHaveValue(/状態: 不明/);
  const before = wire.bytes().length;
  const refresh = dialog.getByRole('button', {name:'更新',exact:true});
  await tabTo(page, refresh);
  // Respect the server's per-run 250 ms observation rate boundary, not readiness.
  await page.waitForTimeout(300);
  const refreshed = page.waitForResponse(r => r.url().endsWith('/api/v1/agents/observe'));
  await page.keyboard.press('Space');
  expect((await refreshed).status()).toBe(200);
  await expect(refresh).toBeFocused();
  const body = dialog.getByLabel('確認結果');
  await body.focus();
  await context.grantPermissions(['clipboard-read','clipboard-write']);
  const text = await body.inputValue();
  await page.evaluate(() => navigator.clipboard.writeText('NO_PTY_LEAK'));
  await body.press('ControlOrMeta+v');
  await page.keyboard.type('NO_PTY_LEAK');
  await body.hover();
  await page.mouse.wheel(0,120);
  await expect(body).toHaveValue(text);
  expect(wire.bytes().length).toBe(before);
  await page.keyboard.press('Escape');
  await expect(dialog).not.toBeVisible();
  await expect(opener).toBeFocused();
  await page.waitForTimeout(300);
  await page.keyboard.press('Enter');
  await expect(dialog.getByRole('heading', {name:'担当情報'})).toBeFocused();
  await expect(dialog.getByLabel('確認結果')).toHaveValue(/種類: Qwen Code/);
  await page.waitForTimeout(300);
  const result = await setName(page, soda.url, {workspace_id:workspace.id,pane_id:pane.id,run_id:run,agent_id:initial.agent.id});
  expect(result).toMatchObject({result:{name:'worker',changed:true}});
  // Naming performs a physical observation. Respect the existing per-run
  // observation interval before opening another observation from the UI.
  await page.waitForTimeout(300);
  await dialog.getByRole('button',{name:'閉じる',exact:true}).click();
  await page.getByRole('button',{name:'担当情報',exact:true}).click();
  await expect(dialog.getByLabel('確認結果')).toHaveValue(/名前: worker/);
  await dialog.getByRole('button',{name:'閉じる',exact:true}).click();
  await page.getByRole('button',{name:'連携グラフ',exact:true}).click();
  const graph = page.getByRole('dialog',{name:'連携グラフ',exact:true});
  const card = graph.locator(`[data-graph-pane="${pane.id}"]`);
  await expect(card).toContainText('worker');
  // Advance only the browser's monotonic clock; no server response is forged.
  await page.clock.fastForward(5001);
  await expect(card).not.toContainText('worker');
  await graph.getByRole('button',{name:'更新',exact:true}).click();
  await expect(card).toContainText('worker');
});
