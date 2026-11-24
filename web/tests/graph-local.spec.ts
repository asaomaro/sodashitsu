import { expect, type Locator, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { mkdir, symlink } from 'node:fs/promises';
import { join } from 'node:path';
import { activePane, create, frames, input, login, output, test } from './harness';

const openButton = (page: Page) => page.getByRole('button', { name: '連携グラフ', exact: true });
const graph = (page: Page) => page.getByRole('dialog', { name: '連携グラフ', exact: true });
const card = (page: Page, pane: string) => graph(page).locator(`[data-graph-pane="${pane}"]`);
const refresh = (page: Page) => graph(page).getByRole('button', { name: '更新', exact: true });
const worktree = (page: Page) => graph(page).locator('[data-graph-worktree]');
const workspaceFrame = (page: Page, workspace: string) => graph(page).locator(`[data-graph-workspace="${workspace}"]`);

function readFrame(frame: Locator) {
  return frame.evaluate(element => {
    const style = (element as HTMLElement).style;
    const x = parseFloat(style.left), y = parseFloat(style.top);
    return { x, y, right: x + parseFloat(style.width), bottom: y + parseFloat(style.height) };
  });
}

test('real Git worktree frames follow only their positioned member workspaces', async ({ page, browser, soda }) => {
  test.setTimeout(60_000);
  const mainPath = join(soda.project, 'main');
  const onePath = join(soda.project, 'linked one');
  const twoPath = join(soda.project, 'linked two');
  const aliasPath = join(soda.project, 'one alias');
  const standalonePath = join(soda.project, 'standalone');
  await mkdir(mainPath);
  await mkdir(standalonePath);
  const git = (...args: string[]) => execFileSync('git', [
    '-C', mainPath, '-c', 'user.name=Sodashitsu graph fixture', '-c', 'user.email=graph@example.invalid', ...args,
  ]);
  git('init', '-q', '-b', 'main');
  git('commit', '-qm', 'test', '--allow-empty');
  git('worktree', 'add', '-qb', 'one', onePath);
  git('worktree', 'add', '-qb', 'two', twoPath);
  await symlink(onePath, aliasPath);

  const wire = frames(page);
  await login(page, soda);
  const createAt = async (cwd: string, shell = '/bin/sh'): Promise<{ workspace_id: string; pane_id: string }> => {
    const response = await page.request.post(soda.url + '/api/v1/workspaces', {
      headers: { Origin: soda.url }, data: { cwd, shell },
    });
    expect(response.status()).toBe(201);
    return response.json();
  };
  const one = await createAt(onePath), main = await createAt(mainPath), two = await createAt(twoPath, '/bin/false');
  const alias = await createAt(aliasPath), standalone = await createAt(standalonePath);
  await openButton(page).click();
  await expect(worktree(page)).toBeVisible();
  await expect(worktree(page)).toHaveCount(1);
  await expect(worktree(page).locator('strong')).toHaveText(main.workspace_id.slice(0, 8));
  await expect(worktree(page)).toContainText('3 worktree');
  await expect(card(page, two.pane_id)).toContainText('停止中');
  const key = (await worktree(page).getAttribute('data-graph-worktree'))!;
  expect(key).toMatch(/^[A-Za-z0-9_-]{43}$/);
  const readLatestGroup = () => {
    const reads = wire.sent.filter(message => message.method === 'graph_arrangement_get');
    const result = wire.received.find(message => message.id === reads.at(-1)?.id)?.result;
    return (result as { worktree_frames?: Array<{ key: string; workspace_ids: string[] }> } | undefined)?.worktree_frames?.[0];
  };
  expect(readLatestGroup()?.workspace_ids).toEqual([main.workspace_id, one.workspace_id, two.workspace_id]);
  await expect(workspaceFrame(page, alias.workspace_id)).toBeVisible();
  await expect(workspaceFrame(page, standalone.workspace_id)).toBeVisible();
  const initial = await readFrame(worktree(page));
  let topmost = main, rightmost = main;
  let topY = Infinity, rightX = -Infinity;
  for (const member of [main, one, two]) {
    const rect = await readFrame(workspaceFrame(page, member.workspace_id));
    expect(rect.x).toBeGreaterThan(initial.x);
    expect(rect.y).toBeGreaterThan(initial.y);
    expect(rect.right).toBeLessThan(initial.right);
    expect(rect.bottom).toBeLessThan(initial.bottom);
    if (rect.y < topY) { topmost = member; topY = rect.y; }
    if (rect.right > rightX) { rightmost = member; rightX = rect.right; }
  }
  await expect(worktree(page)).toHaveCSS('pointer-events', 'none');
  await graph(page).getByRole('button', { name: '全体を表示', exact: true }).click();
  const fitted = (await worktree(page).boundingBox())!;
  const viewport = (await graph(page).locator('.placement-viewport').boundingBox())!;
  expect(fitted.x).toBeGreaterThanOrEqual(viewport.x);
  expect(fitted.y).toBeGreaterThanOrEqual(viewport.y);
  expect(fitted.x + fitted.width).toBeLessThanOrEqual(viewport.x + viewport.width + 1);
  expect(fitted.y + fitted.height).toBeLessThanOrEqual(viewport.y + viewport.height + 1);

  const moving = card(page, topmost.pane_id);
  const point = (await moving.boundingBox())!;
  await page.mouse.move(point.x + point.width / 2, point.y + point.height / 2);
  await page.mouse.down();
  await page.mouse.move(point.x + point.width / 2, point.y + point.height / 2 - 36, { steps: 4 });
  await expect.poll(async () => (await readFrame(worktree(page))).y).toBeLessThan(initial.y);
  await page.keyboard.press('Escape');
  await page.mouse.up();
  await expect.poll(() => readFrame(worktree(page))).toEqual(initial);
  expect(wire.sent.filter(message => message.method === 'graph_arrangement_move')).toHaveLength(0);

  const observerContext = await browser.newContext();
  try {
    const observer = await observerContext.newPage();
    await login(observer, soda);
    await openButton(observer).click();
    await expect(worktree(observer)).toHaveAttribute('data-graph-worktree', key);
    await card(observer, alias.pane_id).focus();
    // Move outward on the axis that does not meet the standalone frames above and below.
    await card(page, rightmost.pane_id).press('Shift+ArrowRight');
    await expect.poll(async () => (await readFrame(worktree(observer))).right).toBeGreaterThan(initial.right);
    await expect.poll(() => readFrame(worktree(observer))).toEqual(await readFrame(worktree(page)));
    await expect(card(observer, alias.pane_id)).toBeFocused();

    const members = [main, one, two];
    const memberFrames = (screen: Page) => Promise.all(members.map(member =>
      readFrame(workspaceFrame(screen, member.workspace_id))));
    const unrelatedFrames = () => Promise.all([alias, standalone].map(workspace =>
      readFrame(workspaceFrame(page, workspace.workspace_id))));
    const sentMoves = () => wire.sent.filter(message => message.method === 'graph_arrangement_move');
    const alreadySent = sentMoves().length;
    const originals = await memberFrames(page);
    const unrelated = await unrelatedFrames();
    const deltaX = (positions: Awaited<ReturnType<typeof memberFrames>>) =>
      positions.map((position, i) => position.x - originals[i].x);
    const heading = worktree(page).getByRole('heading');
    const dragWorktree = async (dx: number) => {
      const start = (await heading.boundingBox())!;
      const x = start.x + 14, y = start.y + start.height / 2;
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + dx, y, { steps: 4 });
    };
    const zoom = await graph(page).locator('.graph-world').evaluate(element =>
      new DOMMatrix(getComputedStyle(element).transform).a);
    await expect(card(page, main.pane_id)).not.toHaveAttribute('aria-disabled', 'true');
    await page.keyboard.down('Alt');
    await dragWorktree(61);
    await expect.poll(async () => deltaX(await memberFrames(page))).toEqual(
      members.map(() => Math.round(61 / zoom)));
    expect(await memberFrames(observer)).toEqual(originals);
    expect(await unrelatedFrames()).toEqual(unrelated);
    expect(sentMoves()).toHaveLength(alreadySent);
    await page.keyboard.press('Escape');
    await page.mouse.up();
    await page.keyboard.up('Alt');
    await expect.poll(() => memberFrames(page)).toEqual(originals);
    expect(sentMoves()).toHaveLength(alreadySent);

    await dragWorktree(91);
    await expect.poll(async () => deltaX(await memberFrames(page))[0]).toBeGreaterThan(0);
    await page.mouse.up();
    await expect.poll(() => sentMoves().length).toBe(alreadySent + 1);
    const groupMove = sentMoves().at(-1)!;
    expect(groupMove.params).toMatchObject({ worktree_key: key });
    const params = groupMove.params as { moves: Array<{ pane_id: string }> };
    expect(params.moves.map(move => move.pane_id).sort()).toEqual(members.map(member => member.pane_id).sort());
    await expect.poll(async () => deltaX(await memberFrames(observer))[0]).toBeGreaterThan(0);
    const confirmed = await memberFrames(observer);
    expect(deltaX(confirmed)).toEqual(members.map(() => deltaX(confirmed)[0]));
    expect(confirmed.map((position, i) => position.y - originals[i].y))
      .toEqual(members.map(() => confirmed[0].y - originals[0].y));
    await expect.poll(() => memberFrames(page)).toEqual(confirmed);
    expect(await unrelatedFrames()).toEqual(unrelated);
    await expect(card(observer, alias.pane_id)).toBeFocused();

    await graph(page).getByRole('button', { name: '全体を表示', exact: true }).click();
    await dragWorktree(71);
    await expect.poll(() => memberFrames(page)).not.toEqual(confirmed);
    const draft = await memberFrames(page);
    const peerRevisions = () => wire.received.filter(message => message.event === 'graph_settings_changed').length;
    const priorRevisions = peerRevisions();
    const movedByPeer = workspaceFrame(observer, rightmost.workspace_id);
    const previousPeerX = (await readFrame(movedByPeer)).x;
    await card(observer, rightmost.pane_id).press('Shift+ArrowRight');
    await expect.poll(async () => (await readFrame(movedByPeer)).x).toBeGreaterThan(previousPeerX);
    await expect.poll(peerRevisions).toBe(priorRevisions + 1);
    expect(await memberFrames(page)).toEqual(draft);
    await page.mouse.up();
    await expect.poll(() => {
      const request = sentMoves().at(-1);
      return wire.received.find(reply => reply.id === request?.id)?.error;
    }).toMatchObject({ code: 'revision_conflict' });
    await expect(graph(page).getByText('別の画面で配置が変更されました。現在の位置を確認してください。')).toBeVisible();
    await expect.poll(() => memberFrames(page)).toEqual(await memberFrames(observer));
    expect(sentMoves()).toHaveLength(alreadySent + 2);
  } finally {
    await observerContext.close();
  }

  const removed = await page.request.delete(`${soda.url}/api/v1/workspaces/${main.workspace_id}`, {
    headers: { Origin: soda.url },
  });
  expect(removed.status()).toBe(200);
  await refresh(page).click();
  await expect(worktree(page)).toHaveAttribute('data-graph-worktree', key);
  await expect(worktree(page)).toContainText('2 worktree');
  await expect(worktree(page).locator('strong')).toHaveText(one.workspace_id.slice(0, 8));
  expect(readLatestGroup()?.workspace_ids).toEqual([one.workspace_id, two.workspace_id]);

  await page.setViewportSize({ width: 560, height: 820 });
  await expect(worktree(page)).toHaveCount(0);
  const target = card(page, alias.pane_id);
  await target.press('Enter');
  await expect(graph(page)).toHaveCount(0);
  await expect(activePane(page)).toHaveAttribute('data-pane-id', alias.pane_id);
  await expect(input(page)).toBeFocused();
  await input(page).pressSequentially("printf 'WORKTREE_%s\\n' PTY");
  await input(page).press('Enter');
  await expect(output(page)).toContainText('WORKTREE_PTY');
});

async function namePane(page: Page, name: string) {
  await page.getByRole('button', { name: 'ペイン名を変更', exact: true }).click();
  await page.getByLabel('新しい名前').fill(name);
  await page.getByRole('button', { name: '名前を保存', exact: true }).click();
  await expect(activePane(page).locator('.pane-heading')).toContainText(name);
}

test('local graph opens by keyboard and selects exact same-name stopped and running panes', async ({ page, soda }) => {
  await login(page, soda);
  await openButton(page).focus();
  await page.keyboard.press('Enter');
  await expect(refresh(page)).toBeFocused();
  const announcements = graph(page).locator('[data-graph-limit-notices]');
  await expect(announcements).toHaveAttribute('aria-live', 'polite');
  await expect(announcements).not.toHaveAttribute('role', 'status');
  await expect(graph(page).getByRole('status')).toHaveText('ペインがありません。');
  await page.keyboard.press('Escape');
  await expect(openButton(page)).toBeFocused();

  await create(page, soda, '/bin/sh');
  const first = (await activePane(page).getAttribute('data-pane-id'))!;
  await namePane(page, '同じ端末');
  await page.getByRole('button', { name: '停止', exact: true }).click();
  await page.getByRole('button', { name: '停止する', exact: true }).click();
  await expect(page.getByRole('button', { name: '起動', exact: true })).toBeEnabled();
  await page.getByRole('button', { name: '＋ タブ追加', exact: true }).click();
  await page.getByRole('button', { name: '作成して起動', exact: true }).click();
  await expect(input(page)).toBeFocused();
  const second = (await activePane(page).getAttribute('data-pane-id'))!;
  expect(second).not.toBe(first);
  await namePane(page, '同じ端末');

  await openButton(page).click();
  await expect(card(page, first)).toContainText('停止中');
  await expect(card(page, second)).toContainText('稼働中');
  await expect(graph(page).getByRole('button', { name: /同じ端末/ })).toHaveCount(2);
  await expect(refresh(page)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(graph(page).getByRole('button', { name: '閉じる', exact: true })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(card(page, first)).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(graph(page)).toHaveCount(0);
  await expect(activePane(page)).toHaveAttribute('data-pane-id', first);
  await expect(activePane(page).locator('.pane-heading button')).toBeFocused();

  await openButton(page).click();
  await card(page, second).press('Enter');
  await expect(graph(page)).toHaveCount(0);
  await expect(activePane(page)).toHaveAttribute('data-pane-id', second);
  await expect(input(page)).toBeFocused();
  await input(page).pressSequentially("printf 'GRAPH_%s\\n' 'RUN'", { delay: 5 });
  await input(page).press('Enter');
  await expect(output(page)).toContainText('GRAPH_RUN');
});

test('retired preflight and old graph replies cannot move a pane or block manual retry', async ({ page, soda }) => {
  type RPC = { id?: number; method?: string; result?: { workspaces?: unknown } };
  const wire = frames(page);
  let holdState = false;
  let failGraph = false;
  let changeMembership = false;
  let resume: (() => void) | undefined;
  await page.routeWebSocket('**/api/v1/ws', route => {
    const server = route.connectToServer();
    const commands = new Map<number, string>();
    route.onMessage(message => {
      if (typeof message === 'string') {
        const request = JSON.parse(message) as RPC;
        if (request.id && request.method) commands.set(request.id, request.method);
      }
      server.send(message);
    });
    server.onMessage(message => {
      if (typeof message !== 'string') { route.send(message); return; }
      const reply = JSON.parse(message) as RPC;
      const method = reply.id === undefined ? undefined : commands.get(reply.id);
      if (reply.id !== undefined) commands.delete(reply.id);
      if (method === 'state_read' && holdState && !resume) {
        resume = () => route.send(message);
      } else if (failGraph && (method === 'graph_arrangement_get' || method === 'graph_read')) {
        if (method === 'graph_read') failGraph = false;
        route.send(JSON.stringify({ id: reply.id, error: { code: 'unavailable' } }));
      } else if (method === 'graph_arrangement_get' && changeMembership) {
        changeMembership = false;
        const workspaces = reply.result!.workspaces as { tabs: { tab_id: string }[] }[];
        workspaces[0]!.tabs[0]!.tab_id = crypto.randomUUID();
        route.send(JSON.stringify(reply));
      } else {
        route.send(message);
      }
    });
  });
  await login(page, soda);
  await create(page, soda, '/bin/sh');
  const first = (await activePane(page).getAttribute('data-pane-id'))!;
  await page.getByRole('button', { name: '＋ タブ追加', exact: true }).click();
  await page.getByRole('button', { name: '作成して起動', exact: true }).click();
  await expect(input(page)).toBeFocused();
  const second = (await activePane(page).getAttribute('data-pane-id'))!;
  const inputBefore = wire.bytes().length;

  await openButton(page).click();
  await expect(card(page, first)).toBeEnabled();
  holdState = true;
  await card(page, first).click();
  await expect(graph(page).getByRole('status')).toHaveText('移動先を確認中');
  await expect.poll(() => Boolean(resume)).toBe(true);
  await page.keyboard.type('discard');
  await page.keyboard.press('Escape');
  await expect(openButton(page)).toBeFocused();
  holdState = false;
  await openButton(page).click();
  await expect(card(page, first)).toBeEnabled();
  resume!();
  expect(wire.bytes().length).toBe(inputBefore);
  await expect(activePane(page)).toHaveAttribute('data-pane-id', second);

  failGraph = true;
  await refresh(page).click();
  await expect(graph(page).getByRole('alert')).toHaveText('連携グラフを読み込めませんでした。');
  changeMembership = true;
  await refresh(page).press('Enter');
  await card(page, first).click();
  await expect(graph(page).getByRole('alert')).toContainText('ペインの所属が変わりました');
  await expect(refresh(page)).toBeFocused();
  await expect(activePane(page)).toHaveAttribute('data-pane-id', second);
  await refresh(page).press('Enter');
  await expect(card(page, first)).toBeEnabled();
  await card(page, first).press('Enter');
  await expect(graph(page)).toHaveCount(0);
  await expect(activePane(page)).toHaveAttribute('data-pane-id', first);
  await expect(input(page)).toBeFocused();
});

test('a selected graph pane uses the normal unzoom action and logout closes the graph', async ({ page, soda }) => {
  const wire = frames(page);
  let unzoomReady = false;
  let releaseUnzoom!: () => void;
  const held = new Promise<void>(resolve => { releaseUnzoom = resolve; });
  let holdUnzoom = true;
  await page.route('**/api/v1/workspace-operations', async route => {
    const operation = route.request().postDataJSON() as { op?: string; enabled?: boolean };
    if (holdUnzoom && operation.op === 'zoom_pane' && operation.enabled === false) {
      holdUnzoom = false;
      const response = await route.fetch();
      unzoomReady = true;
      await held;
      await route.fulfill({ response });
    } else await route.continue();
  });
  await login(page, soda);
  await create(page, soda, '/bin/sh');
  const first = (await activePane(page).getAttribute('data-pane-id'))!;
  await page.getByRole('button', { name: '右に分割', exact: true }).click();
  await page.getByRole('button', { name: '作成して起動', exact: true }).click();
  await expect(input(page)).toBeFocused();
  const second = (await activePane(page).getAttribute('data-pane-id'))!;
  await page.getByRole('button', { name: '拡大', exact: true }).click();
  await expect(page.getByRole('button', { name: '分割表示に戻す', exact: true })).toBeVisible();
  await openButton(page).click();
  await card(page, first).click();
  try {
    await expect.poll(() => unzoomReady).toBe(true);
    await expect(graph(page)).toHaveCount(0);
    await openButton(page).click();
    await expect(card(page, first)).toBeEnabled();
    const reads = () => wire.sent.filter(packet => packet.method === 'state_read').length;
    const before = reads();
    const delivered = page.waitForResponse(response => response.url().endsWith('/api/v1/workspace-operations'));
    releaseUnzoom();
    expect((await delivered).ok()).toBe(true);
    for (let round = 0; round < 2; round++) {
      await refresh(page).click();
      await expect(card(page, first)).toBeEnabled();
    }
    expect(reads()).toBe(before);
    await expect(activePane(page)).toHaveAttribute('data-pane-id', second);
  } finally {
    releaseUnzoom();
  }
  await card(page, first).click();
  await expect(activePane(page)).toHaveAttribute('data-pane-id', first);
  await expect(page.locator(`.pane-surface[data-pane-id="${second}"]`)).toBeVisible();
  await expect(input(page)).toBeFocused();

  await openButton(page).click();
  await expect(card(page, first)).toBeVisible();
  const logout = await page.request.post(soda.url + '/api/v1/logout', { headers: { Origin: soda.url } });
  expect(logout.ok()).toBe(true);
  await expect(graph(page)).toHaveCount(0);
  await expect(page.getByLabel('ログイントークン')).toBeVisible();
});

test('a known placement read failure leaves the list usable, and an auth error retires the graph', async ({ page, soda }) => {
  const observed: string[] = [];
  let issue = 'unavailable';
  let notifyUnknown: (() => void) | undefined;
  let deliverFallback: (() => void) | undefined;
  await page.routeWebSocket('**/api/v1/ws', route => {
    const remote = route.connectToServer();
    let watch: number | undefined;
    let fallback: number | undefined;
    remote.onMessage(message => {
      if (typeof message === 'string') {
        const reply = JSON.parse(message);
        if (watch !== undefined && reply.id === watch && reply.result?.subscription_id) {
          const subscription = reply.result.subscription_id;
          notifyUnknown = () => route.send(JSON.stringify({
            event: 'graph_settings_changed', subscription_id: subscription, state: { kind: 'readback_required' },
          }));
        }
        if (fallback !== undefined && reply.id === fallback && !deliverFallback) {
          deliverFallback = () => route.send(message);
          return;
        }
      }
      route.send(message);
    });
    route.onMessage(message => {
      if (typeof message === 'string') {
        const request = JSON.parse(message) as { id: number; method: string };
        observed.push(request.method);
        if (request.method === 'graph_settings_watch') watch = request.id;
        if (request.method === 'graph_read' && fallback === undefined) fallback = request.id;
        if (request.method === 'graph_arrangement_get' && issue) {
          route.send(JSON.stringify({ id: request.id, error: { code: issue } }));
          return;
        }
      }
      remote.send(message);
    });
  });

  await login(page, soda);
  await create(page, soda, '/bin/sh');
  const pane = (await activePane(page).getAttribute('data-pane-id'))!;
  await openButton(page).click();
  await expect.poll(() => !!notifyUnknown && !!deliverFallback).toBe(true);
  notifyUnknown!();
  deliverFallback!();
  await expect(graph(page).getByRole('alert')).toContainText('現在のペインを一覧表示');
  await expect(card(page, pane)).toBeEnabled();
  await card(page, pane).press('Enter');
  await expect(graph(page)).toHaveCount(0);
  await expect(input(page)).toBeFocused();

  issue = 'authentication_required';
  const reads = () => observed.filter(method => method === 'graph_read').length;
  const fallbackReads = reads();
  expect(fallbackReads).toBe(1);
  await openButton(page).click();
  await expect.poll(() => observed.filter(method => method === 'graph_arrangement_get').length).toBe(2);
  await expect(graph(page)).toHaveCount(0);
  expect(reads()).toBe(fallbackReads);
});

test('the graph draws server coordinates and keeps card focus across the narrow layout', async ({ page, soda }) => {
  await login(page, soda);
  await create(page, soda, '/bin/sh');
  const pane = (await activePane(page).getAttribute('data-pane-id'))!;
  await openButton(page).click();
  const frame = graph(page).locator('[data-graph-workspace]');
  await expect(frame).toBeVisible();
  const node = card(page, pane);
  await expect(node).toBeVisible();
  const cardAtStart = (await node.boundingBox())!;
  const frameAtStart = (await frame.boundingBox())!;
  expect(cardAtStart.width).toBe(200);
  expect(cardAtStart.height).toBe(80);
  expect(cardAtStart.x - frameAtStart.x).toBe(20);
  expect(cardAtStart.y - frameAtStart.y).toBe(40);

  const anchor = { x: cardAtStart.x + 50, y: cardAtStart.y + 30 };
  await page.mouse.move(anchor.x, anchor.y);
  await page.keyboard.down('Control');
  await page.mouse.wheel(0, -30);
  await page.keyboard.up('Control');
  await expect.poll(async () => (await node.boundingBox())!.width).toBeGreaterThan(220);
  const zoomed = (await node.boundingBox())!;
  expect((anchor.x - zoomed.x) / zoomed.width).toBeCloseTo(.25, 2);
  expect((anchor.y - zoomed.y) / zoomed.height).toBeCloseTo(.375, 2);
  await graph(page).getByRole('button', { name: '全体を表示' }).click();
  await expect.poll(async () => (await node.boundingBox())!.width).toBe(200);

  await node.focus();
  await page.setViewportSize({ width: 400, height: 850 });
  await expect(frame).toHaveCount(0);
  await expect(node).toBeFocused();
  await node.press('Enter');
  await expect(graph(page)).toHaveCount(0);
  await expect(input(page)).toBeFocused();
});

test('a frame drag keeps pane spacing, and canvas panning and a cancelled nudge never save', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, '/bin/sh');
  const first = (await activePane(page).getAttribute('data-pane-id'))!;
  await page.getByRole('button', { name: '＋ タブ追加', exact: true }).click();
  await page.getByRole('button', { name: '作成して起動', exact: true }).click();
  await expect(input(page)).toBeFocused();
  const second = (await activePane(page).getAttribute('data-pane-id'))!;
  const a = card(page, first), b = card(page, second);
  const xy = (node: ReturnType<typeof card>) => node.evaluate(button => {
    const element = button as HTMLElement;
    return [parseFloat(element.style.left), parseFloat(element.style.top)];
  });
  const writes = () => wire.sent.filter(frame => frame.method === 'graph_arrangement_move');
  await openButton(page).click();
  await expect.poll(() => xy(a)).toEqual([40, 60]);
  await expect.poll(() => xy(b)).toEqual([280, 60]);
  const viewport = graph(page).locator('.placement-viewport');
  const area = (await viewport.boundingBox())!;
  const before = (await a.boundingBox())!;
  await page.mouse.move(area.x + 16, area.y + 16);
  await page.mouse.down();
  await page.mouse.move(area.x + 51, area.y + 38, { steps: 4 });
  await page.mouse.up();
  await expect.poll(async () => (await a.boundingBox())!.x - before.x).toBe(35);
  expect(writes()).toHaveLength(0);

  const heading = graph(page).locator('[data-graph-workspace] h3');
  const box = (await heading.boundingBox())!;
  const start = { x: box.x + 45, y: box.y + box.height / 2 };
  await page.mouse.move(start.x, start.y);
  await page.keyboard.down('Alt');
  await page.mouse.down();
  await page.mouse.move(start.x + 73, start.y + 47, { steps: 5 });
  await expect.poll(() => xy(a)).toEqual([113, 107]);
  await expect.poll(() => xy(b)).toEqual([353, 107]);
  expect(writes()).toHaveLength(0);
  await page.mouse.up();
  await page.keyboard.up('Alt');
  await expect.poll(() => writes().length).toBe(1);
  await expect(a).not.toHaveAttribute('aria-disabled', 'true');
  expect(await xy(a)).toEqual([113, 107]);
  expect(await xy(b)).toEqual([353, 107]);
  expect((writes()[0]!.params as { moves: unknown[] }).moves).toEqual([
    { pane_id: first, x: 113, y: 107 },
    { pane_id: second, x: 353, y: 107 },
  ]);

  await a.focus();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Escape');
  await expect(graph(page)).toBeVisible();
  await expect.poll(() => xy(a)).toEqual([113, 107]);
  expect(writes()).toHaveLength(1);
  await a.press('Enter');
  await expect(graph(page)).toHaveCount(0);
  await expect(input(page)).toBeFocused();
});

test('a move keeps card focus when the viewport switches to the list before the saved reply', async ({ page, soda }) => {
  let finish: (() => void) | undefined;
  await page.routeWebSocket('**/api/v1/ws', route => {
    const remote = route.connectToServer();
    const movements = new Set<number>();
    route.onMessage(message => {
      if (typeof message === 'string') {
        const request = JSON.parse(message) as { id: number; method: string };
        if (request.method === 'graph_arrangement_move') movements.add(request.id);
      }
      remote.send(message);
    });
    remote.onMessage(message => {
      if (typeof message === 'string') {
        const answer = JSON.parse(message) as { id: number; result?: unknown };
        if (movements.delete(answer.id) && answer.result) {
          finish = () => route.send(message);
          return;
        }
      }
      route.send(message);
    });
  });

  await login(page, soda);
  await create(page, soda, '/bin/sh');
  const id = (await activePane(page).getAttribute('data-pane-id'))!;
  await openButton(page).click();
  const node = card(page, id);
  await expect(node).toBeEnabled();
  await node.press('ArrowRight');
  await expect.poll(() => typeof finish).toBe('function');
  await expect(node).toBeFocused();
  await page.setViewportSize({ width: 400, height: 850 });
  await expect(graph(page).locator('.placement-viewport')).toHaveCount(0);
  await expect(node).toBeFocused();
  await expect(node).toHaveAttribute('aria-disabled', 'true');
  await node.press('Enter');
  await expect(graph(page)).toBeVisible();
  finish!();
  await expect(node).not.toHaveAttribute('aria-disabled', 'true');
  await expect(node).toBeFocused();
  await node.press('Enter');
  await expect(graph(page)).toHaveCount(0);
  await expect(input(page)).toBeFocused();
});

test('explicit management denial from a selection, line read or history watch retires the graph', async ({ page, soda }) => {
  let deny = '';
  const denied: string[] = [];
  await page.routeWebSocket('**/api/v1/ws', route => {
    const remote = route.connectToServer();
    remote.onMessage(message => route.send(message));
    route.onMessage(message => {
      if (typeof message === 'string') {
        const request = JSON.parse(message) as { id: number; method: string };
        if (request.method === deny) {
          denied.push(deny);
          deny = '';
          route.send(JSON.stringify({ id: request.id, error: { code: 'authentication_required' } }));
          return;
        }
      }
      remote.send(message);
    });
  });

  await login(page, soda);
  await create(page, soda, '/bin/sh');
  const id = (await activePane(page).getAttribute('data-pane-id'))!;
  await openButton(page).click();
  await expect(card(page, id)).toBeEnabled();
  deny = 'state_read';
  await card(page, id).press('Enter');
  await expect.poll(() => denied).toEqual(['state_read']);
  await expect(graph(page)).toHaveCount(0);
  await expect(openButton(page)).toBeEnabled();

  deny = 'graph_links_get';
  await openButton(page).click();
  await expect.poll(() => denied).toEqual(['state_read', 'graph_links_get']);
  await expect(graph(page)).toHaveCount(0);
  await expect(openButton(page)).toBeEnabled();

  deny = 'graph_history_watch';
  await openButton(page).click();
  await expect.poll(() => denied).toEqual(['state_read', 'graph_links_get', 'graph_history_watch']);
  await expect(graph(page)).toHaveCount(0);
  await expect(openButton(page)).toBeEnabled();
});
