import {expect, type Page} from '@playwright/test';
import {test} from './work-inspection-harness';
import {activePane,create,frames,input,login,output,state,status,tabTo,type Harness} from './harness';

const dialog=(p:Page)=>p.getByRole('dialog',{name:'別のタブへ移す',exact:true});
const button=(p:Page,name:string)=>dialog(p).getByRole('button',{name,exact:true});
const opener=(p:Page)=>p.locator('[data-transfer-opener]');
async function open(p:Page){await expect(opener(p)).toBeEnabled();await opener(p).click();await expect(dialog(p).getByRole('heading')).toBeFocused();await expect(dialog(p).getByLabel('移動先')).toBeVisible();}
async function choose(p:Page,workspace:string,kind:'existing'|'new',tab?:string,keyboard=false){
 const select=dialog(p).getByLabel('移動先');
 const option=select.locator(`optgroup[label*='${workspace}']`).locator('option').filter({hasText:kind==='new'?'新しいタブ':tab!});
 await expect(option).toHaveCount(1);const value=(await option.getAttribute('value'))!;
 if(keyboard){await tabTo(p,select);await p.keyboard.press('Home');const count=await select.locator('option').count();for(let i=0;i<count && await select.inputValue()!==value;i++)await p.keyboard.press('ArrowDown');await expect(select).toHaveValue(value);}else await select.selectOption(value);
 await tabTo(p,button(p,'確認へ'));await p.keyboard.press('Enter');await expect(button(p,'移す')).toBeVisible();await expect(button(p,'戻る')).toBeFocused();
}
async function targetTab(p:Page,s:Harness,workspace:string){const response=await p.request.post(s.url+'/api/v1/workspace-operations',{data:{op:'add_tab',workspace_id:workspace,cwd:s.project,shell:'/bin/cat'}});expect(response.status()).toBe(200);const result=await response.json();await expect(p.locator(`#tab-${result.tab_id}`)).toBeVisible();return result.tab_id as string;}
async function painted(p:Page,marker:string){await expect(input(p)).toBeFocused();await input(p).pressSequentially(marker);await input(p).press('Enter');await expect(output(p)).toContainText(marker);}

// Browser DOM and browser WS/HTTP traffic establish the user-visible result;
// state and status only establish actual ownership, persistence and run identity.
test('keyboard cancellation, isolated input and existing tab transfer',async({page,context,soda})=>{
 test.setTimeout(90_000);const wire=frames(page);await login(page,soda);await create(page,soda,'/bin/cat');await painted(page,'BEFORE_TRANSFER');
 const ws=(await state(page,soda)).snapshot.workspaces[0]!,source=ws.tabs[0]!.panes[0]!,run=(await status(page,soda,source.id)).run_id;expect(run).toBeTruthy();const target=await targetTab(page,soda,ws.id);
 const ops:string[]=[];page.on('request',r=>{if(r.url().endsWith('/api/v1/terminal/move-pane'))ops.push(r.postDataJSON().op);});
 await input(page).press('Control+Shift+M');await tabTo(page,opener(page));await page.keyboard.press('Enter');await expect(dialog(page).getByLabel('移動先')).toBeVisible();
 const bytes=wire.bytes().length;await context.grantPermissions(['clipboard-read','clipboard-write']);await page.evaluate(()=>navigator.clipboard.writeText('BACKGROUND_PASTE'));await page.keyboard.press('ControlOrMeta+v');await dialog(page).hover();await page.mouse.wheel(0,120);
 const ime=await dialog(page).getByLabel('移動先').evaluate(el=>{el.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));const enter=new KeyboardEvent('keydown',{key:'Enter',isComposing:true,bubbles:true,cancelable:true}),escape=new KeyboardEvent('keydown',{key:'Escape',isComposing:true,bubbles:true,cancelable:true});el.dispatchEvent(enter);el.dispatchEvent(escape);el.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));return [enter.defaultPrevented,escape.defaultPrevented];});expect(ime).toEqual([true,true]);await expect(dialog(page)).toBeVisible();expect(wire.bytes().length).toBe(bytes);
 await choose(page,ws.id,'existing',target,true);await expect(dialog(page)).toContainText('元のタブを閉じます');await tabTo(page,button(page,'取り消し'));await page.keyboard.press('Enter');await expect(dialog(page)).not.toBeVisible();expect(ops.filter(x=>x==='apply')).toHaveLength(0);
 await tabTo(page,opener(page));await page.keyboard.press('Enter');await expect(dialog(page).getByLabel('移動先')).toBeVisible();await choose(page,ws.id,'existing',target,true);await tabTo(page,button(page,'移す'));await page.keyboard.press('Enter');await expect(dialog(page)).not.toBeVisible();await expect(activePane(page)).toHaveAttribute('data-pane-id',source.id);await painted(page,'AFTER_TRANSFER');
 const current=await state(page,soda);expect(current.snapshot.workspaces[0]!.tabs.find(t=>t.id===target)!.panes.some(p=>p.id===source.id)).toBe(true);expect(current.snapshot.workspaces[0]!.tabs.some(t=>t.id===ws.tabs[0]!.id)).toBe(false);expect((await status(page,soda,source.id)).run_id).toBe(run);expect(ops.filter(x=>x==='apply')).toHaveLength(1);expect(wire.sent.some(f=>f.method==='pane_input'&&(f.params as {pane_id:string;run_id:string}).pane_id===source.id&&(f.params as {run_id:string}).run_id===run)).toBe(true);
});

test('new tab in same directory closes source workspace and persists on restart',async({page,soda})=>{
 test.setTimeout(90_000);await login(page,soda);await create(page,soda,'/bin/cat');await painted(page,'BEFORE_NEW_TAB');const source=(await state(page,soda)).snapshot.workspaces[0]!,pane=source.tabs[0]!.panes[0]!,run=(await status(page,soda,pane.id)).run_id;
 const res=await page.request.post(soda.url+'/api/v1/workspaces',{data:{cwd:soda.project,shell:'/bin/cat'}});expect(res.status()).toBe(201);const dest=await res.json();await expect(page.locator('.workspace-list button').filter({hasText:dest.pane_id.slice(0,8)})).toBeVisible();
 await open(page);await choose(page,dest.workspace_id,'new');await expect(dialog(page)).toContainText('元のワークスペースも閉じます');await button(page,'移す').click();await expect(dialog(page)).not.toBeVisible();await expect(activePane(page)).toHaveAttribute('data-pane-id',pane.id);await painted(page,'NEW_TAB_OUTPUT');
 const moved=await state(page,soda);expect(moved.snapshot.workspaces.some(w=>w.id===source.id)).toBe(false);const destination=moved.snapshot.workspaces.find(w=>w.id===dest.workspace_id)!;const tab=destination.tabs.find(t=>t.panes.some(p=>p.id===pane.id))!;expect(tab.id).not.toBe(dest.tab_id);expect((await status(page,soda,pane.id)).run_id).toBe(run);
 await soda.stop();await soda.start();await page.goto(soda.url);await expect(page.locator('.connection')).toHaveText('接続済み');const restored=await state(page,soda);expect(restored.snapshot.workspaces.find(w=>w.id===dest.workspace_id)!.tabs.find(t=>t.id===tab.id)!.panes.some(p=>p.id===pane.id)).toBe(true);await expect(page.locator(`#tab-${tab.id}`)).toBeVisible();
});

test('lost apply response is verified after physical reconnect without retry',async({page,soda})=>{
 test.setTimeout(90_000);const wire=frames(page);let disconnect:(()=>void)|undefined;await page.routeWebSocket('**/api/v1/ws',route=>{const server=route.connectToServer();disconnect=()=>{void route.close({code:1001});};route.onMessage(m=>server.send(m));server.onMessage(m=>route.send(m));});
 await login(page,soda);await create(page,soda,'/bin/cat');await painted(page,'BEFORE_UNKNOWN');const ws=(await state(page,soda)).snapshot.workspaces[0]!,pane=ws.tabs[0]!.panes[0]!,run=(await status(page,soda,pane.id)).run_id,target=await targetTab(page,soda,ws.id);let applies=0,verifies=0;
 await page.route('**/api/v1/terminal/move-pane',async route=>{const body=route.request().postDataJSON();if(body.op==='apply'){applies++;const response=await route.fetch();expect(response.status()).toBe(200);await route.abort('failed');}else{if(body.op==='verify')verifies++;await route.continue();}});
 await open(page);await choose(page,ws.id,'existing',target);await button(page,'移す').click();await expect(dialog(page)).toContainText('自動で再送しません');await button(page,'閉じる').click();const welcomes=wire.received.filter(f=>f.event==='welcome').length;disconnect!();await expect.poll(()=>wire.received.filter(f=>f.event==='welcome').length).toBeGreaterThan(welcomes);await expect(page.locator('.connection')).toHaveText('接続済み');await opener(page).click();await expect(dialog(page)).toContainText('自動で再送しません');await button(page,'結果を確認').click();await expect(dialog(page).getByRole('status')).toHaveText('移動を確認しました。');expect(applies).toBe(1);expect(verifies).toBe(1);await button(page,'閉じる').click();await expect(activePane(page)).toHaveAttribute('data-pane-id',pane.id);expect((await status(page,soda,pane.id)).run_id).toBe(run);
 // Hold an actual Begin reply after the server has answered. Closing the form
 // and selecting another tab must keep that selection when the reply arrives.
 await page.unroute('**/api/v1/terminal/move-pane');const other=await targetTab(page,soda,ws.id);
 async function holdBegin(){let release!:()=>void,entered!:()=>void;const gate=new Promise<void>(yes=>{release=yes;}),started=new Promise<void>(yes=>{entered=yes;});const handler=async(route:import('@playwright/test').Route)=>{if(route.request().postDataJSON().op!=='begin'){await route.continue();return;}const response=await route.fetch();entered();await gate;try{await route.fulfill({response});}catch{/* navigation or logout can cancel the request */}};await page.route('**/api/v1/terminal/move-pane',handler);return {started,release,close:()=>page.unroute('**/api/v1/terminal/move-pane',handler)};}
 const late=await holdBegin();await opener(page).click();await late.started;await button(page,'取り消し').click();await page.locator(`#tab-${other}`).click();await expect(page.locator(`#tab-${other}`)).toHaveAttribute('aria-selected','true');late.release();await late.close();await expect(dialog(page)).not.toBeVisible();await expect(page.locator(`#tab-${other}`)).toHaveAttribute('aria-selected','true');await expect(page.locator('.terminal-host')).toHaveAttribute('aria-busy','false');
 const auth=await holdBegin();await opener(page).click();await auth.started;expect((await page.request.post(soda.url+'/api/v1/logout')).status()).toBe(200);await expect(page.getByLabel('ログイントークン')).toBeVisible();auth.release();await auth.close();await page.getByLabel('ログイントークン').fill(soda.token);await page.getByRole('button',{name:'ログイン',exact:true}).click();await expect(page.locator('.connection')).toHaveText('接続済み');await expect(dialog(page)).not.toBeVisible();expect(applies).toBe(1);
});
