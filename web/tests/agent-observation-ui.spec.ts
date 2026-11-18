import {expect} from '@playwright/test';
import {copyFile,chmod} from 'node:fs/promises';
import {join} from 'node:path';
// Reuse only the existing fixture's isolated server/HOME/PATH/state/asset check.
// No work inspection/configuredWork helper is run by these tests.
import {test,projectChange} from './work-inspection-harness';
import {login,create,frames,state,status,tabTo} from './harness';
const dialog=(page:import('@playwright/test').Page)=>page.getByRole('dialog',{name:'担当情報',exact:true});
const opener=(page:import('@playwright/test').Page)=>page.getByRole('button',{name:'担当情報',exact:true});
test('actual served agent result is readonly inferred metadata and keeps the existing terminal',async({page,soda})=>{
 const calls:{body:unknown;grant:string|undefined}[]=[];page.on('request',r=>{if(r.url().endsWith('/api/v1/agents/observe'))calls.push({body:r.postDataJSON(),grant:r.headers()['soda-connection-id']});});
 const program=join(soda.project,'codex');await copyFile('/bin/cat',program);await chmod(program,0o700);await login(page,soda);await create(page,soda,program);
 await page.locator('.terminal-host').evaluate(e=>{(globalThis as any).__agentTerminal=e;});await opener(page).click();const d=dialog(page);await expect(d.getByRole('heading',{name:'担当情報',exact:true})).toBeFocused();
 const body=d.getByLabel('確認結果',{exact:true});await expect(body).toHaveValue(/種類: Codex/);await expect(body).toHaveValue(/状態: 不明/);await expect(body).toHaveValue(/操作・入力の許可を保証しません/);await expect(body).toHaveAttribute('readonly','');
 const doc=await state(page,soda),w=doc.snapshot.workspaces[0]!,p=w.tabs[0]!.panes[0]!;expect(calls).toEqual([{body:{workspace_id:w.id,pane_id:p.id,run_id:(await status(page,soda,p.id)).run_id},grant:undefined}]);
 expect(await page.locator('.terminal-host').evaluate(e=>(globalThis as any).__agentTerminal===e)).toBe(true);await expect(d.getByRole('heading')).toBeFocused();await d.getByRole('button',{name:'閉じる',exact:true}).click();await expect(opener(page)).toBeFocused();
});
test('native keyboard copy IME paste and wheel remain in the dialog without PTY input',async({page,context,soda})=>{
 const wire=frames(page);await login(page,soda);await create(page,soda,'/bin/cat');await page.keyboard.press('Control+Shift+M');await expect(page.locator('.create-workspace')).toBeFocused();for(let i=0;i<12&&!await opener(page).evaluate(e=>document.activeElement===e);i++)await page.keyboard.press('Shift+Tab');await expect(opener(page)).toBeFocused();await page.keyboard.press('Enter');const d=dialog(page),body=d.getByLabel('確認結果',{exact:true});await expect(body).toBeVisible();
 const before=wire.bytes().length;await page.keyboard.press('Tab');await expect(d.getByRole('button',{name:'閉じる',exact:true})).toBeFocused();await page.keyboard.press('Shift+Tab');await expect(body).toBeFocused();await page.keyboard.press('Tab');await expect(d.getByRole('button',{name:'閉じる',exact:true})).toBeFocused();
 await tabTo(page,body);await context.grantPermissions(['clipboard-read','clipboard-write']);const text=await body.inputValue();await body.press('ControlOrMeta+a');await body.press('ControlOrMeta+c');expect(await page.evaluate(()=>navigator.clipboard.readText())).toBe(text);
 await body.dispatchEvent('compositionstart',{data:'あ'});await body.dispatchEvent('keydown',{key:'Escape',code:'Escape',isComposing:true});await expect(d).toBeVisible();await page.keyboard.press('Escape');await expect(d).toBeVisible();await body.dispatchEvent('compositionend',{data:'あ'});await body.press('ControlOrMeta+v');await body.press('x');await body.hover();await page.mouse.wheel(0,120);await expect(body).toHaveValue(text);expect(wire.bytes().length).toBe(before);
 await page.keyboard.press('Escape');await expect(d).not.toBeVisible();await expect(opener(page)).toBeFocused();expect(wire.bytes().length).toBe(before);
});
test('actual stop closes the view and reopening a stopped terminal performs no observation',async({page,soda})=>{
 const wire=frames(page);let calls=0;page.on('request',r=>{if(r.url().endsWith('/api/v1/agents/observe'))calls++;});await login(page,soda);await create(page,soda,'/bin/cat');await opener(page).click();await expect(dialog(page).getByLabel('確認結果',{exact:true})).toBeVisible();
 const doc=await state(page,soda),p=doc.snapshot.workspaces[0]!.tabs[0]!.panes[0]!,run=(await status(page,soda,p.id)).run_id,connection=String(wire.received.find(f=>f.event==='welcome')!.connection_id);
 const stopped=await page.request.post(soda.url+`/api/v1/panes/${p.id}/stop`,{headers:{'Soda-Connection-Id':connection,'Soda-Run-Id':run!}});expect(stopped.status()).toBe(200);
 await expect(dialog(page)).not.toBeVisible();await expect(page.locator('.terminal-heading')).toContainText('終了');await expect(opener(page)).toBeFocused();const count=calls;
 await opener(page).click();await expect(dialog(page)).toContainText('端末は停止しています。観測は行いません。');await expect(dialog(page).getByLabel('確認結果',{exact:true})).toBeHidden();expect(calls).toBe(count);
});
test('five second expiry clears data without moving focus or polling',async({page,soda})=>{
 await page.clock.install();let calls=0;page.on('request',r=>{if(r.url().endsWith('/api/v1/agents/observe'))calls++;});await login(page,soda);await create(page,soda,'/bin/cat');await opener(page).click();const d=dialog(page);await expect(d.getByLabel('確認結果',{exact:true})).toBeVisible();const refresh=d.getByRole('button',{name:'更新',exact:true});await refresh.focus();const count=calls;
 await page.clock.fastForward(5001);await expect(d).toContainText('確認結果が古くなりました。');await expect(d.getByLabel('確認結果',{exact:true})).toHaveValue('');await expect(refresh).toBeFocused();expect(calls).toBe(count);await page.clock.fastForward(20000);expect(calls).toBe(count);
});
test('a missing opener restores a visible current header action',async({page,soda})=>{
 await login(page,soda);await create(page,soda,'/bin/cat');await opener(page).click();await expect(dialog(page).getByRole('heading')).toBeFocused();await opener(page).evaluate(e=>{(e as HTMLElement).style.display='none';});await dialog(page).getByRole('button',{name:'閉じる',exact:true}).click();await expect(dialog(page)).not.toBeVisible();await expect(page.locator('.app-header button:visible:enabled').first()).toBeFocused();
});

async function heldReply(page:import('@playwright/test').Page){
 let release!:()=>void,enter!:()=>void,finish!:()=>void,captured=false;
 const hold=new Promise<void>(r=>{release=r;}),started=new Promise<void>(r=>{enter=r;}),done=new Promise<void>(r=>{finish=r;});
 const pattern='**/api/v1/agents/observe';
 const handler=async(route:import('@playwright/test').Route)=>{if(captured){await route.continue();return;}captured=true;try{const response=await route.fetch();enter();await hold;try{await route.fulfill({response});}catch{/* cancelled actual browser read */}}finally{finish();}};
 await page.route(pattern,handler);return {started,release,async close(){release();await page.unroute(pattern,handler);if(captured)await done;}};
}
test('late actual reply after close never reopens or steals focus from another modal',async({page,soda})=>{
 await login(page,soda);await create(page,soda,'/bin/cat');const held=await heldReply(page);
 try{await opener(page).click();await held.started;const d=dialog(page);await expect(d.getByRole('heading')).toBeFocused();await expect(d.getByRole('button',{name:'更新',exact:true})).toHaveAttribute('aria-disabled','true');await d.getByRole('button',{name:'閉じる',exact:true}).click();await expect(d).not.toBeVisible();await page.getByRole('button',{name:'アプリ/ビュー',exact:true}).click();const other=page.getByRole('dialog',{name:'アプリ/ビュー',exact:true}),field=other.getByLabel('プロジェクトフォルダ（空欄で解除）',{exact:true});await field.focus();held.release();await held.close();await expect(d).not.toBeVisible();await expect(field).toBeFocused();}finally{await held.close();}
});
test('actual project publications close a delayed view without automatically observing again',async({page,soda})=>{
 const wire=frames(page);let calls=0;page.on('request',r=>{if(r.url().endsWith('/api/v1/agents/observe'))calls++;});await login(page,soda);await create(page,soda,'/bin/cat');const held=await heldReply(page);
 try{await opener(page).click();await held.started;const doc=await state(page,soda),w=doc.snapshot.workspaces[0]!,connection=String(wire.received.find(f=>f.event==='welcome')!.connection_id);await projectChange(page,soda,connection,w.id,soda.project);await expect(dialog(page)).not.toBeVisible();await expect(opener(page)).toBeFocused();await projectChange(page,soda,connection,w.id,null);held.release();await held.close();await expect(dialog(page)).not.toBeVisible();expect(calls).toBe(1);}finally{await held.close();}
});
test('actual websocket disconnect closes the modal and reconnect does not observe',async({page,soda})=>{
 let disconnect:(()=>void)|null=null;await page.routeWebSocket('**/api/v1/ws',socket=>{socket.connectToServer();if(!disconnect)disconnect=()=>socket.close({code:1001,reason:'private agent test reconnect'});});let calls=0;page.on('request',r=>{if(r.url().endsWith('/api/v1/agents/observe'))calls++;});await login(page,soda);await create(page,soda,'/bin/cat');await opener(page).click();await expect(dialog(page).getByLabel('確認結果',{exact:true})).toBeVisible();disconnect!();await expect(dialog(page)).not.toBeVisible();await expect(page.locator('.connection')).toHaveText('接続済み');expect(calls).toBe(1);
});
test('actual logout discards the delayed view and a new login does not revive it',async({page,soda})=>{
 await login(page,soda);await create(page,soda,'/bin/cat');const held=await heldReply(page);try{await opener(page).click();await held.started;expect((await page.request.post(soda.url+'/api/v1/logout')).status()).toBe(200);await expect(page.getByLabel('ログイントークン',{exact:true})).toBeVisible();held.release();await held.close();await expect(dialog(page)).not.toBeVisible();await page.getByLabel('ログイントークン',{exact:true}).fill(soda.token);await page.getByRole('button',{name:'ログイン',exact:true}).click();await expect(page.locator('.connection')).toHaveText('接続済み');await expect(dialog(page)).not.toBeVisible();}finally{await held.close();}
});

test('expiry preserves the focused result element while clearing its stale contents',async({page,soda})=>{
 await page.clock.install();let calls=0;page.on('request',r=>{if(r.url().endsWith('/api/v1/agents/observe'))calls++;});await login(page,soda);await create(page,soda,'/bin/cat');await opener(page).click();const d=dialog(page),body=d.getByLabel('確認結果',{exact:true});await expect(body).toBeVisible();await body.focus();await body.evaluate(e=>{(globalThis as any).__focusedAgentResult=e;});const count=calls;
 await page.clock.fastForward(5001);await expect(d).toContainText('確認結果が古くなりました。');await expect(body).toBeFocused();await expect(body).toHaveValue('');expect(await body.evaluate(e=>(globalThis as any).__focusedAgentResult===e)).toBe(true);expect(calls).toBe(count);await page.keyboard.press('Tab');await expect(d.getByRole('button',{name:'閉じる',exact:true})).toBeFocused();await page.keyboard.press('Escape');await expect(opener(page)).toBeFocused();
});
