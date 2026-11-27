import { expect, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { chmod, copyFile, mkdir, readFile, rename, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { activePane, command, create, frames, input, login, output, root, state, status, type Harness } from './harness';
import { test } from './work-inspection-harness';

const opener = (page: Page) => page.locator('[data-fork-opener]');
const dialog = (page: Page) => page.getByRole('dialog', { name: '会話を分岐', exact: true });
const stage = (page: Page) => dialog(page).locator('[data-fork-stage]');
const graph = (page: Page) => page.getByRole('dialog', { name: '連携グラフ', exact: true });
const openGraph = (page: Page) => page.getByRole('button', { name: '連携グラフ', exact: true }).click();
const graphCard = (page: Page, pane: string) => graph(page).locator(`button[data-graph-pane="${pane}"]`);
const cli = process.env.SODA_TEST_SODACTL_BIN ?? join(root, 'target/release/sodactl');
const quote = (value: string) => "'" + value.replaceAll("'", "'\"'\"'") + "'";

async function fixture(page: Page, soda: Harness, recordNotice = false, engine: 'claude' | 'codex' = 'claude') {
  const bin = join(soda.directory, 'launch');
  const origin = join(soda.directory, 'origin');
  const child = join(soda.directory, 'child');
  for (const path of [bin, origin, child]) await mkdir(path, { mode: 0o700 });
  const parent = join(origin, engine), assigned = join(child, engine);
  for (const path of [parent, assigned]) {
    await copyFile('/usr/bin/python3', path);
    await chmod(path, 0o700);
  }
  const childScript = join(child, 'terminal.py');
  const noticeBytes = join(child, 'notice.bytes');
  await writeFile(childScript, String.raw`
import os
from pathlib import Path
import signal
import sys
import tty

lines = ${engine === 'codex' ? "['Would you like to run the following command?', '› 1. Yes, proceed (y)', '  2. No, and tell Codex what to do differently (esc)', 'Press enter to confirm or esc to cancel']" : "['Do you want to proceed?', '❯ 1. Yes', '  2. No', 'Enter to confirm · Esc to cancel']"}
record = ${recordNotice ? `Path(${JSON.stringify(noticeBytes)})` : 'None'}
if record is not None:
    record.touch()

def draw(*_):
    row = max(1, os.get_terminal_size().lines - len(lines) - 3)
    sys.stdout.write('\x1b[2J\x1b[H' + ''.join(
        f'\x1b[{row + index};1H{text}' for index, text in enumerate(lines)
    ) + f'\x1b[{row + ${engine === 'codex' ? '(1 if len(lines) > 2 else 0)' : '1'}};3H')
    sys.stdout.flush()

signal.signal(signal.SIGWINCH, draw)
draw()
assert sys.stdin.readline() == 'ready\n'
${recordNotice && engine === 'codex' ? `
import json
import subprocess
import uuid
subprocess.run([${JSON.stringify(cli)}, 'agent', 'report-hook', '--engine', 'codex'],
    input=json.dumps({'hook_event_name': 'SessionStart', 'session_id': str(uuid.uuid4()), 'source': 'startup'}),
    text=True, check=True, capture_output=True)
` : ''}
lines = ${engine === 'codex' ? "['› ', '? for shortcuts']" : "['────────────────', '❯ ', '────────────────', '? for shortcuts']"}
if record is not None:
    tty.setraw(0)
    print('${engine === 'codex' ? '\x1b[?1049h' : ''}\x1b[?2004h', end='', flush=True)
draw()
if record is None:
    for line in sys.stdin:
        print('\x1b[1;1H\x1b[2KCHILD_INPUT:' + line.rstrip(), flush=True)
else:
    pending = bytearray()
    with record.open('ab', buffering=0) as observed:
        while data := os.read(0, 4096):
            observed.write(data)
            pending.extend(data)
            while b'\r' in pending:
                line, _, suffix = pending.partition(b'\r')
                pending = bytearray(suffix)
                marker = 'CHILD_NOTICE_RECEIVED' if line.startswith(b'\x1b[200~') else 'CHILD_INPUT:' + line.decode()
                print('\x1b[1;1H\x1b[2K' + marker, end='', flush=True)
`);
  await writeFile(join(bin, engine), `#!/bin/sh\nexec ${quote(assigned)} ${quote(childScript)} "$@"\n`, { mode: 0o700 });
  const originScript = join(origin, 'report.py');
  await writeFile(originScript, `
import json
import subprocess
import sys

cli, session = sys.argv[1:]
def report(session, source):
    subprocess.run([cli, 'agent', 'report-hook', '--engine', '${engine}'],
                   input=json.dumps({'hook_event_name': 'SessionStart', 'session_id': session, 'source': source}),
                   text=True, check=True, capture_output=True)
report(session, 'startup')
print('FORK_ORIGIN_REPORTED', flush=True)
for line in sys.stdin:
    if line.startswith('clear '):
        report(line.split()[1], 'clear')
        print('FORK_SESSION_CHANGED', flush=True)
    else:
        print('ORIGIN_INPUT:' + line.rstrip(), flush=True)
`);
  await soda.stop();
  await soda.start({
    HOME: join(soda.directory, 'home'), PATH: `${bin}:/usr/bin:/bin`, LANG: 'C.UTF-8',
    XDG_CONFIG_HOME: join(soda.directory, 'config'), XDG_DATA_HOME: join(soda.directory, 'data'),
    XDG_CACHE_HOME: join(soda.directory, 'cache'), TMPDIR: soda.directory,
  });
  await login(page, soda);
  await create(page, soda);
  const session = randomUUID();
  const report = () => command(page, [parent, originScript, cli, session].map(quote).join(' '), 'FORK_ORIGIN_REPORTED');
  return { session, report, noticeBytes };
}

test('Codex same-directory fork opens the confirmed child and accepts normal input', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const wire = frames(page);
  const { session, report } = await fixture(page, soda, false, 'codex');
  await report();
  await opener(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
  await expect(stage(page)).toContainText('Codex');
  await expect(dialog(page).locator('code')).toHaveText(session.slice(0, 8));
  await expect(dialog(page).getByRole('radio', { name: '新しいworktree' })).toBeVisible();
  await dialog(page).locator('[data-fork-confirm]').click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'awaiting_input');
  const starts = wire.sent.filter(item => item.method === 'agent_fork_start');
  expect(starts).toHaveLength(1);
  expect(wire.sent.filter(item => typeof item.method === 'string' && item.method.startsWith('agent_fork_worktree_'))).toHaveLength(0);
  const receipt = wire.received.find(item => item.id === starts[0]!.id)?.result as { child: { pane_id: string; run_id: string } };
  await dialog(page).locator('[data-fork-child]').click();
  await expect(activePane(page)).toHaveAttribute('data-pane-id', receipt.child.pane_id);
  await expect(output(page)).toContainText('Would you like to run the following command?');
  await input(page).pressSequentially('ready');
  await input(page).press('Enter');
  await expect(page.locator('.notice')).toContainText('分岐先の準備が完了しました。');
  await command(page, 'CODEX_BROWSER_INPUT', 'CHILD_INPUT:CODEX_BROWSER_INPUT');
});

test('local fork previews without writes, then opens the exact blocked child and observes normal input', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const wire = frames(page);
  const { session, report } = await fixture(page, soda);
  const parent = await activePane(page).getAttribute('data-pane-id');
  const starts = () => wire.sent.filter(item => item.method === 'agent_fork_start');
  await opener(page).click();
  await expect(dialog(page).getByRole('heading')).toBeFocused();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'unavailable');
  await expect(dialog(page).locator('[data-fork-confirm]')).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(dialog(page)).toHaveCount(0);
  await expect(opener(page)).toBeFocused();
  expect(starts()).toHaveLength(0);

  await input(page).focus();
  await report();
  await opener(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
  await expect(dialog(page).locator('code')).toHaveText(session.slice(0, 8));
  await page.keyboard.press('Escape');
  await expect(opener(page)).toBeFocused();
  expect(starts()).toHaveLength(0);
  expect((await state(page, soda)).snapshot.workspaces[0]!.tabs[0]!.panes).toHaveLength(1);

  await opener(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
  await dialog(page).locator('[data-fork-confirm]').evaluate((button: HTMLButtonElement) => {
    button.click();
    button.click();
  });
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'awaiting_input');
  expect(starts()).toHaveLength(1);
  expect(starts()[0]!.params).toMatchObject({ pane_id: parent });
  const receipt = wire.received.find(item => item.id === starts()[0]!.id)?.result as {
    child: { pane_id: string; run_id: string };
  };
  expect(receipt.child.pane_id).not.toBe(parent);
  await expect(dialog(page)).toContainText(receipt.child.pane_id);
  await dialog(page).locator('[data-fork-child]').click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(activePane(page)).toHaveAttribute('data-pane-id', receipt.child.pane_id);
  await expect(input(page)).toBeFocused();
  await expect(output(page)).toContainText('Do you want to proceed?');
  await input(page).pressSequentially('ready', { delay: 8 });
  await input(page).press('Enter');
  await expect(page.locator('.notice')).toContainText('分岐先の準備が完了しました。');
  await command(page, 'E2E_WORKS', 'CHILD_INPUT:E2E_WORKS');
  expect(starts()).toHaveLength(1);
  expect(wire.sent.filter(row => row.method === 'pane_input').some(row =>
    (row.params as { run_id?: string }).run_id === receipt.child.run_id)).toBe(true);
});

test('the open graph traces a real fork, follows the nodes and identifies a source outside the narrow view', async ({ page, browser, soda }) => {
  test.setTimeout(60_000);
  const starts = frames(page);
  const { report } = await fixture(page, soda);
  const source = (await activePane(page).getAttribute('data-pane-id'))!;
  await page.getByRole('button', { name: 'ペイン名を変更', exact: true }).click();
  const rename = page.getByRole('dialog', { name: 'ペイン名を変更', exact: true });
  await rename.getByRole('textbox').fill('A long source label for the live fork annotation '.repeat(2).trim());
  await rename.getByRole('button', { name: '名前を保存', exact: true }).click();
  await expect(rename).toHaveCount(0);
  await report();
  const context = await browser.newContext({ viewport: { width: 1280, height: 820 } });
  try {
    const observer = await context.newPage();
    const wire = frames(observer);
    let suppressSettings = false;
    let disconnect: (() => void) | undefined;
    await observer.routeWebSocket('**/api/v1/ws', route => {
      const server = route.connectToServer();
      disconnect = () => { void route.close({ code: 1001 }); };
      const suppressed = new Set<number>();
      route.onMessage(message => {
        const request = JSON.parse(String(message));
        if (suppressSettings && request.method === 'graph_links_get') suppressed.add(request.id);
        server.send(message);
      });
      server.onMessage(message => {
        const reply = JSON.parse(String(message));
        if (suppressed.delete(reply.id)) return route.send(JSON.stringify({ id: reply.id, error: { code: 'unavailable' } }));
        route.send(message);
      });
    });
    await login(observer, soda);
    await openGraph(observer);
    await expect(graphCard(observer, source)).toBeVisible();
    await expect.poll(() => {
      const settings = wire.sent.find(row => row.method === 'graph_links_get');
      return !!settings && wire.received.some(row => row.id === settings.id && !!row.result);
    }).toBe(true);
    await expect(graph(observer).locator('[data-graph-fork-to]')).toHaveCount(0);
    const viewport = graph(observer).locator('.placement-viewport');
    const beforeFork = (await viewport.boundingBox())!;
    suppressSettings = true;
    await observer.mouse.move(beforeFork.x + beforeFork.width - 12, beforeFork.y + beforeFork.height - 8);
    await observer.mouse.down();

    await opener(page).click();
    await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
    await dialog(page).locator('[data-fork-confirm]').click();
    await expect(stage(page)).toHaveAttribute('data-fork-stage', 'awaiting_input');
    const id = starts.sent.find(row => row.method === 'agent_fork_start')!.id;
    const child = (starts.received.find(row => row.id === id)!.result as { child: { pane_id: string } }).child.pane_id;
    const confirmedReads = () => wire.received.filter(row => {
      const result = row.result as { origins?: { child_pane_id: string }[] } | undefined;
      return result?.origins?.some(origin => origin.child_pane_id === child) === true;
    }).length;
    await expect.poll(confirmedReads).toBeGreaterThan(0);
    await observer.evaluate(() => new Promise<void>(done => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
    await expect(graphCard(observer, child)).toHaveCount(0);
    await observer.mouse.up();

    const edge = graph(observer).locator(`[data-graph-fork-from="${source}"][data-graph-fork-to="${child}"]`);
    await expect(edge.locator('text')).toHaveText('fork');
    suppressSettings = false;
    await expect(edge.locator('.shaft')).toHaveCSS('stroke-dasharray', '6px, 4px');
    await expect(graph(observer).getByRole('list', { name: '現在の会話の分岐' })).toContainText(source.slice(0, 8));
    const first = await edge.locator('.shaft').getAttribute('d');
    await graph(observer).getByRole('button', { name: '拡大', exact: true }).click();
    await expect.poll(() => edge.locator('.shaft').getAttribute('d')).not.toBe(first);

    const mark = graph(observer).locator(`[data-graph-fork-mark="${child}"]`);
    const markId = mark.locator('.graph-fork-mark-id');
    const bounds = (await viewport.boundingBox())!;
    const sourceBounds = (await graphCard(observer, source).boundingBox())!;
    const childBounds = (await graphCard(observer, child).boundingBox())!;
    const sourceIsLeft = sourceBounds.x < childBounds.x;
    const startX = sourceIsLeft ? bounds.x + bounds.width - 12 : bounds.x + 12;
    const dragY = bounds.y + bounds.height - 8;
    const dx = sourceIsLeft ? bounds.x + 12 - (childBounds.x + childBounds.width)
      : bounds.x + bounds.width - 12 - childBounds.x;
    await observer.mouse.move(startX, dragY);
    await observer.mouse.down();
    await observer.mouse.move(startX + dx, dragY, { steps: 5 });
    await observer.mouse.up();
    await expect.poll(async () => {
      const movedSource = (await graphCard(observer, source).boundingBox())!;
      const movedChild = (await graphCard(observer, child).boundingBox())!;
      const right = bounds.x + bounds.width;
      const visible = Math.min(right, movedChild.x + movedChild.width) - Math.max(bounds.x, movedChild.x);
      return { sourceOutside: movedSource.x >= right || movedSource.x + movedSource.width <= bounds.x,
        childSliver: visible > 8 && visible < 16 };
    }).toEqual({ sourceOutside: true, childSliver: true });
    await expect(markId).toHaveText(`fork 元 ${source.slice(0, 8)}`);
    await expect.poll(async () => {
      const badge = (await mark.boundingBox())!, text = (await markId.boundingBox())!;
      return text.x >= bounds.x && text.x + text.width <= bounds.x + bounds.width
        && text.x + text.width < badge.x + badge.width;
    }).toBe(true);
    await graph(observer).getByRole('button', { name: '全体を表示', exact: true }).click();
    await expect(edge).toHaveCount(1);
    const fitted = await edge.locator('.shaft').getAttribute('d');
    await graphCard(observer, child).press('ArrowRight');
    await expect.poll(() => edge.locator('.shaft').getAttribute('d')).not.toBe(fitted);
    await expect.poll(() => {
      const move = wire.sent.find(row => row.method === 'graph_arrangement_move');
      return !!move && wire.received.some(row => row.id === move.id && row.result);
    }).toBe(true);

    await observer.setViewportSize({ width: 390, height: 820 });
    await graph(observer).evaluate(element => {
      element.scrollTop = 0;
      element.style.height = `${element.getBoundingClientRect().height}px`;
      element.style.scrollbarGutter = 'stable';
    });
    await expect(edge).toHaveCount(1);
    const beforeStatus = (await graphCard(observer, child).boundingBox())!;
    await graph(observer).evaluate(element => {
      const canvas = element.querySelector(':scope > .graph-canvas')!;
      const status = document.createElement('p');
      status.id = 'test-graph-status-position';
      status.role = 'status';
      status.textContent = '分岐元を読み込めませんでした。更新してください。';
      status.style.height = `${element.getBoundingClientRect().height}px`;
      canvas.before(status);
    });
    await expect.poll(async () => (await graphCard(observer, child).boundingBox())?.y).toBeGreaterThan(beforeStatus.y + 100);
    await expect(edge).toHaveCount(0);
    await graph(observer).evaluate(element => {
      element.querySelector('#test-graph-status-position')?.remove();
      element.style.height = '';
      element.style.scrollbarGutter = '';
      element.scrollTop = 0;
    });
    await expect(edge).toHaveCount(1);
    await observer.setViewportSize({ width: 390, height: 108 });
    await expect(edge).toHaveCount(0);
    await graph(observer).evaluate(element => { element.scrollTop = element.scrollHeight; });
    await expect.poll(async () => {
      const dialogBounds = (await graph(observer).boundingBox())!;
      const narrowSource = (await graphCard(observer, source).boundingBox())!;
      const narrowChild = (await graphCard(observer, child).boundingBox())!;
      return narrowSource.y + narrowSource.height <= dialogBounds.y && narrowChild.y + narrowChild.height > dialogBounds.y;
    }).toBe(true);
    await expect(markId).toHaveText(`fork 元 ${source.slice(0, 8)}`);
    await expect.poll(() => mark.evaluate(element => {
      const id = element.querySelector('.graph-fork-mark-id')!;
      const name = element.querySelector('.graph-fork-mark-name')!;
      return id.getBoundingClientRect().right < element.getBoundingClientRect().right && name.scrollWidth > name.clientWidth;
    })).toBe(true);
    await expect(edge).toHaveCount(0);
    expect(wire.sent.filter(row => row.method === 'graph_links_update')).toHaveLength(0);

    await observer.setViewportSize({ width: 1280, height: 820 });
    const beforeRefresh = confirmedReads();
    await graph(observer).getByRole('button', { name: '更新', exact: true }).click();
    await expect.poll(confirmedReads).toBeGreaterThan(beforeRefresh);
    await expect(edge).toHaveCount(1);
    const beforeReconnect = confirmedReads();
    disconnect!();
    await expect(graph(observer)).toHaveCount(0);
    await expect(observer.locator('.connection')).toHaveText('接続済み');
    await openGraph(observer);
    await expect.poll(confirmedReads).toBeGreaterThan(beforeReconnect);
    await expect(edge).toHaveCount(1);
    await graphCard(observer, source).click();
    await expect(graph(observer)).toHaveCount(0);
    await expect(activePane(observer)).toHaveAttribute('data-pane-id', source);
    await command(observer, 'GRAPH_FORK_ORIGIN', 'ORIGIN_INPUT:GRAPH_FORK_ORIGIN');
  } finally {
    await context.close();
  }
});

for (const remove of ['source', 'child'] as const) {
  test(`a real fork keeps the delivery draft and hides the relation when its ${remove} is deleted`, async ({ page, browser, soda }) => {
    test.setTimeout(60_000);
    const wire = frames(page);
    const { report } = await fixture(page, soda);
    const source = (await activePane(page).getAttribute('data-pane-id'))!;
    await report();
    await page.getByRole('button', { name: '＋ タブ追加', exact: true }).click();
    await page.getByRole('button', { name: '作成して起動', exact: true }).click();
    await expect(page.getByRole('tab')).toHaveCount(2);
    await page.getByRole('tab').first().click();
    await expect(activePane(page)).toHaveAttribute('data-pane-id', source);

    const context = await browser.newContext({ viewport: { width: 1280, height: 820 } });
    try {
      const observer = await context.newPage();
      const graphWire = frames(observer);
      await login(observer, soda);
      await openGraph(observer);
      await graph(observer).getByRole('button', { name: '線の管理', exact: true }).click();
      const panel = graph(observer).getByRole('region', { name: '線の管理', exact: true });
      await panel.getByRole('button', { name: '線を追加', exact: true }).click();
      await panel.getByRole('button', { name: '線を保存', exact: true }).click();
      const delivery = graph(observer).locator('[data-graph-edge]');
      await expect(delivery).toHaveCount(1);
      await panel.getByRole('button', { name: '編集', exact: true }).click();
      const draft = panel.getByLabel('送る文面', { exact: true });
      await draft.fill('分岐とは独立した下書き');
      await graph(observer).locator('.placement-viewport').evaluate(element => element.scrollIntoView({ block: 'end' }));
      await expect(draft).toBeFocused();
      const writes = graphWire.sent.filter(row => row.method === 'graph_links_update').length;

      await opener(page).click();
      await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
      await dialog(page).locator('[data-fork-confirm]').click();
      await expect(stage(page)).toHaveAttribute('data-fork-stage', 'awaiting_input');
      const started = wire.sent.find(row => row.method === 'agent_fork_start')!;
      const child = (wire.received.find(row => row.id === started.id)!.result as { child: { pane_id: string } }).child.pane_id;
      const annotation = graph(observer).locator(`[data-graph-fork-from="${source}"][data-graph-fork-to="${child}"]`);
      await expect(annotation).toHaveCount(1);
      await expect(delivery).toHaveCount(1);
      await expect(draft).toHaveValue('分岐とは独立した下書き');
      await expect(draft).toBeFocused();
      expect(graphWire.sent.filter(row => row.method === 'graph_links_update')).toHaveLength(writes);

      const removed = remove === 'child' ? child : source;
      if (remove === 'child') await dialog(page).locator('[data-fork-child]').click();
      else await dialog(page).getByRole('button', { name: '閉じる', exact: true }).click();
      await expect(activePane(page)).toHaveAttribute('data-pane-id', removed);
      await page.getByRole('button', { name: 'ペインを閉じる', exact: true }).click();
      await page.getByRole('button', { name: '終了して閉じる', exact: true }).click();
      await expect.poll(async () => (await state(page, soda)).snapshot.workspaces.some(workspace =>
        workspace.tabs.some(tab => tab.panes.some(pane => pane.id === removed)))).toBe(false);
      await expect(annotation).toHaveCount(0);
      await expect(graph(observer).locator(`[data-graph-fork-mark="${child}"]`)).toHaveCount(0);
    } finally {
      await context.close();
    }
  });
}

test('a lost fork receipt shows an unknown result without sending another start', async ({ page, soda }) => {
  test.setTimeout(60_000);
  let started = 0, lost = false;
  await page.routeWebSocket('**/api/v1/ws', route => {
    const server = route.connectToServer();
    let receipt: number | undefined;
    route.onMessage(raw => {
      const message = JSON.parse(String(raw));
      if (message.method === 'agent_fork_start') {
        started++;
        receipt = message.id;
      }
      server.send(raw);
    });
    server.onMessage(raw => {
      const message = JSON.parse(String(raw));
      if (!lost && receipt !== undefined && receipt === message.id && message.result?.status === 'launched') {
        lost = true;
        void route.close({ code: 1012 });
      } else {
        route.send(raw);
      }
    });
  });
  const { report } = await fixture(page, soda);
  await report();
  await opener(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
  await dialog(page).locator('[data-fork-confirm]').click();
  await expect(page.locator('.notice')).toContainText('分岐の結果を確認できませんでした。');
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.locator('.connection')).toHaveText('接続済み');
  expect(lost).toBe(true);
  expect(started).toBe(1);
  expect((await state(page, soda)).snapshot.workspaces[0]!.tabs[0]!.panes).toHaveLength(2);
});

test('a fork pane whose run changes during navigation does not keep the selection', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const { report } = await fixture(page, soda);
  const parent = await activePane(page).getAttribute('data-pane-id');
  await report();
  await opener(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
  await dialog(page).locator('[data-fork-confirm]').click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'awaiting_input');
  const child = (await dialog(page).locator('code').allTextContents()).at(-1)!;
  let checks = 0;
  // Change only the status readback after selection. The browser must retain
  // the old selection, and the real fork PTY stays available for inspection.
  await page.route(`**/api/v1/panes/${child}/status`, async route => {
    if (++checks === 1) { await route.continue(); return; }
    const response = await route.fetch();
    const status = await response.json();
    await route.fulfill({ response, json: { ...status, run_id: randomUUID() } });
  });
  await dialog(page).locator('[data-fork-child]').click();
  await expect(page.locator('.notice')).toContainText('分岐先の実行が変わりました。');
  await expect(activePane(page)).toHaveAttribute('data-pane-id', parent!);
  expect(checks).toBeGreaterThanOrEqual(2);
});

test('a malformed start receipt preserves the unknown fork result after the transport retires', async ({ page, soda }) => {
  test.setTimeout(60_000);
  let starts = 0;
  await page.routeWebSocket('**/api/v1/ws', route => {
    const server = route.connectToServer();
    let active: number | undefined;
    route.onMessage(raw => {
      const message = JSON.parse(String(raw));
      if (message.method === 'agent_fork_start') { starts++; active = message.id; }
      server.send(raw);
    });
    server.onMessage(raw => {
      const message = JSON.parse(String(raw));
      if (active !== undefined && active === message.id && message.result?.status === 'launched') {
        message.result.child.run_id = message.result.child.pane_id;
        route.send(JSON.stringify(message));
      } else {
        route.send(raw);
      }
    });
  });
  const { report } = await fixture(page, soda);
  await report();
  await opener(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
  await dialog(page).locator('[data-fork-confirm]').click();
  await expect(page.locator('.connection')).toHaveAttribute('data-phase', 'protocol_error');
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.locator('.notice')).toContainText('分岐の結果を確認できませんでした。');
  expect(starts).toBe(1);
  expect((await state(page, soda)).snapshot.workspaces[0]!.tabs[0]!.panes).toHaveLength(2);
});

test('the same run reporting a new conversation cannot use an earlier fork confirmation', async ({ page, browser, soda }) => {
  test.setTimeout(60_000);
  const { session, report } = await fixture(page, soda);
  await report();
  await opener(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
  await expect(dialog(page).locator('code')).toHaveText(session.slice(0, 8));
  const another = await browser.newContext();
  try {
    const peer = await another.newPage();
    await login(peer, soda);
    await expect(output(peer)).toContainText('FORK_ORIGIN_REPORTED');
    await input(peer).focus();
    const changed = randomUUID();
    await command(peer, `clear ${changed}`, 'FORK_SESSION_CHANGED');
    await dialog(page).locator('[data-fork-confirm]').click();
    await expect(stage(page)).toContainText('確認した会話が変わりました。');
    expect((await state(page, soda)).snapshot.workspaces[0]!.tabs[0]!.panes).toHaveLength(1);
    await page.keyboard.press('Escape');
    await opener(page).click();
    await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
    await expect(dialog(page).locator('code')).toHaveText(changed.slice(0, 8));
  } finally {
    await another.close();
  }
});

async function blockedChild(page: Page, soda: Harness): Promise<string> {
  const { report } = await fixture(page, soda);
  await report();
  await opener(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
  await dialog(page).locator('[data-fork-confirm]').click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'awaiting_input');
  return (await dialog(page).locator('code').allTextContents()).at(-1)!;
}

async function holdChildRead(page: Page, child: string, ordinal: number, waitBeforeFetch = false) {
  let checking!: () => void, release!: () => void, done!: () => void, count = 0;
  const checked = new Promise<void>(resolve => { checking = resolve; });
  const held = new Promise<void>(resolve => { release = resolve; });
  const finished = new Promise<void>(resolve => { done = resolve; });
  await page.route(`**/api/v1/panes/${child}/status`, async route => {
    if (++count !== ordinal) { await route.continue(); return; }
    try {
      if (waitBeforeFetch) { checking(); await held; }
      const response = await route.fetch();
      if (!waitBeforeFetch) { checking(); await held; }
      await route.fulfill({response}).catch(() => {});
    } finally { done(); }
  });
  return { checked, release, finished };
}

test('a retired child lookup immediately releases terminal input on the new connection', async ({ page, soda }) => {
  test.setTimeout(60_000);
  let disconnect!: () => Promise<void>;
  await page.routeWebSocket('**/api/v1/ws', route => {
    route.connectToServer();
    disconnect = () => route.close({code: 1012});
  });
  const child = await blockedChild(page, soda);
  const pending = await holdChildRead(page, child, 1);
  try {
    await dialog(page).locator('[data-fork-child]').click();
    await pending.checked;
    await disconnect();
    await expect(dialog(page)).toHaveCount(0);
    await expect(page.locator('.connection')).toHaveText('接続済み');
    await expect(output(page)).toContainText('FORK_ORIGIN_REPORTED');
    await input(page).focus();
    await command(page, 'AFTER_RECONNECT', 'ORIGIN_INPUT:AFTER_RECONNECT');
  } finally { pending.release(); }
});

test('a late child lookup does not take focus away from a control the user selected', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const child = await blockedChild(page, soda);
  const pending = await holdChildRead(page, child, 2);
  try {
    await dialog(page).locator('[data-fork-child]').click();
    await pending.checked;
    await expect(dialog(page)).toHaveCount(0);
    await expect(activePane(page)).not.toHaveAttribute('data-pane-id', child);
    const reconnect = page.getByRole('button', {name: '再接続', exact: true});
    await reconnect.focus();
    pending.release();
    await pending.finished;
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    await expect(reconnect).toBeFocused();
  } finally { pending.release(); }
});

test('choosing another pane releases input while the old child lookup is pending', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const child = await blockedChild(page, soda);
  const parent = (await activePane(page).getAttribute('data-pane-id'))!;
  const pending = await holdChildRead(page, child, 2);
  try {
    await dialog(page).locator('[data-fork-child]').click();
    await pending.checked;
    await expect(activePane(page)).toHaveAttribute('data-pane-id', parent);
    await page.locator(`.pane-surface[data-pane-id="${parent}"] .pane-heading button`).click();
    await expect(activePane(page)).toHaveAttribute('data-pane-id', parent);
    await input(page).focus();
    await command(page, 'AFTER_SELECTION', 'ORIGIN_INPUT:AFTER_SELECTION');
  } finally { pending.release(); }
});

test('a connection cut during final child verification leaves the original selection', async ({ page, soda }) => {
  test.setTimeout(60_000);
  let disconnect!: () => Promise<void>;
  await page.routeWebSocket('**/api/v1/ws', route => {
    route.connectToServer();
    disconnect = () => route.close({code: 1012});
  });
  const child = await blockedChild(page, soda);
  const parent = (await activePane(page).getAttribute('data-pane-id'))!;
  const pending = await holdChildRead(page, child, 2);
  try {
    await dialog(page).locator('[data-fork-child]').click();
    await pending.checked;
    await disconnect();
    await expect(page.locator('.connection')).toHaveText('接続済み');
    await expect(activePane(page)).toHaveAttribute('data-pane-id', parent);
    await expect(output(page)).toContainText('FORK_ORIGIN_REPORTED');
    await input(page).focus();
    await command(page, 'AFTER_PROVISIONAL_CUT', 'ORIGIN_INPUT:AFTER_PROVISIONAL_CUT');
  } finally { pending.release(); }
});

test('a removed source and reconnect never select an unchecked fork child', async ({ page, soda }) => {
  test.setTimeout(60_000);
  let disconnect!: () => Promise<void>;
  await page.routeWebSocket('**/api/v1/ws', route => {
    route.connectToServer();
    disconnect = () => route.close({code: 1012});
  });
  const child = await blockedChild(page, soda);
  const parent = (await activePane(page).getAttribute('data-pane-id'))!;
  const pending = await holdChildRead(page, child, 2);
  try {
    await dialog(page).locator('[data-fork-child]').click();
    await pending.checked;
    const response = await page.request.post(soda.url + '/api/v1/workspace-operations',
      { data: {op: 'close_pane', pane_id: parent}, headers: {Origin: soda.url} });
    expect(response.status()).toBe(200);
    await disconnect();
    await expect(page.locator('.connection')).toHaveText('接続済み');
    await expect(activePane(page)).toHaveCount(0);
    await expect.poll(async () => (await state(page, soda)).snapshot.workspaces[0]!.tabs[0]!.focused_pane_id)
      .toBe(child);
    await page.locator('.workspace-list button').filter({hasText: child.slice(0, 8)}).click();
    await expect(activePane(page)).toHaveAttribute('data-pane-id', child);
  } finally { pending.release(); }
});

test('the first subscription cannot transfer input to a restarted fork child', async ({ page, browser, soda }) => {
  test.setTimeout(60_000);
  const child = await blockedChild(page, soda);
  const previousRun = (await status(page, soda, child)).run_id!;
  const workspace = (await state(page, soda)).snapshot.workspaces[0]!;
  await dialog(page).getByRole('button', {name: '閉じる', exact: true}).click();
  const response = await page.request.post(soda.url + '/api/v1/workspace-operations', {
    data: {op: 'add_tab', workspace_id: workspace.id, cwd: soda.project, shell: '/bin/sh'},
  });
  expect(response.status()).toBe(200);
  const other = await response.json();
  await page.locator(`#tab-${other.tab_id}`).click();
  await expect(activePane(page)).toHaveAttribute('data-pane-id', other.pane_id);
  await expect(page.locator(`.pane-surface[data-pane-id="${child}"]`)).toHaveCount(0);
  const separate = await browser.newPage();
  const wire = frames(separate);
  await login(separate, soda);
  const connection = wire.received.find(row => row.event === 'welcome')!.connection_id as string;
  const pending = await holdChildRead(page, child, 3, true);
  try {
    await opener(page).click();
    await dialog(page).locator('[data-fork-child]').click();
    await pending.checked;
    const stopped = await separate.request.post(soda.url + `/api/v1/panes/${child}/stop`, {
      headers: {'Soda-Connection-Id': connection, 'Soda-Run-Id': previousRun},
    });
    expect(stopped.status()).toBe(200);
    const started = await separate.request.post(soda.url + `/api/v1/panes/${child}/start`);
    expect(started.status()).toBe(200);
    expect((await status(separate, soda, child)).run_id).not.toBe(previousRun);
    pending.release();
    await expect(page.locator('.notice')).toContainText('分岐先の実行が変わりました。');
    await expect(activePane(page)).toHaveAttribute('data-pane-id', other.pane_id);
    await expect(activePane(page).locator('.terminal-host')).toHaveAttribute('aria-busy', 'false');
    await input(page).focus();
    await command(page, 'echo ORIGINAL_TAB_"RESTORED"', 'ORIGINAL_TAB_RESTORED');
  } finally { pending.release(); await separate.close(); }
});

test('cancelling a new child check leaves an earlier explicit child selection alone', async ({ page, soda }) => {
  test.setTimeout(60_000);
  const child = await blockedChild(page, soda);
  await dialog(page).getByRole('button', {name: '閉じる', exact: true}).click();
  await page.locator(`.pane-surface[data-pane-id="${child}"] .pane-heading button`).click();
  await expect(activePane(page)).toHaveAttribute('data-pane-id', child);
  await expect(output(page)).toContainText('Do you want to proceed?');
  const pending = await holdChildRead(page, child, 1);
  try {
    await opener(page).click();
    await dialog(page).locator('[data-fork-child]').click();
    await pending.checked;
    await page.keyboard.press('Escape');
    await expect(dialog(page)).toHaveCount(0);
    await expect(activePane(page)).toHaveAttribute('data-pane-id', child);
    await input(page).focus();
    await command(page, 'ready', '? for shortcuts');
    await command(page, 'AFTER_CANCEL', 'CHILD_INPUT:AFTER_CANCEL');
  } finally { pending.release(); }
});

function fixtureGit(soda: Harness, cwd: string, ...args: string[]): string {
  return execFileSync('/usr/bin/git', ['-C', cwd, '-c', 'user.name=Browser Fork Fixture',
    '-c', 'user.email=fork@example.invalid', ...args], {
    encoding: 'utf8', env: { PATH: '/usr/bin:/bin', HOME: join(soda.directory, 'home'), GIT_CONFIG_NOSYSTEM: '1' },
  }).trim();
}

async function initWorktreeOrigin(soda: Harness, requiredFilter = false): Promise<void> {
  const git = (...args: string[]) => fixtureGit(soda, soda.project, ...args);
  git('init', '-qb', 'main');
  await writeFile(join(soda.project, 'tracked'), 'committed');
  if (requiredFilter) await writeFile(join(soda.project, '.gitattributes'), 'tracked filter=review\n');
  git('add', '.');
  git('commit', '-qm', 'seed');
  if (requiredFilter) {
    git('config', 'filter.review.smudge', '/usr/bin/git');
    git('config', 'filter.review.required', 'true');
  }
}

const branchField = (page: Page) => dialog(page).getByRole('textbox', { name: '新しいブランチ名' });
const confirmFork = (page: Page) => dialog(page).locator('[data-fork-confirm]');
const createdPath = (page: Page) => dialog(page).locator('[data-fork-path="created"] code');
const plannedPath = (page: Page) => dialog(page).locator('[data-fork-path="planned"] code');
const noticeChoice = (page: Page) => dialog(page).getByRole('checkbox', { name: /^最初の知らせを送る/ });
const firstNotice = (page: Page) => dialog(page).locator('[data-fork-notice]');

async function openWorktreeFork(page: Page): Promise<void> {
  await opener(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
  await expect(dialog(page).getByRole('radio', { name: '同じ場所' })).toBeChecked();
  await dialog(page).getByRole('radio', { name: '新しいworktree' }).check();
  await expect(branchField(page)).toHaveValue(/^worktree\//);
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'worktree_available');
}

test('worktree fork confirms a real Git checkout and opens the exact child terminal', async ({ page, soda }) => {
  test.setTimeout(60_000);
  await initWorktreeOrigin(soda);
  await writeFile(join(soda.project, 'tracked'), 'uncommitted');
  const head = fixtureGit(soda, soda.project, 'rev-parse', 'HEAD');
  const wire = frames(page), { report, noticeBytes } = await fixture(page, soda, true);
  const origin = (await activePane(page).getAttribute('data-pane-id'))!;
  await report();
  await openWorktreeFork(page);
  const branch = branchField(page), sentInput = wire.bytes();
  await branch.focus();
  expect(await branch.evaluate(element => element.dispatchEvent(new KeyboardEvent('keydown', {
    key: 'Escape', isComposing: true, bubbles: true, cancelable: true,
  })))).toBe(false);
  await expect(dialog(page)).toBeVisible();
  await expect(branch).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(noticeChoice(page)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(confirmFork(page)).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(dialog(page).getByRole('button', { name: '閉じる' })).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(confirmFork(page)).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(noticeChoice(page)).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(branch).toBeFocused();
  await branch.fill('browser/new');
  await expect(confirmFork(page)).toBeDisabled();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'worktree_available');
  await expect(dialog(page)).toContainText('元の未コミット変更 1 件は元の場所に残ります。');
  const path = join(soda.directory, 'state/worktrees/project/browser-new');
  await expect(dialog(page)).toContainText(path);
  expect(wire.bytes()).toEqual(sentInput);
  expect((await state(page, soda)).snapshot.workspaces).toHaveLength(1);
  await confirmFork(page).evaluate((button: HTMLButtonElement) => { button.click(); button.click(); });
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'awaiting_input');
  await expect(createdPath(page)).toHaveText(path);
  const starts = wire.sent.filter(message => message.method === 'agent_fork_worktree_start');
  expect(starts).toHaveLength(1);
  expect(starts[0]!.params).toMatchObject({ pane_id: origin, branch: 'browser/new' });
  expect(starts[0]!.params).not.toHaveProperty('first_notice');
  await expect(firstNotice(page)).toHaveAttribute('data-fork-notice', 'off');
  const receipt = wire.received.find(message => message.id === starts[0]!.id)?.result as {
    fork: { child: { workspace_id: string; pane_id: string; run_id: string } };
  };
  const child = receipt.fork.child;
  expect((await state(page, soda)).snapshot.workspaces.find(workspace => workspace.id === child.workspace_id)?.cwd).toBe(path);
  expect(fixtureGit(soda, path, 'branch', '--show-current')).toBe('browser/new');
  expect(fixtureGit(soda, path, 'rev-parse', 'HEAD')).toBe(head);
  expect(await readFile(join(path, 'tracked'), 'utf8')).toBe('committed');
  expect(await readFile(join(soda.project, 'tracked'), 'utf8')).toBe('uncommitted');
  await expect(activePane(page)).toHaveAttribute('data-pane-id', origin);
  await dialog(page).locator('[data-fork-child]').click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(activePane(page)).toHaveAttribute('data-pane-id', child.pane_id);
  await expect(input(page)).toBeFocused();
  await expect(output(page)).toContainText('Do you want to proceed?');
  await input(page).pressSequentially('ready', { delay: 8 });
  await input(page).press('Enter');
  await expect(page.locator('.notice')).toContainText('分岐先の準備が完了しました。');
  await expect(page.locator('.notice')).toContainText(path);
  await command(page, 'WORKTREE_CHILD', 'CHILD_INPUT:WORKTREE_CHILD');
  expect(await readFile(noticeBytes, 'utf8')).toBe('WORKTREE_CHILD\r');
  expect(wire.sent.some(message => message.method === 'pane_input' &&
    (message.params as { run_id: string }).run_id === child.run_id)).toBe(true);
  await page.locator('.workspace-list button').filter({ hasText: origin.slice(0, 8) }).click();
  await expect(activePane(page)).toHaveAttribute('data-pane-id', origin);
  await expect(output(page)).toContainText('FORK_ORIGIN_REPORTED');
  await expect(input(page)).toBeFocused();
  await command(page, 'WORKTREE_ORIGIN', 'ORIGIN_INPUT:WORKTREE_ORIGIN');
  expect(wire.sent.filter(message => message.method === 'agent_fork_notice_status')).toHaveLength(0);
});

test('Codex worktree sends the selected first notice to the confirmed child', async ({ page, soda }) => {
  test.setTimeout(60_000);
  await initWorktreeOrigin(soda);
  const wire = frames(page);
  const { report, noticeBytes } = await fixture(page, soda, true, 'codex');
  const origin = (await activePane(page).getAttribute('data-pane-id'))!;
  await report();
  await openWorktreeFork(page);
  await branchField(page).fill('browser/codex-notice');
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'worktree_available');
  await expect(noticeChoice(page)).not.toBeChecked();
  await noticeChoice(page).check();
  await confirmFork(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'awaiting_input');
  await expect(firstNotice(page)).toHaveAttribute('data-fork-notice', 'waiting');
  expect(await readFile(noticeBytes)).toHaveLength(0);
  const starts = wire.sent.filter(row => row.method === 'agent_fork_worktree_start');
  expect(starts).toHaveLength(1);
  expect(starts[0]!.params).toMatchObject({ pane_id: origin, branch: 'browser/codex-notice', first_notice: true });
  const receipt = wire.received.find(row => row.id === starts[0]!.id)!.result as {
    worktree_path: string; fork: { child: { pane_id: string } };
  };
  await dialog(page).locator('[data-fork-child]').click();
  await expect(activePane(page)).toHaveAttribute('data-pane-id', receipt.fork.child.pane_id);
  await expect(output(page)).toContainText('Would you like to run the following command?');
  await input(page).pressSequentially('ready', { delay: 8 });
  await input(page).press('Enter');
  await expect.poll(async () => await readFile(noticeBytes, 'utf8'), { timeout: 25_000 }).toMatch(/\r$/u);
  const written = await readFile(noticeBytes, 'utf8');
  expect(written.match(/\r/g)).toHaveLength(1);
  expect(written).toContain(`作業フォルダは \`${receipt.worktree_path}\``);
  expect(written).toContain(`元のフォルダ \`${soda.project}\``);
  await expect(page.locator('.notice')).toContainText('最初の知らせを送りました。');
  await command(page, 'CODEX_WORKTREE_MANUAL', 'CHILD_INPUT:CODEX_WORKTREE_MANUAL');
  expect(await readFile(noticeBytes, 'utf8')).toBe(written + 'CODEX_WORKTREE_MANUAL\r');
});

test('a selected worktree notice waits for approval and finishes after opening its real terminal', async ({ page, soda }) => {
  test.setTimeout(60_000);
  await initWorktreeOrigin(soda);
  const wire = frames(page);
  let finalNotice: (() => void) | undefined;
  await page.routeWebSocket('**/api/v1/ws', route => {
    const server = route.connectToServer();
    let noticeId: number | undefined;
    route.onMessage(raw => {
      const request = JSON.parse(String(raw));
      if (request.method === 'agent_fork_notice_status') noticeId = request.id;
      server.send(raw);
    });
    server.onMessage(raw => {
      const reply = JSON.parse(String(raw));
      if (reply.id === noticeId && reply.result?.status === 'sent' && finalNotice === undefined) {
        finalNotice = () => route.send(raw);
        return;
      }
      route.send(raw);
    });
  });
  const { report, noticeBytes } = await fixture(page, soda, true);
  const origin = (await activePane(page).getAttribute('data-pane-id'))!;
  await report();
  await openWorktreeFork(page);
  await expect(noticeChoice(page)).not.toBeChecked();
  await branchField(page).fill('browser/notice');
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'worktree_available');
  await noticeChoice(page).check();
  await confirmFork(page).click();
  await expect(noticeChoice(page)).toBeDisabled();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'awaiting_input');
  await expect(firstNotice(page)).toHaveAttribute('data-fork-notice', 'waiting');
  expect(await readFile(noticeBytes)).toHaveLength(0);
  const starts = wire.sent.filter(row => row.method === 'agent_fork_worktree_start');
  expect(starts).toHaveLength(1);
  expect(starts[0]!.params).toMatchObject({ pane_id: origin, branch: 'browser/notice', first_notice: true });
  const receipt = wire.received.find(row => row.id === starts[0]!.id)!.result as {
    operation_id: string; worktree_path: string; fork: { child: { pane_id: string; workspace_id: string; run_id: string } };
  };
  const child = receipt.fork.child;
  const reads = wire.sent.filter(row => row.method === 'agent_fork_notice_status');
  expect(reads).not.toHaveLength(0);
  for (const read of reads) expect(read.params).toEqual({ operation_id: receipt.operation_id, ...child });
  await dialog(page).locator('[data-fork-child]').click();
  await expect(activePane(page)).toHaveAttribute('data-pane-id', child.pane_id);
  await expect(output(page)).toContainText('Do you want to proceed?');
  await input(page).pressSequentially('ready', { delay: 8 });
  await input(page).press('Enter');
  await expect(output(page)).toContainText('CHILD_NOTICE_RECEIVED');
  const written = await readFile(noticeBytes, 'utf8');
  expect(written).toMatch(/^\x1b\[200~.*\x1b\[201~\r$/u);
  expect(written).toContain(`作業フォルダは \`${receipt.worktree_path}\``);
  expect(written).toContain(`元のフォルダ \`${soda.project}\``);
  await expect.poll(() => !!finalNotice).toBe(true);
  await opener(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'ready');
  await expect(firstNotice(page)).toHaveAttribute('data-fork-notice', 'waiting');
  await dialog(page).getByRole('button', { name: '閉じる', exact: true }).click();
  finalNotice!();
  await expect(page.locator('.notice')).toContainText('最初の知らせを送りました。');
  await expect(page.locator('.notice')).toContainText('分岐先の準備が完了しました。');
  expect((await page.locator('.notice').innerText()).match(/最初の知らせを送りました。/g)).toHaveLength(1);
  await command(page, 'NOTICE_MANUAL', 'CHILD_INPUT:NOTICE_MANUAL');
  expect(await readFile(noticeBytes, 'utf8')).toBe(written + 'NOTICE_MANUAL\r');
  await page.locator('.workspace-list button').filter({ hasText: origin.slice(0, 8) }).click();
  await openWorktreeFork(page);
  await expect(noticeChoice(page)).not.toBeChecked();
  expect(wire.sent.filter(row => row.method === 'agent_fork_worktree_start')).toHaveLength(1);
});

test('a worktree notice retires its delayed reply when the browser reconnects', async ({ page, soda }) => {
  test.setTimeout(60_000);
  await initWorktreeOrigin(soda);
  await page.addInitScript(() => {
    const NativeSocket = window.WebSocket;
    const sockets: WebSocket[] = [];
    Object.defineProperty(window, '__firstNoticeSockets', { value: sockets });
    window.WebSocket = class extends NativeSocket {
      constructor(url: string | URL, protocols?: string | string[]) {
        super(url, protocols);
        if (this.url.endsWith('/api/v1/ws')) sockets.push(this);
      }
    };
  });
  let late: string | undefined, disconnect: (() => void) | undefined;
  let starts = 0, reads = 0;
  await page.routeWebSocket('**/api/v1/ws', route => {
    const server = route.connectToServer();
    let noticeId: number | undefined;
    route.onMessage(raw => {
      const request = JSON.parse(String(raw));
      if (request.method === 'agent_fork_worktree_start') starts++;
      if (request.method === 'agent_fork_notice_status') {
        reads++;
        if (reads === 1) {
          route.send(JSON.stringify({ id: request.id, error: { code: 'busy' } }));
          return;
        }
        noticeId = request.id;
      }
      server.send(raw);
    });
    server.onMessage(raw => {
      const reply = JSON.parse(String(raw));
      if (reply.id === noticeId && reply.result?.status === 'waiting' && !late) {
        late = JSON.stringify({ ...reply, result: { ...reply.result, status: 'sent' } });
        disconnect = () => { void route.close({ code: 1012 }); };
        return;
      }
      route.send(raw);
    });
  });
  const { report, noticeBytes } = await fixture(page, soda, true);
  await report();
  await openWorktreeFork(page);
  await noticeChoice(page).check();
  await confirmFork(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'awaiting_input');
  await expect(firstNotice(page)).toHaveAttribute('data-fork-notice', 'waiting');
  await expect.poll(() => !!late).toBe(true);
  disconnect!();
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.locator('.connection')).toHaveText('接続済み');
  await expect(page.locator('.notice')).toContainText('最初の知らせの状態を確認できませんでした。');
  await page.evaluate(async message => {
    const sockets = (window as Window & { __firstNoticeSockets?: WebSocket[] }).__firstNoticeSockets;
    const closed = sockets?.find(socket => socket.readyState === WebSocket.CLOSED);
    if (!closed || sockets?.at(-1)?.readyState !== WebSocket.OPEN) throw new Error('expected distinct management sockets');
    closed.dispatchEvent(new MessageEvent('message', { data: message }));
    await new Promise<void>(done => requestAnimationFrame(() => requestAnimationFrame(() => done())));
  }, late!);
  await expect(page.locator('.notice')).not.toContainText('最初の知らせを送りました。');
  await expect(output(page)).toContainText('FORK_ORIGIN_REPORTED');
  await input(page).focus();
  await command(page, 'NOTICE_SOURCE_ACTIVE', 'ORIGIN_INPUT:NOTICE_SOURCE_ACTIVE');
  expect(starts).toBe(1);
  expect(reads).toBe(2);
  expect(await readFile(noticeBytes)).toHaveLength(0);
});

test('the first notice deadline retires pending reads while keeping the ready child', async ({ page, soda }) => {
  test.setTimeout(60_000);
  await initWorktreeOrigin(soda);
  await page.clock.install();
  let release: (() => void) | undefined;
  let reads = 0, completed = 0, hold = false;
  await page.routeWebSocket('**/api/v1/ws', route => {
    const server = route.connectToServer();
    let readiness: number | undefined, notification: number | undefined;
    route.onMessage(raw => {
      const message = JSON.parse(String(raw));
      if (message.method === 'agent_fork_status') readiness = message.id;
      if (message.method === 'agent_fork_notice_status') { notification = message.id; reads++; }
      server.send(raw);
    });
    server.onMessage(raw => {
      const reply = JSON.parse(String(raw));
      if (reply.id === readiness && reply.result) {
        route.send(JSON.stringify({ ...reply, result: { ...reply.result, status: 'ready' } }));
        return;
      }
      if (reply.id === notification && reply.result?.status === 'waiting') {
        if (hold && !release) {
          release = () => route.send(JSON.stringify({ ...reply, result: { ...reply.result, status: 'sent' } }));
          return;
        }
        completed++;
      }
      route.send(raw);
    });
  });
  const { report } = await fixture(page, soda);
  await report();
  await openWorktreeFork(page);
  await noticeChoice(page).check();
  await confirmFork(page).click();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'ready');
  await expect(firstNotice(page)).toHaveAttribute('data-fork-notice', 'waiting');
  await expect.poll(() => completed).toBeGreaterThan(0);
  await page.evaluate(() => new Promise<void>(done => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
  hold = true;
  await page.clock.fastForward(657_500);
  await expect.poll(() => !!release, { timeout: 1500 }).toBe(true);
  await expect(firstNotice(page)).toHaveAttribute('data-fork-notice', 'waiting');
  const suspended = reads;
  await page.clock.fastForward(3_000);
  await expect(firstNotice(page)).toHaveAttribute('data-fork-notice', 'unavailable', { timeout: 500 });
  release!();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'ready');
  await expect(firstNotice(page)).toHaveAttribute('data-fork-notice', 'unavailable');
  await expect(dialog(page).locator('[data-fork-child]')).toBeEnabled();
  await expect(page.locator('.connection')).toHaveText('接続済み');
  expect(reads).toBe(suspended);
});

test('worktree fork disables stale previews and detects Git branch and checkout conflicts', async ({ page, soda }) => {
  test.setTimeout(60_000);
  await initWorktreeOrigin(soda);
  fixtureGit(soda, soda.project, 'branch', 'occupied');
  fixtureGit(soda, soda.project, 'pack-refs', '--all');
  const stale = join(soda.directory, 'state/worktrees/project/registered');
  fixtureGit(soda, soda.project, 'worktree', 'add', '--detach', stale);
  await rename(stale, join(soda.directory, 'moved-registration'));
  let releaseEarlier: (() => void) | undefined;
  let started = 0;
  await page.routeWebSocket('**/api/v1/ws', route => {
    const server = route.connectToServer();
    let delayed: number | undefined;
    route.onMessage(raw => {
      const message = JSON.parse(String(raw));
      if (message.method === 'agent_fork_worktree_preview' && message.params.branch === 'earlier') delayed = message.id;
      if (message.method === 'agent_fork_worktree_start') started++;
      server.send(raw);
    });
    server.onMessage(raw => {
      const message = JSON.parse(String(raw));
      if (delayed !== undefined && message.id === delayed && message.result?.status === 'available') {
        releaseEarlier = () => route.send(raw);
      } else route.send(raw);
    });
  });
  const { report } = await fixture(page, soda);
  await report();
  await openWorktreeFork(page);
  const branch = branchField(page);
  await branch.fill('earlier');
  await expect(confirmFork(page)).toBeDisabled();
  await expect.poll(() => !!releaseEarlier).toBe(true);
  await branch.fill('occupied/nested');
  await expect(stage(page)).toContainText('階層が衝突');
  releaseEarlier!();
  await expect(confirmFork(page)).toBeDisabled();
  await expect(branch).toHaveValue('occupied/nested');
  await expect(stage(page)).toContainText('階層が衝突');
  await branch.fill('occupied');
  await expect(stage(page)).toContainText('そのブランチ名は既に使われています');
  await expect(confirmFork(page)).toBeDisabled();
  await branch.fill('registered');
  await expect(stage(page)).toContainText('予定したworktreeの場所は既に使われています');
  await expect(confirmFork(page)).toBeDisabled();
  await dialog(page).getByRole('radio', { name: '同じ場所' }).check();
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
  await expect(confirmFork(page)).toBeEnabled();
  expect(started).toBe(0);
  expect((await state(page, soda)).snapshot.workspaces).toHaveLength(1);
});

test('worktree fork requires a Git repository with a commit', async ({ page, soda }) => {
  const { report } = await fixture(page, soda);
  await report();
  const selectWorktree = async () => {
    await opener(page).click();
    await expect(stage(page)).toHaveAttribute('data-fork-stage', 'available');
    await dialog(page).getByRole('radio', { name: '新しいworktree' }).check();
  };
  await selectWorktree();
  await expect(stage(page)).toContainText('現在の作業場所はGitリポジトリの中にありません');
  await expect(confirmFork(page)).toBeDisabled();
  await page.keyboard.press('Escape');
  fixtureGit(soda, soda.project, 'init', '-qb', 'main');
  await selectWorktree();
  await expect(stage(page)).toContainText('分岐元にコミットがありません');
  await expect(confirmFork(page)).toBeDisabled();
});

test('worktree fork refuses to create Git state after the live conversation changes', async ({ page, browser, soda }) => {
  test.setTimeout(60_000);
  await initWorktreeOrigin(soda);
  const wire = frames(page), { report } = await fixture(page, soda);
  await report();
  await openWorktreeFork(page);
  await branchField(page).fill('browser/obsolete');
  await expect(stage(page)).toHaveAttribute('data-fork-stage', 'worktree_available');
  const other = await browser.newContext();
  try {
    const peer = await other.newPage();
    await login(peer, soda);
    await expect(output(peer)).toContainText('FORK_ORIGIN_REPORTED');
    await command(peer, `clear ${randomUUID()}`, 'FORK_SESSION_CHANGED');
    await confirmFork(page).click();
    await expect(stage(page)).toContainText('確認した会話が変わりました');
    expect(wire.sent.filter(row => row.method === 'agent_fork_worktree_start')).toHaveLength(1);
    expect(fixtureGit(soda, soda.project, 'for-each-ref', '--format=%(refname)', 'refs/heads')).toBe('refs/heads/main');
    expect((await state(page, soda)).snapshot.workspaces).toHaveLength(1);
  } finally { await other.close(); }
});

for (const [kind, description] of [
  ['partial', 'reports the path when Git creation cannot be confirmed'],
  ['disconnect', 'keeps the planned path when reopened before connection loss'],
  ['expire', 'keeps the pending path across authentication loss and login'],
] as const) {
  test(`worktree fork ${description}`, async ({ page, soda }) => {
    test.setTimeout(60_000);
    await initWorktreeOrigin(soda, kind === 'partial');
    const status = kind === 'partial' ? 'checkout_unconfirmed' : 'checkout_created';
    let starts = 0, seen = false;
    let disconnect: (() => void) | undefined;
    await page.routeWebSocket('**/api/v1/ws', route => {
      const server = route.connectToServer();
      let request: number | undefined;
      route.onMessage(raw => {
        const message = JSON.parse(String(raw));
        if (message.method === 'agent_fork_worktree_start') { starts++; request = message.id; }
        server.send(raw);
      });
      server.onMessage(raw => {
        const message = JSON.parse(String(raw));
        if (request !== undefined && request === message.id && message.result?.status === status) {
          seen = true;
          if (kind === 'disconnect') disconnect = () => { void route.close({ code: 1012 }); };
          if (kind !== 'partial') return;
        }
        route.send(raw);
      });
    });
    const { report } = await fixture(page, soda);
    await report();
    await openWorktreeFork(page);
    await branchField(page).fill('browser/result');
    await expect(stage(page)).toHaveAttribute('data-fork-stage', 'worktree_available');
    const path = join(soda.directory, 'state/worktrees/project/browser-result');
    await confirmFork(page).click();
    if (kind !== 'partial') {
      await expect.poll(() => seen).toBe(true);
      if (kind === 'disconnect') {
        await dialog(page).getByRole('button', { name: '閉じる' }).click();
        await expect(dialog(page)).toHaveCount(0);
        await opener(page).click();
        await expect(stage(page)).toHaveAttribute('data-fork-stage', 'sending');
        await expect(plannedPath(page)).toHaveText(path);
        disconnect!();
      } else {
        const response = await page.request.post(soda.url + '/api/v1/logout', { headers: { Origin: soda.url } });
        expect(response.ok()).toBe(true);
        await expect(page.getByLabel('ログイントークン')).toBeVisible();
        await page.getByLabel('ログイントークン').fill(soda.token);
        await page.getByRole('button', { name: 'ログイン', exact: true }).click();
      }
      await expect(dialog(page)).toHaveCount(0);
      await expect(page.locator('.connection')).toHaveText('接続済み');
      await expect(page.locator('.notice')).toContainText('分岐の結果を確認できませんでした。');
      await expect(page.locator('.notice')).toContainText(`予定パス ${path}`);
    } else {
      await expect(stage(page)).toHaveAttribute('data-fork-stage', 'checkout_unconfirmed');
      await expect(plannedPath(page)).toHaveText(path);
      await expect(dialog(page).locator('[data-fork-child]')).toHaveCount(0);
    }
    expect(seen).toBe(true);
    expect(starts).toBe(1);
    expect(fixtureGit(soda, soda.project, 'show-ref', '--verify', 'refs/heads/browser/result')).toContain('refs/heads/browser/result');
    expect((await state(page, soda)).snapshot.workspaces).toHaveLength(kind === 'partial' ? 1 : 2);
  });
}
