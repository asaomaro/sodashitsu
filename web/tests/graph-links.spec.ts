import { expect, type Page } from '@playwright/test';
import { chmod, copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import type { GraphLinks } from '../src/graph-links';
import { activePane, binary, command, create, frames, input, login, root, test, type Harness } from './harness';

const opener = (page: Page) => page.getByRole('button', { name: '連携グラフ', exact: true });
const graph = (page: Page) => page.getByRole('dialog', { name: '連携グラフ', exact: true });
const toggle = (page: Page) => graph(page).getByRole('button', { name: '線の管理', exact: true });
const panel = (page: Page) => graph(page).getByRole('region', { name: '線の管理', exact: true });
const button = (page: Page, name: string) => panel(page).getByRole('button', { name, exact: true });
const rows = (page: Page) => panel(page).locator('[data-graph-link]');
const row = (page: Page, kind: string) => rows(page).filter({ hasText: kind });
const edges = (page: Page) => graph(page).locator('[data-graph-edge]');
const changes = (wire: ReturnType<typeof frames>) => wire.sent.filter(frame => frame.method === 'graph_links_update');
const reads = (wire: ReturnType<typeof frames>) => wire.sent.filter(frame => frame.method === 'graph_links_get');
const limit = (page: Page) => panel(page).getByLabel('回数上限', { exact: true });
const prompt = (page: Page) => panel(page).getByLabel('送る文面', { exact: true });
const save = (page: Page) => button(page, '線を保存').click();
const add = (page: Page) => button(page, '線を追加').click();
const edit = (page: Page, kind = 'トリガ') => row(page, kind).getByRole('button', { name: '編集', exact: true }).click();
async function initialPlacementRevision(wire: ReturnType<typeof frames>): Promise<number> {
  const revision = () => {
    const request = wire.sent.find(frame => frame.method === 'graph_arrangement_get');
    const reply = request && wire.received.find(frame => frame.id === request.id);
    return (reply?.result as { revision?: number } | undefined)?.revision;
  };
  await expect.poll(revision).toEqual(expect.any(Number));
  return revision()!;
}

const refresh = async (page: Page) => {
  await button(page, '線を更新').click();
  await expect(button(page, '線を更新')).toBeEnabled();
};

async function open(page: Page, wait = true) {
  if (!(await graph(page).isVisible())) await opener(page).click();
  await toggle(page).click();
  await expect(panel(page)).toBeVisible();
  if (wait) await expect(button(page, '線を追加')).toBeEnabled();
}

async function paneId(page: Page): Promise<string> {
  const id = await activePane(page).getAttribute('data-pane-id');
  if (!id) throw new Error('no selected terminal');
  return id;
}

async function namePane(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'ペイン名を変更', exact: true }).click();
  await page.getByLabel('新しい名前').fill('同じ名前の端末');
  await page.getByRole('button', { name: '名前を保存', exact: true }).click();
  await expect(activePane(page).locator('.pane-heading')).toContainText('同じ名前の端末');
}

async function twoPanes(page: Page, soda: Harness, distinguish = false) {
  await login(page, soda);
  await create(page, soda);
  const first = await paneId(page);
  if (distinguish) {
    await namePane(page);
    await page.getByRole('button', { name: '停止', exact: true }).click();
    await page.getByRole('button', { name: '停止する', exact: true }).click();
    await expect(page.getByRole('button', { name: '起動', exact: true })).toBeEnabled();
  }
  await page.getByRole('button', { name: '＋ タブ追加', exact: true }).click();
  await page.getByRole('button', { name: '作成して起動', exact: true }).click();
  await expect(input(page)).toBeFocused();
  const second = await paneId(page);
  expect(second).not.toBe(first);
  if (distinguish) await namePane(page);
  return { first, second };
}

async function addTrigger(page: Page) {
  await add(page);
  await save(page);
  await expect(row(page, 'トリガ')).toHaveCount(1);
}

test('draws distinct links at real pane borders and follows viewport, tab order and removal', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const { first, second } = await twoPanes(page, soda, true);
  await open(page);
  const from = panel(page).getByRole('combobox', { name: '元の端末', exact: true });
  const to = panel(page).getByRole('combobox', { name: '先の端末', exact: true });
  const kind = panel(page).getByRole('combobox', { name: '線の種類', exact: true });
  for (const [rule, source, target, count] of [
    ['trigger', first, second, 1],
    ['trigger', second, first, 2],
    ['supervise', first, second, 3],
    ['approval', first, second, 4],
  ] as const) {
    await add(page);
    await expect(kind).toBeEnabled();
    await kind.selectOption(rule);
    await from.selectOption(source);
    await to.selectOption(target);
    await save(page);
    await expect(edges(page)).toHaveCount(count);
  }

  const forward = edges(page).and(page.locator(`[data-graph-kind=trigger][data-graph-from="${first}"]`));
  const reverse = edges(page).and(page.locator(`[data-graph-kind=trigger][data-graph-from="${second}"]`));
  const supervise = edges(page).and(page.locator('[data-graph-kind=supervise]'));
  const approval = edges(page).and(page.locator('[data-graph-kind=approval]'));
  await expect(supervise).toHaveAttribute('data-graph-from', second);
  await expect(supervise).toHaveAttribute('data-graph-to', first);
  await expect(approval).toHaveAttribute('data-graph-to', second);
  await expect(approval.locator('.head')).toHaveAttribute('d', / A /);
  await expect(supervise.locator('.shaft')).toHaveCSS('stroke-dasharray', '8px, 5px');
  expect(await forward.locator('.shaft').getAttribute('d')).not.toBe(await reverse.locator('.shaft').getAttribute('d'));
  await edit(page, '承認の代理');
  await panel(page).getByRole('combobox', { name: '監督役に任せること', exact: true }).selectOption('delegate');
  await save(page);
  await expect(approval.locator('.shaft')).toHaveCSS('stroke-width', '4px');
  const id = await forward.getAttribute('data-graph-edge');
  const setting = panel(page).locator(`[data-graph-link="${id}"]`);
  await setting.getByRole('button', { name: '一時停止', exact: true }).click();
  await expect(forward).toHaveAttribute('data-graph-paused', 'true');
  await expect(forward).toHaveCSS('opacity', '0.45');
  const descriptions = graph(page).getByRole('list', { name: '現在の連携線' });
  await expect(descriptions.getByRole('listitem')).toHaveCount(4);
  await expect(descriptions.getByText(new RegExp(`${first.slice(0, 8)}.*${second.slice(0, 8)}.*トリガ.*一時停止中`))).toBeAttached();
  await button(page, '線の管理を閉じる').click();

  const checkBorders = async () => {
    await expect.poll(() => forward.evaluate(edge => {
      const canvas = edge.closest('.graph-canvas');
      if (!canvas) return false;
      const origin = canvas.getBoundingClientRect();
      const pane = (id: string | null) => canvas.querySelector(`button[data-graph-pane="${id}"]`)?.getBoundingClientRect();
      const source = pane(edge.getAttribute('data-graph-from'));
      const target = pane(edge.getAttribute('data-graph-to'));
      if (!source || !target) return false;
      const start = (edge.querySelector('.shaft') as SVGPathElement).getPointAtLength(0);
      const tip = (edge.querySelector('.head') as SVGPathElement).getPointAtLength(0);
      function onBorder(point: DOMPoint, node: DOMRect): boolean {
        const x = point.x + origin.left, y = point.y + origin.top;
        const distances = [x - node.left, node.right - x, y - node.top, node.bottom - y];
        return Math.abs(Math.min(...distances)) < 1;
      }
      return onBorder(start, source) && onBorder(tip, target);
    })).toBe(true);
  };
  await checkBorders();
  const wide = await forward.locator('.shaft').getAttribute('d');
  await page.setViewportSize({ width: 400, height: 850 });
  await expect(forward.locator('.shaft')).not.toHaveAttribute('d', wide!);
  await checkBorders();
  const state: { snapshot: { workspaces: { tabs: { id: string; panes: { id: string }[] }[] }[] } } =
    await (await page.request.get(soda.url + '/api/v1/state')).json();
  const tabs = state.snapshot.workspaces.flatMap(workspace => workspace.tabs);
  const firstTab = tabs.find(tab => tab.panes.some(pane => pane.id === first))!;
  const secondTab = tabs.find(tab => tab.panes.some(pane => pane.id === second))!;
  const narrow = await forward.locator('.shaft').getAttribute('d');
  const firstNode = graph(page).locator(`[data-graph-pane="${first}"]`);
  const firstBefore = await firstNode.boundingBox();
  expect((await page.request.post(soda.url + '/api/v1/workspace-operations', {
    headers: { Origin: soda.url },
    data: { op: 'move_tab', tab_id: secondTab.id, before_id: firstTab.id },
  })).status()).toBe(200);
  await graph(page).getByRole('button', { name: '更新', exact: true }).click();
  await expect(forward.locator('.shaft')).not.toHaveAttribute('d', narrow!);
  await checkBorders();
  const firstAfter = await firstNode.boundingBox();
  expect(firstBefore).not.toBeNull();
  expect(firstAfter).toMatchObject({ width: firstBefore?.width, height: firstBefore?.height });

  await open(page);
  await row(page, '承認の代理').getByRole('button', { name: '削除', exact: true }).click();
  await page.getByRole('dialog', { name: '線を削除しますか？' })
    .getByRole('button', { name: '線を削除する', exact: true }).click();
  await expect(approval).toHaveCount(0);
  await expect(edges(page)).toHaveCount(3);
  await button(page, '線の管理を閉じる').click();
  expect((await page.request.post(soda.url + '/api/v1/workspace-operations', {
    headers: { Origin: soda.url }, data: { op: 'close_pane', pane_id: first },
  })).status()).toBe(200);
  await graph(page).getByRole('button', { name: '更新', exact: true }).click();
  await expect(graph(page).locator(`[data-graph-pane="${first}"]`)).toHaveCount(0);
  await expect(edges(page)).toHaveCount(0);
});

test('served settings distinguish real stopped, running and app panes and preserve terminal keyboard ownership', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const wire = frames(page);
  await writeFile(join(soda.directory, 'state/extensions.json'), JSON.stringify({
    schema_version: 1,
    extensions: [{
      id: 'graph-app',
      execution: { kind: 'javascript', script: join(root, 'packages/extension-sdk/examples/app.mjs'), args: [], node: process.execPath },
      main_view: { title: 'Graph SDK app', display: 'sdk-app', mobile_display: null, terminal_display: null, requires_project: false },
    }],
  }), { mode: 0o600 });
  const { first, second } = await twoPanes(page, soda, true);
  expect((await page.request.post(soda.url + '/api/v1/extensions/reload')).status()).toBe(200);
  await page.getByRole('button', { name: 'アプリ/ビュー', exact: true }).click();
  const apps = page.getByRole('dialog', { name: 'アプリ/ビュー', exact: true });
  await apps.getByRole('button', { name: 'アプリを開く: Graph SDK app', exact: true }).click();
  await apps.getByRole('button', { name: '確認した操作を実行', exact: true }).click();
  await apps.getByRole('button', { name: '閉じる', exact: true }).click();
  await expect(page.getByRole('tab')).toHaveCount(3);
  await page.getByRole('tab').last().click();
  await expect(page.getByRole('region', { name: 'Graph SDK app', exact: true }).frameLocator('iframe')
    .getByText('SDK app count 0', { exact: true })).toBeVisible();

  const inputBefore = wire.bytes();
  await opener(page).focus();
  await page.keyboard.press('Enter');
  await expect(graph(page).getByRole('button', { name: '更新', exact: true })).toBeFocused();
  await expect(graph(page).locator('[data-graph-pane]')).toHaveCount(3);
  const appNode = graph(page).locator('[data-graph-pane]').filter({ hasText: 'アプリ' });
  await expect(appNode).toHaveCount(1);
  const appPane = await appNode.getAttribute('data-graph-pane');
  if (!appPane) throw new Error('the app has no current pane id');
  await expect.poll(() => reads(wire).length).toBe(1);
  await page.keyboard.press('Shift+Tab');
  await expect(toggle(page)).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(panel(page).getByRole('heading', { name: '線の管理', exact: true })).toBeFocused();
  await add(page);
  const from = panel(page).getByRole('combobox', { name: '元の端末', exact: true });
  const to = panel(page).getByRole('combobox', { name: '先の端末', exact: true });
  const kinds = panel(page).getByRole('combobox', { name: '線の種類', exact: true });
  await expect(from).toBeFocused();
  await expect(from.locator('option')).toHaveCount(2);
  await expect(from.locator(`option[value="${first}"]`)).toContainText(`同じ名前の端末 (${first.slice(0, 8)})`);
  await expect(from.locator(`option[value="${second}"]`)).toContainText(`同じ名前の端末 (${second.slice(0, 8)})`);
  await from.selectOption(first);
  await to.selectOption(second);
  await expect(limit(page)).toHaveValue('10');
  const lines = panel(page).getByLabel('出力行数', { exact: true });
  await expect(lines).toHaveValue('80');
  await lines.fill('79');
  await panel(page).getByLabel('出力を受け渡す').uncheck();
  await panel(page).getByLabel('出力を受け渡す').check();
  await kinds.selectOption('approval');
  await kinds.selectOption('trigger');
  await expect(lines).toHaveValue('79');
  await limit(page).fill('101');
  await save(page);
  await expect(panel(page).getByRole('alert')).toContainText('数値の範囲');
  expect(changes(wire)).toHaveLength(0);
  await limit(page).fill('100');
  await panel(page).getByRole('combobox', { name: '動く条件', exact: true }).selectOption('blocked');
  await panel(page).getByRole('combobox', { name: '先が作業中の場合', exact: true }).selectOption('skip');
  await prompt(page).fill('確認用の文面 {output}');
  await save(page);
  await expect(row(page, 'トリガ')).toContainText('上限 100 回');
  expect(changes(wire)[0]?.params).toMatchObject({
    operations: [{ op: 'add', from: first, to: second, limit: 100, rule: { kind: 'trigger', on: 'blocked', when_busy: 'skip' } }],
  });

  await add(page);
  await kinds.selectOption('supervise');
  await save(page);
  await expect(row(page, '監督')).toHaveCount(1);
  await add(page);
  await kinds.selectOption('approval');
  await expect(panel(page).getByLabel('出力行数', { exact: true })).toHaveValue('40');
  await panel(page).getByRole('combobox', { name: '監督役に任せること', exact: true }).selectOption('delegate');
  await panel(page).getByLabel('出力行数').fill('500');
  await save(page);
  await expect(row(page, '承認の代理')).toHaveCount(1);
  expect(changes(wire)[2]?.params).toMatchObject({ operations: [{ rule: { kind: 'approval', mode: 'delegate', output_lines: 500 } }] });

  await row(page, '監督').getByRole('button', { name: '一時停止', exact: true }).click();
  await expect(row(page, '監督')).toContainText('一時停止中');
  await button(page, '全体を一時停止').click();
  await expect(panel(page).getByText('全体一時停止中')).toBeVisible();
  await button(page, '全体を再開').click();
  await expect(button(page, '全体を一時停止')).toBeEnabled();
  await row(page, '監督').getByRole('button', { name: '再開', exact: true }).click();
  await expect(row(page, '監督').getByRole('button', { name: '一時停止', exact: true })).toBeEnabled();

  await edit(page);
  await expect(limit(page)).toBeFocused();
  await prompt(page).focus();
  const clipboard = await page.evaluateHandle(() => {
    const data = new DataTransfer();
    data.setData('text/plain', 'paste stays in the editor');
    return data;
  });
  await prompt(page).dispatchEvent('paste', { clipboardData: clipboard });
  await page.keyboard.type('draft');
  await page.keyboard.press('Escape');
  const discard = page.getByRole('dialog', { name: '変更を破棄しますか？', exact: true });
  await expect(discard.getByRole('button', { name: '戻る', exact: true })).toBeFocused();
  const discardButton = discard.getByRole('button', { name: '変更を破棄する', exact: true });
  await page.keyboard.press('Tab');
  await expect(discardButton).toBeFocused();
  await page.keyboard.press('Tab');
  // Chromium can traverse its own chrome between the last and first control.
  if (!(await discard.getByRole('button', { name: '戻る', exact: true }).evaluate(el => document.activeElement === el))) {
    await page.keyboard.press('Tab');
  }
  await expect(discard.getByRole('button', { name: '戻る', exact: true })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(limit(page)).toBeFocused();
  await page.keyboard.press('Escape');
  await discardButton.click();
  await expect(row(page, 'トリガ').getByRole('button', { name: '編集', exact: true })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(toggle(page)).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(opener(page)).toBeFocused();
  expect(changes(wire)).toHaveLength(7);
  expect(wire.bytes()).toEqual(inputBefore);
  await opener(page).click();
  await graph(page).locator(`[data-graph-pane="${second}"]`).click();
  await expect(input(page)).toBeFocused();
  await command(page, "printf 'GRAPH_%s\\n' 'PTY_OK'", 'GRAPH_PTY_OK');

  const point = { pane_id: appPane, x: 27.625, y: -16.25 };
  const placement = await page.evaluate(position => new Promise<unknown>((resolve, reject) => {
    const url = new URL('/api/v1/ws', location.href);
    url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
    const socket = new WebSocket(url, 'soda.v1');
    socket.addEventListener('close', () => reject(new Error('app position socket closed')), { once: true });
    socket.addEventListener('message', event => {
      const response = JSON.parse(String(event.data));
      if (response.error) {
        reject(new Error(String(response.error.code)));
        socket.close();
      } else if (response.event === 'welcome') {
        socket.send(JSON.stringify({ id: 1, method: 'graph_links_get' }));
      } else if (response.id === 1) {
        socket.send(JSON.stringify({ id: 2, method: 'graph_links_update', params: {
          base_revision: response.result.revision, operations: [{ op: 'move_node', ...position }],
        } }));
      } else if (response.id === 2) {
        socket.send(JSON.stringify({ id: 3, method: 'graph_layout_get' }));
      } else if (response.id === 3) {
        resolve(response.result);
        socket.close();
      }
    });
  }), point);
  expect(placement).toMatchObject({ positions: [point] });
  await opener(page).click();
  await expect(graph(page).locator(`[data-graph-pane="${appPane}"]`)).toBeVisible();
});

test('independent browser edits merge and overlapping edits and stale deletion remain explicit', async ({ browser, page, soda }) => {
  test.setTimeout(60_000);
  const wire = frames(page);
  const delay = await delayGraphReplies(page);
  await twoPanes(page, soda);
  const context = await browser.newContext();
  try {
    const peer = await context.newPage();
    await login(peer, soda);
    await open(page);
    await addTrigger(page);
    await open(peer);
    await edit(page);
    await edit(peer);
    await prompt(page).fill('A の文面 {output}');
    await limit(peer).fill('25');
    await save(peer);
    await expect(row(peer, 'トリガ')).toContainText('上限 25 回');
    await save(page);
    await expect(panel(page).getByText('線の設定を保存しました。')).toBeVisible();
    expect(changes(wire).at(-1)?.params).toMatchObject({
      operations: [{ op: 'edit', limit: 25, rule: { prompt: 'A の文面 {output}' } }],
    });

    await refresh(peer);
    await edit(peer);
    await edit(page);
    const beforeConflict = changes(wire).length;
    await prompt(page).fill('A の下書き');
    await prompt(peer).fill('B の確定値');
    await save(peer);
    await expect(panel(peer).getByText('線の設定を保存しました。')).toBeVisible();
    await save(page);
    await expect(panel(page).getByRole('alert')).toContainText('競合しました');
    await expect(panel(page).getByRole('list', { name: '競合した項目の最新値' })).toContainText('B の確定値');
    await expect(prompt(page)).toHaveValue('A の下書き');
    await button(page, '最新の設定を使う').click();
    await expect(prompt(page)).toHaveValue('B の確定値');
    await save(page);
    await expect(panel(page).getByText('現在の設定と一致しています。')).toBeVisible();
    expect(changes(wire)).toHaveLength(beforeConflict);

    await add(page);
    await save(page);
    await expect(panel(page).getByRole('alert')).toContainText('同じ方向・種類');
    await button(page, '編集を取り消す').click();
    expect(changes(wire)).toHaveLength(beforeConflict);

    const remove = row(page, 'トリガ').getByRole('button', { name: '削除', exact: true });
    await remove.click();
    const confirm = page.getByRole('dialog', { name: '線を削除しますか？' });
    await expect(confirm.getByRole('button', { name: '戻る' })).toBeFocused();
    await row(peer, 'トリガ').getByRole('button', { name: '一時停止', exact: true }).click();
    await expect(row(peer, 'トリガ')).toContainText('一時停止中');
    const apply = confirm.getByRole('button', { name: '線を削除する' });
    await apply.click();
    await expect(panel(page).getByRole('alert')).toContainText('確認中に線が変更されました');
    expect(changes(wire)).toHaveLength(beforeConflict);
    await remove.click();
    await page.keyboard.press('Escape');
    await expect(remove).toBeFocused();
    await remove.click();
    await apply.click();
    await expect(panel(page).getByText('線がありません。')).toBeVisible();
    expect(changes(wire)).toHaveLength(beforeConflict + 1);

    await addTrigger(page);
    await refresh(peer);
    await edit(page);
    await limit(page).fill('61');
    const sending = delay.holdUpdateSend();
    await save(page);
    const release = await sending;
    await row(peer, 'トリガ').getByRole('button', { name: '一時停止', exact: true }).click();
    await expect(row(peer, 'トリガ')).toContainText('一時停止中');
    release();
    await expect(panel(page).getByRole('alert')).toContainText('ほかの画面で設定が変わりました');
    const beforeRejected = changes(wire).length;
    const rejected = changes(wire).at(-1);
    expect(rejected?.params).toMatchObject({ operations: [{ op: 'edit', limit: 61 }] });
    expect(wire.received.find(frame => frame.id === rejected?.id)?.error).toMatchObject({ code: 'revision_conflict' });
    await expect(limit(page)).toHaveValue('61');
    await expect(button(page, '線を保存')).toBeDisabled();
    await refresh(page);
    await expect(limit(page)).toHaveValue('61');
    await expect(row(page, 'トリガ')).toContainText('一時停止中');
    expect(changes(wire)).toHaveLength(beforeRejected);
    await save(page);
    await expect(row(page, 'トリガ')).toContainText('上限 61 回');
    await expect(row(page, 'トリガ')).toContainText('一時停止中');
    expect(changes(wire)).toHaveLength(beforeRejected + 1);
  } finally {
    await context.close();
  }
});

type GraphMethod = 'graph_links_get' | 'graph_links_update' | 'graph_history' | 'graph_history_watch';
interface HeldGraphReply {
  message: { id: number; result?: { revision?: number; runs?: unknown[]; subscription_id?: string } };
  release: (result?: unknown) => void;
  fail: (code: string) => void;
  close: () => Promise<void>;
}

async function delayGraphReplies(page: Page) {
  let wanted: GraphMethod | undefined;
  let accept: ((reply: HeldGraphReply) => void) | undefined;
  let sending: ((release: () => void) => void) | undefined;
  let rejectUpdate: string | undefined;
  let sockets = 0;
  let inject: ((value: unknown) => void) | undefined;
  let gap: ((subscription: string) => Promise<void>) | undefined;
  await page.routeWebSocket('**/api/v1/ws', route => {
    const server = route.connectToServer();
    const requests = new Map<number, GraphMethod>();
    sockets++;
    const gapRequestId = 4_000_000_000 + sockets;
    let gapSent: ((message: { result?: { completed?: boolean } }) => void) | undefined;
    inject = value => route.send(JSON.stringify(value));
    gap = subscription => new Promise<void>((resolve, reject) => {
      gapSent = message => {
        if (message.result?.completed !== true) { reject(new Error('server did not end the test subscription')); return; }
        route.send(JSON.stringify({ event: 'graph_history_gap', subscription_id: subscription }));
        resolve();
      };
      server.send(JSON.stringify({
        id: gapRequestId, method: 'graph_history_unwatch', params: { subscription_id: subscription },
      }));
    });
    route.onMessage(raw => {
      if (typeof raw === 'string') {
        const frame = JSON.parse(raw);
        if (frame.method === 'graph_links_get' || frame.method === 'graph_links_update' ||
            frame.method === 'graph_history' || frame.method === 'graph_history_watch') {
          requests.set(frame.id, frame.method);
        }
        if (frame.method === 'graph_links_update' && sending) {
          const resolve = sending;
          sending = undefined;
          resolve(() => server.send(raw));
          return;
        }
        if (frame.method === 'graph_links_update' && rejectUpdate) {
          route.send(JSON.stringify({ id: frame.id, error: { code: rejectUpdate } }));
          rejectUpdate = undefined;
          requests.delete(frame.id);
          return;
        }
      }
      server.send(raw);
    });
    server.onMessage(raw => {
      if (typeof raw === 'string') {
        const message = JSON.parse(raw);
        if (message.id === gapRequestId && gapSent) {
          const finish = gapSent;
          gapSent = undefined;
          finish(message);
          return;
        }
        const method = requests.get(message.id);
        requests.delete(message.id);
        if (wanted && method === wanted && accept) {
          const resolve = accept;
          wanted = undefined;
          accept = undefined;
          resolve({
            message,
            release: result => route.send(result === undefined ? raw : JSON.stringify({ id: message.id, result })),
            fail: code => route.send(JSON.stringify({ id: message.id, error: { code } })),
            close: () => route.close({ code: 1013, reason: 'isolated link edit connection cutoff' }),
          });
          return;
        }
      }
      route.send(raw);
    });
  });
  return {
    sockets: () => sockets,
    inject(value: unknown) {
      if (!inject) throw new Error('graph test socket is not open');
      inject(value);
    },
    gap(subscription: string) {
      if (!gap) throw new Error('graph test socket is not open');
      return gap(subscription);
    },
    rejectNextUpdate: (code: string) => { rejectUpdate = code; },
    holdUpdateSend() {
      if (sending) throw new Error('an outgoing graph edit is already armed');
      return new Promise<() => void>(resolve => { sending = resolve; });
    },
    hold(method: GraphMethod) {
      if (wanted) throw new Error('a graph reply is already armed');
      wanted = method;
      return new Promise<HeldGraphReply>(resolve => { accept = resolve; });
    },
  };
}

async function keepGraphSockets(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const sockets: WebSocket[] = [];
    Object.defineProperty(window, 'graphTestSockets', { value: sockets });
    const ClientSocket = window.WebSocket;
    window.WebSocket = class extends ClientSocket {
      constructor(url: string | URL, protocols?: string | string[]) {
        super(url, protocols);
        sockets.push(this);
      }
    };
  });
}

async function retainGraphReceiver(page: Page): Promise<(frame: object) => Promise<void>> {
  await page.evaluate(() => {
    const state = window as typeof window & {
      graphTestSockets?: WebSocket[];
      releasePreviousGraph?: (data: string) => void;
    };
    const socket = state.graphTestSockets?.at(-1);
    const receive = socket?.onmessage;
    if (!socket || !receive) throw new Error('missing old WebSocket receive handler');
    state.releasePreviousGraph = data => receive.call(socket, new MessageEvent('message', { data }));
  });
  return frame => page.evaluate(data => {
    const state = window as typeof window & { releasePreviousGraph?: (data: string) => void };
    if (!state.releasePreviousGraph) throw new Error('missing delayed WebSocket callback');
    state.releasePreviousGraph(data);
  }, JSON.stringify(frame));
}

test('draws confirmed settings through rejected changes, stale reads and a failed refresh', async ({ page, soda }) => {
  test.setTimeout(60_000);
  await keepGraphSockets(page);
  const delay = await delayGraphReplies(page);
  const { second } = await twoPanes(page, soda);
  await open(page);
  await addTrigger(page);
  await expect(edges(page)).toHaveCount(1);
  const pause = row(page, 'トリガ').getByRole('button', { name: '一時停止', exact: true });
  delay.rejectNextUpdate('invalid_request');
  await pause.click();
  await expect(panel(page).getByRole('alert')).toContainText('線の相手、種類、設定');
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'false');
  const saved = delay.hold('graph_links_update');
  await pause.click();
  const receipt = await saved;
  receipt.fail('outcome_unknown');
  await expect(edges(page)).toHaveCount(0);
  await expect(panel(page).getByRole('alert')).toContainText('保存結果を確認できませんでした');
  await refresh(page);
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'true');
  await button(page, '線の管理を閉じる').click();

  const update = graph(page).getByRole('button', { name: '更新', exact: true });
  const oldRequest = delay.hold('graph_links_get');
  await update.click();
  const old = await oldRequest;
  const newerRequest = delay.hold('graph_links_get');
  await update.click();
  old.release({ ...old.message.result, revision: 999, links: [] });
  const newer = await newerRequest;
  newer.release();
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'true');

  const disruptedRequest = delay.hold('graph_links_get');
  await update.click();
  const disrupted = await disruptedRequest;
  const releasePrevious = await retainGraphReceiver(page);
  await disrupted.close();
  await expect(graph(page)).toHaveCount(0);
  await expect(opener(page)).toBeEnabled();
  await opener(page).click();
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'true');
  await releasePrevious({
    id: disrupted.message.id,
    result: { ...disrupted.message.result, revision: 999, links: [] },
  });
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'true');

  const brokenRequest = delay.hold('graph_links_get');
  await update.click();
  const broken = await brokenRequest;
  broken.fail('unavailable');
  await expect(graph(page).getByText('連携線の現在の設定を読み込めませんでした。')).toBeVisible();
  await expect(edges(page)).toHaveCount(0);
  await graph(page).locator(`[data-graph-pane="${second}"]`).click();
  await expect(graph(page)).toHaveCount(0);
  await expect(input(page)).toBeFocused();
  await command(page, "printf 'EDGES_%s\n' READY", 'EDGES_READY');
});

test('shows current delivery history and fences late line and connection replies', async ({ page, soda }) => {
  test.setTimeout(60_000);
  await keepGraphSockets(page);
  const wire = frames(page);
  const delay = await delayGraphReplies(page);
  await twoPanes(page, soda);
  await open(page);
  await addTrigger(page);
  await add(page);
  await panel(page).getByRole('combobox', { name: '線の種類', exact: true }).selectOption('approval');
  await save(page);
  const trigger = row(page, 'トリガ');
  const approval = row(page, '承認の代理');
  await expect(approval).toHaveCount(1);
  const triggerId = await trigger.getAttribute('data-graph-link');
  const approvalId = await approval.getAttribute('data-graph-link');
  const triggerHistory = trigger.getByRole('button', { name: '履歴', exact: true });
  const approvalHistory = approval.getByRole('button', { name: '履歴', exact: true });
  const history = panel(page).getByRole('region', { name: '配送履歴', exact: true });

  const request = delay.hold('graph_history');
  await triggerHistory.click();
  const oldLine = await request;
  expect(oldLine.message.result?.runs).toEqual([]);
  await expect(history.getByRole('status')).toHaveText('配送履歴を読み込み中');
  const currentRequest = delay.hold('graph_history');
  await approvalHistory.click();
  const current = await currentRequest;
  expect(current.message.result?.runs).toEqual([]);
  current.release({ runs: [
    { link_id: approvalId, at_ms: 2000, result: 'failed', reason: 'partial' },
    { link_id: approvalId, at_ms: 1000, result: 'sent', text: '現在の配送メモ' },
  ] });
  await expect(history.getByRole('listitem').first()).toContainText('部分配送');
  await expect(history.getByRole('listitem').first().locator('pre')).toHaveCount(0);
  await expect(history.locator('time')).toHaveCount(2);
  await expect(history.locator('pre')).toHaveText('現在の配送メモ');
  oldLine.release({ runs: [{ link_id: triggerId, at_ms: 3000, result: 'sent', text: '以前の線の配送メモ' }] });
  await expect.poll(() => wire.received.some(frame => frame.id === oldLine.message.id)).toBe(true);
  await expect(history.locator('pre')).toHaveText('現在の配送メモ');
  await expect(approvalHistory).toHaveAttribute('aria-expanded', 'true');

  const refresh = delay.hold('graph_history');
  await history.getByRole('button', { name: '履歴を更新', exact: true }).click();
  const oldConnection = await refresh;
  await expect(history.getByRole('status')).toHaveText('配送履歴を読み込み中');
  const releasePrevious = await retainGraphReceiver(page);
  const physical = delay.sockets();
  await oldConnection.close();
  await expect(graph(page)).toHaveCount(0);
  await expect(opener(page)).toBeEnabled();
  expect(delay.sockets()).toBeGreaterThan(physical);
  await open(page);
  await approvalHistory.click();
  await expect(history.getByText('配送履歴はありません。')).toBeVisible();
  await releasePrevious({
    id: oldConnection.message.id,
    result: { runs: [{ link_id: approvalId, at_ms: 4000, result: 'sent', text: '以前の接続の配送メモ' }] },
  });
  await expect(history.getByText('配送履歴はありません。')).toBeVisible();
  await expect(history.locator('pre')).toHaveCount(0);
  await history.getByRole('button', { name: '履歴を閉じる', exact: true }).click();
  await expect(approvalHistory).toBeFocused();
});

test('withdraws untransmitted preflight and preserves pending draft until the user decides', async ({ page, soda }) => {
  const wire = frames(page);
  const delay = await delayGraphReplies(page);
  await twoPanes(page, soda);
  await open(page);
  const base = await initialPlacementRevision(wire);
  await add(page);
  await prompt(page).fill('未送信の下書き {output}');
  const wait = delay.hold('graph_links_get');
  await save(page);
  const held = await wait;
  expect(held.message.result?.revision).toBe(base);
  await page.keyboard.press('Escape');
  const confirm = page.getByRole('dialog', { name: '変更を破棄しますか？' });
  await expect(confirm.getByRole('button', { name: '戻る', exact: true })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(prompt(page)).toHaveValue('未送信の下書き {output}');
  await page.keyboard.press('Escape');
  await confirm.getByRole('button', { name: '変更を破棄する' }).click();
  await expect(prompt(page)).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(toggle(page)).toBeFocused();
  await open(page, false);
  await expect(panel(page).getByText('線の設定を読み込み中')).toBeVisible();
  const priorReads = reads(wire).length;
  held.release();
  await expect(button(page, '線を追加')).toBeEnabled();
  expect(reads(wire)).toHaveLength(priorReads + 1);
  await expect(panel(page).getByText('線がありません。')).toBeVisible();
  expect(changes(wire)).toHaveLength(0);
  await addTrigger(page);
  expect(changes(wire)).toHaveLength(1);
});

test('reads committed state on the same and a new physical socket without replaying delayed changes', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const wire = frames(page);
  const delay = await delayGraphReplies(page);
  await twoPanes(page, soda);
  await open(page);
  const base = await initialPlacementRevision(wire);
  const owner = delay.sockets();
  await add(page);
  let pending = delay.hold('graph_links_update');
  await save(page);
  const same = await pending;
  expect(same.message.result?.revision).toBe(base + 1);
  const priorReads = reads(wire).length;
  await page.keyboard.press('Escape');
  await expect(toggle(page)).toBeFocused();
  await open(page, false);
  await expect(panel(page).getByText('線の設定を読み込み中')).toBeVisible();
  expect(reads(wire)).toHaveLength(priorReads);
  expect(delay.sockets()).toBe(owner);
  same.release();
  await expect(row(page, 'トリガ')).toHaveCount(1);
  await expect(panel(page).getByText('線の設定を保存しました。')).toHaveCount(0);
  expect(reads(wire)).toHaveLength(priorReads + 1);
  expect(changes(wire)).toHaveLength(1);

  await edit(page);
  await limit(page).fill('34');
  pending = delay.hold('graph_links_update');
  await save(page);
  const past = await pending;
  expect(past.message.result?.revision).toBe(base + 2);
  await past.close();
  await expect(graph(page)).toHaveCount(0);
  await expect(opener(page)).toBeEnabled();
  expect(delay.sockets()).toBeGreaterThan(owner);
  await open(page);
  await expect(row(page, 'トリガ')).toContainText('上限 34 回');
  await expect(panel(page).getByText('線の設定を保存しました。')).toHaveCount(0);
  expect(changes(wire)).toHaveLength(2);
});

test('an endpoint closed between the settings read and topology refresh disappears from both rows and choices', async ({ page, soda }) => {
  const wire = frames(page);
  const delay = await delayGraphReplies(page);
  const { second } = await twoPanes(page, soda);
  await open(page);
  const base = await initialPlacementRevision(wire);
  await addTrigger(page);
  await add(page);
  await expect(panel(page).getByRole('combobox', { name: '先の端末', exact: true }).locator(`option[value="${second}"]`)).toHaveCount(1);
  const pending = delay.hold('graph_links_get');
  await button(page, '線を更新').click();
  const old = await pending;
  expect(old.message.result?.revision).toBe(base + 1);
  const response = await page.request.post(soda.url + '/api/v1/workspace-operations', {
    headers: { Origin: soda.url },
    data: { op: 'close_pane', pane_id: second },
  });
  expect(response.status()).toBe(200);
  old.release();
  await expect(panel(page).getByRole('combobox', { name: '先の端末', exact: true }).locator(`option[value="${second}"]`)).toHaveCount(0);
  await expect(panel(page).getByText('線がありません。')).toBeVisible();
  await expect(rows(page)).toHaveCount(0);
  await save(page);
  await expect(panel(page).getByRole('alert')).toContainText('端末が閉じられました');
  expect(changes(wire)).toHaveLength(1);
});

const graphHistoryRegion = (page: Page) => panel(page).getByRole('region', { name: '配送履歴', exact: true });
const watches = (wire: ReturnType<typeof frames>) => wire.sent.filter(frame => frame.method === 'graph_history_watch');
const unwatches = (wire: ReturnType<typeof frames>) => wire.sent.filter(frame => frame.method === 'graph_history_unwatch');

async function graphSubscription(
  wire: ReturnType<typeof frames>, index: number, method = 'graph_history_watch',
): Promise<string> {
  const id = () => {
    const request = wire.sent.filter(frame => frame.method === method)[index];
    const reply = request && wire.received.find(frame => frame.id === request.id);
    return (reply?.result as { subscription_id?: string } | undefined)?.subscription_id;
  };
  await expect.poll(id).toEqual(expect.any(String));
  return id()!;
}

function graphEvent(subscription: string, link: string, sequence: number, run: Record<string, unknown>) {
  return { event: 'graph_fired', subscription_id: subscription, sequence: String(sequence),
    run: { link_id: link, ...run } };
}


function limitEvent(subscription: string, link: string, limit: number) {
  return { event: 'graph_limit_reached', subscription_id: subscription, link_id: link, limit };
}

function withGraphPause(reply: HeldGraphReply, paused: boolean): GraphLinks {
  const document = reply.message.result as GraphLinks | undefined;
  if (!document?.links.length) throw new Error('no link in the graph settings reply');
  return { ...document, links: document.links.map(link => ({ ...link, paused })) };
}

async function closeGraph(page: Page) {
  if (await panel(page).isVisible()) await toggle(page).click();
  await graph(page).getByRole('button', { name: '閉じる', exact: true }).first().click();
  await expect(graph(page)).not.toBeVisible();
  await expect(opener(page)).toBeFocused();
}

async function codexGraphTerminals(directory: string) {
  const phase = join(directory, 'codex-phase');
  const recorded = join(directory, 'codex-received');
  const script = join(directory, 'codex-screen.py');
  await writeFile(phase, 'idle');
  await writeFile(script, [
    'import os, pathlib, select, sys, tty',
    'tty.setraw(0)',
    'source, path = sys.argv[1] == "source", sys.argv[2]',
    'capture = None if source else open(path, "wb", buffering=0)',
    'seen = None',
    'os.write(1, b"\\x1b[?2004h")',
    'while True:',
    '    mode = pathlib.Path(path).read_text() if source else "idle"',
    '    rows = os.get_terminal_size(0).lines',
    '    if mode in ("idle", "working", "blocked") and rows > 4 and (mode, rows) != seen:',
    '        seen = (mode, rows)',
    '        p = rows - 2',
    '        skin = f"\\x1b[2J\\x1b[{p};1H› \\x1b[{p+1};1H  ? for shortcuts"',
    '        if mode == "working": skin += f"\\x1b[{p-1};1H  ◦ Working (2s • esc to interrupt)"',
    '        if mode == "blocked":',
    '            skin = (f"\\x1b[2J\\x1b[{p-2};1HWould you like to run the following command?"',
    '                    f"\\x1b[{p-1};1H› 1. Yes, proceed (y)"',
    '                    f"\\x1b[{p};1H  2. No, and tell Codex what to do differently (esc)"',
    '                    f"\\x1b[{p+1};1HPress enter to confirm or esc to cancel")',
    '            p -= 1',
    '        os.write(1, (skin + f"\\x1b[{p};3H").encode())',
    '    if select.select([0], [], [], 0.02)[0]:',
    '        got = os.read(0, 16384)',
    '        if not got: break',
    '        if capture is not None: capture.write(got)',
  ].join('\n') + '\n');
  const launch = async (mode: string, file: string) => {
    const folder = join(directory, mode);
    await mkdir(folder);
    const program = join(folder, 'codex'), executable = join(folder, 'launch');
    await copyFile('/usr/bin/python3', program);
    await chmod(program, 0o700);
    const quote = (value: string) => "'" + value.replaceAll("'", "'\"'\"'") + "'";
    await writeFile(executable, '#!/bin/sh\nexec ' + [program, script, mode, file].map(quote).join(' ') + '\n', { mode: 0o700 });
    return executable;
  };
  return { from: await launch('source', phase), to: await launch('target', recorded), phase, recorded };
}

test('shows explicit delegation and its real delivery without changing ordinary notices', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const terminals = await codexGraphTerminals(soda.directory);
  await login(page, soda);
  await create(page, soda, terminals.from);
  const from = await paneId(page);
  const created = await page.request.post(soda.url + '/api/v1/workspaces', {
    data: { cwd: soda.project, shell: terminals.to },
  });
  expect(created.status()).toBe(201);
  const to = (await created.json()).pane_id as string;
  await open(page);
  await add(page);
  await panel(page).getByRole('combobox', { name: '元の端末', exact: true }).selectOption(from);
  await panel(page).getByRole('combobox', { name: '先の端末', exact: true }).selectOption(to);
  await panel(page).getByRole('combobox', { name: '線の種類', exact: true }).selectOption('approval');
  const mode = panel(page).getByRole('combobox', { name: '監督役に任せること', exact: true });
  const description = panel(page).getByText('監督役が、配下の現在の承認待ちを確定または取り消します。', { exact: true });
  await expect(mode).toHaveValue('notify');
  await expect(description).toHaveCount(0);
  await mode.selectOption('delegate');
  await expect(description).toBeVisible();
  await limit(page).fill('1');
  await save(page);
  const approval = row(page, '承認の代理');
  await approval.getByRole('button', { name: '編集', exact: true }).click();
  await expect(mode).toHaveValue('delegate');
  await panel(page).getByRole('button', { name: '編集を取り消す', exact: true }).click();
  await approval.getByRole('button', { name: '履歴', exact: true }).click();
  const history = graphHistoryRegion(page);
  await expect(history.getByText('配送履歴はありません。')).toBeVisible();
  // Keep a baseline for the actual graph sampler before changing the fixture's screen.
  await page.waitForTimeout(3200);
  await writeFile(terminals.phase, 'blocked');
  await expect(history.getByText('送信済み', { exact: true })).toBeVisible();
  await expect(history.locator('pre')).toContainText('が承認待ちです');
  await expect(history.locator('pre')).not.toContainText('reply-approval');
  await expect.poll(async () => (await readFile(terminals.recorded)).toString()).toMatch(
    /^\x1b\[200~[\s\S]+sodactl agent reply-approval [0-9a-f-]{36} approve[\s\S]+\x1b\[201~\r$/,
  );
  await expect(approval.getByRole('button', { name: '再開', exact: true })).toBeVisible();
  await history.getByRole('button', { name: '履歴を閉じる', exact: true }).click();
  await closeGraph(page);

  const cli = process.env.SODA_TEST_SODACTL_BIN ?? join(dirname(binary), 'sodactl');
  const script = join(soda.project, 'ordinary-notice.sh');
  const shell = (value: string) => "'" + value.replaceAll("'", "'\\''") + "'";
  const session_id = 'native-delegate-and-ordinary-notice';
  const hook = (value: object) => `printf '%s' ${shell(JSON.stringify(value))} | ${shell(cli)} agent report-hook --engine claude`;
  await writeFile(script, ['#!/bin/sh', 'set -eu',
    hook({ hook_event_name: 'SessionStart', source: 'startup', session_id }),
    hook({ hook_event_name: 'Notification', notification_type: 'idle_prompt', session_id }),
    'echo ORDINARY-NOTICE-REPORTED', ''].join('\n'), { mode: 0o700 });
  await page.getByRole('button', { name: '＋ 新規作成', exact: true }).click();
  await page.getByLabel('作業フォルダ（絶対パス）').fill(soda.project);
  await page.getByRole('button', { name: '作成して起動', exact: true }).click();
  await expect(input(page)).toBeFocused();
  await command(page, './ordinary-notice.sh', 'ORDINARY-NOTICE-REPORTED');
  await page.locator('[data-notification-opener]').click();
  const notices = page.getByRole('dialog', { name: '通知', exact: true });
  await expect(notices.locator('[data-notice-id]')).toHaveCount(1);
});

test('shows one real PTY delivery on both current Vue edges and updates the open histories', async ({ page, browser, soda }) => {
  test.setTimeout(60_000);
  const terminals = await codexGraphTerminals(soda.directory);
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, terminals.from);
  const from = await paneId(page);
  const created = await page.request.post(soda.url + '/api/v1/workspaces', {
    data: { cwd: soda.project, shell: terminals.to },
  });
  expect(created.status()).toBe(201);
  const to = (await created.json()).pane_id as string;
  expect(to).toEqual(expect.any(String));
  await open(page);
  await add(page);
  await panel(page).getByRole('combobox', { name: '元の端末', exact: true }).selectOption(from);
  await panel(page).getByRole('combobox', { name: '先の端末', exact: true }).selectOption(to);
  await panel(page).getByLabel('出力を受け渡す', { exact: true }).uncheck();
  await prompt(page).fill('paired graph browser');
  await save(page);
  await expect(row(page, 'トリガ')).toHaveCount(1);

  const reduced = await browser.newContext({ reducedMotion: 'reduce' });
  try {
    const other = await reduced.newPage(), otherWire = frames(other);
    await login(other, soda);
    await open(other);
    await expect(row(other, 'トリガ')).toHaveCount(1);
    const firstEdge = edges(page).first(), secondEdge = edges(other).first();
    await expect(firstEdge).toBeVisible();
    await expect(secondEdge).toBeVisible();
    await graphSubscription(wire, 0);
    await graphSubscription(otherWire, 0);
    for (const tab of [page, other]) {
      await row(tab, 'トリガ').getByRole('button', { name: '履歴', exact: true }).click();
      await expect(graphHistoryRegion(tab).getByText('配送履歴はありません。')).toBeVisible();
    }
    // The private fixture supplies a stable working screen across both endpoint sampling turns.
    await page.waitForTimeout(3200);
    await writeFile(terminals.phase, 'working');
    await page.waitForTimeout(1200);
    await writeFile(terminals.phase, 'idle');
    await Promise.all([
      expect(firstEdge).toHaveAttribute('data-graph-result', 'sent'),
      expect(secondEdge).toHaveAttribute('data-graph-result', 'sent'),
    ]);
    await expect(firstEdge.locator('.result-name')).toHaveText('送信済み');
    expect(await secondEdge.locator('.shaft').evaluate(el => getComputedStyle(el).animationName)).toBe('none');
    for (const tab of [page, other]) {
      await expect(graphHistoryRegion(tab).getByRole('listitem')).toHaveCount(1);
      await expect(graphHistoryRegion(tab).locator('pre')).toHaveText('paired graph browser');
    }
    await expect.poll(async () => (await readFile(terminals.recorded)).toString('hex'))
      .toBe(Buffer.from('\x1b[200~paired graph browser\x1b[201~\r').toString('hex'));
    await expect(firstEdge).not.toHaveAttribute('data-graph-result');
    await expect(secondEdge).not.toHaveAttribute('data-graph-result');

    await graphHistoryRegion(page).getByRole('button', { name: '履歴を閉じる', exact: true }).click();
    await toggle(page).click();
    await graph(page).locator(`[data-graph-pane="${from}"]`).click();
    await expect(input(page)).toBeFocused();
    await input(page).press('x');
    await expect.poll(() => wire.bytes().at(-1)).toBe('x'.charCodeAt(0));
  } finally {
    await reduced.close();
  }
});

test('orders the retired Vue subscription before reopening and renews the active edge result', async ({ page, soda }) => {
  const delay = await delayGraphReplies(page), wire = frames(page);
  await twoPanes(page, soda);
  await open(page);
  await addTrigger(page);
  const link = await row(page, 'トリガ').getAttribute('data-graph-link');
  expect(link).toEqual(expect.any(String));
  await graphSubscription(wire, 0);
  await closeGraph(page);
  await expect.poll(() => {
    const request = unwatches(wire)[0];
    return request && (wire.received.find(frame => frame.id === request.id)?.result as { completed?: boolean })?.completed;
  }).toBe(true);

  const oldReply = delay.hold('graph_history_watch');
  await opener(page).click();
  const retired = await oldReply;
  const old = retired.message.result?.subscription_id;
  expect(old).toEqual(expect.any(String));
  await closeGraph(page);
  await opener(page).click();
  await expect(edges(page)).toHaveCount(1);
  expect(watches(wire)).toHaveLength(2);
  expect(unwatches(wire)).toHaveLength(1);
  const nextReply = delay.hold('graph_history_watch');
  retired.release();
  const next = await nextReply;
  const recent = next.message.result?.subscription_id;
  expect(recent).toEqual(expect.any(String));
  expect(recent).not.toBe(old);
  const operations = wire.sent.filter(frame =>
    frame.method === 'graph_history_watch' || frame.method === 'graph_history_unwatch');
  expect(operations.slice(-3).map(frame => frame.method)).toEqual([
    'graph_history_watch', 'graph_history_unwatch', 'graph_history_watch',
  ]);
  expect(operations.at(-2)!.params).toEqual({ subscription_id: old });
  next.release();

  const edge = edges(page).first();
  await edge.evaluate(element => {
    const changed: string[] = [];
    new MutationObserver(() => {
      const result = element.getAttribute('data-graph-result');
      if (result) changed.push(result);
      element.setAttribute('data-observed-results', JSON.stringify(changed));
    }).observe(element, { attributes: true, attributeFilter: ['data-graph-result'] });
  });
  delay.inject(graphEvent(old!, link!, 99, { at_ms: 12, result: 'failed', reason: 'partial' }));
  delay.inject(graphEvent(recent!, link!, 1, { at_ms: 12, result: 'waiting' }));
  await expect(edge).toHaveAttribute('data-graph-result', 'waiting');
  await expect(edge.locator('.result-name')).toHaveText('待機');
  await page.waitForTimeout(875);
  delay.inject(graphEvent(recent!, link!, 2, { at_ms: 13, result: 'skipped', reason: 'resolved' }));
  await expect(edge.filter({ hasText: '見送り' })).toHaveAttribute('data-graph-result', 'skipped');
  await page.waitForTimeout(725);
  await expect(edge).toHaveAttribute('data-graph-result', 'skipped');
  await expect(edge).toHaveAttribute('data-observed-results', '["waiting","skipped"]');
  await expect(edge).not.toHaveAttribute('data-graph-result');

  await open(page);
  delay.inject(graphEvent(recent!, link!, 3, { at_ms: 14, result: 'waiting' }));
  await expect(edge).toHaveAttribute('data-graph-result', 'waiting');
  await row(page, 'トリガ').getByRole('button', { name: '削除', exact: true }).click();
  await page.getByRole('button', { name: '線を削除する', exact: true }).click();
  await expect(edges(page)).toHaveCount(0);
  delay.inject(graphEvent(recent!, link!, 4, { at_ms: 15, result: 'waiting' }));
  await expect(edges(page)).toHaveCount(0);
  await closeGraph(page);
});

test('refreshes an open history after concurrent results and fences an old reply at a gap', async ({ page, soda }) => {
  const delay = await delayGraphReplies(page), wire = frames(page);
  await twoPanes(page, soda);
  await open(page);
  await addTrigger(page);
  const link = await row(page, 'トリガ').getAttribute('data-graph-link');
  expect(link).toEqual(expect.any(String));
  const observer = await graphSubscription(wire, 0);
  const history = graphHistoryRegion(page);
  const reads = () => wire.sent.filter(frame => frame.method === 'graph_history');
  const initialReply = delay.hold('graph_history');
  await row(page, 'トリガ').getByRole('button', { name: '履歴', exact: true }).click();
  const initial = await initialReply;
  const first = { link_id: link, at_ms: 12, result: 'sent', text: '一回目の配送' };
  const latest = { link_id: link, at_ms: 14, result: 'sent', text: '二回目の配送' };
  delay.inject(graphEvent(observer, link!, 0, first));
  delay.inject(graphEvent(observer, link!, 1, latest));
  await expect(edges(page).first()).toHaveAttribute('data-graph-result', 'sent');
  expect(reads()).toHaveLength(1);
  const followUpReply = delay.hold('graph_history');
  initial.release({ runs: [first] });
  const followUp = await followUpReply;
  followUp.release({ runs: [latest, first] });
  await expect(history.locator('pre')).toHaveText(['二回目の配送', '一回目の配送']);
  expect(reads()).toHaveLength(2);

  const heldHistory = delay.hold('graph_history');
  await history.getByRole('button', { name: '履歴を更新', exact: true }).click();
  const held = await heldHistory;
  // Arm an additional read in the old generation while the first response is held.
  delay.inject(graphEvent(observer, link!, 2, { at_ms: 15, result: 'waiting' }));
  await expect(edges(page).first()).toHaveAttribute('data-graph-result', 'waiting');
  const gapWatch = delay.hold('graph_history_watch');
  await delay.gap(observer);
  const recovery = await gapWatch;
  expect(recovery.message.result?.subscription_id).not.toBe(observer);
  await expect(history.getByRole('status')).toHaveText('配送履歴を読み込み中');
  expect(reads()).toHaveLength(3);

  const restoredHistory = delay.hold('graph_history');
  recovery.release();
  await expect.poll(() => reads().length).toBe(4);
  const restored = await restoredHistory;
  held.release({ runs: [{ ...latest, text: '旧購読から届いた行' }] });
  await expect(history.getByText('旧購読から届いた行')).toHaveCount(0);
  restored.release({ runs: [{ ...latest, at_ms: 18, text: '再購読後の配送履歴' }, first] });
  await expect(history.locator('pre')).toHaveText(['再購読後の配送履歴', '一回目の配送']);
  expect(reads()).toHaveLength(4);
  await history.getByRole('button', { name: '履歴を閉じる', exact: true }).click();
  await closeGraph(page);
});

test('shows one actual graph limit notice in each current view with and without the graph open', async ({ page, browser, soda }) => {
  test.setTimeout(60_000);
  const terminals = await codexGraphTerminals(soda.directory);
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, terminals.from);
  const from = await paneId(page);
  const created = await page.request.post(soda.url + '/api/v1/workspaces', {
    data: { cwd: soda.project, shell: terminals.to },
  });
  expect(created.status()).toBe(201);
  const to = (await created.json()).pane_id as string;
  await open(page);
  await add(page);
  await panel(page).getByRole('combobox', { name: '元の端末', exact: true }).selectOption(from);
  await panel(page).getByRole('combobox', { name: '先の端末', exact: true }).selectOption(to);
  await panel(page).getByLabel('出力を受け渡す', { exact: true }).uncheck();
  await prompt(page).fill('graph limit toast');
  await limit(page).fill('1');
  await save(page);
  const link = await row(page, 'トリガ').getAttribute('data-graph-link');
  expect(link).toEqual(expect.any(String));
  await closeGraph(page);
  await input(page).click();
  await expect(input(page)).toBeFocused();

  const context = await browser.newContext();
  try {
    const other = await context.newPage();
    const otherWire = frames(other);
    await login(other, soda);
    await opener(other).click();
    const otherRefresh = graph(other).getByRole('button', { name: '更新', exact: true });
    await expect(otherRefresh).toBeFocused();
    const [firstId, secondId] = await Promise.all([
      graphSubscription(wire, 0, 'graph_limit_watch'),
      graphSubscription(otherWire, 0, 'graph_limit_watch'),
    ]);
    expect(firstId).not.toBe(secondId);

    await page.waitForTimeout(3200);
    await writeFile(terminals.phase, 'working');
    await page.waitForTimeout(1200);
    await writeFile(terminals.phase, 'idle');
    const toast = (view: Page) => view.locator('[data-graph-limit-notice]');
    const region = (view: Page) => view.locator('[data-graph-limit-notices]');
    const caption = '連携の線（' + link!.slice(0, 8) + '）が上限の 1 回に達したので止めました。';
    await Promise.all([expect(toast(page)).toHaveText(caption), expect(toast(other)).toHaveText(caption)]);
    await expect(toast(page)).toHaveAttribute('data-graph-limit-notice', link!);
    await expect(toast(other)).toHaveAttribute('data-graph-limit-notice', link!);
    await expect(region(page)).toHaveAttribute('role', 'status');
    await expect(graph(other).locator('[data-graph-limit-notices]')).toHaveAttribute('aria-live', 'polite');
    await expect(graph(page)).toHaveCount(0);
    await expect(input(page)).toBeFocused();
    await expect(otherRefresh).toBeFocused();
    await expect.poll(async () => (await readFile(terminals.recorded)).toString('hex'))
      .toBe(Buffer.from('\x1b[200~graph limit toast\x1b[201~\r').toString('hex'));
    for (const [stream, subscription] of [[wire, firstId], [otherWire, secondId]] as const) {
      expect(stream.received.filter(frame => frame.event === 'graph_limit_reached')).toEqual([
        { event: 'graph_limit_reached', subscription_id: subscription, link_id: link, limit: 1 },
      ]);
    }

    await other.waitForTimeout(1500);
    await closeGraph(other);
    await expect(toast(other)).toHaveText(caption);
    await expect(graph(other)).toHaveCount(0);
    await opener(other).click();
    await expect(graph(other).locator('[data-graph-limit-notice]')).toHaveText(caption);
    await expect(otherRefresh).toBeFocused();
    await other.waitForTimeout(2550);
    await expect(toast(other)).toHaveCount(0, { timeout: 850 });
    await expect(otherRefresh).toBeFocused();
    await expect(toast(page)).toHaveCount(0);
  } finally {
    await context.close();
  }
});

test('coalesces graph limit refreshes around an initial read, a history recovery and a failed read', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const wire = frames(page), delay = await delayGraphReplies(page);
  await twoPanes(page, soda);
  await open(page);
  await addTrigger(page);
  const link = (await row(page, 'トリガ').getAttribute('data-graph-link'))!;
  const subscription = await graphSubscription(wire, 0, 'graph_limit_watch');
  await closeGraph(page);

  const initialPromise = delay.hold('graph_links_get');
  await opener(page).click();
  const initial = await initialPromise;
  const history = await graphSubscription(wire, 1);
  const initialReads = reads(wire).length;
  const initialWrites = changes(wire).length;
  const notices = page.locator('[data-graph-limit-notices]');
  const notify = async (limit: number) => {
    delay.inject(limitEvent(subscription, link, limit));
    await expect(notices).toContainText('上限の ' + limit + ' 回');
  };
  await notify(2);
  await notify(3);
  expect(reads(wire)).toHaveLength(initialReads);

  const passivePromise = delay.hold('graph_links_get');
  initial.release();
  const passive = await passivePromise;
  const stopped = withGraphPause(passive, true);
  expect(stopped.revision).toBe(initial.message.result?.revision);
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'false');
  await notify(4);
  await notify(5);
  expect(reads(wire)).toHaveLength(initialReads + 1);
  const coalescedPromise = delay.hold('graph_links_get');
  passive.release(stopped);
  const coalesced = await coalescedPromise;
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'true');
  coalesced.release(stopped);

  const recoveryPromise = delay.hold('graph_links_get');
  await delay.gap(history);
  const recovery = await recoveryPromise;
  expect(reads(wire)).toHaveLength(initialReads + 3);
  await notify(6);
  await notify(7);
  expect(reads(wire)).toHaveLength(initialReads + 3);
  const afterRecoveryPromise = delay.hold('graph_links_get');
  recovery.release(stopped);
  const afterRecovery = await afterRecoveryPromise;
  expect(reads(wire)).toHaveLength(initialReads + 4);
  afterRecovery.fail('unavailable');
  const warning = graph(page).getByText('連携線の現在の設定を読み込めませんでした。', { exact: true });
  await expect(warning).toBeVisible();
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'true');
  expect(changes(wire)).toHaveLength(initialWrites);

  const manualPromise = delay.hold('graph_links_get');
  await graph(page).getByRole('button', { name: '更新', exact: true }).click();
  const manual = await manualPromise;
  manual.release();
  await expect(warning).toHaveCount(0);
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'false');
  expect(reads(wire)).toHaveLength(initialReads + 5);
});

test('orders graph limit refreshes after an in-progress save and discards a read started before a save', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const wire = frames(page), delay = await delayGraphReplies(page);
  await twoPanes(page, soda);
  await open(page);
  await addTrigger(page);
  const link = (await row(page, 'トリガ').getAttribute('data-graph-link'))!;
  const subscription = await graphSubscription(wire, 0, 'graph_limit_watch');
  const notices = page.locator('[data-graph-limit-notices]');
  const notify = async (limit: number) => {
    delay.inject(limitEvent(subscription, link, limit));
    await expect(notices).toContainText('上限の ' + limit + ' 回');
  };

  await edit(page);
  await prompt(page).fill('一回目の保存');
  const writePromise = delay.hold('graph_links_update');
  const firstReadCount = reads(wire).length;
  const firstWriteCount = changes(wire).length;
  await save(page);
  const write = await writePromise;
  await notify(2);
  await notify(3);
  expect(reads(wire)).toHaveLength(firstReadCount + 1);
  const afterWritePromise = delay.hold('graph_links_get');
  write.release();
  const afterWrite = await afterWritePromise;
  afterWrite.release(withGraphPause(afterWrite, true));
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'true');
  await expect(row(page, 'トリガ').getByRole('button', { name: '再開', exact: true })).toBeEnabled();
  expect(reads(wire)).toHaveLength(firstReadCount + 2);
  expect(changes(wire)).toHaveLength(firstWriteCount + 1);

  await edit(page);
  await prompt(page).fill('二回目の保存');
  const passivePromise = delay.hold('graph_links_get');
  await notify(4);
  const passive = await passivePromise;
  await notify(5);
  await save(page);
  await expect(panel(page).getByText('線の設定を確認・保存中')).toBeVisible();
  expect(reads(wire)).toHaveLength(firstReadCount + 3);

  // This reply has the same revision, but represents the state before the save started.
  // The subsequent ordinary read still shows stopped until the write is released.
  const ordinaryPromise = delay.hold('graph_links_get');
  passive.release(withGraphPause(passive, false));
  const ordinary = await ordinaryPromise;
  expect(ordinary.message.result?.revision).toBe(passive.message.result?.revision);
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'true');
  const nextWritePromise = delay.hold('graph_links_update');
  ordinary.release(withGraphPause(ordinary, true));
  const nextWrite = await nextWritePromise;
  const lastReadPromise = delay.hold('graph_links_get');
  nextWrite.release(withGraphPause(nextWrite, true));
  const lastRead = await lastReadPromise;
  lastRead.release(withGraphPause(lastRead, true));
  await expect(row(page, 'トリガ').getByRole('button', { name: '再開', exact: true })).toBeEnabled();
  await expect(panel(page).getByText('線の設定を保存しました。', { exact: true })).toBeVisible();
  expect(reads(wire)).toHaveLength(firstReadCount + 5);
  expect(changes(wire)).toHaveLength(firstWriteCount + 2);

  await edit(page);
  await prompt(page).fill('送信前に取り消す保存');
  const beforeCancelPromise = delay.hold('graph_links_get');
  await notify(6);
  const beforeCancel = await beforeCancelPromise;
  await save(page);
  await expect(panel(page).getByText('線の設定を確認・保存中')).toBeVisible();
  await toggle(page).click();
  const discard = page.getByRole('dialog', { name: '変更を破棄しますか？' });
  await discard.getByRole('button', { name: '変更を破棄する', exact: true }).click();
  await expect(prompt(page)).toHaveCount(0);
  const afterCancelPromise = delay.hold('graph_links_get');
  beforeCancel.release(withGraphPause(beforeCancel, false));
  const afterCancel = await afterCancelPromise;
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'true');
  afterCancel.release(withGraphPause(afterCancel, true));
  expect(reads(wire)).toHaveLength(firstReadCount + 7);
  expect(changes(wire)).toHaveLength(firstWriteCount + 2);
});

test('fences old graph limit reads after reopening and across an ordinary connection change', async ({ page, soda }) => {
  test.setTimeout(60_000);
  await keepGraphSockets(page);
  const wire = frames(page), delay = await delayGraphReplies(page);
  await twoPanes(page, soda);
  await open(page);
  await addTrigger(page);
  const link = (await row(page, 'トリガ').getAttribute('data-graph-link'))!;
  const subscription = await graphSubscription(wire, 0, 'graph_limit_watch');
  await closeGraph(page);

  const closedReads = reads(wire).length;
  delay.inject(limitEvent(subscription, link, 2));
  await expect(page.locator('[data-graph-limit-notices]')).toContainText('上限の 2 回');
  expect(reads(wire)).toHaveLength(closedReads);
  await opener(page).click();
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'false');
  expect(reads(wire)).toHaveLength(closedReads + 1);

  const oldPromise = delay.hold('graph_links_get');
  delay.inject(limitEvent(subscription, link, 3));
  const old = await oldPromise;
  await closeGraph(page);
  const newPromise = delay.hold('graph_links_get');
  await opener(page).click();
  old.release(withGraphPause(old, false));
  const newGraph = await newPromise;
  expect(newGraph.message.result?.revision).toBe(old.message.result?.revision);
  newGraph.release(withGraphPause(newGraph, true));
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'true');
  expect(reads(wire)).toHaveLength(closedReads + 3);

  const disconnectedPromise = delay.hold('graph_links_get');
  delay.inject(limitEvent(subscription, link, 4));
  const disconnected = await disconnectedPromise;
  const releasePrevious = await retainGraphReceiver(page);
  await disconnected.close();
  await expect(graph(page)).toHaveCount(0);
  const nextSubscription = await graphSubscription(wire, 1, 'graph_limit_watch');
  expect(nextSubscription).not.toBe(subscription);
  await expect(opener(page)).toBeEnabled();
  await open(page);
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'false');
  await expect(row(page, 'トリガ').getByRole('button', { name: '一時停止', exact: true })).toBeEnabled();
  await releasePrevious({ id: disconnected.message.id, result: withGraphPause(disconnected, true) });
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'false');
  await expect(row(page, 'トリガ').getByRole('button', { name: '一時停止', exact: true })).toBeEnabled();
});

test('shows the actual graph limit stop at the same revision and keeps the current draft and focus', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const terminals = await codexGraphTerminals(soda.directory);
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, terminals.from);
  const from = await paneId(page);
  const created = await page.request.post(soda.url + '/api/v1/workspaces', {
    data: { cwd: soda.project, shell: terminals.to },
  });
  expect(created.status()).toBe(201);
  const to = (await created.json()).pane_id as string;
  await open(page);
  await add(page);
  await panel(page).getByRole('combobox', { name: '元の端末', exact: true }).selectOption(from);
  await panel(page).getByRole('combobox', { name: '先の端末', exact: true }).selectOption(to);
  await panel(page).getByLabel('出力を受け渡す', { exact: true }).uncheck();
  await prompt(page).fill('verified graph limit');
  await limit(page).fill('1');
  await save(page);

  const edge = edges(page).and(page.locator(`[data-graph-from="${from}"][data-graph-to="${to}"]`));
  await expect(edge).toHaveAttribute('data-graph-paused', 'false');
  const link = (await edge.getAttribute('data-graph-edge'))!;
  const before = wire.received.find(frame => frame.id === changes(wire).at(-1)?.id)?.result as GraphLinks;
  expect(before.links.find(item => item.id === link)?.paused).toBe(false);
  await edit(page);
  await limit(page).fill('9');
  await prompt(page).fill('保存前の下書き');
  await expect(prompt(page)).toBeFocused();
  const readCount = reads(wire).length, writeCount = changes(wire).length;
  const terminalInput = wire.bytes();
  const subscription = await graphSubscription(wire, 0, 'graph_limit_watch');

  await page.waitForTimeout(3200);
  await writeFile(terminals.phase, 'working');
  await page.waitForTimeout(1200);
  await writeFile(terminals.phase, 'idle');
  await expect.poll(async () => (await readFile(terminals.recorded)).toString('hex'))
    .toBe(Buffer.from('\x1b[200~verified graph limit\x1b[201~\r').toString('hex'));
  await expect(edge).toHaveAttribute('data-graph-paused', 'true');
  const resume = row(page, 'トリガ').getByRole('button', { name: '再開', exact: true });
  await expect(resume).toBeVisible();
  await expect(button(page, '最新の設定を使う')).toBeVisible();
  await expect(prompt(page)).toHaveValue('保存前の下書き');
  await expect(limit(page)).toHaveValue('9');
  await expect(prompt(page)).toBeFocused();
  expect(wire.received.filter(frame => frame.event === 'graph_limit_reached')).toEqual([limitEvent(subscription, link, 1)]);
  expect(reads(wire)).toHaveLength(readCount + 1);
  expect(changes(wire)).toHaveLength(writeCount);
  expect(wire.bytes()).toEqual(terminalInput);
  const current = wire.received.find(frame => frame.id === reads(wire).at(-1)?.id)?.result as GraphLinks;
  expect(current.revision).toBe(before.revision);
  expect(current.links.find(item => item.id === link)?.paused).toBe(true);

  await button(page, '編集を取り消す').click();
  await page.getByRole('button', { name: '変更を破棄する', exact: true }).click();
  await resume.click();
  await expect(edge).toHaveAttribute('data-graph-paused', 'false');
  await expect(row(page, 'トリガ').getByRole('button', { name: '一時停止', exact: true })).toBeEnabled();
  expect(changes(wire)).toHaveLength(writeCount + 1);
  expect(changes(wire).at(-1)?.params).toEqual({
    base_revision: before.revision, operations: [{ op: 'pause_link', id: link, paused: false }],
  });
});

test('shows a lowered graph limit only in other current views after an actual delivery', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const terminals = await codexGraphTerminals(soda.directory);
  const editorWire = frames(page);
  await login(page, soda);
  await create(page, soda, terminals.from);
  const from = await paneId(page);
  const created = await page.request.post(soda.url + '/api/v1/workspaces', {
    data: { cwd: soda.project, shell: terminals.to },
  });
  expect(created.status()).toBe(201);
  const to = (await created.json()).pane_id as string;
  await open(page);
  await add(page);
  await panel(page).getByRole('combobox', { name: '元の端末', exact: true }).selectOption(from);
  await panel(page).getByRole('combobox', { name: '先の端末', exact: true }).selectOption(to);
  await panel(page).getByLabel('出力を受け渡す', { exact: true }).uncheck();
  await prompt(page).fill('lower saved cap');
  await limit(page).fill('3');
  await save(page);
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'false');
  const link = (await row(page, 'トリガ').getAttribute('data-graph-link'))!;

  const observer = await page.context().newPage();
  const closed = await page.context().newPage();
  try {
    const observerWire = frames(observer), closedWire = frames(closed);
    await Promise.all([observer.goto(soda.url), closed.goto(soda.url)]);
    await expect(observer.locator('.connection')).toHaveText('接続済み');
    await expect(closed.locator('.connection')).toHaveText('接続済み');
    await open(observer);
    await expect(edges(observer)).toHaveAttribute('data-graph-paused', 'false');
    await input(closed).click();
    await expect(input(closed)).toBeFocused();
    const registrations = await Promise.all([editorWire, observerWire, closedWire]
      .map(wire => graphSubscription(wire, 0, 'graph_limit_watch')));
    expect(new Set(registrations).size).toBe(3);

    await page.waitForTimeout(3200);
    await writeFile(terminals.phase, 'working');
    await page.waitForTimeout(1200);
    await writeFile(terminals.phase, 'idle');
    await expect.poll(async () => (await readFile(terminals.recorded)).toString('hex'))
      .toBe(Buffer.from('\x1b[200~lower saved cap\x1b[201~\r').toString('hex'));
    await row(page, 'トリガ').getByRole('button', { name: '履歴', exact: true }).click();
    await expect(graphHistoryRegion(page).locator('pre')).toHaveText('lower saved cap');
    await graphHistoryRegion(page).getByRole('button', { name: '履歴を閉じる', exact: true }).click();
    await expect(edges(page)).toHaveAttribute('data-graph-paused', 'false');

    await edit(page);
    await limit(page).fill('1');
    const beforeEditor = reads(editorWire).length;
    const beforeObserver = reads(observerWire).length;
    const beforeClosed = reads(closedWire).length;
    await save(page);

    const notice = (view: Page) => view.locator('[data-graph-limit-notice]');
    const caption = '連携の線（' + link.slice(0, 8) + '）が上限の 1 回に達したので止めました。';
    await Promise.all([
      expect(notice(observer)).toHaveText([caption]), expect(notice(closed)).toHaveText([caption]),
      expect(edges(page)).toHaveAttribute('data-graph-paused', 'true'),
      expect(edges(observer)).toHaveAttribute('data-graph-paused', 'true'),
    ]);
    for (const view of [page, observer]) {
      await expect(row(view, 'トリガ').getByRole('button', { name: '再開', exact: true })).toBeEnabled();
    }
    await expect(notice(page)).toHaveCount(0);
    await expect(graph(closed)).toHaveCount(0);
    await expect(input(closed)).toBeFocused();
    expect(reads(editorWire)).toHaveLength(beforeEditor + 1);
    expect(reads(observerWire)).toHaveLength(beforeObserver + 1);
    expect(reads(closedWire)).toHaveLength(beforeClosed);
    const notifications = (wire: ReturnType<typeof frames>) => wire.received.filter(frame => frame.event === 'graph_limit_reached');
    expect(notifications(editorWire)).toEqual([]);
    expect(notifications(observerWire)).toEqual([limitEvent(registrations[1]!, link, 1)]);
    expect(notifications(closedWire)).toEqual([limitEvent(registrations[2]!, link, 1)]);

    await opener(closed).click();
    await expect(edges(closed)).toHaveAttribute('data-graph-paused', 'true');
    expect(reads(closedWire)).toHaveLength(beforeClosed + 1);
  } finally {
    await Promise.all([observer.close(), closed.close()]);
  }
});

test('pointer placement previews the edge, Escape cancels, and the server corrects the committed position', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, '/bin/sh');
  const first = await paneId(page);
  const peers: string[] = [];
  for (let i = 0; i < 2; i++) {
    const response = await page.request.post(soda.url + '/api/v1/workspaces', {
      headers: { Origin: soda.url }, data: { cwd: soda.project, shell: '/bin/sh' },
    });
    expect(response.status()).toBe(201);
    peers.push((await response.json()).pane_id);
  }
  const [second, third] = peers as [string, string];
  const node = (id: string) => graph(page).locator(`button[data-graph-pane="${id}"]`);
  const a = node(first), b = node(second), c = node(third);
  const xy = (row: ReturnType<typeof node>) => row.evaluate(button => {
    const element = button as HTMLElement;
    return [parseFloat(element.style.left), parseFloat(element.style.top)];
  });
  const moves = () => wire.sent.filter(frame => frame.method === 'graph_arrangement_move');

  await open(page);
  await add(page);
  await panel(page).getByRole('combobox', { name: '元の端末', exact: true }).selectOption(first);
  await panel(page).getByRole('combobox', { name: '先の端末', exact: true }).selectOption(second);
  await save(page);
  await expect(edges(page)).toHaveCount(1);
  await button(page, '線の管理を閉じる').click();
  await expect(a).toBeEnabled();
  const shaft = edges(page).locator('.shaft');
  const endpoints = () => shaft.evaluate(node => {
    const path = node as SVGPathElement;
    const start = path.getPointAtLength(0), end = path.getPointAtLength(path.getTotalLength());
    return [start.x, start.y, end.x, end.y];
  });
  const original = await endpoints();
  const displacement = async () => Math.max(...(await endpoints()).map((point, index) => Math.abs(point - original[index]!)));
  await expect.poll(() => xy(a)).toEqual([40, 60]);
  await expect.poll(() => xy(b)).toEqual([40, -100]);
  await expect.poll(() => xy(c)).toEqual([40, 220]);

  async function holdOverOther() {
    const from = (await a.boundingBox())!;
    const to = (await b.boundingBox())!;
    await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
    await page.mouse.down();
    await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 5 });
    await expect.poll(() => xy(a)).toEqual([40, -100]);
    await expect.poll(displacement).toBeGreaterThan(1);
  }

  await holdOverOther();
  expect(moves()).toHaveLength(0);
  await page.keyboard.press('Escape');
  await page.mouse.up();
  await expect(graph(page)).toBeVisible();
  await expect.poll(() => xy(a)).toEqual([40, 60]);
  await expect.poll(displacement).toBeLessThan(.1);
  expect(moves()).toHaveLength(0);

  await holdOverOther();
  await page.mouse.up();
  await expect.poll(() => xy(a)).toEqual([40, -260]);
  expect(moves()).toHaveLength(1);
  expect((moves()[0]!.params as { moves: unknown[] }).moves).toEqual([{ pane_id: first, x: 40, y: -100 }]);
  expect(await xy(b)).toEqual([40, -100]);
  expect(await xy(c)).toEqual([40, 220]);
  await expect(a).toBeFocused();

  await a.press('Shift+ArrowRight');
  await expect.poll(() => xy(a)).toEqual([140, -260]);
  await expect.poll(() => moves().length).toBe(2);
  await expect(a).not.toHaveAttribute('aria-disabled', 'true');
  await expect(a).toBeFocused();
});

test('placement rereads two real connection conflicts and never replays an unknown result', async ({ page, browser, soda }) => {
  test.setTimeout(60_000);
  const captured: { method: string; id: number; params?: { base_revision?: number } }[] = [];
  const readRevisions = new Map<number, number>();
  let unknown = false, blockedAttempt = 0;
  let release: (() => void) | undefined;
  await page.routeWebSocket('**/api/v1/ws', route => {
    const remote = route.connectToServer();
    const commands = new Map<number, string>();
    route.onMessage(message => {
      if (typeof message === 'string') {
        const request = JSON.parse(message) as typeof captured[number];
        if (request.id && request.method) commands.set(request.id, request.method);
        captured.push(request);
        if (request.method === 'graph_arrangement_move' && moves().length === blockedAttempt) {
          release = () => remote.send(message);
          return;
        }
      }
      remote.send(message);
    });
    remote.onMessage(message => {
      if (typeof message === 'string') {
        const answer = JSON.parse(message) as { id?: number; event?: string; result?: { revision?: number } };
        // Hold the editor's revision hints to exercise an intentionally stale request.
        if (answer.event === 'graph_settings_changed') return;
        const method = answer.id === undefined ? undefined : commands.get(answer.id);
        if (answer.id !== undefined) commands.delete(answer.id);
        if (method === 'graph_arrangement_get' && answer.result?.revision !== undefined)
          readRevisions.set(answer.id!, answer.result.revision);
        if (unknown && method === 'graph_arrangement_move' && answer.result) {
          unknown = false;
          route.send(JSON.stringify({ id: answer.id, error: { code: 'outcome_unknown' } }));
          return;
        }
      }
      route.send(message);
    });
  });
  const moves = () => captured.filter(request => request.method === 'graph_arrangement_move');
  const reads = () => captured.filter(request => request.method === 'graph_arrangement_get');

  await login(page, soda);
  await create(page, soda, '/bin/sh');
  const id = await paneId(page);
  await page.getByRole('button', { name: '＋ タブ追加', exact: true }).click();
  await page.getByRole('button', { name: '作成して起動', exact: true }).click();
  await expect(input(page)).toBeFocused();
  const node = (inPage: Page) => graph(inPage).locator(`button[data-graph-pane="${id}"]`);
  const x = (inPage: Page) => node(inPage).evaluate(button => parseFloat((button as HTMLElement).style.left));
  const alert = graph(page).getByRole('alert');
  await open(page);
  await addTrigger(page);
  await expect(edges(page)).toHaveAttribute('data-graph-paused', 'false');
  await button(page, '線の管理を閉じる').click();
  await expect(node(page)).toBeEnabled();
  await expect.poll(() => x(page)).toBe(40);

  const second = await browser.newContext();
  try {
    const peer = await second.newPage();
    await login(peer, soda);
    await open(peer, false);
    const pause = button(peer, '全体を一時停止');
    const resume = button(peer, '全体を再開');
    await pause.click();
    await expect(resume).toBeEnabled();

    await node(page).press('ArrowRight');
    await expect.poll(() => moves().length).toBe(2);
    const retryRevision = readRevisions.get(reads().at(-1)!.id);
    expect(retryRevision).toBeGreaterThan(moves()[0]!.params!.base_revision!);
    expect(moves()[1]!.params!.base_revision).toBe(retryRevision);
    await expect(node(page)).not.toHaveAttribute('aria-disabled', 'true');
    await expect.poll(() => x(page)).toBe(60);
    await expect(alert).toHaveCount(0);
    await expect(edges(page)).toHaveAttribute('data-graph-paused', 'true');

    await button(peer, '線の管理を閉じる').click();
    await graph(peer).getByRole('button', { name: '更新', exact: true }).click();
    await expect.poll(() => x(peer)).toBe(60);
    await expect(node(peer)).toBeEnabled();
    await node(peer).press('Shift+ArrowRight');
    await expect.poll(() => x(peer)).toBe(160);
    await expect(node(peer)).not.toHaveAttribute('aria-disabled', 'true');
    await node(page).press('ArrowRight');
    await expect(alert).toContainText('別の画面で配置が変更');
    await expect.poll(() => x(page)).toBe(160);
    expect(moves()).toHaveLength(3);

    unknown = true;
    const readBeforeUnknown = reads().length;
    await node(page).press('ArrowRight');
    await expect(alert).toContainText('保存結果が不明');
    await expect(node(page)).not.toHaveAttribute('aria-disabled', 'true');
    await expect.poll(() => x(page)).toBe(180);
    expect(reads()).toHaveLength(readBeforeUnknown + 1);
    expect(moves()).toHaveLength(4);
    await expect(node(page)).toBeFocused();

    await open(peer, false);
    await resume.click();
    await expect(pause).toBeEnabled();
    blockedAttempt = moves().length + 2;
    const readBeforeRetry = reads().length;
    await node(page).press('ArrowRight');
    await expect.poll(() => typeof release).toBe('function');
    await pause.click();
    await expect(resume).toBeEnabled();
    release!();
    release = undefined;
    await expect(alert).toContainText('別の画面で配置が変更');
    expect(reads()).toHaveLength(readBeforeRetry + 2);
    expect(moves()).toHaveLength(blockedAttempt);
    await expect.poll(() => x(page)).toBe(180);
    await expect(node(page)).toBeFocused();
  } finally {
    release?.();
    await second.close();
  }
});

for (const change of ['tab membership', 'frame members'] as const) {
  test(`placement refuses to replay a stale move after a change in ${change}`, async ({ page, browser, soda }) => {
    const requests = new Map<number, string>();
    const moves: { base_revision: number; moves: { pane_id: string }[] }[] = [];
    let release: (() => void) | undefined;
    let membership: string | undefined;
    let recovered: { revision: number; positions: { pane_id: string; x: number; y: number }[] } | undefined;
    await page.routeWebSocket('**/api/v1/ws', route => {
      const remote = route.connectToServer();
      route.onMessage(message => {
        if (typeof message === 'string') {
          const request = JSON.parse(message);
          if (request.id) requests.set(request.id, request.method);
          if (request.method === 'graph_arrangement_move') {
            moves.push(request.params);
            if (moves.length === 1) {
              release = () => remote.send(message);
              return;
            }
          }
        }
        remote.send(message);
      });
      remote.onMessage(message => {
        if (typeof message !== 'string') { route.send(message); return; }
        const response = JSON.parse(message);
        const method = requests.get(response.id);
        requests.delete(response.id);
        if (method === 'graph_arrangement_get' && response.result && moves.length) {
          recovered = response.result;
          if (membership) {
            // The Linux workspace operations preserve a pane's tab identity.
            // Deliver a bare membership change on the real conflict readback.
            response.result.workspaces[0].tabs[0].tab_id = membership;
          }
          route.send(JSON.stringify(response));
          return;
        }
        route.send(message);
      });
    });
    await login(page, soda);
    await create(page, soda, '/bin/sh');
    const id = await paneId(page);
    await opener(page).click();
    const node = (where: Page, pane: string) => graph(where).locator(`button[data-graph-pane="${pane}"]`);
    const initial = node(page, id);
    const point = () => initial.evaluate((element, paneId) => {
      const style = (element as HTMLElement).style;
      return { pane_id: paneId, x: parseFloat(style.left), y: parseFloat(style.top) };
    }, id);
    await expect(initial).toBeEnabled();
    const original = await point();
    const frame = graph(page).locator('[data-graph-workspace]');
    const workspace = (await frame.getAttribute('data-graph-workspace'))!;
    const context = await browser.newContext();
    try {
      const peer = await context.newPage();
      await login(peer, soda);
      let added: string | undefined;
      if (change === 'tab membership') {
        await open(peer, false);
        await initial.press('ArrowRight');
        await expect.poll(() => typeof release).toBe('function');
        await button(peer, '全体を一時停止').click();
        await expect(button(peer, '全体を再開')).toBeEnabled();
        membership = await page.evaluate(() => crypto.randomUUID());
      } else {
        await opener(peer).click();
        await expect(node(peer, id)).toBeEnabled();
        const title = (await frame.locator('h3').boundingBox())!;
        await page.mouse.move(title.x + 10, title.y + title.height / 2);
        await page.mouse.down();
        await page.mouse.move(title.x + 70, title.y + title.height / 2, { steps: 4 });
        await page.mouse.up();
        await expect.poll(() => typeof release).toBe('function');
        const created = await peer.request.post(soda.url + '/api/v1/workspace-operations', {
          headers: { Origin: soda.url },
          data: { op: 'add_tab', workspace_id: workspace, cwd: soda.project, shell: '/bin/sh' },
        });
        expect(created.status()).toBe(200);
        added = (await created.json()).pane_id;
        expect(added).toBeTruthy();
        await graph(peer).getByRole('button', { name: '更新', exact: true }).click();
        await expect(node(peer, added!)).toBeEnabled();
      }
      release!();
      release = undefined;
      await expect(graph(page).getByRole('alert')).toContainText('別の画面で配置が変更');
      await expect.poll(point).toEqual(original);
      expect(recovered?.revision).toBeGreaterThan(moves[0]!.base_revision);
      expect(recovered?.positions).toContainEqual(original);
      expect(moves.map(move => move.moves.map(point => point.pane_id))).toEqual([[id]]);
      if (added) await expect(node(page, added)).toBeEnabled();
    } finally {
      release?.();
      await context.close();
    }
  });
}

test('draws an edge between the canvas card and an unplaced card in the list', async ({ page, soda }) => {
  let unplaced = '';
  await page.routeWebSocket('**/api/v1/ws', route => {
    const remote = route.connectToServer();
    const reads = new Set<number>();
    route.onMessage(message => {
      if (typeof message === 'string') {
        const request = JSON.parse(message) as { id: number; method: string };
        if (request.method === 'graph_arrangement_get') reads.add(request.id);
      }
      remote.send(message);
    });
    remote.onMessage(message => {
      if (typeof message === 'string') {
        const answer = JSON.parse(message) as { id: number; result?: { positions: { pane_id: string }[]; unplaced: string[] } };
        if (reads.delete(answer.id) && answer.result && unplaced) {
          answer.result.positions = answer.result.positions.filter(point => point.pane_id !== unplaced);
          answer.result.unplaced.push(unplaced);
          route.send(JSON.stringify(answer));
          return;
        }
      }
      route.send(message);
    });
  });
  const { first, second } = await twoPanes(page, soda);
  unplaced = second;
  await open(page);
  await addTrigger(page);
  await button(page, '線の管理を閉じる').click();
  await expect(graph(page).locator(`.placement-viewport [data-graph-pane="${first}"]`)).toBeVisible();
  await expect(graph(page).locator(`.graph-workspace [data-graph-pane="${second}"]`)).toBeVisible();
  await expect(edges(page)).toHaveCount(1);
  await expect(edges(page).locator('.shaft')).toHaveAttribute('d', /^M [\d.]+ [\d.]+ L [\d.]+ [\d.]+$/);
  await expect(graph(page).getByRole('list', { name: '現在の連携線' })).toContainText(second.slice(0, 8));
});
