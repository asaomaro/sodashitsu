import { readFile, readdir } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, type Locator, type Response } from '@playwright/test';
import { create, frames, input, login, output, test } from './harness';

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
  await terminal.press('Control+v');
  await expect.poll(sent).toBe(path + '\x16');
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
