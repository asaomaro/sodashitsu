import {expect, type Page} from '@playwright/test';
import {chmod, copyFile, mkdir, symlink, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {test} from './work-inspection-harness';
import {activePane, create, frames, input, login, output, state, status, tabTo, type Harness} from './harness';

const graph=(p:Page)=>p.getByRole('dialog',{name:'連携グラフ',exact:true});
const form=(p:Page)=>p.getByRole('dialog',{name:/^(ペインを追加|追加内容の確認|追加の結果)$/});
const button=(p:Page,name:string)=>form(p).getByRole('button',{name,exact:true});
const sent=(wire:ReturnType<typeof frames>,method:string)=>wire.sent.filter(x=>x.method===method);
async function privateEngines(soda:Harness) {
  const bin=join(soda.directory,'bin'); await mkdir(bin);
  await copyFile('/bin/cat',join(bin,'qwen')); await chmod(join(bin,'qwen'),0o700);
  await writeFile(join(bin,'codex'),`#!${join(soda.directory,'engine-interpreter')}\nprintf 'GRAPH_ENGINE_STARTED\\n'\nexec /bin/cat\n`,{mode:0o700});
  const env={HOME:join(soda.directory,'home'),CODEX_HOME:join(soda.directory,'codex'),CLAUDE_CONFIG_DIR:join(soda.directory,'claude'),PATH:`${bin}:/usr/bin:/bin`,LANG:'C.UTF-8',TMPDIR:soda.directory,XDG_CONFIG_HOME:join(soda.directory,'config'),XDG_DATA_HOME:join(soda.directory,'data'),XDG_CACHE_HOME:join(soda.directory,'cache'),XDG_STATE_HOME:join(soda.directory,'xdg-state')};
  await soda.stop(); await soda.start(env); return env;
}
async function open(p:Page) {await p.getByRole('button',{name:'連携グラフ',exact:true}).click();await graph(p).getByRole('button',{name:'ペインを追加',exact:true}).click();await expect(form(p).getByLabel('ワークスペース')).toBeFocused();}
async function review(p:Page) {await button(p,'内容を確認').click();await expect(form(p).getByRole('heading',{name:'追加内容の確認'})).toBeFocused();}
async function submit(p:Page) {await button(p,'追加する').click();await expect(form(p).getByRole('heading',{name:'追加の結果'})).toBeFocused();}

// Success and visibility assertions are from the served DOM and browser frames;
// HTTP state/status below only establish or inspect actual persisted server state.
test('target, cancellation, names, supervisor, reconnect and saved pane',async({page,context,soda})=>{
 test.setTimeout(90_000);const env=await privateEngines(soda);const wire=frames(page);
 let disconnect:(()=>void)|undefined;
 await page.routeWebSocket('**/api/v1/ws',route=>{const server=route.connectToServer();disconnect=()=>{void route.close({code:1001});};route.onMessage(m=>server.send(m));server.onMessage(m=>route.send(m));});
 await login(page,soda);await create(page,soda,'/bin/cat');
 const workspace=(await state(page,soda)).snapshot.workspaces[0]!;const source=workspace.tabs[0]!.panes[0]!;
 const response=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:{op:'add_tab',workspace_id:workspace.id,cwd:soda.project,shell:'/bin/cat'}});expect(response.status()).toBe(200);const target=await response.json();
 await expect(page.locator(`#tab-${target.tab_id}`)).toBeVisible();await open(page);
 const initialOptions=sent(wire,'graph_pane_options').length;
 await form(page).getByRole('combobox',{name:/^タブ/}).selectOption(target.tab_id);
 await expect.poll(()=>sent(wire,'graph_pane_options').length).toBeGreaterThan(initialOptions);
 await expect(form(page).getByLabel('種類')).toBeEnabled();
 await form(page).getByLabel('種類').selectOption('qwen');await form(page).getByLabel('ペイン表示名').fill('EXPLICIT_PANE');
 await form(page).getByLabel(/担当名/).fill('worker');await form(page).getByLabel('監督役').selectOption(source.id);
 const before=wire.bytes().length, mutations=sent(wire,'graph_pane_add').length;
 await context.grantPermissions(['clipboard-read','clipboard-write']);await page.evaluate(()=>navigator.clipboard.writeText('paste_guard'));
 await form(page).getByLabel('ペイン表示名').focus();await page.keyboard.press('ControlOrMeta+v');await form(page).hover();await page.mouse.wheel(0,120);
 // CompositionEvent simulation checks the browser event boundary; it does not claim an installed OS IME.
 const ime=await form(page).getByLabel('ペイン表示名').evaluate(el=>{el.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));const enter=new KeyboardEvent('keydown',{key:'Enter',isComposing:true,bubbles:true,cancelable:true});const escape=new KeyboardEvent('keydown',{key:'Escape',isComposing:true,bubbles:true,cancelable:true});el.dispatchEvent(enter);el.dispatchEvent(escape);el.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true}));return {enter:enter.defaultPrevented,escape:escape.defaultPrevented};});
 expect(ime).toEqual({enter:false,escape:true});
 await expect(form(page).getByLabel('ペイン表示名')).toBeVisible();expect(wire.bytes().length).toBe(before);
 await form(page).getByLabel('ペイン表示名').fill('EXPLICIT_PANE');await tabTo(page,button(page,'内容を確認'));await page.keyboard.press('Shift+Tab');await expect(form(page).getByLabel('監督役')).toBeFocused();await page.keyboard.press('Tab');await page.keyboard.press('Space');await expect(form(page).getByRole('heading',{name:'追加内容の確認'})).toBeFocused();await tabTo(page,button(page,'取消'));await page.keyboard.press('Enter');
 expect(sent(wire,'graph_pane_add')).toHaveLength(mutations);await expect(graph(page).getByRole('button',{name:'ペインを追加',exact:true})).toBeFocused();
 await graph(page).getByRole('button',{name:'ペインを追加',exact:true}).click();await form(page).getByRole('combobox',{name:/^タブ/}).selectOption(target.tab_id);await expect(form(page).getByLabel('種類')).toBeEnabled();
 await form(page).getByLabel('種類').selectOption('qwen');await form(page).getByLabel('ペイン表示名').fill('EXPLICIT_PANE');await form(page).getByLabel(/担当名/).fill('worker');await form(page).getByLabel('監督役').selectOption(source.id);await review(page);
 await expect(form(page)).toContainText(target.tab_id.slice(0,8));await expect(form(page)).toContainText('担当名: worker');await submit(page);
 await expect(form(page)).toContainText('起動: OS 起動済み');await expect(form(page)).toContainText('監督線: 設定済み');await expect(form(page)).toContainText('担当名: 確定: worker',{timeout:15000});
 expect(sent(wire,'graph_pane_add')).toHaveLength(mutations+1);const request=sent(wire,'graph_pane_add').at(-1)!.params as Record<string,unknown>;expect(request).toMatchObject({workspace_id:workspace.id,tab_id:target.tab_id,kind:'qwen',agent_name:'worker',supervisor:source.id});
 const doc=await state(page,soda), tab=doc.snapshot.workspaces[0]!.tabs.find(t=>t.id===target.tab_id)!;const child=tab.panes.find(p=>p.label==='EXPLICIT_PANE')!;expect(child).toBeTruthy();const run=(await status(page,soda,child.id)).run_id;expect(run).toBeTruthy();
 await button(page,'閉じる').click();await graph(page).getByRole('button',{name:'追加の結果',exact:true}).click();await expect(form(page)).toContainText('担当名: 確定: worker');
 await button(page,'閉じる').click();await graph(page).getByRole('button',{name:'閉じる',exact:true}).click();const welcomes=wire.received.filter(f=>f.event==='welcome').length;disconnect!();await expect.poll(()=>wire.received.filter(f=>f.event==='welcome').length).toBeGreaterThan(welcomes);await expect(page.locator('.connection')).toHaveText('接続済み');
 await page.getByRole('button',{name:'連携グラフ',exact:true}).click();await graph(page).getByRole('button',{name:'追加の結果',exact:true}).click();await expect(form(page)).toContainText('起動: OS 起動済み');expect(sent(wire,'graph_pane_add')).toHaveLength(mutations+1);
 await button(page,'端末を開く').click();await expect(activePane(page)).toHaveAttribute('data-pane-id',child.id);await expect(input(page)).toBeFocused();const inputStart=wire.sent.length;await input(page).pressSequentially('GRAPH_PANE_OUTPUT');await input(page).press('Enter');await expect.poll(()=>wire.sent.slice(inputStart).some(frame=>frame.method==='pane_input' && (frame.params as Record<string,unknown>)?.pane_id===child.id && (frame.params as Record<string,unknown>)?.run_id===run)).toBe(true);await expect(output(page)).toContainText('GRAPH_PANE_OUTPUT');
 await page.getByRole('button',{name:'連携グラフ',exact:true}).click();await graph(page).getByRole('button',{name:'追加の結果',exact:true}).click();await button(page,'新しい追加').click();await expect(form(page).getByLabel('ペイン表示名')).toHaveValue('');await button(page,'取消').click();expect(sent(wire,'graph_pane_add')).toHaveLength(mutations+1);
 await soda.stop();await soda.start(env);await page.goto(soda.url);await expect(page.locator('.connection')).toHaveText('接続済み');const restored=await state(page,soda);expect(restored.snapshot.workspaces[0]!.tabs.find(t=>t.id===target.tab_id)!.panes.filter(p=>p.id===child.id)).toHaveLength(1);expect((await status(page,soda,child.id)).run_id).not.toBe(run);
});

test('definite failed start continues once in the same pane',async({page,soda})=>{
 test.setTimeout(60_000);await privateEngines(soda);const wire=frames(page);await login(page,soda);await create(page,soda,'/bin/cat');await open(page);
 await expect(form(page).getByLabel('種類')).toBeEnabled();await form(page).getByLabel('種類').selectOption('codex');await form(page).getByLabel('ペイン表示名').fill('RETRY_PANE');await review(page);await submit(page);
 await expect(form(page)).toContainText('起動: 起動に失敗しました');await expect(button(page,'起動を続ける')).toBeVisible({timeout:15000});
 const first=(await state(page,soda)).snapshot.workspaces[0]!.tabs.flatMap(t=>t.panes).filter(p=>p.label==='RETRY_PANE');expect(first).toHaveLength(1);expect((await status(page,soda,first[0]!.id)).run_id).toBeNull();
 await symlink('/bin/sh',join(soda.directory,'engine-interpreter'));await button(page,'起動を続ける').click();await expect(form(page)).toContainText('起動: OS 起動済み');expect(sent(wire,'graph_pane_continue')).toHaveLength(1);expect(sent(wire,'graph_pane_add')).toHaveLength(1);
 const after=(await state(page,soda)).snapshot.workspaces[0]!.tabs.flatMap(t=>t.panes).filter(p=>p.label==='RETRY_PANE');expect(after.map(p=>p.id)).toEqual([first[0]!.id]);await expect.poll(async()=>{const current=await status(page,soda,first[0]!.id);return current.status==='running' && !!current.run_id;}).toBe(true);await button(page,'端末を開く').click();await expect(activePane(page)).toHaveAttribute('data-pane-id',first[0]!.id);await expect(output(page)).toContainText('GRAPH_ENGINE_STARTED');
});

test('automatic names remain distinct and a conflicting explicit name is rejected',async({page,soda})=>{
 test.setTimeout(90_000);await privateEngines(soda);const wire=frames(page);await login(page,soda);await create(page,soda,'/bin/cat');await open(page);
 const fill=async(label:string,name:string)=>{await expect(form(page).getByLabel('種類')).toBeEnabled();await form(page).getByLabel('種類').selectOption('qwen');await form(page).getByLabel('ペイン表示名').fill(label);await form(page).getByLabel(/担当名/).fill(name);await review(page);await submit(page);};
 await fill('AUTO_ONE','');await expect(form(page)).toContainText('担当名: 確定: qwen-1',{timeout:15000});await button(page,'新しい追加').click();
 await fill('AUTO_TWO','');await expect(form(page)).toContainText('担当名: 確定: qwen-2',{timeout:15000});await button(page,'新しい追加').click();
 await fill('CONFLICT','qwen-1');await expect(form(page)).toContainText('担当名が既に使われています');await expect(form(page)).toContainText('作成されませんでした');
 const panes=(await state(page,soda)).snapshot.workspaces[0]!.tabs.flatMap(t=>t.panes);expect(panes.filter(p=>p.label==='CONFLICT')).toHaveLength(0);expect(panes.filter(p=>p.label==='AUTO_ONE'||p.label==='AUTO_TWO')).toHaveLength(2);expect(sent(wire,'graph_pane_add')).toHaveLength(3);
});
