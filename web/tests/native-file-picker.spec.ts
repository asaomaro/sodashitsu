import { chromium, expect, type Page } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { activePane, create, frames, input, login, output, root, tabTo, test } from './harness';

// Explicitly run this spec on an isolated X11 desktop. It creates its own headed
// browser so the ordinary headless suite never sends keys to an OS window.
const endpoint = /\/api\/v1\/panes\/[^/]+\/dropped-file$/;
const quote = (path: string) => "'" + path.replaceAll("'", "'\\''") + "' ";

test('native chooser cancellation, repeated and empty selection use the real terminal', async ({ soda }) => {
  test.skip(process.env.SODA_NATIVE_PICKER !== '1', 'requires an isolated X11 desktop and native chooser');
  test.setTimeout(90_000);
  const file = join(soda.directory, 'PickerFile.txt');
  const empty = join(soda.directory, 'PickerEmpty.txt');
  await writeFile(file, 'native picker bytes\n');
  await writeFile(empty, '');
  const server = await chromium.launchServer({ headless: false, args: ['--no-sandbox', '--disable-gpu', '--ozone-platform=x11'],
    env: { ...process.env, DBUS_SESSION_BUS_ADDRESS: 'unix:path=/tmp/soda-picker-probe-no-bus', GTK_USE_PORTAL: '0', GDK_BACKEND: 'x11', WAYLAND_DISPLAY: '' } });
  const browser = await chromium.connect(server.wsEndpoint());
  const pid = server.process().pid!;
  const native = (action: string, path?: string) => JSON.parse(execFileSync('python3', [join(root, 'scripts/native_picker_keys.py'), String(pid), action, ...(path ? [path] : [])], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] })) as {properties: string};
  async function open(page: Page, key: 'Enter' | 'Space') {
    const button = activePane(page).getByRole('button', {name: 'ファイルを選ぶ'});
    await button.focus();
    await expect(button).toBeFocused();
    await page.keyboard.press(key);
    await expect.poll(() => { try { return /WM_NAME\(.*\) = "Open Files?"/.test(native('inspect').properties); } catch { return false; } }, {timeout: 8_000}).toBe(true);
  }
  try {
    const page = await browser.newPage({ viewport: {width: 1280, height: 820} });
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Emulation.setFocusEmulationEnabled', {enabled: false});
    await cdp.send('Page.setInterceptFileChooserDialog', {enabled: false});
    const wire = frames(page);
    await login(page, soda);
    await create(page, soda);
    await input(page).pressSequentially("printf '\\033[?1004h\\033[>3u'; printf 'MODES_READY\\n'; exec cat");
    await input(page).press('Enter');
    await expect(output(page)).toContainText('MODES_READY');
    await page.bringToFront();
    let requests = 0;
    page.on('request', request => { if (endpoint.test(new URL(request.url()).pathname)) requests++; });
    const beforeButton = wire.bytes().length;
    await input(page).press('Control+Shift+M');
    await tabTo(page, activePane(page).getByRole('button', {name: 'ファイルを選ぶ'}));
    await expect.poll(() => wire.bytes().subarray(beforeButton).toString()).toContain('\x1b[O');
    const baseline = wire.bytes().length;
    await open(page, 'Enter');
    native('escape');
    await expect(activePane(page)).toContainText('ファイル選択を取り消しました');
    await expect(activePane(page).getByRole('button', {name: 'ファイルを選ぶ'})).toBeFocused();
    expect(requests).toBe(0);
    expect(wire.bytes().subarray(baseline)).toHaveLength(0);
    for (const [index, path] of [file, file, empty].entries()) {
      if (index > 0) {
        const before = wire.bytes().length;
        await activePane(page).getByRole('button', {name: 'ファイルを選ぶ'}).focus();
        await expect.poll(() => wire.bytes().subarray(before).toString()).toBe('\x1b[O');
      }
      const operationStart = wire.bytes().length;
      await open(page, index === 0 ? 'Space' : 'Enter');
      const response = page.waitForResponse(value => endpoint.test(new URL(value.url()).pathname));
      native('path', path);
      native('accept');
      const saved = await response;
      expect(saved.status()).toBe(201);
      await expect(input(page)).toBeFocused();
      await expect(activePane(page)).toContainText('貼り付けました');
      const emitted = wire.bytes().subarray(operationStart).toString();
      expect(emitted, `terminal input bytes: ${Buffer.from(emitted).toString('hex')}`).toMatch(/^'[^']+' $/);
      const savedPath = emitted.slice(1, -2);
      expect(await readFile(savedPath)).toEqual(await readFile(path));
      expect(emitted).toBe(quote(savedPath));
    }
    expect(requests).toBe(3);
    const after = wire.bytes().length;
    await input(page).pressSequentially('NATIVE_AFTER');
    await input(page).press('Enter');
    await expect(output(page)).toContainText('NATIVE_AFTER');
    expect(wire.bytes().subarray(after).toString()).toBe('NATIVE_AFTER\r');
    const beforeFocus = wire.bytes().length;
    await activePane(page).getByRole('button', {name: 'ファイルを選ぶ'}).focus();
    await expect.poll(() => wire.bytes().subarray(beforeFocus).toString()).toBe('\x1b[O');
    await input(page).focus();
    await expect.poll(() => wire.bytes().subarray(beforeFocus).toString()).toBe('\x1b[O\x1b[I');

    // Retire the physical server connection while the actual OS chooser owns
    // focus. A late choice must neither upload nor reclaim another control.
    await open(page, 'Enter');
    await soda.stop();
    await expect(page.locator('.connection')).not.toHaveText('接続済み');
    const other = page.locator('[data-notification-opener]');
    await other.focus();
    const retired = wire.bytes().length;
    native('path', file);
    native('accept');
    await expect.poll(() => { try { return !/WM_NAME\(.*\) = "Open Files?"/.test(native('inspect').properties); } catch { return true; } }).toBe(true);
    await expect(other).toBeFocused();
    expect(requests).toBe(3);
    expect(wire.bytes().length).toBe(retired);
  } finally {
    await browser.close();
    await server.close();
  }
});
