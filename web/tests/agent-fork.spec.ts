import { expect, type Page } from '@playwright/test';
import { randomUUID } from 'node:crypto';
import { chmod, copyFile, mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { activePane, command, create, frames, input, login, output, root, state, type Harness } from './harness';
import { test } from './work-inspection-harness';

const opener = (page: Page) => page.locator('[data-fork-opener]');
const dialog = (page: Page) => page.getByRole('dialog', { name: '会話を分岐', exact: true });
const stage = (page: Page) => dialog(page).locator('[data-fork-stage]');
const cli = process.env.SODA_TEST_SODACTL_BIN ?? join(root, 'target/release/sodactl');
const quote = (value: string) => "'" + value.replaceAll("'", "'\"'\"'") + "'";

async function fixture(page: Page, soda: Harness) {
  const bin = join(soda.directory, 'launch');
  const origin = join(soda.directory, 'origin');
  const child = join(soda.directory, 'child');
  for (const path of [bin, origin, child]) await mkdir(path, { mode: 0o700 });
  const parent = join(origin, 'claude'), assigned = join(child, 'claude');
  for (const path of [parent, assigned]) {
    await copyFile('/usr/bin/python3', path);
    await chmod(path, 0o700);
  }
  const childScript = join(child, 'terminal.py');
  await writeFile(childScript, String.raw`
import os
import signal
import sys

lines = ['Do you want to proceed?', '❯ 1. Yes', '  2. No', 'Enter to confirm · Esc to cancel']

def draw(*_):
    row = max(1, os.get_terminal_size().lines - len(lines) - 3)
    sys.stdout.write('\x1b[2J\x1b[H' + ''.join(
        f'\x1b[{row + index};1H{text}' for index, text in enumerate(lines)
    ) + f'\x1b[{row + 1};3H')
    sys.stdout.flush()

signal.signal(signal.SIGWINCH, draw)
draw()
assert sys.stdin.readline() == 'ready\n'
lines = ['────────────────', '❯ ', '────────────────', '? for shortcuts']
draw()
for line in sys.stdin:
    print('\x1b[1;1H\x1b[2KCHILD_INPUT:' + line.rstrip(), flush=True)
`);
  await writeFile(join(bin, 'claude'), `#!/bin/sh\nexec ${quote(assigned)} ${quote(childScript)} "$@"\n`, { mode: 0o700 });
  const originScript = join(origin, 'report.py');
  await writeFile(originScript, `
import json
import subprocess
import sys

cli, session = sys.argv[1:]
subprocess.run([cli, 'agent', 'report-hook', '--engine', 'claude'],
               input=json.dumps({'hook_event_name': 'SessionStart', 'session_id': session, 'source': 'startup'}),
               text=True, check=True, capture_output=True)
print('FORK_ORIGIN_REPORTED', flush=True)
for line in sys.stdin:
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
  return { session, report };
}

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
