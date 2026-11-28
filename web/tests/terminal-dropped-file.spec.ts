import { createHash } from 'node:crypto';
import { open, readFile, readdir, stat } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, type Locator, type Page } from '@playwright/test';
import { activePane, create, frames, input, login, output, state, status, test, type Harness } from './harness';

const endpoint = /\/api\/v1\/panes\/[^/]+\/dropped-file$/;
const content = [0, 13, 200, 255, 0, 13, 10];
const name = "報告 ' copy.bin";

async function drag(target: Locator, kind: 'file' | 'multiple' | 'folder' | 'empty' = 'file') {
  return target.evaluate((el, { kind, content, name }) => {
    const data = new DataTransfer();
    data.items.add(new File(kind === 'empty' ? [] : [Uint8Array.from(content)],
      kind === 'empty' ? 'empty.txt' : name, { type: kind === 'empty' ? 'text/plain' : 'application/octet-stream' }));
    if (kind === 'multiple') data.items.add(new File(['second'], 'second.txt'));
    const original = DataTransferItem.prototype.webkitGetAsEntry;
    if (kind === 'folder') {
      // Blink can create a fresh wrapper for an item when DataTransferItemList is read.
      DataTransferItem.prototype.webkitGetAsEntry = () => ({ isDirectory: true, isFile: false }) as FileSystemEntry;
    }
    try {
      return ['dragover', 'drop'].map(type => !el.dispatchEvent(new DragEvent(type, {
        dataTransfer: data, bubbles: true, cancelable: true,
      })));
    } finally {
      DataTransferItem.prototype.webkitGetAsEntry = original;
    }
  }, { kind, content, name });
}

async function split(page: Page): Promise<string> {
  await page.getByRole('button', { name: '右に分割', exact: true }).click();
  await page.getByRole('button', { name: '作成して起動' }).click();
  await expect(page.getByRole('dialog')).not.toBeVisible();
  await expect(page.locator('.terminal-host[aria-busy=false]')).toHaveCount(2);
  await expect(input(page)).toBeFocused();
  return (await activePane(page).getAttribute('data-pane-id'))!;
}

const pane = (page: Page, id: string) => page.locator('.pane-surface[data-pane-id="' + id + '"]');
async function holdAdditionalPaneStatus(page: Page, soda: Harness, splitFrom: string, known: string[]) {
  const statusPath = /\/api\/v1\/panes\/([^/]+)\/status$/;
  let blocked: string | undefined;
  let release!: () => void;
  const gate = new Promise<void>(resolve => { release = resolve; });
  await page.route(statusPath, async route => {
    const id = statusPath.exec(new URL(route.request().url()).pathname)?.[1];
    if (!id || known.includes(id)) {
      await route.continue();
      return;
    }
    blocked = id;
    await gate;
    await route.continue();
  });
  const created = await page.request.post(soda.url + '/api/v1/workspace-operations', {
    data: { op: 'split_pane', pane_id: splitFrom, direction: 'down', ratio: 0.5,
      cwd: soda.project, shell: '/bin/sh' },
  });
  expect(created.status()).toBe(200);
  const id = (await created.json() as {pane_id: string}).pane_id;
  await expect.poll(() => blocked).toBe(id);
  await expect(pane(page, id)).toBeVisible();
  return { id, release };
}
const isUpload = (url: string) => endpoint.test(new URL(url).pathname);
const quote = (path: string) => "'" + path.replaceAll("'", "'\\''") + "' ";

test('dropping onto an unselected terminal reserves input order and inserts a safely quoted path', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  const first = (await activePane(page).getAttribute('data-pane-id'))!;
  await input(page).pressSequentially('sha256sum < ');
  await expect.poll(() => wire.bytes().toString()).toBe('sha256sum < ');
  await expect(output(page)).toContainText('sha256sum <');
  const second = await split(page);
  expect(second).not.toBe(first);
  const selection = await holdAdditionalPaneStatus(page, soda, second, [first, second]);
  await expect(activePane(page)).toHaveAttribute('data-pane-id', second);

  let release!: () => void;
  let savedPath = '';
  let requestRun = '';
  const gate = new Promise<void>(resolve => { release = resolve; });
  await page.route(endpoint, async route => {
    requestRun = route.request().headers()['soda-run-id']!;
    const saved = await route.fetch();
    expect(saved.status()).toBe(201);
    savedPath = (await saved.json() as {path: string}).path;
    await gate;
    await route.fulfill({ response: saved });
  });
  const baseline = wire.bytes().length;
  const suffix = " > verified.sha256 && printf 'DROP_%s\\n' OK";
  try {
    expect(await drag(pane(page, first).locator('.terminal-host'))).toEqual([true, true]);
    await expect(activePane(page)).toHaveAttribute('data-pane-id', first);
    await expect(input(page)).not.toBeFocused();
    expect(requestRun).toBe('');
    selection.release();
    await expect(input(page)).toBeFocused();
    await expect.poll(() => savedPath).toContain('soda-drop-');
    expect(requestRun).toBe((await status(page, soda, first)).run_id);
    await input(page).pressSequentially(suffix);
    expect(wire.bytes().subarray(baseline)).toHaveLength(0);
  } finally { selection.release(); release(); }
  await expect.poll(() => wire.bytes().subarray(baseline).toString()).toBe(quote(savedPath) + suffix);
  await expect(output(page)).not.toContainText('DROP_OK');
  await expect(readFile(join(soda.project, 'verified.sha256'))).rejects.toMatchObject({ code: 'ENOENT' });
  await input(page).press('Enter');
  await expect(output(page)).toContainText('DROP_OK');
  expect(await readFile(savedPath)).toEqual(Buffer.from(content));
  expect((await readFile(join(soda.project, 'verified.sha256'), 'utf8')).split(' ')[0])
    .toBe(createHash('sha256').update(Buffer.from(content)).digest('hex'));
});


test('multiple local files preserve order, bytes and one non-executing paste', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  const paths: string[] = [];
  page.on('response', async response => {
    if (isUpload(response.url()) && response.status() === 201)
      paths.push((await response.json() as {path: string}).path);
  });
  const baseline = wire.bytes().length;
  await drag(activePane(page).locator('.terminal-host'), 'multiple');
  await expect.poll(() => paths.length).toBe(2);
  await expect.poll(() => wire.bytes().subarray(baseline).toString()).toBe(paths.map(quote).join(''));
  expect(await readFile(paths[0]!)).toEqual(Buffer.from(content));
  expect(await readFile(paths[1]!)).toEqual(Buffer.from('second'));
  expect(wire.bytes().subarray(baseline).toString()).not.toContain('\r');
});

test('a second drop preserves the first upload cancellation and ignores its late result', async ({ page, soda }) => {
  const wire=frames(page);await login(page,soda);await create(page,soda,'/bin/cat');
  let release!:()=>void, savedPath='';const gate=new Promise<void>(resolve=>{release=resolve;});
  let requests=0;
  await page.route(endpoint,async route=>{
    requests++;const saved=await route.fetch();savedPath=(await saved.json() as {path:string}).path;
    await gate;await route.fulfill({response:saved}).catch(()=>{});
  });
  const baseline=wire.bytes().length;
  try {
    const host=activePane(page).locator('.terminal-host');
    await drag(host);await expect.poll(()=>savedPath).toContain('soda-drop-');
    const cancel=activePane(page).getByRole('button',{name:'送信を取り消す'});
    await expect(cancel).toBeVisible();
    await drag(host);
    await expect(page.getByRole('alert')).toContainText('別のファイルを送信中');
    await expect(cancel).toBeVisible();expect(requests).toBe(1);
    await cancel.click();await expect(cancel).not.toBeVisible();
    await expect(input(page)).toBeFocused();
    release();
    await input(page).pressSequentially('LIVE');await input(page).press('Enter');
    await expect(output(page)).toContainText('LIVE');
    expect(wire.bytes().subarray(baseline).toString()).toBe('LIVE\r');
    expect(requests).toBe(1);
  } finally {release();}
});

test('a late response and buffered keys stay off a replacement terminal, and invalid drops never navigate', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  const first = (await activePane(page).getAttribute('data-pane-id'))!;
  const second = await split(page);
  const firstTarget = pane(page, first).locator('.terminal-host');
  let requests = 0;
  page.on('request', request => { if (isUpload(request.url())) requests++; });
  expect(await drag(page.locator('.pane-heading').first())).toEqual([true, true]);
  expect(await drag(firstTarget, 'folder')).toEqual([true, true]);
  await expect(page.getByRole('alert')).toContainText('フォルダ');
  expect(requests).toBe(0);
  await expect(page).toHaveURL(soda.url + '/');

  let release!: () => void;
  let delayed = '';
  const gate = new Promise<void>(resolve => { release = resolve; });
  await page.route(endpoint, async route => {
    const saved = await route.fetch();
    delayed = (await saved.json() as {path: string}).path;
    await gate;
    await route.fulfill({ response: saved }).catch(() => {});
  });
  const baseline = wire.bytes().length;
  try {
    await drag(firstTarget);
    await expect.poll(() => delayed).toContain('soda-drop-');
    await expect(input(page)).toBeFocused();
    await input(page).pressSequentially('RETIRED');
    await pane(page, second).locator('.pane-heading button').click();
    await expect(activePane(page)).toHaveAttribute('data-pane-id', second);
    await expect(input(page)).toBeFocused();
  } finally { release(); }
  await input(page).pressSequentially('LIVE');
  await input(page).press('Enter');
  await expect(output(page)).toContainText('LIVE');
  await expect(output(page)).not.toContainText('RETIRED');
  expect(wire.bytes().subarray(baseline).toString()).toBe('LIVE\r');
  expect(requests).toBe(1);
  expect(await readFile(delayed)).toEqual(Buffer.from(content));
});

test('changing focus during held selection cancels the drop even when the target is focused again', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  const first = (await activePane(page).getAttribute('data-pane-id'))!;
  const second = await split(page);
  const selection = await holdAdditionalPaneStatus(page, soda, second, [first, second]);
  let uploads = 0;
  page.on('request', request => { if (isUpload(request.url())) uploads++; });
  const baseline = wire.bytes().length;
  try {
    await drag(pane(page, first).locator('.terminal-host'));
    await expect(activePane(page)).toHaveAttribute('data-pane-id', first);
    await expect(input(page)).not.toBeFocused();
    await page.getByRole('button', { name: '右に分割', exact: true }).focus();
    await input(page).focus();
    await expect(input(page)).toBeFocused();
    expect(uploads).toBe(0);
  } finally { selection.release(); }
  await expect(pane(page, selection.id).locator('.terminal-host')).toHaveAttribute('aria-busy', 'false');
  await expect(page.getByRole('alert')).toContainText('入力');
  await input(page).pressSequentially('AFTER_CANCEL');
  await input(page).press('Enter');
  await expect(output(page)).toContainText('AFTER_CANCEL');
  expect(uploads).toBe(0);
  expect(wire.bytes().subarray(baseline).toString()).toBe('AFTER_CANCEL\r');
});

test('the fixed local agent window accepts an empty file on its exact run', async ({ page, context, soda }) => {
  await login(page, soda);
  await create(page, soda);
  const first = (await activePane(page).getAttribute('data-pane-id'))!;
  const workspace = (await state(page, soda)).snapshot.workspaces[0]!.id;
  const run = (await status(page, soda, first)).run_id!;
  const agent = await context.newPage();
  const wire = frames(agent);
  await agent.goto(soda.url + '/#soda-native-agent=' + workspace + '&pane=' + first + '&run=' + run);
  const textarea = agent.getByLabel('端末への入力', { exact: true });
  await expect(agent.locator('.terminal-host')).toHaveAttribute('aria-busy', 'false');
  await expect(textarea).toBeVisible();
  await textarea.focus();
  await textarea.pressSequentially('wc -c < ');
  const response = agent.waitForResponse(value => isUpload(value.url()));
  expect(await drag(agent.locator('.terminal-host'), 'empty')).toEqual([true, true]);
  const saved = await response;
  expect(saved.status()).toBe(201);
  expect(saved.request().headers()['soda-run-id']).toBe(run);
  const path = (await saved.json() as {path: string}).path;
  await expect.poll(() => wire.bytes().toString()).toContain(quote(path));
  await textarea.pressSequentially(" > verified-empty && printf 'EMPTY_%s\\n' OK");
  await textarea.press('Enter');
  await expect(agent.locator('.xterm-accessibility-tree')).toContainText('EMPTY_OK');
  expect((await readFile(join(soda.project, 'verified-empty'), 'utf8')).trim()).toBe('0');
  expect(await readdir(join(soda.directory, 'state', 'dropped-files'))).toHaveLength(1);
  await agent.close();
});

test('the 20 second hold discards every path and releases keys to the same run', async ({ page, soda }) => {
  test.setTimeout(40_000);
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  let release!: () => void, requests = 0, firstPath = '';
  const gate = new Promise<void>(resolve => { release = resolve; });
  await page.route(endpoint, async route => {
    requests++;
    const saved = await route.fetch();
    if (requests === 1) firstPath = (await saved.json() as {path: string}).path;
    else await gate;
    await route.fulfill({response: saved}).catch(() => {});
  });
  const baseline = wire.bytes().length;
  try {
    const start = Date.now();
    await drag(activePane(page).locator('.terminal-host'), 'multiple');
    await expect.poll(() => requests).toBe(2);
    await input(page).pressSequentially('HELD');
    expect(wire.bytes().subarray(baseline)).toHaveLength(0);
    await expect(page.getByRole('alert')).toContainText('待ち時間', {timeout: 25_000});
    const elapsed = Date.now() - start;
    expect(elapsed).toBeGreaterThanOrEqual(19_000);
    expect(elapsed).toBeLessThan(25_000);
    await expect.poll(() => wire.bytes().subarray(baseline).toString()).toBe('HELD');
    expect(await readFile(firstPath)).toEqual(Buffer.from(content));
    release();
    await input(page).pressSequentially('LIVE');
    await input(page).press('Enter');
    await expect(output(page)).toContainText('HELDLIVE');
    expect(wire.bytes().subarray(baseline).toString()).toBe('HELDLIVE\r');
    expect(requests).toBe(2);
  } finally { release(); }
});

for (const failure of ['known', 'unknown'] as const) {
  test(`a ${failure} later failure pastes only the confirmed prefix without retry`, async ({ page, soda }) => {
    const wire = frames(page);
    await login(page, soda);
    await create(page, soda, '/bin/cat');
    let requests = 0, firstPath = '', secondPath = '';
    await page.route(endpoint, async route => {
      requests++;
      if (requests === 1) {
        const saved = await route.fetch();
        firstPath = (await saved.json() as {path: string}).path;
        await route.fulfill({response: saved});
      } else if (failure === 'known') {
        await route.fulfill({status: 429, contentType: 'application/json', body: JSON.stringify({error:{code:'dropped_file_busy'}})});
      } else {
        const saved = await route.fetch();
        secondPath = (await saved.json() as {path: string}).path;
        await route.abort();
      }
    });
    const baseline = wire.bytes().length;
    await drag(activePane(page).locator('.terminal-host'), 'multiple');
    await expect.poll(() => requests).toBe(2);
    await expect.poll(() => wire.bytes().subarray(baseline).toString()).toBe(quote(firstPath));
    await expect(page.getByRole('alert')).toBeVisible();
    expect(await readFile(firstPath)).toEqual(Buffer.from(content));
    if (failure === 'unknown') expect(await readFile(secondPath)).toEqual(Buffer.from('second'));
    expect(requests).toBe(2);
  });
}

test('actual terminal bracketed paste mode wraps the single file paste', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda);
  await input(page).pressSequentially("printf '\\033[?2004h'; printf 'MODE_READY\\n'");
  await input(page).press('Enter');
  await expect(output(page)).toContainText('MODE_READY');
  const baseline = wire.bytes().length;
  const response = page.waitForResponse(value => isUpload(value.url()));
  await drag(activePane(page).locator('.terminal-host'));
  const path = (await (await response).json() as {path:string}).path;
  await expect.poll(() => wire.bytes().subarray(baseline).toString()).toBe('\x1b[200~' + quote(path) + '\x1b[201~');
  expect(await readFile(path)).toEqual(Buffer.from(content));
});


test('256 MiB local disk file reaches the actual private store', async ({ page, soda }) => {
  test.skip(process.env.SODA_FILE_LARGE !== '1', 'explicit large transfer');
  test.setTimeout(60_000);
  const source = join(soda.project, 'large.bin');
  const handle = await open(source, 'w');
  try { await handle.truncate(256 * 1024 * 1024); } finally { await handle.close(); }
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  const chooser = page.waitForEvent('filechooser');
  await activePane(page).getByRole('button', {name:'ファイルを選ぶ'}).click();
  const start = Date.now();
  const response = page.waitForResponse(value => isUpload(value.url()), {timeout: 30_000});
  await (await chooser).setFiles(source);
  const saved = await response;
  expect(saved.status()).toBe(201);
  const directories = await readdir(join(soda.directory, 'state', 'dropped-files'));
  expect(directories).toHaveLength(1);
  const path = join(soda.directory, 'state', 'dropped-files', directories[0]!, 'large.bin');
  await expect.poll(() => wire.bytes().toString(), {timeout: 25_000}).toContain(quote(path));
  const transferMs = Date.now() - start;
  expect((await stat(path)).size).toBe(256 * 1024 * 1024);
  const hash = async (file: string) => {
    const {createReadStream} = await import('node:fs');
    const digest = createHash('sha256');
    for await (const chunk of createReadStream(file)) digest.update(chunk);
    return digest.digest('hex');
  };
  expect(await hash(path)).toBe(await hash(source));
  console.log(`local 256 MiB picker-to-paste: ${transferMs} ms; SHA-256 verified separately`);
});

test('restarting the same pane discards old file and keys and accepts the new run', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  const pane = (await activePane(page).getAttribute('data-pane-id'))!;
  const oldRun = (await status(page, soda, pane)).run_id;
  expect(oldRun).toBeTruthy();
  let release!: () => void;
  let finish!: () => void;
  let oldUploadRun = '';
  const gate = new Promise<void>(resolve => { release = resolve; });
  const finished = new Promise<void>(resolve => { finish = resolve; });
  await page.route(endpoint, async route => {
    const saved = await route.fetch();
    expect(saved.status()).toBe(201);
    oldUploadRun = route.request().headers()['soda-run-id']!;
    await gate;
    await route.fulfill({ response: saved }).catch(() => {}).finally(finish);
  });
  const terminal = input(page);
  const offset = wire.bytes().length;
  let newRun: string | null = null;
  try {
    await drag(activePane(page).locator('.terminal-host'));
    await expect.poll(() => oldUploadRun).toBe(oldRun);
    await terminal.pressSequentially('STALE');
    expect(wire.bytes().subarray(offset)).toHaveLength(0);
    const connection = String(wire.received.find(frame => frame.event === 'welcome')?.connection_id);
    const stopped = await page.request.post(`${soda.url}/api/v1/panes/${pane}/stop`, {
      headers: { 'Soda-Connection-Id': connection, 'Soda-Run-Id': oldRun! },
    });
    expect(stopped.status()).toBe(200);
    expect((await stopped.json()).exit.leader_reaped).toBe(true);
    const start = page.getByRole('button', { name: '起動', exact: true });
    await expect(start).toBeEnabled();
    await start.click();
    await expect(activePane(page).locator('.pane-state')).toHaveText('稼働中');
    newRun = (await status(page, soda, pane)).run_id;
    expect(newRun).toBeTruthy();
    expect(newRun).not.toBe(oldRun);
  } finally {
    release();
  }
  await finished;
  await terminal.focus();
  await terminal.pressSequentially('CURRENT');
  await terminal.press('Enter');
  await expect(output(page)).toContainText('CURRENT');
  expect(wire.bytes().subarray(offset).toString()).toBe('CURRENT\r');
  const inputFrames = wire.sent.filter(frame => frame.method === 'pane_input');
  expect(inputFrames.length).toBeGreaterThan(0);
  for (const frame of inputFrames) expect(frame.params).toMatchObject({ pane_id: pane, run_id: newRun });
});
