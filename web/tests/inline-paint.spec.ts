import { test, expect } from '@playwright/test';

test('applies only current images and releases replaced and unmounted assets', async ({page}) => {
  await page.goto('/tests/inline-paint-fixture.html');
  const run = (body:string) => page.evaluate(body);
  await run('fixture.ready()');
  await run('fixture.start("one")'); expect(await run('fixture.result("one")')).toBe(true);
  expect(await run('fixture.tiles()')).toBe(1);
  await run('fixture.start("early", {valid:false})'); expect(await run('fixture.result("early")')).toBe(false);
  expect(await run('fixture.tiles()')).toBe(1);
  await run('fixture.hold(); fixture.start("late")');
  await expect.poll(() => run('fixture.pending()')).toBe(1);
  await run('fixture.invalidate("late"); fixture.release()'); expect(await run('fixture.result("late")')).toBe(false);
  expect(await run('fixture.tiles()')).toBe(0); expect(await run('fixture.revoked()')).toBe(1);
  await run('fixture.start("next")'); expect(await run('fixture.result("next")')).toBe(true);
  expect(await run('fixture.tiles()')).toBe(1);
  await run('fixture.start("empty", {graphics:false})'); expect(await run('fixture.result("empty")')).toBe(true);
  expect(await run('fixture.tiles()')).toBe(0); expect(await run('fixture.revoked()')).toBe(2);
  await run('fixture.start("last")'); expect(await run('fixture.result("last")')).toBe(true);
  await run('fixture.unmount()'); expect(await run('fixture.tiles()')).toBe(0); expect(await run('fixture.revoked()')).toBe(3);
});


test('an older expired apply cannot clear a newer accepted image', async ({page}) => {
  await page.goto('/tests/inline-paint-fixture.html');
  const run = (body:string) => page.evaluate(body);
  await run('fixture.hold(); fixture.start("old")');
  await expect.poll(() => run('fixture.pending()')).toBe(1);
  await run('fixture.start("new")');
  await expect.poll(() => run('fixture.pending()')).toBe(2);
  await run('fixture.releaseAt(1)'); expect(await run('fixture.result("new")')).toBe(true);
  expect(await run('fixture.tiles()')).toBe(1);
  await run('fixture.invalidate("old"); fixture.releaseAt(0)'); expect(await run('fixture.result("old")')).toBe(false);
  expect(await run('fixture.tiles()')).toBe(1);
});

test('a queued image frame cannot repaint after its accepted snapshot loses ownership', async ({page}) => {
  await page.goto('/tests/inline-paint-fixture.html');
  const run = (body:string) => page.evaluate(body);
  await run('fixture.imageUpdate("frame")'); expect(await run('fixture.imageTiles()')).toBe(1);
  await run('fixture.imageRefresh(); fixture.imageRemoveTiles(); fixture.imageInvalidate(); fixture.imageFire()');
  expect(await run('fixture.imageTiles()')).toBe(0);
  await run('fixture.imageClear()'); expect(await run('fixture.imageTiles()')).toBe(0);
});

test('ordinary scrollback limit trim preserves retained text and selection',async({page})=>{
  await page.goto('/tests/inline-paint-fixture.html');
  const run=(body:string)=>page.evaluate(body);
  await run('fixture.trimStart()');
  expect(await run('fixture.trimState()')).toMatchObject({baseY:2,selected:'bb',rows:['aa','bb','cc','dd']});
  await run('fixture.trimNext()');
  expect(await run('fixture.trimState()')).toMatchObject({baseY:2,selected:'bb',rows:['bb','cc','dd','ee']});
});


test('initial fit reports measured pixels even when the snapshot grid already matches', async ({page}) => {
  await page.goto('/tests/inline-paint-fixture.html');
  await page.evaluate('fixture.start("fit", {graphics:false})');
  expect(await page.evaluate('fixture.result("fit")')).toBe(true);
  const result = await page.evaluate('fixture.fitSameGrid()') as {events:{size:number[];snapshotGrid:number[]}[];screen:{width:number;height:number};box:{width:number;height:number}};
  expect(result.screen.width).toBeGreaterThan(0);
  expect(result.screen.height).toBeGreaterThan(0);
  expect(result.box.width).toBeGreaterThan(10);
  expect(result.box.height).toBeGreaterThan(10);
  expect(result.events).toHaveLength(1);
  expect(result.events[0]!.snapshotGrid).toEqual([2,1]);
  expect(result.events[0]!.size.slice(0,2)).toEqual([2,1]);
  expect(result.events[0]!.size.slice(2)).toEqual([Math.round(result.screen.width),Math.round(result.screen.height)]);
});
