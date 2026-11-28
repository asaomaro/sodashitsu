import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { expect, type Locator, type Page } from '@playwright/test';
import { activePane, create, frames, input, login, output, status, test, type Harness } from './harness';

const orange = [255, 51, 16, 255];
const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4byzwHwAFuQJC7TDWsgAAAABJRU5ErkJggg==';
const tiles = (page: Page) => activePane(page).locator('.terminal-image-tile');

async function fixture(page: Page, soda: Harness) {
  const program = join(soda.directory, 'inline-terminal');
  await writeFile(program, `#!/usr/bin/python3
import os
import tty

tty.setraw(0)
png = b"${png}"
reset = b"\\x1b[2J\\x1b[3J\\x1b[H"
def image(cols=2, rows=2):
    return (f"\\x1b]1337;File=inline=1;size=70;width={cols};height={rows};preserveAspectRatio=0:".encode()
            + png + b"\\x1b\\\\")

os.write(1, reset + b"INLINE_READY")
while key := os.read(0, 1):
    if key == b"p":
        os.write(1, reset + b"IMAGE_READY\\x1b[2;3H" + image() + b"\\x1b[1;20H")
    elif key == b"c":
        os.write(1, b"\\x1b[3;3H")
    elif key == b"x":
        os.write(1, b"\\x1b[2;3HZ\\x1b[1;20H")
    elif key == b"e":
        os.write(1, b"\\x1b[2;1H\\x1b[2K\\x1b[3;1H\\x1b[2K\\x1b[1;20HERASED")
    elif key == b"b":
        os.write(1, reset + b"IMAGE_BUDGET")
        for col in range(1, 10):
            os.write(1, f"\\x1b[4;{col}H".encode() + image(1, 1))
    elif key == b"i":
        os.write(1, b"\\x1b[5;1HLIVE_RECEIVED")
    elif key == b"s":
        os.write(1, b"\\x1b[999;1H" + b"\\r\\nscroll-content" * 100 + b"\\r\\nSCROLL_END")
`, { mode: 0o700 });
  await login(page, soda);
  await create(page, soda, program);
  await expect(output(page)).toContainText('INLINE_READY');
}

// Inspect a painted browser screenshot, including xterm and the CSS image layer.
async function pixel(page: Page, tile: Locator): Promise<number[]> {
  const data = (await tile.screenshot()).toString('base64');
  return page.evaluate(async data => {
    const blob = new Blob([Uint8Array.from(atob(data), character => character.charCodeAt(0))], { type: 'image/png' });
    const bitmap = await createImageBitmap(blob);
    try {
      const canvas = document.createElement('canvas');
      canvas.width = bitmap.width;
      canvas.height = bitmap.height;
      const context = canvas.getContext('2d')!;
      context.drawImage(bitmap, 0, 0);
      return Array.from(context.getImageData(Math.floor(canvas.width / 2), Math.floor(canvas.height / 2), 1, 1).data);
    } finally {
      bitmap.close();
    }
  }, data);
}

test('painted PNG follows a committed PTY, survives same-run subscription and leaves no image in another run', async ({ page, soda }) => {
  const wire = frames(page);
  await fixture(page, soda);
  const pane = (await activePane(page).getAttribute('data-pane-id'))!;
  const run = (await status(page, soda, pane)).run_id;
  expect(run).toBeTruthy();

  await input(page).press('p');
  await expect(output(page)).toContainText('IMAGE_READY');
  await expect(tiles(page)).toHaveCount(2);
  await expect.poll(() => pixel(page, tiles(page).first())).toEqual(orange);
  expect(wire.sent.some(request => request.method === 'pane_subscribe' &&
    (request.params as { inline_images?: boolean }).inline_images === true)).toBe(true);
  expect(wire.received.some(event => event.event === 'terminal_commit' && event.run_id === run && event.graphics)).toBe(true);
  await expect(tiles(page).first().locator('..')).toHaveCSS('pointer-events', 'none');

  await input(page).press('c');
  await expect(tiles(page).last()).toHaveCSS('opacity', '0.55');
  await expect(tiles(page).first()).toHaveCSS('opacity', '1');
  await expect(activePane(page).locator('.xterm-cursor').first()).toBeVisible();
  const measured: { box: Awaited<ReturnType<Locator['boundingBox']>> } = { box: null };
  await expect.poll(async () => { measured.box = await tiles(page).first().boundingBox(); return measured.box !== null; }).toBe(true);
  const box = measured.box;
  if (!box) throw new Error('painted image tile has no bounding box');
  await page.mouse.move(box.x + 1, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width - 1, box.y + box.height / 2, { steps: 4 });
  await page.mouse.up();
  await expect(tiles(page).first()).toHaveCSS('opacity', '0.55');
  await expect(activePane(page).locator('.xterm-selection div').first()).toBeVisible();

  const before = wire.received.length;
  await page.reload();
  await expect(page.locator('.connection')).toHaveText('接続済み');
  await expect(tiles(page)).toHaveCount(2);
  await expect.poll(() => pixel(page, tiles(page).first())).toEqual(orange);
  expect(wire.received.slice(before).some(event => event.event === 'terminal_begin' && event.base_sequence === null && event.run_id === run)).toBe(true);

  const width = (await tiles(page).first().boundingBox())!.width;
  await input(page).press('x');
  await expect(output(page)).toContainText('Z');
  await expect.poll(async () => (await tiles(page).first().boundingBox())!.width).toBeLessThan(width);
  await expect.poll(() => pixel(page, tiles(page).first())).toEqual(orange);
  await input(page).press('e');
  await expect(output(page)).toContainText('ERASED');
  await expect(tiles(page)).toHaveCount(0);
  await input(page).press('p');
  await expect(tiles(page)).toHaveCount(2);

  await page.getByRole('button', { name: '＋ タブ追加', exact: true }).click();
  await page.getByRole('button', { name: '作成して起動', exact: true }).click();
  await expect(input(page)).toBeFocused();
  await expect(activePane(page)).not.toHaveAttribute('data-pane-id', pane);
  await expect(tiles(page)).toHaveCount(0);
  await page.getByRole('tab').first().click();
  await expect(activePane(page)).toHaveAttribute('data-pane-id', pane);
  await expect(tiles(page)).toHaveCount(2);
  await page.getByRole('button', { name: '停止', exact: true }).click();
  await page.getByRole('button', { name: '停止する', exact: true }).click();
  await page.getByRole('button', { name: '起動', exact: true }).click();
  await expect(output(page)).toContainText('INLINE_READY');
  await expect(tiles(page)).toHaveCount(0);
  await expect.poll(async () => (await status(page, soda, pane)).run_id).not.toBe(run);
});

test('the ninth image leaves eight painted tiles and terminal input remains usable', async ({ page, soda }) => {
  await fixture(page, soda);
  await input(page).press('b');
  await expect(output(page)).toContainText('IMAGE_BUDGET');
  await expect(tiles(page)).toHaveCount(8);
  await expect.poll(() => pixel(page, tiles(page).first())).toEqual(orange);
  await input(page).press('i');
  await expect(output(page)).toContainText('LIVE_RECEIVED');
  await expect(tiles(page)).toHaveCount(8);
});

test('scrollback brings image tiles back with their underlying text rows', async ({ page, soda }) => {
  await fixture(page, soda);
  await input(page).press('p');
  await expect(tiles(page)).toHaveCount(2);
  await input(page).press('s');
  await expect(output(page)).toContainText('SCROLL_END');
  await expect(tiles(page)).toHaveCount(0);
  await activePane(page).locator('.xterm-screen').hover();
  const scrollBar = activePane(page).locator('.xterm .scrollbar.vertical');
  const track = (await scrollBar.boundingBox())!;
  const thumb = (await scrollBar.locator('.slider').boundingBox())!;
  const x = thumb.x + thumb.width / 2;
  await page.mouse.move(x, thumb.y + thumb.height / 2);
  await page.mouse.down();
  await page.mouse.move(x, track.y + thumb.height / 2, { steps: 8 });
  await page.mouse.up();
  await expect(output(page)).toContainText('IMAGE_READY');
  await expect(tiles(page)).toHaveCount(2);
  await expect.poll(() => pixel(page, tiles(page).first())).toEqual(orange);
});
