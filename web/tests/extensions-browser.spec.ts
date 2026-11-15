import { expect,type Page } from '@playwright/test';
import { mkdir,writeFile } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { join } from 'node:path';
import { test,root,login,create,frames,tabTo,type Harness } from './harness';
function native(id='rust'){const program=process.env.SODA_TEST_EXTENSION_BIN;if(!program)throw Error('run scripts/smoke --web with its test native peer');return {id,execution:{kind:'native',program,args:['server']},description:'日本語の説明'.repeat(20)};}
async function configure(soda:Harness,entries:unknown[]){await writeFile(join(soda.directory,'state/extensions.json'),JSON.stringify({schema_version:1,extensions:entries}),{mode:0o600});}
async function reload(page:Page,soda:Harness){const result=await page.request.post(soda.url+'/api/v1/extensions/reload');expect(result.status()).toBe(200);}
const manager=(page:Page)=>page.getByRole('dialog',{name:'拡張機能',exact:true});
async function open(page:Page){await page.getByRole('button',{name:'拡張機能',exact:true}).click();await expect(manager(page)).toBeVisible();await expect(manager(page).getByRole('heading',{name:'拡張機能',exact:true})).toBeFocused();}
async function select(page:Page,id:string){await manager(page).getByRole('button').filter({has:page.getByText(id,{exact:true})}).click();await expect(manager(page).getByRole('heading',{name:'登録内容（全項目）'})).toBeVisible();}
async function confirm(page:Page,name:string){const d=manager(page);await d.getByRole('button',{name,exact:true}).click();await expect(d.getByRole('button',{name:'取消',exact:true})).toBeFocused();await d.getByRole('button',{name:'確認した内容で確定'}).click();}
async function succeeded(page:Page){await expect(manager(page).getByRole('region',{name:'変更結果'})).toContainText('succeeded');}

test('actual Rust and Node peers expose full current registration, logs and explicit saved controls',async({page,soda},info)=>{
 const node=execFileSync('node',['-p','process.execPath'],{encoding:'utf8'}).trim();
 await configure(soda,[native(),{id:'node',execution:{kind:'javascript',script:join(root,'fixtures/process/server-extension.mjs'),args:[],node}},{...native('configured-off'),enabled:false}]);
 await login(page,soda);await reload(page,soda);await open(page);
 await expect(manager(page).getByRole('button').filter({has:page.getByText('node',{exact:true})})).toContainText('running');
 await select(page,'rust');await expect(manager(page).locator('.extension-registration')).toContainText('日本語の説明'.repeat(20));
 await expect(manager(page).locator('.extension-registration')).toContainText('"allow"');await expect(manager(page).locator('.extension-registration')).toContainText('"cwd"');
 await manager(page).getByRole('button',{name:'ログを見る',exact:true}).click();await expect(manager(page).getByRole('region',{name:'拡張のログ'})).toContainText('verified');
 await confirm(page,'無効にする');await succeeded(page);await expect(manager(page).getByRole('button',{name:'有効にする',exact:true})).toBeVisible();
 await manager(page).getByRole('button',{name:'結果表示を閉じる'}).click();await confirm(page,'有効にする');await succeeded(page);
 await manager(page).getByRole('button',{name:'結果表示を閉じる'}).click();await confirm(page,'再起動');await expect(manager(page).getByRole('status')).toContainText('再起動を完了');
 await page.screenshot({path:info.outputPath('extension-details.png')});
 await manager(page).getByRole('button',{name:'一覧へ戻る'}).click();await select(page,'configured-off');await expect(manager(page).getByRole('button',{name:'無効にする',exact:true})).toBeDisabled();
 await manager(page).getByRole('button',{name:'拡張機能を閉じる'}).click();await expect(manager(page)).not.toBeVisible();await expect(page.getByRole('button',{name:'拡張機能',exact:true})).toBeFocused();
});

test('project decisions confirm the actual root and complete JSON, and enabling does not approve it',async({page,soda})=>{
 await mkdir(join(soda.project,'.git'));await writeFile(join(soda.project,'.git/HEAD'),'ref: refs/heads/main\n');await mkdir(join(soda.project,'.soda'),{mode:0o700});
 await writeFile(join(soda.project,'.soda/extensions.json'),JSON.stringify({schema_version:1,extensions:[{...native('project-peer'),allow:['script-html']}]}),{mode:0o600});
 await login(page,soda);await create(page,soda);await open(page);await select(page,'project-peer');await expect(manager(page).locator('.extension-details')).toContainText(soda.project);
 await confirm(page,'無効にする');await succeeded(page);await manager(page).getByRole('button',{name:'結果表示を閉じる'}).click();
 await confirm(page,'有効にする');await succeeded(page);await expect(manager(page).getByRole('button',{name:'承認',exact:true})).toBeVisible();await manager(page).getByRole('button',{name:'結果表示を閉じる'}).click();
 await manager(page).getByRole('button',{name:'承認',exact:true}).click();await expect(manager(page).locator('.extension-details')).toContainText(soda.project);await expect(manager(page).locator('.extension-registration')).toContainText('script-html');
 await manager(page).getByRole('button',{name:'取消',exact:true}).click();await expect(manager(page).getByRole('button',{name:'承認',exact:true})).toBeVisible();
 await confirm(page,'承認');await succeeded(page);await expect(manager(page).getByRole('button',{name:'承認',exact:true})).not.toBeVisible();await manager(page).getByRole('button',{name:'結果表示を閉じる'}).click();
 await confirm(page,'承認・拒否を取り消す');await succeeded(page);await expect(manager(page).getByRole('button',{name:'承認',exact:true})).toBeVisible();
});

test('modal traps keyboard, stops observations on close and stays within a 390px viewport',async({page,soda},info)=>{
 await configure(soda,[native()]);const wire=frames(page);await login(page,soda);await reload(page,soda);await create(page,soda);
 await page.setViewportSize({width:390,height:780});await open(page);await select(page,'rust');
 const before=wire.bytes().length;await manager(page).locator('.extension-registration').hover();await page.mouse.wheel(0,180);await page.keyboard.type('NO_PTY_INPUT');await page.keyboard.press('ArrowUp');await page.keyboard.press('PageDown');
 for(let i=0;i<20;i++){await page.keyboard.press('Tab');expect(await manager(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);}
 for(let i=0;i<20;i++){await page.keyboard.press('Shift+Tab');expect(await manager(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);}
 expect(wire.bytes().length).toBe(before);
 expect(await manager(page).evaluate(d=>d.getBoundingClientRect().left>=0&&d.getBoundingClientRect().right<=innerWidth)).toBe(true);
 expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
 await page.screenshot({path:info.outputPath('extension-390.png')});
 let reads=0;page.on('request',r=>{if(r.url().includes('/api/v1/extensions'))reads++;});
 await page.keyboard.press('Escape');await expect(manager(page)).not.toBeVisible();const closed=reads;
 // The observation interval is two seconds; this wait checks that none is scheduled after close.
 await page.waitForTimeout(2200);expect(reads).toBe(closed);await expect(page.getByRole('button',{name:'拡張機能',exact:true})).toBeFocused();
});

test('an accepted change survives close and reopen without replay or a late focus steal',async({page,soda})=>{
 await configure(soda,[native()]);await login(page,soda);await reload(page,soda);await open(page);await select(page,'rust');
 let held=false,release!:()=>void,changes=0;
 await page.route('**/api/v1/extensions/change',async route=>{changes++;const response=await route.fetch();held=true;await new Promise<void>(resolve=>{release=resolve;});await route.fulfill({response});});
 await confirm(page,'無効にする');await expect.poll(()=>held).toBe(true);
 const id=await manager(page).getByRole('region',{name:'変更結果'}).locator('dd').last().innerText();
 await manager(page).getByRole('button',{name:'拡張機能を閉じる'}).click();await open(page);await expect(manager(page).getByRole('region',{name:'変更結果'})).toContainText(id);
 await manager(page).getByRole('button',{name:'拡張機能を閉じる'}).focus();release();await succeeded(page);await expect(manager(page).getByRole('button',{name:'拡張機能を閉じる'})).toBeFocused();expect(changes).toBe(1);
});

test('closing an unsubmitted confirmation discards it while retaining no change request',async({page,soda})=>{
 await configure(soda,[native()]);await login(page,soda);await reload(page,soda);let changes=0;
 page.on('request',r=>{if(r.url().endsWith('/api/v1/extensions/change'))changes++;});
 await open(page);await select(page,'rust');await manager(page).getByRole('button',{name:'無効にする',exact:true}).click();await expect(manager(page).getByRole('button',{name:'確認した内容で確定'})).toBeVisible();
 await page.keyboard.press('Escape');await expect(manager(page)).not.toBeVisible();await open(page);
 await expect(manager(page).getByRole('button',{name:'確認した内容で確定'})).not.toBeVisible();await expect(manager(page).locator('.extension-list')).toBeVisible();expect(changes).toBe(0);
});

test('returning from details restores the same registration button',async({page,soda})=>{
 await configure(soda,[native()]);await login(page,soda);await reload(page,soda);await open(page);await select(page,'rust');
 await manager(page).getByRole('button',{name:'一覧へ戻る'}).click();await expect(manager(page).locator('[data-extension-key="user:rust"]')).toBeFocused();
});

test('periodic observation does not repeatedly fetch full registration JSON',async({page,soda})=>{
 await configure(soda,[native()]);await login(page,soda);await reload(page,soda);let reads=0,full=0;
 page.on('request',r=>{if(r.url().endsWith('/api/v1/extensions'))reads++;if(r.url().endsWith('/api/v1/extensions/candidate'))full++;});
 await open(page);await select(page,'rust');await expect.poll(()=>reads).toBeGreaterThanOrEqual(4);expect(full).toBe(1);
 await manager(page).getByRole('button',{name:'登録内容を更新',exact:true}).click();await expect.poll(()=>full).toBe(2);await expect(manager(page).locator('.extension-registration')).toContainText('"execution"');
});

test('a changed digest invalidates confirmation and removal falls back to the manager heading',async({page,soda})=>{
 await configure(soda,[native()]);await login(page,soda);await reload(page,soda);await open(page);await select(page,'rust');let changes=0;
 page.on('request',r=>{if(r.url().endsWith('/api/v1/extensions/change'))changes++;});
 await manager(page).getByRole('button',{name:'無効にする',exact:true}).click();await expect(manager(page).getByRole('button',{name:'確認した内容で確定'})).toBeVisible();
 await configure(soda,[{...native(),description:'更新された登録です'}]);await reload(page,soda);
 await expect(manager(page).getByRole('alert')).toContainText('登録内容が変わりました');await expect(manager(page).getByRole('button',{name:'確認した内容で確定'})).not.toBeVisible();expect(changes).toBe(0);
 await manager(page).getByRole('button',{name:'登録内容を更新'}).click();await expect(manager(page).locator('.extension-registration')).toContainText('更新された登録です');
 await manager(page).getByRole('button',{name:'登録内容を更新'}).focus();await configure(soda,[]);await reload(page,soda);
 await expect(manager(page)).toContainText('対象の登録がなくなりました');await expect(manager(page).getByRole('heading',{name:'拡張機能',exact:true})).toBeFocused();await expect(manager(page)).toContainText('拡張機能は登録されていません');expect(changes).toBe(0);
});

test('a renewed real connection reads a known accepted result after a lost HTTP reply without replay',async({page,soda})=>{
 const wire=frames(page);let current:import('@playwright/test').WebSocketRoute|null=null;
 await page.routeWebSocket('**/api/v1/ws',route=>{current=route;const server=route.connectToServer();route.onMessage(message=>server.send(message));server.onMessage(message=>route.send(message));});
 await configure(soda,[native()]);await login(page,soda);await reload(page,soda);await open(page);await select(page,'rust');
 let held=false,release!:()=>void,changes=0,reads=0;
 page.on('request',r=>{if(r.url().endsWith('/api/v1/extensions/operation'))reads++;});
 await page.route('**/api/v1/extensions/change',async route=>{changes++;await route.fetch();held=true;await new Promise<void>(resolve=>{release=resolve;});await route.fulfill({status:503,contentType:'application/json',body:'{}'});});
 await confirm(page,'無効にする');await expect.poll(()=>held).toBe(true);expect(await manager(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);const id=await manager(page).getByRole('region',{name:'変更結果'}).locator('dd').last().innerText();
 await manager(page).getByRole('button',{name:'拡張機能を閉じる'}).click();
 (current as import('@playwright/test').WebSocketRoute|null)?.close({code:1012,reason:'isolated connection renewal'});
 await expect.poll(()=>wire.received.filter(f=>f.event==='welcome').length).toBeGreaterThanOrEqual(2);await expect(page.locator('.connection')).toHaveText('接続済み');await open(page);
 release();await succeeded(page);await expect(manager(page).getByRole('region',{name:'変更結果'})).toContainText(id);expect(reads).toBeGreaterThan(0);expect(changes).toBe(1);
 const welcomes=wire.received.filter(f=>f.event==='welcome');expect(welcomes[0]!.connection_id).not.toBe(welcomes.at(-1)!.connection_id);
});

test('closing a pending registration read aborts it and ignores the late reply after reopen',async({page,soda})=>{
 await configure(soda,[native()]);await login(page,soda);await reload(page,soda);await open(page);
 let held=false,release!:()=>void,aborted=false;
 page.on('requestfailed',r=>{if(r.url().endsWith('/api/v1/extensions/candidate'))aborted=true;});
 await page.route('**/api/v1/extensions/candidate',async route=>{const response=await route.fetch();held=true;await new Promise<void>(resolve=>{release=resolve;});await route.fulfill({response}).catch(()=>{});});
 await manager(page).locator('[data-extension-key="user:rust"]').click();await expect.poll(()=>held).toBe(true);await manager(page).getByRole('button',{name:'拡張機能を閉じる'}).click();
 await open(page);release();await expect.poll(()=>aborted).toBe(true);await expect(manager(page).locator('.extension-list')).toBeVisible();await expect(manager(page).locator('.extension-registration')).not.toBeVisible();await expect(manager(page).getByRole('heading',{name:'拡張機能',exact:true})).toBeFocused();
});

test('session revocation clears private candidates and operation results from the UI',async({page,context,soda})=>{
 await configure(soda,[native()]);await login(page,soda);await reload(page,soda);await open(page);await select(page,'rust');await confirm(page,'無効にする');await succeeded(page);
 const id=await manager(page).getByRole('region',{name:'変更結果'}).locator('dd').last().innerText();
 const other=await context.newPage();await other.goto(soda.url);await expect(other.locator('.connection')).toHaveText('接続済み');await other.getByRole('button',{name:'ログアウト',exact:true}).click();
 await expect(page.getByLabel('ログイントークン')).toBeVisible();await expect(page.locator('body')).not.toContainText(id);await expect(page.getByLabel('ログイントークン')).toBeFocused();
 await page.getByLabel('ログイントークン').fill(soda.token);await page.getByRole('button',{name:'ログイン',exact:true}).click();await expect(page.locator('.connection')).toHaveText('接続済み');await open(page);
 await expect(manager(page).getByRole('region',{name:'変更結果'})).not.toBeVisible();await expect(manager(page).locator('.extension-registration')).not.toBeVisible();await other.close();
});

test('dismissing a completed result retains a keyboard focus inside the modal',async({page,soda})=>{
 await configure(soda,[native()]);await login(page,soda);await reload(page,soda);await open(page);await select(page,'rust');await confirm(page,'無効にする');await succeeded(page);
 await manager(page).getByRole('button',{name:'結果表示を閉じる'}).click();await expect(manager(page).getByRole('region',{name:'変更結果'})).not.toBeVisible();
 await expect(manager(page).getByRole('heading',{name:'拡張機能',exact:true})).toBeFocused();await page.keyboard.press('Tab');expect(await manager(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);
});

test('keyboard alone selects, reads logs, cancels, confirms and returns without leaking PTY input',async({page,soda})=>{
 await configure(soda,[native()]);const wire=frames(page);await login(page,soda);await reload(page,soda);await create(page,soda);const before=wire.bytes().length;
 const entry=page.getByRole('button',{name:'拡張機能',exact:true});await entry.focus();await page.keyboard.press('Enter');await expect(manager(page).getByRole('heading',{name:'拡張機能',exact:true})).toBeFocused();
 await tabTo(page,manager(page).locator('[data-extension-key="user:rust"]'));await page.keyboard.press('Space');await expect(manager(page).locator('.extension-registration')).toBeVisible();
 await tabTo(page,manager(page).getByRole('button',{name:'ログを見る',exact:true}));await page.keyboard.press('Enter');await expect(manager(page).getByRole('region',{name:'拡張のログ'})).toContainText('verified');
 const disable=manager(page).getByRole('button',{name:'無効にする',exact:true});await tabTo(page,disable);await page.keyboard.press('Space');await expect(manager(page).getByRole('button',{name:'取消',exact:true})).toBeFocused();await page.keyboard.press('Enter');await expect(disable).toBeFocused();
 await page.keyboard.press('Enter');await expect(manager(page).getByRole('button',{name:'取消',exact:true})).toBeFocused();await page.keyboard.press('Tab');await expect(manager(page).getByRole('button',{name:'確認した内容で確定'})).toBeFocused();await page.keyboard.press('Space');await succeeded(page);
 expect(wire.bytes().length).toBe(before);await page.keyboard.press('Escape');await expect(entry).toBeFocused();
});
