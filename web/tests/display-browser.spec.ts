// Real SDK programs -> native services/grants/raw body -> served Vue -> actual opaque author.
// No fake Client, success stub, test route, fixed authorization, or artificial frame-ready.
import {expect,type Locator,type Page} from '@playwright/test';
import {execFileSync} from 'node:child_process';
import {writeFile} from 'node:fs/promises';
import {isAbsolute,join} from 'node:path';
import {submitPolicy} from './display-policy';
import {test,root,login,create,input,command,frames,type Harness} from './harness';
const settings=(page:Page)=>page.getByRole('dialog',{name:'表示設定',exact:true});
async function policy(page:Page,enabled:boolean,wire:ReturnType<typeof frames>){
 await page.getByRole('button',{name:'表示設定',exact:true}).click();await expect(settings(page).getByRole('checkbox')).toBeVisible();
 const before=wire.bytes().length;await settings(page).getByRole('heading',{name:'表示設定',exact:true}).focus();await page.keyboard.type('NO_PTY_INPUT');await settings(page).hover();await page.mouse.wheel(0,160);expect(wire.bytes().length).toBe(before);
 await settings(page).getByRole('checkbox').setChecked(enabled);await settings(page).getByRole('button',{name:'確認へ進む'}).click();await submitPolicy(settings(page),enabled);
 await settings(page).getByRole('button',{name:'閉じる',exact:true}).click();await expect(settings(page)).not.toBeVisible();
}
async function configure(page:Page,soda:Harness,kind:'Rust'|'Node',allow=true){
 const node=process.env.SODA_TEST_NODE??execFileSync('node',['-p','process.execPath'],{encoding:'utf8'}).trim();
 const program=process.env.SODA_TEST_DISPLAY_BIN;
 if(kind==='Rust'&&(!program||!isAbsolute(program)))throw Error('run scripts/smoke --web with the current display example');
 const execution=kind==='Rust'?{kind:'native',program,args:[]}:{kind:'javascript',script:join(root,'packages/extension-sdk/examples/display.mjs'),args:[],node};
 await writeFile(join(soda.directory,'state/extensions.json'),JSON.stringify({schema_version:1,extensions:[{id:`${kind.toLowerCase()}-display`,execution,allow:allow?['script-html']:[]}]}),{mode:0o600});
 await login(page,soda);expect((await page.request.post(soda.url+'/api/v1/extensions/reload')).status()).toBe(200);await create(page,soda);
}
async function engage(panel:Locator){await panel.locator('.display-frame-shell').scrollIntoViewIfNeeded();await expect(panel.getByRole('button',{name:'操作を始める',exact:true})).toBeEnabled();await panel.getByRole('button',{name:'操作を始める',exact:true}).click();}
for(const kind of ['Rust','Node'] as const)test(`actual ${kind} SDK drives current static/script Vue, exact integers, reconnect, policy and closure`,async({page,soda})=>{
 test.setTimeout(60000);if(kind==='Node')await page.setViewportSize({width:390,height:900});
 const wire=frames(page);await configure(page,soda,kind);
 const panel=page.getByRole('region',{name:`${kind} SDK status`,exact:true}),script=page.getByRole('region',{name:`${kind} SDK script`,exact:true});
 await expect(panel.frameLocator('iframe').getByText(`${kind} SDK count 0`,{exact:true})).toBeVisible();
 await expect.poll(()=>wire.received.some(event=>event.event==='displays_changed'&&(event.displays as any[]).some(item=>item.name==='sdk-panel'&&item.dock==='left')&&(event.displays as any[]).some(item=>item.name==='sdk-band'&&item.edge==='bottom'))).toBe(true);await expect(panel.locator('.display-owner')).toContainText(`${kind.toLowerCase()}-display · 全体`);await expect(input(page)).toBeFocused();
 await command(page,'printf "SODA_DISPLAY_BEFORE\\n"','SODA_DISPLAY_BEFORE');const before=wire.bytes().length;expect(before).toBeGreaterThan(0);
 await panel.frameLocator('iframe').getByRole('button',{name:'増やす',exact:true}).click();await expect(panel.frameLocator('iframe').getByText(`${kind} SDK count 1`,{exact:true})).toBeVisible();
 await panel.frameLocator('iframe').getByRole('button',{name:'スクリプトを開く',exact:true}).click();
 // Visible author feedback proves the actual SDK handled the forbidden attempt.
 await expect(panel.frameLocator('iframe').getByText('スクリプト表示は許可されていません')).toBeVisible();await expect(script).toHaveCount(0);
 await policy(page,true,wire);await panel.frameLocator('iframe').getByRole('button',{name:'スクリプトを開く',exact:true}).click();
 if(kind==='Node')await page.locator('.display-tray').getByRole('button',{name:`${kind} SDK script`,exact:true}).click();
 await expect(script.frameLocator('iframe').locator('#data')).toHaveText('1 / 18446744073709551615 / bigint');const firstId=await script.getAttribute('data-display-id');expect(firstId).toBeTruthy();
 await engage(script);await script.frameLocator('iframe').getByRole('textbox',{name:'Script input'}).click();await page.keyboard.type('editor-text');await expect(script.frameLocator('iframe').getByRole('textbox')).toHaveValue('editor-text');
 await script.locator('iframe').evaluate(element=>{(window as unknown as {sdkFrame:Element}).sdkFrame=element;});
 await script.frameLocator('iframe').getByRole('button',{name:'更新を要求'}).click();await expect(script.frameLocator('iframe').locator('#data')).toHaveText('2 / 18446744073709551615 / bigint');
 expect(await script.locator('iframe').evaluate(element=>element===(window as unknown as {sdkFrame:Element}).sdkFrame)).toBe(true);await expect(script.frameLocator('iframe').getByRole('textbox')).toHaveValue('editor-text');expect(wire.bytes().length).toBe(before);
 await page.getByRole('button',{name:'再接続',exact:true}).click();await expect(page.locator('.connection')).toHaveText('接続済み');await expect(script.frameLocator('iframe').locator('#data')).toHaveText('2 / 18446744073709551615 / bigint');expect(await script.getAttribute('data-display-id')).toBe(firstId);
 await policy(page,false,wire);await expect(script).toHaveCount(0);await expect(panel).toBeVisible();
 await policy(page,true,wire);await expect(script).toHaveCount(0); // Enabling does not recreate a closed face.
 await panel.frameLocator('iframe').getByRole('button',{name:'スクリプトを開く',exact:true}).click();if(kind==='Node')await page.locator('.display-tray').getByRole('button',{name:`${kind} SDK script`,exact:true}).click();await expect(script.frameLocator('iframe').locator('#data')).toHaveText('2 / 18446744073709551615 / bigint');expect(await script.getAttribute('data-display-id')).not.toBe(firstId);
 if(kind==='Node')await page.locator('.display-tray').getByRole('button',{name:`${kind} SDK status`,exact:true}).click();
 await panel.frameLocator('iframe').getByRole('button',{name:'すべて閉じる',exact:true}).click();await expect(page.locator('.display-surface')).toHaveCount(0);expect(wire.bytes().length).toBe(before);
 await input(page).click();await command(page,'printf "SODA_DISPLAY_AFTER\\n"','SODA_DISPLAY_AFTER');
});
test('global script policy never substitutes for the actual extension allow',async({page,soda})=>{
 const wire=frames(page);await configure(page,soda,'Node',false);await policy(page,true,wire);const panel=page.getByRole('region',{name:'Node SDK status',exact:true});await panel.frameLocator('iframe').getByRole('button',{name:'スクリプトを開く',exact:true}).click();await expect(panel.frameLocator('iframe').getByText('スクリプト表示は許可されていません')).toBeVisible();await expect(page.getByRole('region',{name:'Node SDK script',exact:true})).toHaveCount(0);
});
