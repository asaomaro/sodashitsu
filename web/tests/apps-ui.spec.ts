import {test,type Harness} from './harness';
import {expect,type Page} from '@playwright/test';
import {build} from 'vite';
import vue from '@vitejs/plugin-vue';
import {resolve} from 'node:path';
let code:string,css:string;
test.beforeAll(async()=>{
 const result=await build({configFile:false,logLevel:'silent',plugins:[vue()],define:{'process.env.NODE_ENV':'"production"'},build:{target:'es2022',lib:{entry:resolve('tests/fixtures/apps-ui.ts'),name:'AppsUIFixture',formats:['iife']},write:false}});
 const outputs=(Array.isArray(result)?result:[result]).flatMap(r=>'output' in r?r.output:[]);
 const chunks=outputs.filter(o=>o.type==='chunk');if(chunks.length!==1||chunks[0]?.type!=='chunk')throw Error('single fixture chunk required');code=chunks[0].code;
 css=outputs.filter(o=>o.type==='asset'&&o.fileName.endsWith('.css')).map(o=>o.type==='asset'?String(o.source):'').join('\n');
});
async function prepare(page:Page,soda:Harness){await page.goto(soda.url);await page.evaluate(()=>{document.body.innerHTML='<div id="fixture"></div>';for(const link of document.querySelectorAll('link[rel=stylesheet]'))link.remove();});await page.evaluate(css=>{const style=document.createElement('style');style.textContent=css;document.head.append(style);},css);await page.evaluate(code);}
async function call(page:Page,method:string,...args:unknown[]){return page.evaluate(({method,args})=>(globalThis as any).appsUI[method](...args),{method,args});}
const tape=(page:Page,key:string)=>page.evaluate(key=>(globalThis as any).appsUI[key],key);
test('selected main and UUID view mount once; unselected mobile never reads or becomes ready',async({page,soda})=>{
 await prepare(page,soda);await call(page,'load');await expect(page.locator('iframe')).toHaveCount(2);await expect(page.frameLocator('.app-region-center iframe').getByLabel('App input')).toBeVisible();
 await expect.poll(()=>tape(page,'reads')).toHaveLength(2);expect(await tape(page,'reads')).not.toContain('sdk-mobile');
 await call(page,'narrow',true);await expect.poll(()=>tape(page,'reads')).toHaveLength(3);expect(await tape(page,'reads')).toContain('sdk-mobile');await expect(page.locator('iframe')).toHaveCount(2);
 await page.getByRole('button',{name:'ビューを閉じる',exact:true}).click();expect(await tape(page,'closes')).toEqual(['view']);expect(await tape(page,'mutations')).toEqual([]);await expect(page.locator('iframe')).toHaveCount(2);
});
test('disclosure releases the frame and explicit opening reads it again; inactive closes all resources',async({page,soda})=>{
 await prepare(page,soda);await call(page,'load');const heading=page.getByRole('button',{name:'アプリ例',exact:true});await expect(page.locator('iframe')).toHaveCount(2);
 await heading.click();await expect(page.locator('iframe')).toHaveCount(1);await expect(heading).toHaveAttribute('aria-expanded','false');await heading.click();await expect(page.locator('iframe')).toHaveCount(2);await expect.poll(()=>tape(page,'reads')).toHaveLength(3);
 await call(page,'inactive');await expect(page.locator('iframe')).toHaveCount(0);await expect(page.getByText('拡張が停止中、または現在の対象外です。')).toHaveCount(2);
});
test('all fixed placements keep headings and the center reachable at desktop and narrow widths',async({page,soda})=>{
 await prepare(page,soda);
 for(const width of [1100,390]){await page.setViewportSize({width,height:820});for(const position of ['left','right','top','bottom','float','band-top','band-bottom']){
  await call(page,'placement',position);await expect(page.locator(`.app-view-host[data-placement="${position}"]`)).toBeVisible();await expect(page.getByRole('button',{name:'ビューを閉じる',exact:true})).toBeInViewport();
  const boxes=await page.evaluate(()=>({center:document.querySelector('.app-region-center')!.getBoundingClientRect().toJSON(),scroll:document.documentElement.scrollWidth,width:innerWidth}));expect(boxes.center.width).toBeGreaterThanOrEqual(120);expect(boxes.center.height).toBeGreaterThanOrEqual(120);expect(boxes.scroll).toBeLessThanOrEqual(boxes.width);
 }}
});
test('script engagement uses the shared trusted focus owner and Escape restores its live heading',async({page,soda})=>{
 await prepare(page,soda);await call(page,'script');const center=page.locator('.app-region-center'),start=center.getByRole('button',{name:'操作を始める',exact:true}),head=center.getByRole('button',{name:'アプリ例',exact:true});
 await expect(start).toBeEnabled();await start.dispatchEvent('click');await expect(start).toBeVisible();await start.click();await expect(start).toHaveCount(0);const input=page.frameLocator('.app-region-center iframe').getByLabel('App input');await input.fill('inside');await input.press('Escape');await expect(head).toBeFocused();await expect(start).toBeVisible();
 await call(page,'blocked',true);await expect(head).toBeDisabled();await expect(center.locator('.display-frame')).toHaveAttribute('inert','');
});

async function openManager(page:Page){await page.getByRole('button',{name:'アプリ/ビュー',exact:true}).click();const dialog=page.getByRole('dialog',{name:'アプリ/ビュー',exact:true});await expect(dialog).toBeVisible();return dialog;}
test('named native dialog cancels without a mutation and returns focus to its live opener',async({page,soda})=>{
 await prepare(page,soda);const dialog=await openManager(page);await expect(dialog.getByRole('heading',{name:'アプリ/ビュー',exact:true})).toBeFocused();await expect(dialog.getByRole('button',{name:'アプリを開く: アプリ例',exact:true})).toBeVisible();await dialog.getByRole('button',{name:'アプリを開く: アプリ例',exact:true}).click();await expect(dialog.getByRole('button',{name:'取消',exact:true})).toBeFocused();await page.keyboard.press('Escape');await expect(dialog).not.toBeVisible();expect(await tape(page,'submitted')).toEqual([]);await expect(page.locator('#apps-opener')).toBeFocused();
});
test('main, view target placement and project changes require explicit single confirmation',async({page,soda})=>{
 await prepare(page,soda);let dialog=await openManager(page);await dialog.getByRole('button',{name:'アプリを開く: アプリ例',exact:true}).click();await dialog.getByRole('button',{name:'確認した操作を実行',exact:true}).click();await expect.poll(()=>tape(page,'submitted')).toHaveLength(1);await expect(dialog.locator('[data-app-operation]')).toHaveCount(1);
 await dialog.getByRole('radio',{name:'タブ',exact:true}).check();await dialog.getByLabel('配置',{exact:true}).selectOption('band-top');await dialog.getByRole('button',{name:'ビューを追加: 詳細',exact:true}).click();await dialog.getByRole('button',{name:'確認した操作を実行',exact:true}).click();await expect.poll(()=>tape(page,'submitted')).toHaveLength(2);expect((await tape(page,'submitted'))[1].intent.change).toMatchObject({kind:'add_view',target:'tab',placement:'band-top'});
 await dialog.getByLabel('プロジェクトフォルダ（空欄で解除）',{exact:true}).fill('/private/project');await dialog.getByRole('button',{name:'プロジェクトの変更を確認',exact:true}).click();await expect(dialog.getByRole('button',{name:'取消',exact:true})).toBeFocused();await dialog.getByRole('button',{name:'確認した操作を実行',exact:true}).click();await expect.poll(()=>tape(page,'submitted')).toHaveLength(3);expect((await tape(page,'submitted'))[2].intent.change).toMatchObject({kind:'set_project',project_dir:'/private/project'});
 await dialog.getByRole('button',{name:'閉じる',exact:true}).click();dialog=await openManager(page);await expect(dialog.locator('[data-app-operation]')).toHaveCount(3);expect(await tape(page,'submitted')).toHaveLength(3);
});
test('actual connection generation rejects a confirmation and focuses the live heading',async({page,soda})=>{
 await prepare(page,soda);const dialog=await openManager(page);await dialog.getByRole('button',{name:'アプリを開く: アプリ例',exact:true}).click();await call(page,'advanceEpoch');await expect(dialog.getByRole('button',{name:'確認した操作を実行',exact:true})).toHaveCount(0);await expect(dialog.getByRole('heading',{name:'アプリ/ビュー',exact:true})).toBeFocused();expect(await tape(page,'submitted')).toEqual([]);
});
test('public operation schemas stay text and exact integer JSON survives explicit confirmation',async({page,soda})=>{
 await prepare(page,soda);const dialog=await openManager(page);await dialog.getByRole('button',{name:'操作を選ぶ 66666666',exact:true}).click();await expect(dialog.getByLabel('引数（JSON object）')).toBeVisible();await expect(dialog.locator('pre')).toContainText('18446744073709551615');await dialog.getByLabel('引数（JSON object）').fill('{"large":18446744073709551615}');await dialog.getByRole('button',{name:'公開操作の実行を確認',exact:true}).click();await dialog.getByRole('button',{name:'確認した操作を実行',exact:true}).click();await expect.poll(()=>tape(page,'submitted')).toHaveLength(1);expect((await tape(page,'submitted'))[0].intent.params_json).toBe('{"large":18446744073709551615}');
});
test('late public list after closing does not steal focus or survive reopening, and modal keys stay inside',async({page,soda})=>{
 await prepare(page,soda);await call(page,'holdPublic');const dialog=await openManager(page);await dialog.getByRole('button',{name:'操作を選ぶ 66666666',exact:true}).click();await expect.poll(()=>tape(page,'publicReads')).toHaveLength(1);await dialog.getByRole('button',{name:'閉じる',exact:true}).click();await expect(page.locator('#apps-opener')).toBeFocused();await openManager(page);await call(page,'releasePublic');await expect(dialog.getByLabel('引数（JSON object）')).toHaveCount(0);
 const before=await tape(page,'boundary');await dialog.getByRole('heading',{name:'アプリ/ビュー',exact:true}).focus();await page.keyboard.press('Shift+Tab');const last=dialog.getByRole('button').last();await expect(last).toBeFocused();await page.keyboard.press('Tab');await expect(dialog.getByRole('button',{name:'閉じる',exact:true})).toBeFocused();await dialog.dispatchEvent('paste');await dialog.dispatchEvent('wheel');expect(await tape(page,'boundary')).toEqual(before);
});
test('current source change discards an unsubmitted confirmation and invalid JSON never reaches the owner',async({page,soda})=>{
 await prepare(page,soda);const dialog=await openManager(page);await dialog.getByRole('button',{name:'アプリを開く: アプリ例',exact:true}).click();await call(page,'sourceChange');await expect(dialog.getByRole('button',{name:'確認した操作を実行',exact:true})).toHaveCount(0);await expect(dialog.getByRole('heading',{name:'アプリ/ビュー',exact:true})).toBeFocused();expect(await tape(page,'submitted')).toEqual([]);
 await dialog.getByRole('button',{name:'操作を選ぶ 66666666',exact:true}).click();await dialog.getByLabel('引数（JSON object）').fill('{"x":1,"x":2}');await dialog.getByRole('button',{name:'公開操作の実行を確認',exact:true}).click();await expect(dialog.getByText('引数は64KiB以内のJSON objectで指定してください。',{exact:true})).toBeVisible();await expect(dialog.getByRole('button',{name:'確認した操作を実行',exact:true})).toHaveCount(0);expect(await tape(page,'submitted')).toEqual([]);
});
test('narrow named dialog keeps confirmation and cancellation controls reachable',async({page,soda})=>{
 await page.setViewportSize({width:390,height:820});await prepare(page,soda);const dialog=await openManager(page);await dialog.getByRole('button',{name:'アプリを開く: アプリ例',exact:true}).click();await expect(dialog.getByRole('button',{name:'取消',exact:true})).toBeInViewport();await expect(dialog.getByRole('button',{name:'確認した操作を実行',exact:true})).toBeInViewport();expect(await dialog.evaluate(e=>e.scrollWidth<=e.clientWidth)).toBe(true);await dialog.getByRole('button',{name:'取消',exact:true}).click();expect(await tape(page,'submitted')).toEqual([]);
});
test('pending public list is cancelled on a current epoch change and gives a new selection instruction',async({page,soda})=>{
 await prepare(page,soda);await call(page,'holdPublic');const dialog=await openManager(page);await dialog.getByRole('button',{name:'操作を選ぶ 66666666',exact:true}).click();await expect(dialog.getByText('公開操作を取得しています。',{exact:true})).toBeVisible();await call(page,'advanceEpoch');await expect(dialog.getByText('現在の接続または対象が変わりました。選択内容を確認し直してください。',{exact:true})).toBeVisible();await expect(dialog.getByText('公開操作を取得しています。',{exact:true})).toHaveCount(0);await call(page,'releasePublic');await expect(dialog.getByLabel('引数（JSON object）')).toHaveCount(0);expect(await tape(page,'submitted')).toEqual([]);
});
