import { readFile, readdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, type Locator, type Response } from '@playwright/test';
import { activePane, create, frames, input, login, output, status, test } from './harness';

const imageEndpoint = /\/api\/v1\/panes\/[^/]+\/clipboard-image$/;
const gif = 'R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7';

async function paste(terminal: Locator, type: string, text = '') {
  return terminal.evaluate(async (element, { type, text, gif }) => {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 1;
    let blob: Blob | null;
    if (type === 'image/gif') {
      blob = new Blob([Uint8Array.from(atob(gif), char => char.charCodeAt(0))], { type });
    } else {
      canvas.getContext('2d')!.fillRect(0, 0, 1, 1);
      blob = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, type));
    }
    if (!blob || blob.type !== type) throw new Error('image fixture unavailable');
    const clipboard = new DataTransfer();
    clipboard.items.add(new File([blob], 'local-only', { type }));
    if (text) clipboard.setData('text/plain', text);
    element.dispatchEvent(new ClipboardEvent('paste', { clipboardData: clipboard, bubbles: true, cancelable: true }));
    return Array.from(new Uint8Array(await blob.arrayBuffer()));
  }, { type, text, gif });
}

function expectImageUpload(response: Response) {
  expect(response.status()).toBe(201);
  expect(response.request().method()).toBe('POST');
  expect(response.request().headers()['soda-run-id']).toBeTruthy();
  expect(response.request().headers()['soda-connection-id']).toBeTruthy();
}

test('normal paste saves PNG, JPEG, GIF and WebP, and delivers each path to the real terminal', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  const terminal = input(page);
  for (const [mime, extension] of [['image/png', 'png'], ['image/jpeg', 'jpg'], ['image/gif', 'gif'], ['image/webp', 'webp']] as const) {
    const offset = wire.bytes().length;
    const waiting = page.waitForResponse(response => imageEndpoint.test(new URL(response.url()).pathname));
    const expected = await paste(terminal, mime);
    const response = await waiting;
    expectImageUpload(response);
    expect(response.request().headers()['content-type']).toBe(mime);
    const sent = () => wire.bytes().subarray(offset).toString();
    await expect.poll(sent).toMatch(new RegExp(`/clipboard-images/soda-image-[0-9a-f-]+\\.${extension}$`));
    const path = sent();
    expect(await readFile(path)).toEqual(Buffer.from(expected));
    await terminal.press('Enter');
    await expect(output(page)).toContainText(path.split('/').at(-1)!);
  }
  expect(await readdir(join(soda.directory, 'state', 'clipboard-images'))).toHaveLength(4);
});

test('a paste carrying text and an image sends only its text', async ({ page, soda }) => {
  const wire = frames(page);
  let uploads = 0;
  page.on('request', request => { if (imageEndpoint.test(new URL(request.url()).pathname)) uploads++; });
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  const terminal = input(page);
  await paste(terminal, 'image/png', 'plain clip サンプル');
  await terminal.press('Enter');
  await expect(output(page)).toContainText('plain clip サンプル');
  await expect.poll(() => wire.bytes().toString()).toContain('plain clip サンプル');
  expect(uploads).toBe(0);
  await expect(readdir(join(soda.directory, 'state', 'clipboard-images'))).rejects.toMatchObject({ code: 'ENOENT' });
});

test('a real saved image precedes keys typed while the browser response is held', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  let release!: () => void;
  let savedPath = '';
  const gate = new Promise<void>(resolve => { release = resolve; });
  await page.route(imageEndpoint, async route => {
    const saved = await route.fetch();
    savedPath = (await saved.json() as {path: string}).path;
    await gate;
    await route.fulfill({ response: saved });
  });
  const terminal = input(page);
  const offset = wire.bytes().length;
  try {
    await paste(terminal, 'image/png');
    await expect.poll(() => savedPath).toContain('soda-image-');
    await terminal.pressSequentially('AFTER_IMAGE');
    expect(wire.bytes().subarray(offset)).toHaveLength(0);
  } finally {
    release();
  }
  await expect.poll(() => wire.bytes().subarray(offset).toString()).toBe(savedPath + 'AFTER_IMAGE');
  await terminal.press('Enter');
  await expect(output(page)).toContainText('AFTER_IMAGE');
});

test('Ctrl+V reads a permitted image and falls back to the usual key when the clipboard has only text', async ({ page, context, soda }) => {
  const wire = frames(page);
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  const terminal = input(page);
  await page.evaluate(async () => {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 1;
    const blob = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, 'image/png'));
    if (!blob) throw new Error('PNG clipboard fixture unavailable');
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
  });
  const offset = wire.bytes().length;
  const waiting = page.waitForResponse(response => imageEndpoint.test(new URL(response.url()).pathname));
  await terminal.press('Control+v');
  const response = await waiting;
  expectImageUpload(response);
  const sent = () => wire.bytes().subarray(offset).toString();
  await expect.poll(sent).toMatch(/\/clipboard-images\/soda-image-[0-9a-f-]+\.png$/);
  const path = sent();
  await page.evaluate(() => navigator.clipboard.writeText('plaintext'));
  await page.keyboard.down('Control');
  try {
    await page.keyboard.down('v');
    await expect.poll(sent).toBe(path + '\x16');
    await page.keyboard.down('v');
    await page.keyboard.down('v');
    await expect.poll(sent).toBe(path + '\x16\x16\x16');
    await page.keyboard.up('Control');
    await page.keyboard.down('v');
    await expect.poll(sent).toBe(path + '\x16\x16\x16v');
  } finally {
    await page.keyboard.up('v');
    await page.keyboard.up('Control');
  }
});

test('a held Ctrl+V does not release a Kitty event into a newly focused terminal', async ({ page, context, soda }) => {
  const wire = frames(page);
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  const program = join(soda.directory, 'kitty-terminal');
  await writeFile(program, "#!/bin/sh\nprintf '\\033[>3uKITTY_READY\\n'\nexec /bin/cat\n", { mode: 0o700 });
  await login(page, soda);
  await create(page, soda, program);
  const terminal = input(page);
  await expect(output(page)).toContainText('KITTY_READY');
  await page.evaluate(() => navigator.clipboard.writeText('plaintext'));
  const offset = wire.bytes().length;
  const sent = () => wire.bytes().subarray(offset).toString();
  const pressed = '\x1b[118;5:1u';
  await page.keyboard.down('Control');
  try {
    await page.keyboard.down('v');
    await expect.poll(sent).toBe(pressed);
    await page.getByRole('button', { name: 'ペイン名を変更', exact: true }).focus();
    await expect(terminal).not.toBeFocused();
    await terminal.focus();
    await expect(terminal).toBeFocused();
    await page.keyboard.up('v');
  } finally {
    await page.keyboard.up('Control');
  }
  await terminal.pressSequentially('CURRENT');
  await expect.poll(sent).toBe(pressed + 'CURRENT');
});

test('after a Kitty image paste, an ordinary V repeat still gets its own key release', async ({ page, context, soda }) => {
  const wire = frames(page);
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  const program = join(soda.directory, 'kitty-all-events');
  await writeFile(program, "#!/bin/sh\nprintf '\\033[>11uKITTY_READY\\n'\nexec /bin/cat\n", { mode: 0o700 });
  await login(page, soda);
  await create(page, soda, program);
  const terminal = input(page);
  await expect(output(page)).toContainText('KITTY_READY');
  await page.evaluate(async () => {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 1;
    const blob = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, 'image/png'));
    if (!blob) throw new Error('PNG clipboard fixture unavailable');
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
  });
  const offset = wire.bytes().length;
  const sent = () => wire.bytes().subarray(offset).toString();
  await page.keyboard.down('Control');
  try {
    await page.keyboard.down('v');
    await expect.poll(sent).toMatch(/\/clipboard-images\/soda-image-[0-9a-f-]+\.png/);
    await page.keyboard.up('Control');
    await page.keyboard.down('v');
  } finally {
    await page.keyboard.up('v');
  }
  await expect.poll(sent).toContain('\x1b[118;1:2u\x1b[118;1:3u');
});

test('a stale held V cannot trigger the browser paste shortcut in another pane', async ({ page, context, soda }) => {
  const wire = frames(page);
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  const first = (await activePane(page).getAttribute('data-pane-id'))!;
  await page.getByRole('button', { name: '右に分割', exact: true }).click();
  const split = page.getByRole('dialog', { name: '右に端末を分割' });
  await split.getByLabel('起動するプログラム').fill('/bin/cat');
  await split.getByRole('button', { name: '作成して起動' }).click();
  await expect(page.locator('.pane-surface')).toHaveCount(2);
  const other = (await page.locator(`.pane-surface:not([data-pane-id="${first}"])`).getAttribute('data-pane-id'))!;
  expect(other).not.toBe(first);
  const select = (pane: string) => page.locator(`.pane-surface[data-pane-id="${pane}"] .pane-heading button`);
  await select(first).click();
  await expect(input(page)).toBeFocused();
  const clip = 'STALE_REPEAT_CLIPBOARD';
  await page.evaluate(text => navigator.clipboard.writeText(text), clip);
  const offset = wire.bytes().length;
  const sent = () => wire.bytes().subarray(offset).toString();
  await page.keyboard.down('Control');
  try {
    await page.keyboard.down('v');
    await expect.poll(sent).toBe('\x16');
    await page.keyboard.down('Shift');
    await select(other).click();
    await expect(activePane(page)).toHaveAttribute('data-pane-id', other);
    await expect(input(page)).toBeFocused();
    await page.keyboard.down('v');
  } finally {
    await page.keyboard.up('v');
    await page.keyboard.up('Shift');
    await page.keyboard.up('Control');
  }
  await input(page).pressSequentially('CURRENT');
  await expect.poll(sent).toBe('\x16CURRENT');
  await input(page).press('Control+Shift+v');
  await expect.poll(sent).toBe('\x16CURRENT' + clip);
});

test('a response received after focus leaves and returns cannot paste a late path', async ({ page, soda }) => {
  const wire = frames(page);
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  let release!: () => void;
  let finish!: () => void;
  let savedPath = '';
  const gate = new Promise<void>(resolve => { release = resolve; });
  const finished = new Promise<void>(resolve => { finish = resolve; });
  await page.route(imageEndpoint, async route => {
    const saved = await route.fetch();
    savedPath = (await saved.json() as {path: string}).path;
    await gate;
    // The page can have already aborted the request when focus moved.
    await route.fulfill({ response: saved }).catch(() => {}).finally(finish);
  });
  const terminal = input(page);
  const offset = wire.bytes().length;
  try {
    await paste(terminal, 'image/png');
    await expect.poll(() => savedPath).toContain('soda-image-');
    await terminal.pressSequentially('STALE');
    expect(wire.bytes().subarray(offset)).toHaveLength(0);
    await page.getByRole('button', { name: 'ペイン名を変更', exact: true }).focus();
    await expect(terminal).not.toBeFocused();
    await terminal.focus();
    await expect(terminal).toBeFocused();
  } finally {
    release();
  }
  await finished;
  await terminal.pressSequentially('CURRENT');
  await expect.poll(() => wire.bytes().subarray(offset).toString()).toBe('CURRENT');
});

test('paste during composition keeps its own input and does not upload an image', async ({ page, soda }) => {
  const wire = frames(page);
  let uploads = 0;
  page.on('request', request => { if (imageEndpoint.test(new URL(request.url()).pathname)) uploads++; });
  await login(page, soda);
  await create(page, soda, '/bin/cat');
  const terminal = input(page);
  const offset = wire.bytes().length;
  await terminal.evaluate(element => element.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true })));
  await paste(terminal, 'image/png', 'STALE');
  await paste(terminal, 'image/png');
  await terminal.evaluate(element => element.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: '' })));
  await terminal.pressSequentially('CURRENT');
  await expect.poll(() => wire.bytes().subarray(offset).toString()).toBe('CURRENT');
  expect(uploads).toBe(0);
});

test('stopping and restarting the same pane drops old paste bytes and accepts the new run', async ({ page, soda }) => {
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
  await page.route(imageEndpoint, async route => {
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
    await paste(terminal, 'image/png');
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
