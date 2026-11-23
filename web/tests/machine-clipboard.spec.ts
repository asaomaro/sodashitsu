import { createHash } from 'node:crypto';
import { spawn } from 'node:child_process';
import { readFile, readdir } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { expect, test, type Locator } from '@playwright/test';
import { binary, input, output, root } from './harness';

interface Fixture {
  url: string;
  token: string;
  machine: string;
  workspace: string;
  aPane: string;
  bPane: string;
  aDirectory: string;
  bDirectory: string;
}

interface Packet {
  id?: number;
  method?: string;
  params?: { data_base64?: string; offset?: number; size?: number };
  result?: { path?: string };
}
const gif = 'R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7';

async function paste(terminal: Locator, mime: string, wide = false) {
  return terminal.evaluate(async (element, { mime, wide, gif }) => {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = wide ? 448 : 1;
    const context = canvas.getContext('2d')!;
    if (wide) {
      const picture = context.createImageData(canvas.width, canvas.height);
      let seed = 7;
      for (let i = 0; i < picture.data.length; i += 4) {
        seed ^= seed << 13; seed ^= seed >>> 17; seed ^= seed << 5;
        picture.data[i] = seed & 255;
        picture.data[i + 1] = (seed >>> 8) & 255;
        picture.data[i + 2] = (seed >>> 16) & 255;
        picture.data[i + 3] = 255;
      }
      context.putImageData(picture, 0, 0);
    } else context.fillRect(0, 0, 1, 1);
    const blob = mime === 'image/gif'
      ? new Blob([Uint8Array.from(atob(gif), char => char.charCodeAt(0))], { type: mime })
      : await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, mime));
    if (!blob || blob.type !== mime) throw new Error('image fixture unavailable');
    const clipboard = new DataTransfer();
    clipboard.items.add(new File([blob], 'clipboard-test', { type: mime }));
    element.dispatchEvent(new ClipboardEvent('paste', { clipboardData: clipboard, bubbles: true, cancelable: true }));
    return {
      size: blob.size,
      sha256: Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', await blob.arrayBuffer())),
        byte => byte.toString(16).padStart(2, '0')).join(''),
    };
  }, { mime, wide, gif });
}

test('browser image paste reaches the selected SSH run and a machine switch retires pending input', async ({ page }) => {
  test.setTimeout(65_000);
  const child = spawn('/usr/bin/python3', [join(root, 'scripts/machine_question_fixture.py'), binary], {
    cwd: root,
    env: { PATH: '/usr/bin:/bin', LANG: 'C.UTF-8', SODA_TEST_PYTHONPATH: process.env.SODA_TEST_PYTHONPATH ?? '' },
    stdio: ['pipe', 'pipe', 'pipe'],
  });
  child.stdin.on('error', () => {});
  let diagnostic = '';
  child.stderr.on('data', chunk => { diagnostic = (diagnostic + String(chunk)).slice(-8192); });
  const lines = createInterface({ input: child.stdout });
  const exited = new Promise<number | null>(resolve => {
    child.once('exit', resolve);
    child.once('error', () => resolve(null));
  });
  let failed = false;
  try {
    const fixture = await new Promise<Fixture>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('private A/B image fixture was not ready')), 30_000);
      lines.once('line', line => {
        clearTimeout(timer);
        try { resolve(JSON.parse(line) as Fixture); }
        catch { reject(new Error('invalid private fixture readiness')); }
      });
      void exited.then(() => {
        clearTimeout(timer);
        reject(new Error('private A/B image fixture exited before readiness'));
      });
    });
    const browserAsset = await fetch(fixture.url + '/assets/app.js', { signal: AbortSignal.timeout(8000) });
    expect(browserAsset.ok).toBe(true);
    expect(Buffer.from(await browserAsset.arrayBuffer()).equals(await readFile(join(root, 'web/dist/assets/app.js')))).toBe(true);
    const aImages = join(dirname(fixture.aDirectory), 'A', 'clipboard-images');
    const bImages = join(dirname(fixture.bDirectory), 'B', 'clipboard-images');
    const sent: Packet[] = [], received: Packet[] = [];
    let localPosts = 0;
    let holdPart = false;
    let held = false;
    page.on('request', request => {
      if (new URL(request.url()).pathname.endsWith('/clipboard-image')) localPosts++;
    });
    await page.routeWebSocket(url => url.pathname.includes('/api/v1/machine-channels/'), route => {
      const server = route.connectToServer();
      let holdID: number | undefined;
      route.onMessage(message => {
        if (typeof message === 'string') {
          const packet = JSON.parse(message) as Packet;
          sent.push(packet);
          if (holdPart && packet.method === 'clipboard_image_chunk') holdID = packet.id;
        }
        server.send(message);
      });
      server.onMessage(message => {
        if (typeof message === 'string') {
          const packet = JSON.parse(message) as Packet;
          if (holdID !== undefined && packet.id === holdID) { held = true; return; }
          received.push(packet);
        }
        route.send(message);
      });
    });
    await page.goto(fixture.url);
    await page.getByLabel('ログイントークン').fill(fixture.token);
    await page.getByRole('button', { name: 'ログイン', exact: true }).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    const picker = page.getByRole('dialog', { name: '接続先を切り替える' });
    const machines = picker.getByLabel('接続先', { exact: true });
    const workspaces = picker.getByLabel('ワークスペース', { exact: true });
    async function selectB() {
      const first = sent.length;
      await page.locator('[data-machine-picker]').click();
      await expect(machines.locator('option', { hasText: 'private native B' })).toBeEnabled();
      await machines.selectOption(fixture.machine);
      await expect(workspaces.locator(`option[value="${fixture.workspace}"]`)).toHaveCount(1);
      await workspaces.selectOption(fixture.workspace);
      await picker.getByRole('button', { name: '切り替える', exact: true }).click();
      await expect(page.locator(`.pane-surface[data-pane-id="${fixture.bPane}"]`)).toBeVisible();
      await expect(input(page)).toBeEnabled();
      await expect.poll(() => sent.slice(first).some(packet => packet.method === 'pane_ack')).toBe(true);
      await input(page).focus();
    }
    const images = () => received.flatMap(packet => packet.result?.path ? [packet.result.path] : []);
    const remoteInput = (from: number) => sent.slice(from).flatMap(packet =>
      packet.method === 'pane_input' && packet.params?.data_base64
        ? [Buffer.from(packet.params.data_base64, 'base64url')] : []);
    await selectB();
    await input(page).pressSequentially("stty -echo; printf 'CLIPBOARD_%s\\n' 'READY'; cat", { delay: 5 });
    await input(page).press('Enter');
    await expect(output(page)).toContainText('CLIPBOARD_READY');
    for (const [mime, extension] of [['image/png','png'],['image/jpeg','jpg'],['image/gif','gif'],['image/webp','webp']] as const) {
      const count = images().length, from = sent.length;
      const fixtureImage = await paste(input(page), mime, mime === 'image/png');
      await input(page).pressSequentially('AFTER');
      await expect.poll(() => images().length).toBe(count + 1);
      const path = images().at(-1)!;
      expect(dirname(path)).toBe(bImages);
      expect(path.endsWith('.' + extension)).toBe(true);
      const bytes = await readFile(path);
      expect(bytes.length).toBe(fixtureImage.size);
      expect(createHash('sha256').update(bytes).digest('hex')).toBe(fixtureImage.sha256);
      if (mime === 'image/png') {
        expect(fixtureImage.size).toBeGreaterThan(256 * 1024);
        expect(sent.slice(from).filter(packet => packet.method === 'clipboard_image_chunk').length).toBeGreaterThan(1);
      }
      await expect.poll(() => Buffer.concat(remoteInput(from)).toString()).toBe(path + 'AFTER');
      await input(page).press('Enter');
      await expect(output(page)).toContainText(path.split('/').at(-1)! + 'AFTER');
    }
    expect(localPosts).toBe(0);
    await expect(readdir(aImages)).rejects.toMatchObject({ code: 'ENOENT' });
    expect(await readdir(bImages)).toHaveLength(4);

    holdPart = true;
    const commitsBeforeSwitch = sent.filter(packet => packet.method === 'clipboard_image_commit').length;
    const start = sent.length;
    await paste(input(page), 'image/png');
    await expect.poll(() => held).toBe(true);
    await input(page).pressSequentially('DISCARDED');
    await page.locator('[data-machine-picker]').click();
    await machines.selectOption({ label: 'このPC' });
    await picker.getByRole('button', { name: '切り替える', exact: true }).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${fixture.aPane}"]`)).toBeVisible();
    await expect(input(page)).toBeEnabled();
    await expect(output(page)).toContainText('$');
    await input(page).focus();
    const localReply = page.waitForResponse(response => new URL(response.url()).pathname.endsWith('/clipboard-image'));
    await paste(input(page), 'image/png');
    expect((await localReply).status()).toBe(201);
    expect(remoteInput(start)).toEqual([]);
    expect(sent.filter(packet => packet.method === 'clipboard_image_commit')).toHaveLength(commitsBeforeSwitch);
    expect(await readdir(bImages)).toHaveLength(4);
    expect(await readdir(aImages)).toHaveLength(1);
    expect(localPosts).toBe(1);

    holdPart = false;
    await selectB();
    await paste(input(page), 'image/png');
    await expect.poll(() => images().length).toBe(5);
    expect(dirname(images().at(-1)!)).toBe(bImages);
    expect(await readdir(bImages)).toHaveLength(5);
  } catch (error) {
    failed = true;
    if (diagnostic) test.info().annotations.push({ type: 'private fixture', description: diagnostic });
    throw error;
  } finally {
    lines.close();
    child.stdin.end(JSON.stringify({ action: 'stop' }) + '\n');
    const kill = setTimeout(() => child.kill('SIGTERM'), 12_000);
    try {
      const exit = await exited;
      if (!failed) expect(exit).toBe(0);
    } finally { clearTimeout(kill); }
  }
});
