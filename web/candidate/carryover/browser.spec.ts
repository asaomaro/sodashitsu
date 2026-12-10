import { test, expect } from '@playwright/test';

test.beforeEach(async ({page}) => { await page.goto('/carryover/'); await page.evaluate(() => (window as any).fixture.ready()); });
test('drag owns key and paste from pointer down until key release', async ({page}) => {
  const result = await page.evaluate(() => { const f=(window as any).fixture; f.startDrag(); f.key('keydown','a'); f.paste(); f.key('keydown','Escape'); f.key('keyup','Escape'); f.key('keyup','a'); return f.events(); });
  expect(result).toEqual([]);
});
test('failed read preserves dirty draft and selection', async ({page}) => {
  await page.evaluate(() => (window as any).fixture.select('a'));
  await page.getByLabel('編集', {exact:true}).check();
  await page.getByLabel('ファイル編集').fill('my draft');
  await page.evaluate(() => {const f=(window as any).fixture; f.failRead(true); return f.select('b');});
  await expect(page.getByLabel('ファイル編集')).toHaveValue('my draft');
  const state=await page.evaluate(() => ({drafts:(window as any).fixture.drafts(),selection:(window as any).fixture.selection()}));
  expect(Object.values(state.drafts)).toContainEqual({text:'my draft',loaded:'original',version:'v1'});
  expect(state.selection).toBe('a');
});
test('IME save is ignored', async ({page}) => {
  await page.evaluate(() => (window as any).fixture.select('a'));
  await page.getByLabel('編集', {exact:true}).check(); await page.getByLabel('ファイル編集').fill('changed');
  await page.getByLabel('ファイル編集').evaluate(el=>el.dispatchEvent(new KeyboardEvent('keydown',{key:'s',ctrlKey:true,isComposing:true,bubbles:true,cancelable:true})));
  expect((await page.evaluate(() => (window as any).fixture.requests())).filter((x:any)=>x.operation==='write')).toHaveLength(0);
});
test('repeated save sends once', async ({page}) => {
  await page.evaluate(() => (window as any).fixture.select('a'));
  await page.getByLabel('編集', {exact:true}).check(); await page.getByLabel('ファイル編集').fill('changed');
  await page.getByLabel('ファイル編集').press('Control+s'); await page.getByLabel('ファイル編集').press('Control+s');
  expect((await page.evaluate(() => (window as any).fixture.requests())).filter((x:any)=>x.operation==='write')).toHaveLength(1);
});
test('opening conversation does not take focus already moved elsewhere', async ({page}) => {
  expect(await page.evaluate(() => (window as any).fixture.focusRace())).toBe('elsewhere');
});
test('closing a focused conversation returns to its opener', async ({page}) => {
  await page.evaluate(() => (window as any).fixture.openFromElsewhere());
  await expect(page.getByRole('dialog')).toBeFocused();
  await page.getByRole('button',{name:'閉じる'}).click();
  await expect(page.locator('#elsewhere')).toBeFocused();
});
test('closing after selection changes does not return focus to the old pane', async ({page}) => {
  await page.evaluate(() => (window as any).fixture.openFromElsewhere());
  await page.evaluate(() => (window as any).fixture.selectPane('other-pane'));
  await page.getByRole('button',{name:'閉じる'}).click();
  expect(await page.evaluate(() => (window as any).fixture.focusCalls())).toEqual([]);
  await expect(page.locator('#elsewhere')).not.toBeFocused();
});
test('pending save excludes reread until the write settles', async ({page}) => {
  await page.evaluate(() => (window as any).fixture.select('a'));
  await page.getByLabel('編集', {exact:true}).check();
  await page.getByLabel('ファイル編集').fill('changed');
  await page.getByLabel('ファイル編集').press('Control+s');
  const readsBefore = await page.evaluate(() => (window as any).fixture.requests().filter((x:any)=>x.operation==='read').length);
  await page.getByLabel('ファイルの相対パス').fill('a');
  await page.getByRole('button',{name:'開く',exact:true}).click();
  const readsAfter = await page.evaluate(() => (window as any).fixture.requests().filter((x:any)=>x.operation==='read').length);
  expect(readsAfter).toBe(readsBefore);
  await page.evaluate(() => (window as any).fixture.finishWrite());
  await expect(page.getByLabel('ファイル編集')).toHaveValue('changed');
  await expect(page.locator('.workspace-path')).toHaveText('a');
});
