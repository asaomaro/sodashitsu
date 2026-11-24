import { expect, type Page } from '@playwright/test';
import { activePane, create, frames, input, login, output, test, type Harness } from './harness';

const openButton = (page: Page) => page.getByRole('button', { name: '連携グラフ', exact: true });
const graph = (page: Page) => page.getByRole('dialog', { name: '連携グラフ', exact: true });
const linkedEdge = (page: Page) => graph(page).locator('[data-graph-edge]');
const linkPanel = (page: Page) => graph(page).getByRole('region', { name: '線の管理', exact: true });
const command = (page: Page, name: string) => linkPanel(page).getByRole('button', { name, exact: true });
const card = (page: Page, id: string) => graph(page).locator(`button[data-graph-pane="${id}"]`);
const arrangements = (wire: ReturnType<typeof frames>) =>
  wire.sent.filter(frame => frame.method === 'graph_arrangement_get');
const revisionEvents = (wire: ReturnType<typeof frames>) =>
  wire.received.filter(frame => frame.event === 'graph_settings_changed');
const originReads = (wire: ReturnType<typeof frames>) =>
  wire.sent.filter(frame => frame.method === 'graph_fork_origins_get');
const forkEdge = (page: Page, from: string, to: string) =>
  graph(page).locator(`[data-graph-fork-from="${from}"][data-graph-fork-to="${to}"]`);

async function initialize(editor: Page, soda: Harness): Promise<string> {
  await login(editor, soda);
  await create(editor, soda, '/bin/sh');
  const id = (await activePane(editor).getAttribute('data-pane-id'))!;
  await editor.getByRole('button', { name: '＋ タブ追加', exact: true }).click();
  await editor.getByRole('button', { name: '作成して起動', exact: true }).click();
  await expect(input(editor)).toBeFocused();
  await openButton(editor).click();
  await graph(editor).getByRole('button', { name: '線の管理', exact: true }).click();
  await command(editor, '線を追加').click();
  await command(editor, '線を保存').click();
  await expect(linkedEdge(editor)).toHaveAttribute('data-graph-paused', 'false');
  return id;
}

async function x(page: Page, id: string): Promise<number> {
  return card(page, id).evaluate(element => parseFloat((element as HTMLElement).style.left));
}

async function anotherPane(page: Page, source: string): Promise<string> {
  const panes = await graph(page).locator('button[data-graph-pane]').evaluateAll(nodes =>
    nodes.map(node => (node as HTMLElement).dataset.graphPane!));
  const target = panes.find(id => id !== source);
  if (!target) throw new Error('expected a second graph pane');
  return target;
}

test('fork origin reads reject a retired reply and follow placement that arrives before its watch event', async ({ page, browser, soda }) => {
  const pane = await initialize(page, soda);
  const target = await anotherPane(page, pane);
  const context = await browser.newContext();
  try {
    const observer = await context.newPage();
    const wire = frames(observer);
    let holdOrigin = false, holdReplacement = false, holdRevision = false;
    let deliveredRevisions = 0;
    let releaseOrigin: (() => void) | undefined, releaseReplacement: (() => void) | undefined;
    let releaseRevision: (() => void) | undefined;
    await observer.routeWebSocket('**/api/v1/ws', route => {
      const server = route.connectToServer();
      let originId: number | undefined;
      route.onMessage(message => {
        const request = JSON.parse(String(message));
        if ((holdOrigin || holdReplacement) && request.method === 'graph_fork_origins_get') originId = request.id;
        server.send(message);
      });
      server.onMessage(message => {
        const reply = JSON.parse(String(message));
        if (originId !== undefined && reply.id === originId && reply.result && (holdOrigin || holdReplacement)) {
          const origins = holdOrigin ? [{ source_pane_id: pane, child_pane_id: target }]
            : [{ source_pane_id: target, child_pane_id: pane }];
          const deliver = () => route.send(JSON.stringify({ ...reply, result: { ...reply.result, origins } }));
          if (holdOrigin) releaseOrigin = deliver;
          else releaseReplacement = deliver;
        } else if (reply.event === 'graph_settings_changed') {
          const deliver = () => { deliveredRevisions++; route.send(message); };
          if (holdRevision) releaseRevision = deliver;
          else deliver();
        } else route.send(message);
      });
    });
    await login(observer, soda);
    expect(originReads(wire)).toHaveLength(0);
    await openButton(observer).click();
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'false');
    await expect.poll(() => originReads(wire).length).toBe(1);
    const refresh = graph(observer).getByRole('button', { name: '更新', exact: true });
    const unavailable = graph(observer).getByText('分岐元を読み込めませんでした。更新してください。', { exact: true });
    holdOrigin = true;
    await refresh.click();
    await expect.poll(() => !!releaseOrigin).toBe(true);

    await command(page, '全体を一時停止').click();
    await expect.poll(() => deliveredRevisions).toBe(1);
    holdOrigin = false;
    holdReplacement = true;
    releaseOrigin!();
    await expect.poll(() => !!releaseReplacement).toBe(true);
    await expect(forkEdge(observer, pane, target)).toHaveCount(0);
    holdReplacement = false;
    releaseReplacement!();
    await expect(forkEdge(observer, target, pane)).toHaveCount(1);
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'true');
    await expect.poll(() => originReads(wire).length).toBe(3);
    await expect(unavailable).toHaveCount(0);

    holdRevision = true;
    const originalX = await x(observer, pane);
    await card(observer, pane).press('ArrowRight');
    await expect.poll(() => x(observer, pane)).toBe(originalX + 20);
    await expect.poll(() => !!releaseRevision).toBe(true);
    expect(deliveredRevisions).toBe(1);
    await expect.poll(() => originReads(wire).length).toBe(4);
    holdRevision = false;
    releaseRevision!();
    expect(deliveredRevisions).toBe(2);
    await expect(unavailable).toHaveCount(0);
    expect(originReads(wire)).toHaveLength(4);
  } finally {
    await context.close();
  }
});

test('fork origins read back the same revision and retire a delayed reply across a real reconnect', async ({ page, browser, soda }) => {
  const source = await initialize(page, soda);
  const target = await anotherPane(page, source);
  const context = await browser.newContext();
  try {
    const observer = await context.newPage();
    const wire = frames(observer);
    await observer.addInitScript(() => {
      const sockets: WebSocket[] = [];
      const NativeSocket = window.WebSocket;
      Object.defineProperty(window, '__forkGraphSockets', { value: sockets });
      window.WebSocket = class extends NativeSocket {
        constructor(url: string | URL, protocols?: string | string[]) {
          super(url, protocols);
          sockets.push(this);
        }
      };
    });
    let held: string | undefined, holdOrigin = false, useReplacementOrigin = false;
    let readback: (() => void) | undefined, disconnect: (() => void) | undefined;
    const revisions: number[] = [];
    await observer.routeWebSocket('**/api/v1/ws', route => {
      const server = route.connectToServer();
      disconnect = () => { void route.close({ code: 1001 }); };
      let watchId: number | undefined, originsId: number | undefined;
      route.onMessage(message => {
        const request = JSON.parse(String(message));
        if (request.method === 'graph_settings_watch') watchId = request.id;
        if (request.method === 'graph_fork_origins_get') originsId = request.id;
        server.send(message);
      });
      server.onMessage(message => {
        const reply = JSON.parse(String(message));
        if (watchId !== undefined && reply.id === watchId && reply.result?.subscription_id) {
          readback = () => route.send(JSON.stringify({
            event: 'graph_settings_changed', subscription_id: reply.result.subscription_id,
            state: { kind: 'readback_required' },
          }));
        }
        if (originsId !== undefined && reply.id === originsId && reply.result) {
          if (holdOrigin) {
            held = JSON.stringify({ ...reply, result: {
              ...reply.result, origins: [{ source_pane_id: source, child_pane_id: target }],
            } });
            return;
          }
          revisions.push(reply.result.revision);
          if (useReplacementOrigin) {
            route.send(JSON.stringify({ ...reply, result: {
              ...reply.result, origins: [{ source_pane_id: target, child_pane_id: source }],
            } }));
            return;
          }
        }
        route.send(message);
      });
    });
    await login(observer, soda);
    await openButton(observer).click();
    await expect(linkedEdge(observer)).toHaveCount(1);
    await expect.poll(() => revisions.length === 1 && !!readback).toBe(true);
    readback!();
    await expect.poll(() => revisions.length).toBe(2);
    expect(revisions[1]).toBe(revisions[0]);

    holdOrigin = true;
    await graph(observer).getByRole('button', { name: '更新', exact: true }).click();
    await expect.poll(() => !!held).toBe(true);
    holdOrigin = false;
    useReplacementOrigin = true;
    disconnect!();
    await expect(graph(observer)).toHaveCount(0);
    await expect(observer.locator('.connection')).toHaveText('接続済み');
    await openButton(observer).click();
    await expect(linkedEdge(observer)).toHaveCount(1);
    await expect.poll(() => revisions.length).toBe(3);
    await expect(forkEdge(observer, target, source)).toHaveCount(1);
    await observer.evaluate(async message => {
      const sockets = (window as Window & { __forkGraphSockets?: WebSocket[] }).__forkGraphSockets!;
      if (sockets[0]?.readyState !== WebSocket.CLOSED || sockets.at(-1)?.readyState !== WebSocket.OPEN) {
        throw new Error('expected a retired socket and an open replacement');
      }
      sockets[0]!.dispatchEvent(new MessageEvent('message', { data: message }));
      await new Promise<void>(done => requestAnimationFrame(() => requestAnimationFrame(() => done())));
    }, held!);
    await expect(observer.locator('.connection')).toHaveText('接続済み');
    await expect(forkEdge(observer, source, target)).toHaveCount(0);
    await expect(forkEdge(observer, target, source)).toHaveCount(1);
    await expect(linkedEdge(observer)).toHaveCount(1);
    expect(originReads(wire)).toHaveLength(4);
  } finally {
    await context.close();
  }
});

test('two open graphs share confirmed moves and lines while keeping a draft and ordinary PTY input', async ({ page, browser, soda }) => {
  const editorWire = frames(page);
  const id = await initialize(page, soda);
  const observerContext = await browser.newContext();
  try {
    const observer = await observerContext.newPage();
    const observerWire = frames(observer);
    await login(observer, soda);
    await openButton(observer).click();
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'false');
    await graph(observer).getByRole('button', { name: '線の管理', exact: true }).click();
    await command(observer, '編集').click();
    const draft = linkPanel(observer).getByLabel('送る文面', { exact: true });
    await draft.fill('保存していない別画面の下書き');
    await expect(draft).toBeFocused();
    const firstReads = arrangements(observerWire).length;

    await command(page, '全体を一時停止').click();
    await expect(command(page, '全体を再開')).toBeEnabled();
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'true');
    await expect(draft).toHaveValue('保存していない別画面の下書き');
    await expect(draft).toBeFocused();
    expect(arrangements(observerWire)).toHaveLength(firstReads + 1);
    expect(revisionEvents(observerWire)).toHaveLength(1);

    await command(page, '線の管理を閉じる').click();
    await expect(card(page, id)).toBeEnabled();
    const original = await x(observer, id);
    const ownReads = arrangements(editorWire).length;
    await card(page, id).press('ArrowRight');
    await expect.poll(() => x(observer, id)).toBe(original + 20);
    await expect(card(page, id)).not.toHaveAttribute('aria-disabled', 'true');
    expect(arrangements(editorWire)).toHaveLength(ownReads);
    expect(arrangements(observerWire)).toHaveLength(firstReads + 2);
    await expect(draft).toBeFocused();
    await expect(draft).toHaveValue('保存していない別画面の下書き');

    await observer.keyboard.press('Escape');
    await observer.getByRole('button', { name: '変更を破棄する', exact: true }).click();
    await expect(draft).toHaveCount(0);
    await command(observer, '線の管理を閉じる').click();
    await graph(observer).getByRole('button', { name: '閉じる', exact: true }).click();
    await expect(graph(observer)).toHaveCount(0);
    await expect.poll(() => observerWire.sent.filter(frame => frame.method === 'graph_settings_unwatch').length).toBe(1);
    await input(observer).click();
    await input(observer).pressSequentially("printf 'GRAPH_%s\\n' REVISION");
    await input(observer).press('Enter');
    await expect(output(observer)).toContainText('GRAPH_REVISION');
    expect(arrangements(observerWire)).toHaveLength(firstReads + 2);
  } finally {
    await observerContext.close();
  }
});

test('an incoming confirmed revision waits for the visible drag draft to finish', async ({ page, browser, soda }) => {
  const id = await initialize(page, soda);
  const observerContext = await browser.newContext();
  try {
    const observer = await observerContext.newPage();
    const wire = frames(observer);
    await login(observer, soda);
    await openButton(observer).click();
    const node = card(observer, id);
    await expect(node).toBeEnabled();
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'false');
    await expect.poll(() => wire.sent.filter(frame => frame.method === 'graph_settings_watch').length).toBe(1);
    const reads = arrangements(wire).length;
    const original = await x(observer, id);
    const center = (await node.boundingBox())!;
    await observer.mouse.move(center.x + center.width / 2, center.y + center.height / 2);
    await observer.mouse.down();
    await observer.mouse.move(center.x + center.width / 2 + 55, center.y + center.height / 2, { steps: 4 });
    await expect.poll(() => x(observer, id)).toBeGreaterThan(original);
    const preview = await x(observer, id);

    await command(page, '全体を一時停止').click();
    await expect.poll(() => revisionEvents(wire).length).toBe(1);
    expect(arrangements(wire)).toHaveLength(reads);
    expect(await x(observer, id)).toBe(preview);
    await observer.keyboard.press('Escape');
    await observer.mouse.up();

    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'true');
    await expect.poll(() => x(observer, id)).toBe(original);
    expect(arrangements(wire)).toHaveLength(reads + 1);
    expect(wire.sent.filter(frame => frame.method === 'graph_arrangement_move')).toHaveLength(0);
    await expect(node).toBeFocused();
  } finally {
    await observerContext.close();
  }
});

async function holdArrangement(page: Page) {
  let armed = false;
  let releaseReply: (() => void) | undefined;
  await page.routeWebSocket('**/api/v1/ws', route => {
    const server = route.connectToServer();
    let request: number | undefined;
    route.onMessage(message => {
      const frame = JSON.parse(String(message));
      if (armed && frame.method === 'graph_arrangement_get') request = frame.id;
      server.send(message);
    });
    server.onMessage(message => {
      const frame = JSON.parse(String(message));
      if (armed && request !== undefined && frame.id === request) {
        releaseReply = () => route.send(message);
      } else {
        route.send(message);
      }
    });
  });
  return {
    arm() { armed = true; },
    held: () => !!releaseReply,
    release() { armed = false; releaseReply?.(); },
  };
}

test('passive refresh preserves focus on the viewport controls', async ({ page, browser, soda }) => {
  await initialize(page, soda);
  const context = await browser.newContext();
  try {
    const observer = await context.newPage();
    const reply = await holdArrangement(observer);
    await login(observer, soda);
    await openButton(observer).click();
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'false');
    const zoom = graph(observer).getByRole('button', { name: '拡大', exact: true });
    await zoom.focus();
    await expect(zoom).toBeFocused();
    reply.arm();
    await command(page, '全体を一時停止').click();
    await expect.poll(reply.held).toBe(true);
    await expect(zoom).toBeFocused();
    await expect(zoom).toHaveAttribute('aria-disabled', 'true');
    reply.release();
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'true');
    await expect(zoom).toBeEnabled();
    await expect(zoom).toBeFocused();
  } finally {
    await context.close();
  }
});

test('a peer revision waits for the visible background pan to finish', async ({ page, browser, soda }) => {
  await initialize(page, soda);
  const context = await browser.newContext();
  try {
    const observer = await context.newPage();
    const wire = frames(observer);
    await login(observer, soda);
    await openButton(observer).click();
    const viewport = graph(observer).locator('.placement-viewport');
    const world = viewport.locator('.graph-world');
    const transform = () => world.evaluate(element => (element as HTMLElement).style.transform);
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'false');
    await expect.poll(() => registration(wire, 0)?.state.kind).toBe('current');
    const reads = arrangements(wire).length;
    const original = await transform();
    const box = (await viewport.boundingBox())!;
    await observer.mouse.move(box.x + 10, box.y + 10);
    await observer.mouse.down();
    await observer.mouse.move(box.x + 90, box.y + 55, { steps: 4 });
    await expect.poll(transform).not.toBe(original);
    const panned = await transform();
    await command(page, '全体を一時停止').click();
    await expect.poll(() => revisionEvents(wire).length).toBe(1);
    expect(await transform()).toBe(panned);
    expect(arrangements(wire)).toHaveLength(reads);
    await observer.mouse.up();
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'true');
    expect(await transform()).toBe(panned);
  } finally {
    await context.close();
  }
});

test('a narrow list card can finish selection before a pending passive refresh', async ({ page, browser, soda }) => {
  const id = await initialize(page, soda);
  const context = await browser.newContext({ viewport: { width: 640, height: 820 } });
  try {
    const observer = await context.newPage();
    const reply = await holdArrangement(observer);
    await login(observer, soda);
    await openButton(observer).click();
    const node = card(observer, id);
    await expect(node).toBeVisible();
    await expect(graph(observer).locator('.placement-viewport')).toHaveCount(0);
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'false');
    const box = (await node.boundingBox())!;
    await observer.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await observer.mouse.down();
    reply.arm();
    await command(page, '全体を一時停止').click();
    await expect.poll(reply.held).toBe(true);
    await observer.mouse.up();
    await expect(graph(observer)).toHaveCount(0);
    await expect(activePane(observer)).toHaveAttribute('data-pane-id', id);
    await expect(input(observer)).toBeFocused();
    reply.release();
    await openButton(observer).click();
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'true');
    await expect(card(observer, id)).toBeEnabled();
  } finally {
    await context.close();
  }
});

for (const recovery of ['confirmed event', 'late registration', 'readback notification',
  'readback while loading the list', 'newer event during a failed read'] as const) {
  test(`an open fallback list recovers from a ${recovery}`, async ({ page, browser, soda }) => {
    const id = await initialize(page, soda);
    const context = await browser.newContext();
    try {
      const observer = await context.newPage();
      let rejectInitial = true;
      let lastEvent = -1;
      let releaseRegistration: (() => void) | undefined;
      let releaseList: (() => void) | undefined;
      let sendReadback: (() => void) | undefined;
      let failFirstRecovery: (() => void) | undefined;
      await observer.routeWebSocket('**/api/v1/ws', route => {
        const server = route.connectToServer();
        let watchRequest: number | undefined, firstRecovery: number | undefined, listRequest: number | undefined;
        server.onMessage(message => {
          const frame = JSON.parse(String(message));
          if (frame.event === 'graph_settings_changed' && frame.state?.kind === 'current') {
            lastEvent = frame.state.revision;
          }
          if (watchRequest !== undefined && frame.id === watchRequest && frame.result?.subscription_id) {
            const subscription = frame.result.subscription_id;
            sendReadback = () => route.send(JSON.stringify({
              event: 'graph_settings_changed', subscription_id: subscription, state: { kind: 'readback_required' },
            }));
          }
          if (firstRecovery !== undefined && frame.id === firstRecovery) {
            failFirstRecovery = () => route.send(JSON.stringify({ id: firstRecovery, error: { code: 'unavailable' } }));
            return;
          }
          if (listRequest !== undefined && frame.id === listRequest) {
            releaseList = () => route.send(message);
            return;
          }
          route.send(message);
        });
        route.onMessage(message => {
          const frame = JSON.parse(String(message));
          if (frame.method === 'graph_settings_watch') {
            watchRequest = frame.id;
            if (recovery === 'late registration') {
              releaseRegistration = () => server.send(message);
              return;
            }
          }
          if (frame.method === 'graph_arrangement_get') {
            if (rejectInitial) {
              rejectInitial = false;
              route.send(JSON.stringify({ id: frame.id, error: { code: 'unavailable' } }));
              return;
            }
            if (recovery === 'newer event during a failed read' && firstRecovery === undefined) {
              firstRecovery = frame.id;
            }
          }
          if (recovery === 'readback while loading the list' && frame.method === 'graph_read') listRequest = frame.id;
          server.send(message);
        });
      });
      await login(observer, soda);
      await openButton(observer).click();
      if (recovery === 'readback while loading the list') {
        await expect.poll(() => !!releaseList && !!sendReadback).toBe(true);
        await expect(graph(observer).getByRole('alert')).toHaveCount(0);
        sendReadback!();
        releaseList!();
        await expect(graph(observer).locator('.placement-viewport')).toBeVisible();
        await expect(card(observer, id)).toBeEnabled();
        return;
      }
      await expect(graph(observer).getByRole('alert')).toContainText('現在のペインを一覧表示');
      await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'false');
      if (recovery !== 'late registration') await expect.poll(() => !!sendReadback).toBe(true);
      await card(observer, id).focus();
      await expect(card(observer, id)).toBeFocused();
      if (recovery === 'readback notification') {
        sendReadback!();
      } else {
        await command(page, '全体を一時停止').click();
        await expect(command(page, '全体を再開')).toBeEnabled();
        if (recovery === 'late registration') {
          await expect.poll(() => !!releaseRegistration).toBe(true);
          releaseRegistration!();
        }
        if (recovery === 'newer event during a failed read') {
          await expect.poll(() => !!failFirstRecovery).toBe(true);
          const pendingRevision = lastEvent;
          await command(page, '全体を再開').click();
          await expect.poll(() => lastEvent).toBeGreaterThan(pendingRevision);
          failFirstRecovery!();
        }
      }
      await expect(graph(observer).locator('.placement-viewport')).toBeVisible();
      await expect(card(observer, id)).toBeEnabled();
      await expect(card(observer, id)).toBeFocused();
      const paused = recovery === 'confirmed event' || recovery === 'late registration';
      await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', String(paused));
    } finally {
      await context.close();
    }
  });
}

test('peer placement preserves focus when an unplaced list card moves to the canvas', async ({ page, browser, soda }) => {
  const id = await initialize(page, soda);
  const context = await browser.newContext();
  try {
    const observer = await context.newPage();
    let initialArrangement: number | undefined;
    let registered = false;
    await observer.routeWebSocket('**/api/v1/ws', route => {
      const server = route.connectToServer();
      let watchRequest: number | undefined;
      route.onMessage(message => {
        const frame = JSON.parse(String(message));
        if (frame.method === 'graph_arrangement_get' && initialArrangement === undefined) initialArrangement = frame.id;
        if (frame.method === 'graph_settings_watch') watchRequest = frame.id;
        server.send(message);
      });
      server.onMessage(message => {
        const frame = JSON.parse(String(message));
        if (watchRequest !== undefined && frame.id === watchRequest && frame.result?.subscription_id) registered = true;
        if (initialArrangement !== undefined && frame.id === initialArrangement && frame.result) {
          frame.result.positions = (frame.result.positions as { pane_id: string }[]).filter(point => point.pane_id !== id);
          frame.result.unplaced = [...frame.result.unplaced, id];
          route.send(JSON.stringify(frame));
        } else {
          route.send(message);
        }
      });
    });
    await login(observer, soda);
    await openButton(observer).click();
    const selector = `button[data-graph-pane="${id}"]`;
    const listed = graph(observer).locator(`li ${selector}`);
    await listed.focus();
    await expect(listed).toBeFocused();
    await expect.poll(() => registered).toBe(true);
    await command(page, '全体を一時停止').click();
    const placed = graph(observer).locator(`.graph-world ${selector}`);
    await expect(placed).toBeFocused();
    await expect(listed).toHaveCount(0);
  } finally {
    await context.close();
  }
});

test('a placement press defers passive refresh before reaching the drag threshold', async ({ page, browser, soda }) => {
  const id = await initialize(page, soda);
  const context = await browser.newContext();
  try {
    const observer = await context.newPage();
    const wire = frames(observer);
    await login(observer, soda);
    await openButton(observer).click();
    const node = card(observer, id);
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'false');
    await expect.poll(() => registration(wire, 0)?.state.kind).toBe('current');
    const original = await x(observer, id);
    const reads = arrangements(wire).length;
    const center = (await node.boundingBox())!;
    const start = { x: center.x + center.width / 2, y: center.y + center.height / 2 };
    await observer.mouse.move(start.x, start.y);
    await observer.mouse.down();
    await command(page, '全体を一時停止').click();
    await expect.poll(() => revisionEvents(wire).length).toBe(1);
    await observer.mouse.move(start.x + 55, start.y, { steps: 4 });
    await expect.poll(() => x(observer, id)).toBeGreaterThan(original);
    expect(arrangements(wire)).toHaveLength(reads);
    await observer.keyboard.press('Escape');
    await observer.mouse.up();
    await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'true');
    await expect.poll(() => x(observer, id)).toBe(original);
    await expect(node).toBeFocused();
  } finally {
    await context.close();
  }
});

for (const pointer of ['mouse', 'touch'] as const) {
  test(`releasing a ${pointer} placement press still selects the card with a refresh queued`, async ({ page, browser, soda }) => {
    const id = await initialize(page, soda);
    const context = await browser.newContext({ hasTouch: pointer === 'touch' });
    try {
      const observer = await context.newPage();
      const wire = frames(observer);
      await login(observer, soda);
      await openButton(observer).click();
      const node = card(observer, id);
      await expect(linkedEdge(observer)).toHaveAttribute('data-graph-paused', 'false');
      await expect.poll(() => registration(wire, 0)?.state.kind).toBe('current');
      const reads = arrangements(wire).length;
      const center = (await node.boundingBox())!;
      const point = { x: center.x + center.width / 2, y: center.y + center.height / 2 };
      const touch = pointer === 'touch' ? await context.newCDPSession(observer) : undefined;
      if (touch) {
        await touch.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [point] });
      } else {
        await observer.mouse.move(point.x, point.y);
        await observer.mouse.down();
      }
      await command(page, '全体を一時停止').click();
      await expect.poll(() => revisionEvents(wire).length).toBe(1);
      if (touch) {
        await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      } else {
        await observer.mouse.up();
      }
      await expect(graph(observer)).toHaveCount(0);
      await expect(activePane(observer)).toHaveAttribute('data-pane-id', id);
      await expect(input(observer)).toBeFocused();
      expect(arrangements(wire)).toHaveLength(reads);
    } finally {
      await context.close();
    }
  });
}

async function keepRevisionSocket(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const sockets: WebSocket[] = [];
    Object.defineProperty(window, 'graphRevisionTestSockets', { value: sockets });
    const Socket = window.WebSocket;
    window.WebSocket = class extends Socket {
      constructor(url: string | URL, protocols?: string | string[]) {
        super(url, protocols);
        sockets.push(this);
      }
    };
  });
}

function registration(wire: ReturnType<typeof frames>, index: number) {
  const request = wire.sent.filter(frame => frame.method === 'graph_settings_watch')[index];
  const reply = request && wire.received.find(frame => frame.id === request.id);
  return reply?.result as { subscription_id: string; state: { kind: string; revision: number } } | undefined;
}

function confirmedRevision(wire: ReturnType<typeof frames>, watch: NonNullable<ReturnType<typeof registration>>) {
  const latest = revisionEvents(wire).filter(packet =>
    packet.subscription_id === watch.subscription_id
    && (packet.state as { kind?: string } | undefined)?.kind === 'current').at(-1);
  const state = (latest?.state ?? watch.state) as { kind: string; revision: number };
  return state.kind === 'current' ? state : undefined;
}

async function injectRevisions(page: Page, packets: unknown[]): Promise<void> {
  await page.evaluate(async packets => {
    const sockets = (window as unknown as { graphRevisionTestSockets: WebSocket[] }).graphRevisionTestSockets;
    const socket = sockets.at(-1)!;
    if (!socket.onmessage) throw new Error('missing graph socket handler');
    for (const packet of packets) socket.dispatchEvent(new MessageEvent('message', { data: JSON.stringify(packet) }));
    await new Promise<void>(resolve => setTimeout(resolve, 0));
  }, packets);
}

test('a deferred readback remains due after confirmation of the same revision', async ({ page, soda }) => {
  const wire = frames(page);
  await keepRevisionSocket(page);
  await login(page, soda);
  await create(page, soda, '/bin/sh');
  const id = (await activePane(page).getAttribute('data-pane-id'))!;
  await openButton(page).click();
  const node = card(page, id);
  await expect(node).toBeEnabled();
  await expect.poll(() => registration(wire, 0)?.subscription_id).toBeTruthy();
  const start = registration(wire, 0)!;
  await expect.poll(() => confirmedRevision(wire, start)?.revision ?? -1).toBeGreaterThanOrEqual(0);
  const confirmed = confirmedRevision(wire, start)!;
  const oldReads = arrangements(wire).length, oldX = await x(page, id);
  const center = (await node.boundingBox())!;
  await page.mouse.move(center.x + center.width / 2, center.y + center.height / 2);
  await page.mouse.down();
  await page.mouse.move(center.x + center.width / 2 + 50, center.y + center.height / 2, { steps: 4 });
  await expect.poll(() => x(page, id)).toBeGreaterThan(oldX);
  const event = { event: 'graph_settings_changed', subscription_id: start.subscription_id };
  // Exercise the browser's current socket handler with a deterministic pair
  // that the real server can coalesce before this screen receives it.
  await injectRevisions(page, [{ ...event, state: { kind: 'readback_required' } }, { ...event, state: confirmed }]);
  expect(arrangements(wire)).toHaveLength(oldReads);
  await page.keyboard.press('Escape');
  await page.mouse.up();
  await expect.poll(() => x(page, id)).toBe(oldX);
  await expect.poll(() => arrangements(wire).length).toBe(oldReads + 1);
  expect(wire.sent.filter(frame => frame.method === 'graph_arrangement_move')).toHaveLength(0);
  await expect(node).toBeFocused();
});

test('a closed graph subscription cannot trigger a read in the reopened graph', async ({ page, soda }) => {
  const wire = frames(page);
  await keepRevisionSocket(page);
  const id = await initialize(page, soda);
  await expect.poll(() => registration(wire, 0)?.subscription_id).toBeTruthy();
  const old = registration(wire, 0)!;
  await command(page, '線の管理を閉じる').click();
  await graph(page).getByRole('button', { name: '閉じる', exact: true }).click();
  await expect(graph(page)).toHaveCount(0);
  await expect.poll(() => wire.sent.filter(frame => frame.method === 'graph_settings_unwatch').length).toBe(1);

  await openButton(page).click();
  await expect.poll(() => registration(wire, 1)?.subscription_id).toBeTruthy();
  const current = registration(wire, 1)!;
  expect(current.subscription_id).not.toBe(old.subscription_id);
  await expect(card(page, id)).toBeEnabled();
  const before = arrangements(wire).length;
  const normal = await x(page, id);
  await injectRevisions(page, [{
    event: 'graph_settings_changed',
    subscription_id: old.subscription_id,
    state: { kind: 'readback_required' },
  }]);

  // The settings read uses the same request lane. Its completion provides a
  // browser-visible boundary after any read scheduled by the injected event.
  await graph(page).getByRole('button', { name: '線の管理', exact: true }).click();
  await expect(command(page, '線を追加')).toBeEnabled();
  await expect.poll(() => x(page, id)).toBe(normal);
  expect(arrangements(wire)).toHaveLength(before);
  await expect(graph(page).getByRole('alert')).toHaveCount(0);
});
