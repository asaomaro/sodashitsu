import { expect, type Page } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { activePane, command, create, frames, input, login, root, test, type Harness } from './harness';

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
      const canvas = edge.closest('.graph-canvas')!;
      const origin = canvas.getBoundingClientRect();
      const pane = (id: string | null) => canvas.querySelector(`button[data-graph-pane="${id}"]`)!.getBoundingClientRect();
      const start = (edge.querySelector('.shaft') as SVGPathElement).getPointAtLength(0);
      const tip = (edge.querySelector('.head') as SVGPathElement).getPointAtLength(0);
      function onBorder(point: DOMPoint, node: DOMRect): boolean {
        const x = point.x + origin.left, y = point.y + origin.top;
        const distances = [x - node.left, node.right - x, y - node.top, node.bottom - y];
        return Math.abs(Math.min(...distances)) < 1;
      }
      return onBorder(start, pane(edge.getAttribute('data-graph-from'))) &&
        onBorder(tip, pane(edge.getAttribute('data-graph-to')));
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

type GraphMethod = 'graph_links_get' | 'graph_links_update' | 'graph_history';
interface HeldGraphReply {
  message: { id: number; result?: { revision?: number; runs?: unknown[] } };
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
  await page.routeWebSocket('**/api/v1/ws', route => {
    const server = route.connectToServer();
    const requests = new Map<number, GraphMethod>();
    sockets++;
    route.onMessage(raw => {
      if (typeof raw === 'string') {
        const frame = JSON.parse(raw);
        if (frame.method === 'graph_links_get' || frame.method === 'graph_links_update' || frame.method === 'graph_history') {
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
  await add(page);
  await prompt(page).fill('未送信の下書き {output}');
  const wait = delay.hold('graph_links_get');
  await save(page);
  const held = await wait;
  expect(held.message.result?.revision).toBe(0);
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
  const owner = delay.sockets();
  await add(page);
  let pending = delay.hold('graph_links_update');
  await save(page);
  const same = await pending;
  expect(same.message.result?.revision).toBe(1);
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
  expect(past.message.result?.revision).toBe(2);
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
  await addTrigger(page);
  await add(page);
  await expect(panel(page).getByRole('combobox', { name: '先の端末', exact: true }).locator(`option[value="${second}"]`)).toHaveCount(1);
  const pending = delay.hold('graph_links_get');
  await button(page, '線を更新').click();
  const old = await pending;
  expect(old.message.result?.revision).toBe(1);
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
