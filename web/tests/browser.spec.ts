import { randomUUID } from 'node:crypto';
import { expect, type Page, type WebSocketRoute, type Locator } from '@playwright/test';
import { writeFile, readFile } from 'node:fs/promises';
import { join } from 'node:path';
import type { Document, PaneStatus } from '../src/protocol';
import { test, login, create, activePane, input, output, state, status, frames, command, tabTo, type Harness } from './harness';


test('login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry',async({page,context,soda},info)=>{
 const wire=frames(page);await login(page,soda);
 await page.getByRole('button',{name:'ワークスペースを作成',exact:true}).click();await expect(page.getByLabel('作業フォルダ（絶対パス）')).toBeFocused();await page.getByLabel('作業フォルダ（絶対パス）').fill('/never-submitted');await page.keyboard.press('Escape');
 expect((await state(page,soda)).snapshot.workspaces).toHaveLength(0);await expect(page.getByRole('button',{name:'ワークスペースを作成',exact:true})).toBeFocused();
 await create(page,soda);await command(page,"printf 'UNICODE_日本語_🦀\\n'",'UNICODE_日本語_🦀');
 await expect.poll(()=>wire.bytes().toString('utf8')).toContain("UNICODE_日本語_🦀");
 await input(page).pressSequentially("printf 'IME_",{delay:8});const cdp=await context.newCDPSession(page);
 await cdp.send('Input.imeSetComposition',{text:'仮',selectionStart:1,selectionEnd:1});await expect(page.locator('.composition-view.active')).toHaveText('仮');
 await input(page).evaluate(element=>element.dispatchEvent(new KeyboardEvent('keydown',{key:'M',code:'KeyM',keyCode:77,ctrlKey:true,shiftKey:true,isComposing:true,bubbles:true})));
 await expect(page.locator('.composition-view.active')).toHaveText('仮');expect(wire.bytes().toString('utf8')).not.toContain('仮');
 await cdp.send('Input.insertText',{text:'合成'});await input(page).pressSequentially("\\n'",{delay:8});await input(page).press('Enter');await expect(output(page)).toContainText('IME_合成');
 await expect.poll(()=>wire.bytes().toString('utf8').split('合成').length).toBe(2);
 await input(page).press('Control+Shift+M');await expect(page.getByRole('button',{name:'＋ 新規作成',exact:true})).toBeFocused();
 await context.grantPermissions(['clipboard-read','clipboard-write']);
 const screen=await page.locator('.xterm-screen').boundingBox();expect(screen).not.toBeNull();
 // Select the actual rendered output row; native clipboard text is observed in the browser.
 await page.mouse.move(screen!.x+1,screen!.y+27);await page.mouse.down();await page.mouse.move(screen!.x+240,screen!.y+27,{steps:12});await page.mouse.up();await input(page).press('Control+Shift+C');
 await expect.poll(()=>page.evaluate(()=>navigator.clipboard.readText())).toContain('UNICODE_日本語_🦀');
 await page.evaluate(()=>navigator.clipboard.writeText("printf 'PASTE_DONE\\n'\r"));await input(page).press('Control+Shift+V');await expect(output(page)).toContainText('PASTE_DONE');
 await Promise.all([page.waitForResponse(r=>r.url().endsWith('/resize')&&r.ok()),page.setViewportSize({width:390,height:728})]);
 await expect.poll(()=>page.evaluate(()=>{const host=document.querySelector('.terminal-host')!,screen=document.querySelector('.xterm-screen')!,h=host.getBoundingClientRect(),s=screen.getBoundingClientRect();return s.bottom<=h.bottom&&s.right<=h.right&&document.body.scrollWidth<=innerWidth;})).toBe(true);
 await expect(page.getByLabel('ワークスペース・端末')).toBeVisible();await expect(page.getByRole('button',{name:'停止',exact:true})).toBeVisible();
 await page.screenshot({path:info.outputPath('narrow.png')});
 expect(wire.sent.some(frame=>frame.method==='pane_ack')).toBe(true);
});

test('stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process',async({page,soda})=>{
 await login(page,soda);await create(page,soda);const first=await state(page,soda),workspace=first.snapshot.workspaces[0]!,pane=workspace.tabs[0]!.panes[0]!.id;
 const run=(await status(page,soda,pane)).run_id;expect(run).not.toBeNull();
 await page.getByRole('button',{name:'停止',exact:true}).click();await expect(page.getByRole('button',{name:'取り消し',exact:true})).toBeFocused();await page.keyboard.press('Escape');expect((await status(page,soda,pane)).run_id).toBe(run);
 await page.getByRole('button',{name:'停止',exact:true}).click();await page.getByRole('button',{name:'停止する',exact:true}).click();await expect(page.getByRole('button',{name:'起動',exact:true})).toBeEnabled();
 await page.getByRole('button',{name:'起動',exact:true}).click();await expect(input(page)).toBeFocused();expect((await status(page,soda,pane)).run_id).not.toBe(run);
 await page.getByRole('button',{name:'削除',exact:true}).click();await expect(page.getByRole('button',{name:'取り消し',exact:true})).toBeFocused();await page.getByRole('button',{name:'取り消し',exact:true}).click();expect((await state(page,soda)).snapshot.workspaces[0]!.id).toBe(workspace.id);
 await soda.stop();await soda.start();await page.goto(soda.url);await expect(page.getByRole('status')).toHaveText('接続済み');await expect(page.getByRole('button',{name:'起動',exact:true})).toBeEnabled();
 const restored=await state(page,soda);expect(restored.snapshot.workspaces[0]!.id).toBe(workspace.id);expect(restored.snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id).toBe(pane);expect((await status(page,soda,pane)).status).toBe('not_running');
 await page.getByRole('button',{name:'削除',exact:true}).click();await page.getByRole('button',{name:'削除する',exact:true}).click();await expect(page.getByRole('button',{name:'＋ 新規作成',exact:true})).toBeFocused();expect((await state(page,soda)).snapshot.workspaces).toHaveLength(0);
});

test('network reconnect gets a new connection and never replays an old input batch',async({page,soda})=>{
 const wire=frames(page),observedInputs:string[]=[];let intercepted:WebSocketRoute|null=null,drop=false,held=0;
 await page.routeWebSocket('**/api/v1/ws',route=>{intercepted=route;const server=route.connectToServer();route.onMessage(message=>{const frame=JSON.parse(String(message));if(frame.method==='pane_input')observedInputs.push(Buffer.from(frame.params.data_base64,'base64url').toString('utf8'));if(drop&&frame.method==='pane_input'){held++;drop=false;route.close({code:1013,reason:'isolated test disconnect'});return;}server.send(message);});server.onMessage(message=>route.send(message));});
 await login(page,soda);await create(page,soda);const old=wire.received.find(frame=>frame.event==='welcome')!.connection_id;
 drop=true;await input(page).press('x');await expect.poll(()=>held).toBe(1);await expect(page.getByRole('status')).toHaveText('接続済み');await expect.poll(()=>wire.received.filter(frame=>frame.event==='welcome').length).toBeGreaterThan(1);
 await expect(input(page)).toBeFocused();expect(wire.received.filter(frame=>frame.event==='welcome').at(-1)!.connection_id).not.toBe(old);
 await command(page,"printf 'RECONNECTED\\n'",'RECONNECTED');expect(observedInputs.join('').split('x').length).toBe(2);expect(intercepted).not.toBeNull();
});

test('malformed current frames stop input until explicit reconnect; logout revokes the other tab',async({page,context,soda})=>{
 let armed=false,malformed=false,injected=0;
 await page.routeWebSocket('**/api/v1/ws',route=>{
  const server=route.connectToServer();
  route.onMessage(message=>{
   if(armed&&JSON.parse(String(message)).method==='pane_input'){armed=false;malformed=true;}
   server.send(message);
  });
  server.onMessage(message=>{
   const frame=JSON.parse(String(message));
   if(malformed&&frame.event==='terminal_begin'){
    malformed=false;injected++;route.send(JSON.stringify({...frame,cols:'bad'}));
   }else route.send(message);
  });
 });
 await login(page,soda);await create(page,soda);await expect(input(page)).toBeFocused();
 armed=true;await page.keyboard.press('a');
 await expect(page.getByRole('status')).toHaveText('更新エラー');
 expect(injected).toBe(1);
 await expect(page.getByRole('alert')).toContainText('画面の更新を検証できませんでした');
 await page.getByRole('button',{name:'再接続',exact:true}).click();await expect(page.getByRole('status')).toHaveText('接続済み');await expect(input(page)).toBeFocused();
 const other=await context.newPage();await other.goto(soda.url);await expect(other.getByRole('status')).toHaveText('接続済み');await page.getByRole('button',{name:'ログアウト',exact:true}).click();
 await expect(page.getByLabel('ログイントークン')).toBeFocused();await expect(other.getByLabel('ログイントークン')).toBeFocused();
});

test('failed start and oversized paste are visible failures without an implicit fallback',async({page,soda})=>{
 await login(page,soda);await page.getByRole('button',{name:'ワークスペースを作成',exact:true}).click();await page.getByLabel('作業フォルダ（絶対パス）').fill(soda.project);await page.getByLabel('起動するプログラム').fill(join(soda.directory,'does-not-exist'));await page.getByRole('button',{name:'作成して起動'}).click();await expect(page.getByRole('alert')).toBeVisible();await expect(page.getByRole('dialog')).toBeVisible();await page.getByRole('button',{name:'取り消し',exact:true}).click();
 expect((await state(page,soda)).snapshot.workspaces).toHaveLength(0);await create(page,soda);const wire=frames(page),before=wire.sent.filter(f=>f.method==='pane_input').length;
 await input(page).evaluate(element=>{const data=new DataTransfer();data.setData('text/plain','A'.repeat(65537));element.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}));});
 await expect(page.getByRole('alert')).toContainText('入力が上限を超えています');expect(wire.sent.filter(f=>f.method==='pane_input')).toHaveLength(before);
});

test('actual VT history, attributes, alternate screen and enhanced input reach the same raw process',async({page,soda},info)=>{
 const program=join(soda.directory,'raw-terminal.py'),log=join(soda.directory,'input.ndjson');
 const source=`#!/usr/bin/env python3
import os,sys,tty,base64,json
log=${JSON.stringify(log)}
tty.setraw(0)
def out(value): os.write(1,value.encode('utf8'))
for i in range(100): out('HISTORY_%03d\\r\\n'%i)
out('\\x1b[31;4:3mRED_UNDERLINE_界é🦀\\x1b[0m\\r\\nRAW_READY\\r\\n')
while True:
 data=os.read(0,8192)
 if not data: break
 with open(log,'a') as f: f.write(json.dumps({'data':base64.b64encode(data).decode()})+'\\n')
 if data==b'a': out('\\x1b[?1049hALT_VISIBLE')
 elif data==b'n': out('\\x1b[?1049lNORMAL_RETURNED')
 elif data==b'k': out('\\x1b[>31uKITTY_READY')
 elif data==b'w': out('\\r\\n'+'W'*(os.get_terminal_size(1).columns-1)+'界Z\\r\\nWIDE_EDGE_READY')
 elif data==b'c': out('\\r\\n界X\\x1b[2G\\x1b[X\\r\\nCLIPPED_WIDE_READY')
 elif data==b'm': out('\\x1b[?1003h\\x1b[?1006hMOUSE_READY')
 elif data==b'h': out('\\x1b[3jHISTORY_CLEARED')
 elif data==b'q': break
`;await writeFile(program,source,{mode:0o700});
 const wire=frames(page);await login(page,soda);await create(page,soda,program);await expect(output(page)).toContainText('RAW_READY');
 // The canvas is inspected in the screenshot; accessible DOM and browser frames are
 // additional observations, never a separate WS client's ready signal.
 await expect(output(page)).toContainText('RED_UNDERLINE_界é🦀');await page.screenshot({path:info.outputPath('native-attributes.png')});
 expect(wire.received.some(frame=>frame.event==='terminal_begin'&&(frame.normal as {history:number}).history>0)).toBe(true);
 await page.locator('.xterm-screen').hover();await page.mouse.wheel(0,-1200);await expect(output(page)).toContainText('HISTORY_');
 await input(page).press('a');await expect(output(page)).toContainText('ALT_VISIBLE');expect(await output(page).innerText()).not.toContain('RAW_READY');
 await input(page).press('n');await expect(output(page)).toContainText('NORMAL_RETURNED');
 await input(page).press('w');await expect(output(page)).toContainText('界Z');await expect(output(page)).toContainText('WIDE_EDGE_READY');
 await input(page).press('c');await expect(output(page)).toContainText('CLIPPED_WIDE_READY');await expect(page.getByRole('status')).toHaveText('接続済み');
 await input(page).press('m');await expect(output(page)).toContainText('MOUSE_READY');const screen=await page.locator('.xterm-screen').boundingBox();await page.mouse.click(screen!.x+50,screen!.y+20);
 const received=async()=>{try{return (await readFile(log,'utf8')).trim().split('\n').map(line=>Buffer.from((JSON.parse(line) as {data:string}).data,'base64')).reduce((a,b)=>Buffer.concat([a,b]),Buffer.alloc(0)).toString('utf8');}catch{return '';}};
 await expect.poll(received).toContain('\x1b[<');
 await input(page).press('k');await expect(output(page)).toContainText('KITTY_READY');await input(page).press('Control+a');await expect.poll(received).toContain('\x1b[97;5:1u');
 await input(page).press('Shift+A');await expect.poll(received).toContain('\x1b[97:65;2:1;65u');
});

test('repeated subscription failures stop automatic reconnect after six attempts',async({page,soda})=>{
 let broken=false,active:WebSocketRoute|null=null,subscriptions=0;
 await page.routeWebSocket('**/api/v1/ws',route=>{active=route;const server=route.connectToServer();route.onMessage(message=>{const frame=JSON.parse(String(message));if(frame.method==='pane_subscribe'){subscriptions++;if(broken){route.close({code:1013,reason:'isolated observation failure'});return;}}server.send(message);});server.onMessage(message=>route.send(message));});
 await login(page,soda);await create(page,soda);broken=true;(active as WebSocketRoute|null)?.close({code:1013,reason:'isolated initial disconnect'});
 await expect(page.getByRole('status')).toHaveText('未接続',{timeout:20000});expect(subscriptions).toBe(7);await expect(page.getByRole('button',{name:'再接続',exact:true})).toBeEnabled();
});

test('keyboard alone reaches dialogs, pane selection, history and copy after process exit',async({page,context,soda})=>{
 await page.goto(soda.url);await page.getByLabel('ログイントークン').fill(soda.token);await page.getByLabel('ログイントークン').press('Enter');await expect(page.getByRole('status')).toHaveText('接続済み');
 const add=page.getByRole('button',{name:'＋ 新規作成',exact:true});await expect(add).toBeFocused();await page.keyboard.press('Enter');await expect(page.getByLabel('作業フォルダ（絶対パス）')).toBeFocused();
 await page.getByLabel('作業フォルダ（絶対パス）').fill(soda.project);await page.keyboard.press('Tab');await expect(page.getByLabel('起動するプログラム')).toBeFocused();await page.keyboard.press('Tab');await expect(page.getByRole('button',{name:'取り消し',exact:true})).toBeFocused();await page.keyboard.press('Tab');await expect(page.getByRole('button',{name:'作成して起動'})).toBeFocused();await page.keyboard.press('Enter');await expect(input(page)).toBeFocused();
 await input(page).press('Control+Shift+M');await expect(add).toBeFocused();await page.keyboard.press('Enter');await page.keyboard.press('Escape');await expect(add).toBeFocused();await page.keyboard.press('Tab');await page.keyboard.press('Enter');await expect(input(page)).toBeFocused();
 await command(page,'i=0; while [ $i -lt 100 ]; do printf "KEY_HISTORY_%s\\n" "$i"; i=$((i+1)); done','KEY_HISTORY_99');const firstVisible=Math.min(...Array.from((await output(page).innerText()).matchAll(/KEY_HISTORY_(\d+)/g),m=>Number(m[1])));await input(page).press('Shift+PageUp');await expect(output(page)).not.toContainText('KEY_HISTORY_99');await expect.poll(async()=>Math.min(...Array.from((await output(page).innerText()).matchAll(/KEY_HISTORY_(\d+)/g),m=>Number(m[1])))).toBeLessThan(firstVisible);await expect(page.getByRole('alert')).toHaveCount(0);
 await command(page,"printf 'COPY_AFTER_EXIT\\n'; exit",'COPY_AFTER_EXIT');await expect(page.getByRole('button',{name:'起動',exact:true})).toBeEnabled();await context.grantPermissions(['clipboard-read','clipboard-write']);
 await input(page).press('Control+Shift+M');await expect(add).toBeFocused();await tabTo(page,page.getByRole('button',{name:'起動',exact:true}));await tabTo(page,page.getByRole('button',{name:'全選択',exact:true}));await expect(page.getByRole('button',{name:'全選択',exact:true})).toBeFocused();await page.keyboard.press('Enter');await input(page).press('Control+Shift+C');await expect.poll(()=>page.evaluate(()=>navigator.clipboard.readText())).toContain('COPY_AFTER_EXIT');
});

test('a pending first commit keeps select-all disabled and never focuses an unpainted terminal',async({page,soda})=>{
 const wire=frames(page);let hold=false,holding=false;const queue:(string|Buffer)[]=[];let release=()=>{};
 await page.routeWebSocket('**/api/v1/ws',route=>{const server=route.connectToServer();route.onMessage(message=>server.send(message));server.onMessage(message=>{const value=JSON.parse(String(message));if(hold&&value.event==='terminal_commit')holding=true;if(holding)queue.push(message);else route.send(message);});release=()=>{hold=false;holding=false;for(const message of queue.splice(0))route.send(message);};});
 await login(page,soda);await create(page,soda);hold=true;await page.getByRole('button',{name:'再接続',exact:true}).click();await expect(page.locator('.terminal-host')).toHaveAttribute('aria-busy','true');await input(page).waitFor({state:'attached'});
 expect(await page.getByRole('button',{name:'全選択',exact:true}).isDisabled()).toBe(true);expect(await input(page).evaluate(element=>document.activeElement===element)).toBe(false);
 await page.keyboard.type('DROP_ME',{delay:5});expect(wire.bytes().toString('utf8')).not.toContain('DROP_ME');release();await expect(page.locator('.terminal-host')).toHaveAttribute('aria-busy','false');await expect(input(page)).toBeFocused();await expect(page.getByRole('button',{name:'全選択',exact:true})).toBeEnabled();await command(page,"printf 'AFTER_PAINT\\n'",'AFTER_PAINT');
});


test('malformed native wide-cell layout closes without rendering or ACK',async({page,soda})=>{
 const wire=frames(page);let corrupt=false,affected:string|null=null;
 await page.routeWebSocket('**/api/v1/ws',route=>{const server=route.connectToServer();route.onMessage(message=>server.send(message));server.onMessage(message=>{
  const frame=JSON.parse(String(message));if(corrupt&&frame.event==='terminal_rows'&&frame.rows.length){corrupt=false;affected=frame.sequence;const row=frame.rows[0],cols=row.cells.length;row.text='界X'+' '.repeat(cols-2);row.cells=Array(cols).fill(5);row.cells[0]=14;row.wrapped=false;route.send(JSON.stringify(frame));}else route.send(message);
 });});
 await login(page,soda);await create(page,soda);corrupt=true;await input(page).press('b');await expect(page.getByRole('status')).toHaveText('更新エラー');expect(affected).not.toBeNull();
 expect(wire.sent.some(frame=>frame.method==='pane_ack'&&(frame.params as {sequence:string}).sequence===affected)).toBe(false);
});

test('workspace tabs add, split, name, reorder and close real panes',async({page,soda})=>{
 await login(page,soda);await create(page,soda);await command(page,"printf 'ORIGINAL_PANE\\n'",'ORIGINAL_PANE');
 const first=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!;
 await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await expect(page.getByLabel('作業フォルダ（絶対パス）')).toHaveValue(soda.project);
 await page.getByRole('button',{name:'取り消し',exact:true}).click();expect((await state(page,soda)).snapshot.workspaces[0]!.tabs).toHaveLength(1);
 await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await page.getByRole('button',{name:'作成して起動',exact:true}).click();
 await expect(page.getByRole('tab')).toHaveCount(2);await expect(input(page)).toBeFocused();await command(page,"printf 'SECOND_TAB\\n'",'SECOND_TAB');
 await page.getByRole('button',{name:'タブ名を変更',exact:true}).click();await expect(page.getByLabel('新しい名前')).toBeFocused();await page.getByLabel('新しい名前').fill('調査タブ');await page.getByRole('button',{name:'名前を保存',exact:true}).click();await expect(page.getByRole('tab',{selected:true})).toContainText('調査タブ');
 await page.getByRole('button',{name:'タブを前へ',exact:true}).click();await expect(page.getByRole('tab').first()).toContainText('調査タブ');await expect(page.getByRole('tab',{selected:true})).toBeFocused();
 await page.getByRole('button',{name:'右に分割',exact:true}).click();await page.getByRole('button',{name:'作成して起動',exact:true}).click();
 await expect(page.getByLabel('このタブの入力先').locator('option')).toHaveCount(2);await expect(input(page)).toBeFocused();await command(page,"printf 'RIGHT_PANE\\n'",'RIGHT_PANE');
 await page.getByRole('button',{name:'ペイン名を変更',exact:true}).click();await page.getByLabel('新しい名前').fill('右の端末');await page.getByRole('button',{name:'名前を保存',exact:true}).click();await expect(page.getByLabel('このタブの入力先')).toContainText('右の端末');
 await page.getByRole('button',{name:'ペインを閉じる',exact:true}).click();await expect(page.getByRole('dialog')).toContainText('右の端末');await expect(page.getByRole('button',{name:'取り消し',exact:true})).toBeFocused();await page.keyboard.press('Escape');
 let releaseClose!:()=>void,closeAccepted!:()=>void;const closeGate=new Promise<void>(resolve=>{releaseClose=resolve;}),accepted=new Promise<void>(resolve=>{closeAccepted=resolve;});
 await page.route('**/api/v1/workspace-operations',async route=>{if(route.request().postDataJSON().op!=='close_pane'){await route.continue();return;}const response=await route.fetch();closeAccepted();await closeGate;await route.fulfill({response});});
 await page.getByRole('button',{name:'ペインを閉じる',exact:true}).click();await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await accepted;await expect(page.getByLabel('このタブの入力先').locator('option')).toHaveCount(1);await expect(page.locator('.terminal-host')).toHaveAttribute('aria-busy','false');releaseClose();await expect(page.getByRole('dialog')).not.toBeVisible();await page.unroute('**/api/v1/workspace-operations');await expect(output(page)).toContainText('SECOND_TAB');await expect(input(page)).toBeFocused();
 await page.getByRole('tab').last().click();await expect(output(page)).toContainText('ORIGINAL_PANE');await expect(page.getByRole('tab').last()).toBeFocused();
 await page.getByRole('button',{name:'タブを閉じる',exact:true}).click();await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.getByRole('tab')).toHaveCount(1);await expect(output(page)).toContainText('SECOND_TAB');await expect(input(page)).toBeFocused();
 expect((await state(page,soda)).snapshot.workspaces[0]!.tabs.some(t=>t.id===first.id)).toBe(false);
 await page.getByRole('button',{name:'タブを閉じる',exact:true}).click();await expect(page.getByRole('dialog')).toContainText('ワークスペースも閉じます');await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.getByRole('heading',{name:'作業を始める',exact:true})).toBeVisible();
});

test('a delayed created pane deleted by another client never leaves the browser on a missing selection',async({page,soda})=>{
 await login(page,soda);await create(page,soda);await command(page,"printf 'KEEP_EXISTING_PANE\\n'",'KEEP_EXISTING_PANE');
 const original=(await state(page,soda)).snapshot.workspaces[0]!,originalTab=original.tabs[0]!.id;
 let release!:()=>void,accept!:()=>void;const gate=new Promise<void>(resolve=>{release=resolve;}),accepted=new Promise<void>(resolve=>{accept=resolve;});
 await page.route('**/api/v1/workspace-operations',async route=>{if(route.request().postDataJSON().op!=='add_tab'){await route.continue();return;}const response=await route.fetch();accept();await gate;await route.fulfill({response});});
 await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await page.getByRole('button',{name:'作成して起動',exact:true}).click();await accepted;
 await expect(page.locator('[role=tab]')).toHaveCount(2);const created=(await state(page,soda)).snapshot.workspaces[0]!.tabs.find(t=>t.id!==originalTab)!;
 const response=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:{op:'close_tab',tab_id:created.id,expected_pane_ids:null}});expect(response.status()).toBe(200);
 await expect(page.locator('[role=tab]')).toHaveCount(1);release();await expect(page.getByRole('dialog')).not.toBeVisible();
 await expect(page.getByRole('tab',{selected:true})).toHaveAttribute('id',`tab-${originalTab}`);await expect(output(page)).toContainText('KEEP_EXISTING_PANE');await expect(page.getByRole('alert')).toContainText('操作対象がなくなりました');
 await expect(page.getByRole('button',{name:'ペインを閉じる',exact:true})).toBeEnabled();
});

test('a delayed add result preserves a manually focused inactive tab after closing the pending dialog',async({page,soda})=>{
 await login(page,soda);await create(page,soda);const original=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.id;
 await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await page.getByRole('button',{name:'作成して起動',exact:true}).click();await expect(input(page)).toBeFocused();await expect(page.getByRole('tab')).toHaveCount(2);
 const selectedId=await page.getByRole('tab',{selected:true}).getAttribute('id');let release!:()=>void,accept!:()=>void;const gate=new Promise<void>(resolve=>{release=resolve;}),accepted=new Promise<void>(resolve=>{accept=resolve;});
 let posts=0;await page.route('**/api/v1/workspace-operations',async route=>{if(route.request().postDataJSON().op!=='add_tab'){await route.continue();return;}posts++;const response=await route.fetch();accept();await gate;await route.fulfill({response});});
 await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await page.getByRole('button',{name:'作成して起動',exact:true}).click();await accepted;await expect(page.locator('[role=tab]')).toHaveCount(3);
 await page.getByRole('button',{name:'閉じる',exact:true}).click();await expect(page.getByRole('tab',{selected:true})).toBeFocused();await page.keyboard.press('Home');
 const inactive=page.locator(`#tab-${original}`);await expect(inactive).toBeFocused();await expect(inactive).toHaveAttribute('aria-selected','false');
 release();await expect(page.getByRole('button',{name:'＋ タブ追加',exact:true})).toBeEnabled();await expect(page.getByRole('tab',{selected:true})).toHaveAttribute('id',selectedId!);await expect(inactive).toBeFocused();expect(posts).toBe(1);
});

test('keyboard alone manages tabs and panes in a narrow viewport without leaking UI keys',async({page,soda},info)=>{
 const wire=frames(page);await login(page,soda);await create(page,soda);await command(page,"printf 'KEYBOARD_ORIGINAL\\n'",'KEYBOARD_ORIGINAL');
 await input(page).press('Control+Shift+M');await tabTo(page,page.getByRole('button',{name:'＋ タブ追加',exact:true}));await page.keyboard.press('Enter');
 await expect(page.getByLabel('作業フォルダ（絶対パス）')).toBeFocused();await page.keyboard.press('Tab');await page.keyboard.press('Tab');await page.keyboard.press('Tab');await page.keyboard.press('Enter');await expect(input(page)).toBeFocused();await command(page,"printf 'KEYBOARD_SECOND\\n'",'KEYBOARD_SECOND');
 const firstTab=page.getByRole('tab').first(),lastTab=page.getByRole('tab').last();await input(page).press('Control+Shift+M');await tabTo(page,lastTab);await page.keyboard.press('ArrowLeft');await expect(firstTab).toBeFocused();await expect(lastTab).toHaveAttribute('aria-selected','true');await expect(output(page)).toContainText('KEYBOARD_SECOND');await page.keyboard.press('End');await expect(lastTab).toBeFocused();await page.keyboard.press('Home');await page.keyboard.press('Enter');await expect(firstTab).toHaveAttribute('aria-selected','true');await expect(firstTab).toBeFocused();await expect(output(page)).toContainText('KEYBOARD_ORIGINAL');
 await tabTo(page,page.getByRole('button',{name:'下に分割',exact:true}));await page.keyboard.press('Enter');await page.keyboard.press('Tab');await page.keyboard.press('Tab');await page.keyboard.press('Tab');await page.keyboard.press('Enter');await expect(input(page)).toBeFocused();await command(page,"printf 'KEYBOARD_DOWN\\n'",'KEYBOARD_DOWN');
 const before=wire.bytes().length;await input(page).press('Control+Shift+M');await tabTo(page,page.getByRole('button',{name:'ペイン名を変更',exact:true}));await page.keyboard.press('Enter');await expect(page.getByLabel('新しい名前')).toBeFocused();await page.keyboard.type('keyboard-pane');await page.keyboard.press('Tab');await page.keyboard.press('Tab');await page.keyboard.press('Enter');await expect(page.getByRole('button',{name:'ペイン名を変更',exact:true})).toBeFocused();
 await page.setViewportSize({width:390,height:728});await tabTo(page,page.getByLabel('このタブの入力先'));await page.keyboard.press('Home');await expect(output(page)).toContainText('KEYBOARD_ORIGINAL');await expect(page.getByLabel('このタブの入力先')).toBeFocused();await page.keyboard.press('End');await expect(output(page)).toContainText('KEYBOARD_DOWN');await expect(page.getByLabel('このタブの入力先')).toBeFocused();
 await expect.poll(()=>page.evaluate(()=>document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);await page.screenshot({path:info.outputPath('workspace-controls-mobile.png')});expect(wire.bytes().length).toBe(before);
 await page.keyboard.press('Shift+Tab');await page.keyboard.press('Shift+Tab');await page.keyboard.press('Shift+Tab');await expect(page.getByRole('button',{name:'タブを後へ',exact:true})).toBeFocused();await page.keyboard.press('Enter');await expect(page.getByRole('tab',{selected:true})).toBeFocused();
 await tabTo(page,page.getByRole('button',{name:'ペインを閉じる',exact:true}));await page.keyboard.press('Enter');await expect(page.getByRole('button',{name:'取り消し',exact:true})).toBeFocused();await page.keyboard.press('Escape');await expect(page.getByRole('button',{name:'ペインを閉じる',exact:true})).toBeFocused();await page.keyboard.press('Enter');await page.keyboard.press('Tab');await page.keyboard.press('Enter');await expect(output(page)).toContainText('KEYBOARD_ORIGINAL');await expect(input(page)).toBeFocused();
 await input(page).press('Control+Shift+M');await tabTo(page,page.getByRole('button',{name:'タブを閉じる',exact:true}));await page.keyboard.press('Enter');await page.keyboard.press('Tab');await page.keyboard.press('Enter');await expect(output(page)).toContainText('KEYBOARD_SECOND');await expect(input(page)).toBeFocused();expect(wire.bytes().length).toBe(before);
});

test('stale dialog targets and malformed topology replies stay visible without retargeting a pane',async({page,soda})=>{
 await login(page,soda);await create(page,soda);await command(page,"printf 'UNCHANGED_ORIGINAL\\n'",'UNCHANGED_ORIGINAL');
 await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await page.getByRole('button',{name:'作成して起動',exact:true}).click();await expect(input(page)).toBeFocused();
 const current=(await state(page,soda)).snapshot.workspaces[0]!.tabs[1]!;let browserPosts=0;page.on('request',request=>{if(request.url().endsWith('/api/v1/workspace-operations'))browserPosts++;});
 await page.getByRole('button',{name:'タブ名を変更',exact:true}).click();const removed=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:{op:'close_tab',tab_id:current.id,expected_pane_ids:null}});expect(removed.status()).toBe(200);await expect(page.locator('[role=tab]')).toHaveCount(1);
 await page.getByLabel('新しい名前').fill('must-not-retarget');await page.getByRole('button',{name:'名前を保存',exact:true}).click();await expect(page.getByRole('dialog').getByRole('alert')).toContainText('操作対象がなくなりました');expect(browserPosts).toBe(0);await expect.poll(()=>page.getByRole('dialog').evaluate(element=>element.contains(document.activeElement))).toBe(true);
 await page.getByRole('button',{name:'取り消し',exact:true}).click();await expect(output(page)).toContainText('UNCHANGED_ORIGINAL');
 await page.route('**/api/v1/workspace-operations',async route=>{await route.fulfill({status:200,contentType:'application/json',body:'{"updated":"true"}'});});
 await page.getByRole('button',{name:'タブ名を変更',exact:true}).click();await page.getByLabel('新しい名前').fill('invalid-result');await page.getByRole('button',{name:'名前を保存',exact:true}).click();await expect(page.getByRole('dialog').getByRole('alert')).toContainText('画面の更新を検証できませんでした');await expect(page.getByRole('button',{name:'名前を保存',exact:true})).toBeEnabled();await expect.poll(()=>page.getByRole('dialog').evaluate(element=>element.contains(document.activeElement))).toBe(true);expect(browserPosts).toBe(1);
 await page.getByRole('button',{name:'取り消し',exact:true}).click();await page.unroute('**/api/v1/workspace-operations');expect((await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.label).toBe('');
 await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await page.getByLabel('起動するプログラム').fill(join(soda.directory,'no-program'));await page.getByRole('button',{name:'作成して起動',exact:true}).click();await expect(page.getByRole('dialog').getByRole('alert')).toContainText('操作結果を確認できませんでした');await expect(page.getByRole('button',{name:'取り消し',exact:true})).toBeEnabled();expect((await state(page,soda)).snapshot.workspaces[0]!.tabs).toHaveLength(1);await page.getByRole('button',{name:'取り消し',exact:true}).click();
});

test('a failed late reply keeps a different tab focus and never resends an accepted add',async({page,soda})=>{
 await login(page,soda);await create(page,soda);const first=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.id;
 await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await page.getByRole('button',{name:'作成して起動',exact:true}).click();await expect(input(page)).toBeFocused();const selectedId=await page.getByRole('tab',{selected:true}).getAttribute('id');
 let release!:()=>void,accept!:()=>void,posts=0;const gate=new Promise<void>(resolve=>{release=resolve;}),accepted=new Promise<void>(resolve=>{accept=resolve;});
 await page.route('**/api/v1/workspace-operations',async route=>{posts++;await route.fetch();accept();await gate;await route.fulfill({status:503,contentType:'application/json',body:'{"error":"service_unavailable"}'});});
 await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await page.getByRole('button',{name:'作成して起動',exact:true}).click();await accepted;await expect(page.locator('[role=tab]')).toHaveCount(3);await page.getByRole('button',{name:'閉じる',exact:true}).click();await expect(page.getByRole('tab',{selected:true})).toBeFocused();await page.keyboard.press('Home');const inactive=page.locator(`#tab-${first}`);await expect(inactive).toBeFocused();
 release();await expect(page.getByRole('alert')).toContainText('操作結果を確認できませんでした');await expect(page.getByRole('button',{name:'＋ タブ追加',exact:true})).toBeEnabled();await expect(inactive).toBeFocused();await expect(page.getByRole('tab',{selected:true})).toHaveAttribute('id',selectedId!);expect(posts).toBe(1);
});

test('closing a tab rechecks a changed confirmation set before sending any close',async({page,soda})=>{
 await login(page,soda);await create(page,soda);const w=(await state(page,soda)).snapshot.workspaces[0]!,tab=w.tabs[0]!,p1=tab.panes[0]!.id;
 const closes:Record<string,unknown>[]=[];page.on('request',request=>{if(request.url().endsWith('/api/v1/workspace-operations')&&request.method()==='POST'){const body=request.postDataJSON() as Record<string,unknown>;if(body.op==='close_tab')closes.push(body);}});
 await page.getByRole('button',{name:'タブを閉じる',exact:true}).click();await expect(page.getByRole('dialog')).toContainText('このタブの1端末');
 const split=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:{op:'split_pane',pane_id:p1,direction:'right',ratio:0.5,cwd:soda.project,shell:'/bin/sh'}});expect(split.status()).toBe(200);const p2=(await split.json() as {pane_id:string}).pane_id;
 await expect(page.locator('[role=tab]')).toContainText('2端末');await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();
 await expect(page.getByRole('dialog').getByRole('alert')).toContainText('対象の端末が変わりました');await expect(page.getByRole('dialog')).toContainText('このタブの2端末');expect(closes).toHaveLength(0);
 for(const pane of [p1,p2])expect((await status(page,soda,pane)).status).toBe('running');
 await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.getByRole('heading',{name:'作業を始める',exact:true})).toBeVisible();expect(closes).toHaveLength(1);expect((closes[0]!.expected_pane_ids as string[]).slice().sort()).toEqual([p1,p2].slice().sort());
});

test('the server rejects an unseen changed close set before any pane exits and the UI asks again',async({page,soda})=>{
 let hold=false,delayed:{route:WebSocketRoute;data:string|Buffer}|null=null;
 await page.routeWebSocket('**/api/v1/ws',route=>{const server=route.connectToServer();route.onMessage(message=>server.send(message));server.onMessage(message=>{const frame=JSON.parse(String(message)) as {event?:string};if(hold&&frame.event==='state_changed')delayed={route,data:message};else route.send(message);});});
 await login(page,soda);await create(page,soda);const w=(await state(page,soda)).snapshot.workspaces[0]!,tab=w.tabs[0]!,p1=tab.panes[0]!.id;
 const closes:Record<string,unknown>[]=[];page.on('request',request=>{if(request.url().endsWith('/api/v1/workspace-operations')&&request.method()==='POST'){const body=request.postDataJSON() as Record<string,unknown>;if(body.op==='close_tab')closes.push(body);}});
 await page.getByRole('button',{name:'タブを閉じる',exact:true}).click();hold=true;
 const split=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:{op:'split_pane',pane_id:p1,direction:'down',ratio:0.5,cwd:soda.project,shell:'/bin/sh'}});expect(split.status()).toBe(200);const p2=(await split.json() as {pane_id:string}).pane_id;const before=await state(page,soda);
 await expect.poll(()=>delayed!==null).toBe(true);await expect(page.locator('[role=tab]')).toContainText('1端末');
 await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.getByRole('dialog').getByRole('alert')).toContainText('対象の端末が変わりました');await expect(page.getByRole('dialog')).toContainText('このタブの2端末');await expect(page.getByRole('button',{name:'終了して閉じる',exact:true})).toBeEnabled();expect(closes).toHaveLength(1);expect(closes[0]!.expected_pane_ids).toEqual([p1]);
 expect(await state(page,soda)).toEqual(before);for(const pane of [p1,p2])expect((await status(page,soda,pane)).status).toBe('running');
 hold=false;const pending=delayed as {route:WebSocketRoute;data:string|Buffer}|null;if(pending)pending.route.send(pending.data);
 await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.getByRole('heading',{name:'作業を始める',exact:true})).toBeVisible();expect(closes).toHaveLength(2);expect((closes[1]!.expected_pane_ids as string[]).slice().sort()).toEqual([p1,p2].slice().sort());
});

test('a delayed native close event cannot clear a newly reopened confirmation',async({page,soda})=>{
 await login(page,soda);await create(page,soda);await page.getByRole('button',{name:'ペインを閉じる',exact:true}).click();
 await page.getByRole('dialog').evaluate(element=>{Reflect.set(window,'__isolatedCloseHeld',false);element.addEventListener('close',event=>{if(!Reflect.get(window,'__isolatedCloseHeld')){Reflect.set(window,'__isolatedCloseHeld',true);event.stopImmediatePropagation();}},true);});
 await page.keyboard.press('Escape');await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'__isolatedCloseHeld'))).toBe(true);await expect(page.getByRole('button',{name:'ペインを閉じる',exact:true})).toBeFocused();await page.keyboard.press('Enter');await expect(page.getByRole('heading',{name:'ペインを閉じますか？',exact:true})).toBeVisible();
 await page.getByRole('dialog').evaluate(element=>element.dispatchEvent(new Event('close')));await expect(page.getByRole('heading',{name:'ペインを閉じますか？',exact:true})).toBeVisible();await expect(page.getByRole('dialog')).toHaveJSProperty('open',true);await expect(page.getByRole('button',{name:'取り消し',exact:true})).toBeFocused();
 await page.keyboard.press('Tab');await page.keyboard.press('Enter');await expect(page.getByRole('heading',{name:'作業を始める',exact:true})).toBeVisible();await expect(page.getByRole('dialog')).not.toBeVisible();
});

test('nested panes retain their own output, splitter preview cancels, and zoom restores running panes',async({page,soda},info)=>{
 const wire=frames(page);await login(page,soda);await create(page,soda);
 const first=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id;
 await command(page,"printf 'PANE_ORIGINAL\\n'",'PANE_ORIGINAL');
 await page.getByRole('button',{name:'右に分割',exact:true}).click();await page.getByRole('button',{name:'作成して起動'}).click();await expect(page.getByRole('dialog')).not.toBeVisible();await expect(input(page)).toBeFocused();
 await command(page,"printf 'PANE_RIGHT\\n'",'PANE_RIGHT');
 const second=await activePane(page).getAttribute('data-pane-id');
 await page.getByRole('button',{name:'下に分割',exact:true}).click();await page.getByRole('button',{name:'作成して起動'}).click();await expect(page.getByRole('dialog')).not.toBeVisible();await expect(input(page)).toBeFocused();
 await command(page,"printf 'PANE_DOWN\\n'",'PANE_DOWN');
 const third=await activePane(page).getAttribute('data-pane-id');
 const pane=(id:string)=>page.locator(`.pane-surface[data-pane-id="${id}"]`);
 await expect(page.locator('.pane-surface')).toHaveCount(3);
 await expect(pane(first).locator('.xterm-accessibility-tree')).toContainText('PANE_ORIGINAL');
 await expect(pane(second!).locator('.xterm-accessibility-tree')).toContainText('PANE_RIGHT');
 const a=(await pane(first).boundingBox())!,b=(await pane(second!).boundingBox())!,c=(await pane(third!).boundingBox())!;
 expect(a.x+a.width).toBeLessThanOrEqual(b.x);expect(b.y+b.height).toBeLessThanOrEqual(c.y);expect(Math.abs(b.x-c.x)).toBeLessThan(1);expect(a.height).toBeGreaterThan(b.height);
 const tab=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!,layout=tab.layout;if(layout.kind!=='split')throw Error('expected native split');
 const separator=page.locator(`[role=separator][data-split-id="${layout.id}"]`),edits:string[]=[];
 page.on('request',request=>{if(request.url().endsWith('/workspace-operations'))edits.push(request.postData()??'');});
 await separator.focus();await page.keyboard.press('ArrowLeft');await expect(separator).toHaveAttribute('aria-valuenow','48');await page.keyboard.press('Escape');await expect(separator).toHaveAttribute('aria-valuenow','50');expect(edits).toHaveLength(0);
 await page.keyboard.press('ArrowLeft');await page.keyboard.press('Enter');await expect.poll(async()=>{const layout=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.layout;return layout.kind==='split'?layout.ratio:null;}).toBe(0.48);await expect(separator).toBeFocused();expect(edits.filter(raw=>JSON.parse(raw).op==='resize_split')).toHaveLength(1);
 const errors:string[]=[];page.on('pageerror',error=>errors.push(error.message));
 const other=page.getByRole('separator').nth(1),box=(await separator.boundingBox())!,inputBefore=wire.bytes();
 await other.focus();await page.mouse.move(box.x+4,box.y+box.height/2);await page.mouse.down();await page.mouse.move(box.x+74,box.y+box.height/2,{steps:6});await page.mouse.up();
 await expect.poll(async()=>{const layout=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.layout;return layout.kind==='split'?layout.ratio:0;}).toBeGreaterThan(0.5);expect(errors).toEqual([]);
 const saved=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.layout;if(saved.kind!=='split')throw Error('expected split');
 const beforeCancel=edits.length,bar=(await separator.boundingBox())!;
 await other.focus();await page.mouse.move(bar.x+4,bar.y+bar.height/2);await page.mouse.down();await page.mouse.move(bar.x-40,bar.y+bar.height/2,{steps:4});await page.keyboard.press('Escape');await page.mouse.up();
 await expect(separator).toHaveAttribute('aria-valuenow',String(Math.round(saved.ratio*100)));expect(edits).toHaveLength(beforeCancel);expect(wire.bytes()).toEqual(inputBefore);expect(errors).toEqual([]);
 const downElement=await pane(third!).elementHandle();
 await page.getByRole('button',{name:'拡大',exact:true}).click();await expect(page.locator('.pane-surface')).toHaveCount(1);await expect(output(page)).toContainText('PANE_DOWN');
 await page.getByRole('button',{name:'分割表示に戻す',exact:true}).click();await expect(page.locator('.pane-surface')).toHaveCount(3);await expect(pane(second!).locator('.xterm-accessibility-tree')).toContainText('PANE_RIGHT');
 expect(await downElement!.evaluate(element=>element.isConnected)).toBe(true);
 const subscriptions=wire.sent.filter(frame=>frame.method==='pane_subscribe').length;
 await pane(first).getByRole('button',{name:`端末 ${first.slice(0,8)} を選択`,exact:true}).click();await expect(input(page)).toBeFocused();await command(page,"printf 'ONLY_FIRST\\n'",'ONLY_FIRST');
 expect(wire.sent.filter(frame=>frame.method==='pane_subscribe')).toHaveLength(subscriptions);
 await expect(pane(second!).locator('.xterm-accessibility-tree')).not.toContainText('ONLY_FIRST');await expect(pane(third!).locator('.xterm-accessibility-tree')).not.toContainText('ONLY_FIRST');
 await page.screenshot({path:info.outputPath('nested-panes.png')});
 await page.getByRole('button',{name:'ペインを閉じる',exact:true}).click();await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.locator('.pane-surface')).toHaveCount(2);
 await expect(pane(third!).locator('.xterm-accessibility-tree')).toContainText('PANE_DOWN');expect(await downElement!.evaluate(element=>element.isConnected)).toBe(true);
});

test('real 9, 32 and 64 panes render individually and a slow tail retires before 63 paced unsubscriptions',async({page,soda},info)=>{
 test.setTimeout(180000);await page.setViewportSize({width:2560,height:1800});
 const wire=frames(page),queue:(string|Buffer)[]=[];let holdPane='',holding=false,heldSequence='',release=()=>{};
 await page.routeWebSocket('**/api/v1/ws',route=>{
  const server=route.connectToServer();route.onMessage(message=>server.send(message));
  server.onMessage(message=>{const value=JSON.parse(String(message));if(holdPane&&value.event==='terminal_commit'&&value.pane_id===holdPane){holding=true;heldSequence=String(value.sequence);}if(holding)queue.push(message);else route.send(message);});
  release=()=>{holdPane='';holding=false;for(const message of queue.splice(0))route.send(message);};
 });
 const programs:string[]=[];
 for(let index=0;index<65;index++){
  const marker=`PANE_${String(index).padStart(2,'0')}`,program=join(soda.project,`terminal-${index}.py`);
  await writeFile(program,`#!/usr/bin/python3\nimport os,tty\ntty.setraw(0)\nmarker=b'${marker}'\nos.write(1,marker+b'_READY\\r\\n')\nwhile True:\n value=os.read(0,8192)\n if not value:break\n os.write(1,b'\\r\\n'+marker+b'_INPUT_'+value+b'\\r\\n')\n`,{mode:0o700});programs.push(program);
 }
 await login(page,soda);await create(page,soda,programs[0]!);
 const first=(await state(page,soda)).snapshot.workspaces[0]!,tab=first.tabs[0]!,panes=[{id:tab.panes[0]!.id,index:0}],leaves=[{id:panes[0]!.id,depth:0}];
 async function edit(body:unknown){const response=await page.request.post(soda.url+'/api/v1/workspace-operations',{data:body});expect(response.status()).toBe(200);return response.json();}
 const pane=(id:string)=>page.locator(`.pane-surface[data-pane-id="${id}"]`);
 async function observed(count:number){
  await expect(page.locator('.pane-surface')).toHaveCount(count);await expect(page.locator('.pane-surface .terminal-host[aria-busy=false]')).toHaveCount(count,{timeout:15000});
  for(const item of panes)await expect(pane(item.id).locator('.xterm-accessibility-tree')).toContainText(`PANE_${String(item.index).padStart(2,'0')}_READY`);
  const visible=await page.locator('.pane-surface').evaluateAll(elements=>elements.every(element=>{const box=element.getBoundingClientRect();return box.width>=179&&box.height>=119&&box.left>=0&&box.top>=0&&box.right<=innerWidth+1&&box.bottom<=innerHeight+1;}));expect(visible).toBe(true);
  expect(new Set(wire.received.filter(frame=>frame.event==='terminal_commit').map(frame=>frame.pane_id)).size).toBe(count);await expect(page.getByRole('status')).toHaveText('接続済み');
 }
 for(let index=1;index<64;index++){
  const leaf=leaves.shift()!;
  const result=await edit({op:'split_pane',pane_id:leaf.id,direction:leaf.depth%2===0?'right':'down',ratio:0.5,cwd:soda.project,shell:programs[index]});
  panes.push({id:result.pane_id,index});leaves.push({id:leaf.id,depth:leaf.depth+1},{id:result.pane_id,depth:leaf.depth+1});
  if([9,32,64].includes(panes.length)){await observed(panes.length);await page.screenshot({path:info.outputPath(`panes-${panes.length}.png`)});}
 }
 // The native limit includes every tab. After exercising one 64-pane layout,
 // reserve one of those slots for another tab and retain 63 observed panes.
 const removed=panes[1]!;await edit({op:'close_pane',pane_id:removed.id});await expect(pane(removed.id)).toHaveCount(0);panes.splice(1,1);
 const other=await edit({op:'add_tab',workspace_id:first.id,cwd:soda.project,shell:programs[64]});
 const otherTab=page.locator(`#tab-${other.tab_id}`);await expect(otherTab).toBeVisible();await expect(page.locator('.pane-surface')).toHaveCount(63);
 // Explicit renewal makes this fixture exercise the current connection grant.
 // Prior welcomes describe retired sessions and must never authorize the POST.
 const priorWelcomes=wire.received.filter(frame=>frame.event==='welcome').length;
 await page.getByRole('button',{name:'再接続',exact:true}).click();
 await expect.poll(()=>wire.received.filter(frame=>frame.event==='welcome').length).toBeGreaterThan(priorWelcomes);
 await expect(page.locator('.connection')).toHaveText('接続済み');
 await expect(page.locator('.pane-surface .terminal-host[aria-busy=false]')).toHaveCount(63,{timeout:15000});
 const tail=panes.at(-1)!,tailStatus=await status(page,soda,tail.id),connection=String(wire.received.filter(frame=>frame.event==='welcome').at(-1)!.connection_id);
 const oldRun=(await status(page,soda,panes[0]!.id)).run_id,welcomes=wire.received.filter(frame=>frame.event==='welcome').length;
 holdPane=tail.id;
 const response=await page.request.post(soda.url+`/api/v1/panes/${tail.id}/input`,{data:Buffer.from('X'),headers:{'Content-Type':'application/octet-stream','Soda-Connection-Id':connection,'Soda-Run-Id':tailStatus.run_id!}});expect(response.status()).toBe(202);
 await expect.poll(()=>holding).toBe(true);await expect.poll(()=>wire.received.some(frame=>frame.event==='terminal_begin'&&frame.pane_id===tail.id&&frame.sequence===heldSequence)).toBe(true);
 const before=wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length;
 await otherTab.click();await expect.poll(()=>wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length).toBeGreaterThan(before);
 expect((wire.sent.filter(frame=>frame.method==='pane_unsubscribe')[before]!.params as {pane_id:string}).pane_id).toBe(tail.id);
 release();
 await expect(output(page)).toContainText('PANE_64_READY',{timeout:15000});await expect(page.locator('.pane-surface')).toHaveCount(1);await expect(page.getByRole('status')).toHaveText('接続済み');
 expect(wire.sent.filter(frame=>frame.method==='pane_unsubscribe').slice(before)).toHaveLength(63);expect(wire.received.filter(frame=>frame.event==='welcome')).toHaveLength(welcomes);
 expect((await status(page,soda,tail.id)).status).toBe('running');expect((await status(page,soda,panes[0]!.id)).run_id).toBe(oldRun);
 await input(page).click();await input(page).press('q');await expect(output(page)).toContainText('PANE_64_INPUT_q');expect((wire.sent.filter(frame=>frame.method==='pane_input').at(-1)!.params as {pane_id:string}).pane_id).toBe(other.pane_id);
});

test('a delayed pane status and first paint preserve a newer keyboard focus on an inactive tab',async({page,soda})=>{
 await login(page,soda);await create(page,soda);const old=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!;
 await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await page.getByRole('button',{name:'作成して起動'}).click();await expect(input(page)).toBeFocused();
 const fresh=(await state(page,soda)).snapshot.workspaces[0]!.tabs[1]!,pane=fresh.panes[0]!.id,oldTab=page.locator(`#tab-${old.id}`),freshTab=page.locator(`#tab-${fresh.id}`);
 await oldTab.click();await expect(activePane(page)).toHaveAttribute('data-pane-id',old.panes[0]!.id);await expect(activePane(page).locator('.terminal-host')).toHaveAttribute('aria-busy','false');
 let release=()=>{},held=false;
 await page.route(`**/api/v1/panes/${pane}/status`,async route=>{const response=await route.fetch();held=true;await new Promise<void>(resolve=>{release=resolve;});await route.fulfill({response}).catch(()=>{});});
 await page.locator('.workspace-group button').filter({hasText:pane.slice(0,8)}).click();await expect.poll(()=>held).toBe(true);
 await tabTo(page,freshTab);await page.keyboard.press('Home');await expect(oldTab).toBeFocused();
 release();await expect(activePane(page)).toHaveAttribute('data-pane-id',pane);await expect(activePane(page).locator('.terminal-host')).toHaveAttribute('aria-busy','false');await expect(oldTab).toBeFocused();
 await activePane(page).getByRole('button',{name:`端末 ${pane.slice(0,8)} を選択`,exact:true}).click();await expect(input(page)).toBeFocused();await command(page,"printf 'FOCUS_INTENT_OK\\n'",'FOCUS_INTENT_OK');
});

test('a hidden status HTTP read aborts before it can block another panes in-flight unsubscribe',async({page,soda})=>{
 const wire=frames(page),queue:(string|Buffer)[]=[];let holdPane='',holding=false,releaseWS=()=>{};
 await page.routeWebSocket('**/api/v1/ws',route=>{const server=route.connectToServer();route.onMessage(message=>server.send(message));server.onMessage(message=>{const value=JSON.parse(String(message));if(value.event==='terminal_commit'&&value.pane_id===holdPane)holding=true;if(holding)queue.push(message);else route.send(message);});releaseWS=()=>{holding=false;holdPane='';for(const message of queue.splice(0))route.send(message);};});
 await login(page,soda);await create(page,soda);const first=(await state(page,soda)).snapshot.workspaces[0]!,pane=first.tabs[0]!.panes[0]!.id;
 async function edit(data:unknown){const response=await page.request.post(soda.url+'/api/v1/workspace-operations',{data});expect(response.status()).toBe(200);return response.json();}
 const other=await edit({op:'add_tab',workspace_id:first.id,cwd:soda.project,shell:'/bin/sh'}),otherTab=page.locator(`#tab-${other.tab_id}`);await expect(otherTab).toBeVisible();
 let statusHeld=false,aborted=false,releaseStatus=()=>{};
 const isAdded=(url:string)=>url.includes('/api/v1/panes/')&&url.endsWith('/status')&&!url.includes(pane)&&!url.includes(other.pane_id);
 page.on('requestfailed',request=>{if(isAdded(request.url()))aborted=true;});
 await page.route('**/api/v1/panes/*/status',async route=>{if(!isAdded(route.request().url())){await route.continue();return;}const response=await route.fetch();statusHeld=true;await new Promise<void>(resolve=>{releaseStatus=resolve;});await route.fulfill({response}).catch(()=>{});});
 await edit({op:'split_pane',pane_id:pane,direction:'right',ratio:0.5,cwd:soda.project,shell:'/bin/sh'});await expect.poll(()=>statusHeld).toBe(true);await expect(page.locator('.pane-surface')).toHaveCount(2);
 holdPane=pane;const current=await status(page,soda,pane),connection=String(wire.received.find(frame=>frame.event==='welcome')!.connection_id);
 const response=await page.request.post(soda.url+`/api/v1/panes/${pane}/input`,{data:Buffer.from("printf 'STATUS_CANCEL\\n'\n"),headers:{'Content-Type':'application/octet-stream','Soda-Connection-Id':connection,'Soda-Run-Id':current.run_id!}});expect(response.status()).toBe(202);await expect.poll(()=>holding).toBe(true);
 const count=wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length,welcomes=wire.received.filter(frame=>frame.event==='welcome').length;
 try{
  await otherTab.click();await expect.poll(()=>aborted).toBe(true);await expect.poll(()=>wire.sent.filter(frame=>frame.method==='pane_unsubscribe').length).toBeGreaterThan(count);
  expect((wire.sent.filter(frame=>frame.method==='pane_unsubscribe')[count]!.params as {pane_id:string}).pane_id).toBe(pane);releaseWS();
  await expect(activePane(page)).toHaveAttribute('data-pane-id',other.pane_id);await expect(activePane(page).locator('.terminal-host')).toHaveAttribute('aria-busy','false');
  expect(wire.received.filter(frame=>frame.event==='welcome')).toHaveLength(welcomes);await input(page).click();await command(page,"printf 'UNBLOCKED_OTHER\\n'",'UNBLOCKED_OTHER');
 }finally{releaseStatus();releaseWS();}
});

test('pane mouse and paste ownership survives remote focus, remote zoom and narrow keyboard selection',async({page,soda},info)=>{
 const programs:string[]=[];
 for(let index=0;index<2;index++){const program=join(soda.project,`input-${index}.py`);await writeFile(program,`#!/usr/bin/python3\nimport os,tty\ntty.setraw(0)\nos.write(1,b'\\x1b[?2004h\\x1b[?1000h\\x1b[?1006hINPUT_${index}_READY\\r\\n')\nwhile True:\n value=os.read(0,8192)\n if not value:break\n os.write(1,b'\\r\\nOUT_'+value.hex().encode()+b'\\r\\n')\n`,{mode:0o700});programs.push(program);}
 const wire=frames(page);await login(page,soda);await create(page,soda,programs[0]!);const first=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id;
 await page.getByRole('button',{name:'右に分割',exact:true}).click();await page.getByLabel('起動するプログラム').fill(programs[1]!);await page.getByRole('button',{name:'作成して起動'}).click();await expect(input(page)).toBeFocused();await expect(output(page)).toContainText('INPUT_1_READY');
 const second=(await activePane(page).getAttribute('data-pane-id'))!,one=page.locator(`.pane-surface[data-pane-id="${first}"]`),screen=(await one.locator('.xterm-screen').boundingBox())!,before=wire.sent.filter(frame=>frame.method==='pane_input').length;
 await page.mouse.click(screen.x+25,screen.y+18);await expect(activePane(page)).toHaveAttribute('data-pane-id',first);await expect(input(page)).toBeFocused();
 await expect.poll(()=>wire.sent.filter(frame=>frame.method==='pane_input').length).toBeGreaterThan(before);
 const mouse=wire.sent.filter(frame=>frame.method==='pane_input').slice(before);expect(mouse.every(frame=>(frame.params as {pane_id:string}).pane_id===first)).toBe(true);expect(Buffer.concat(mouse.map(frame=>Buffer.from((frame.params as {data_base64:string}).data_base64,'base64url'))).toString('utf8')).toMatch(/\x1b\[<0;\d+;\d+M/);
 const paste=async(text:string)=>input(page).evaluate((element,text)=>{const data=new DataTransfer();data.setData('text/plain',text);element.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}));},text);
 await paste('FIRST_PASTE');await expect(output(page)).toContainText(Buffer.from('\x1b[200~FIRST_PASTE\x1b[201~').toString('hex'));
 async function edit(data:unknown){const response=await page.request.post(soda.url+'/api/v1/workspace-operations',{data});expect(response.status()).toBe(200);}
 await edit({op:'focus_pane',pane_id:second});await expect.poll(()=>wire.received.some(frame=>frame.event==='state_changed'&&(frame.state as Document).snapshot.focus?.pane_id===second)).toBe(true);
 await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));await expect(activePane(page)).toHaveAttribute('data-pane-id',first);await expect(input(page)).toBeFocused();
 await edit({op:'zoom_pane',pane_id:second,enabled:true});await expect(page.locator('.pane-surface')).toHaveCount(1);await expect(activePane(page)).toHaveAttribute('data-pane-id',second);await expect(page.getByRole('alert')).toContainText('入力先を確認');expect(await input(page).evaluate(element=>element===document.activeElement)).toBe(false);
 const noInput=wire.sent.filter(frame=>frame.method==='pane_input').length;await page.keyboard.type('MUST_NOT_ENTER');expect(wire.sent.filter(frame=>frame.method==='pane_input')).toHaveLength(noInput);
 await input(page).click();await paste('SECOND');await expect(output(page)).toContainText(Buffer.from('\x1b[200~SECOND\x1b[201~').toString('hex'));expect((wire.sent.filter(frame=>frame.method==='pane_input').at(-1)!.params as {pane_id:string}).pane_id).toBe(second);
 await page.setViewportSize({width:390,height:728});await page.getByRole('button',{name:'分割表示に戻す',exact:true}).click();await expect(page.locator('.pane-surface')).toHaveCount(2);await expect(page.locator('.terminal-host[aria-busy=false]')).toHaveCount(2);
 await expect(page.getByRole('button',{name:'拡大',exact:true})).toBeFocused();
 const keyboardBefore=wire.sent.filter(frame=>frame.method==='pane_input').length;
 await page.keyboard.press('Shift+Tab');await page.keyboard.press('Shift+Tab');const selector=page.getByLabel('このタブの入力先');await expect(selector).toBeFocused();await page.keyboard.press('Home');await expect(activePane(page)).toHaveAttribute('data-pane-id',first);await expect(selector).toBeFocused();await page.keyboard.press('End');await expect(activePane(page)).toHaveAttribute('data-pane-id',second);await expect(selector).toBeFocused();expect(wire.sent.filter(frame=>frame.method==='pane_input')).toHaveLength(keyboardBefore);
 await expect.poll(()=>page.locator('.pane-surface').evaluateAll(panes=>panes.every(pane=>{const host=pane.querySelector('.terminal-host')!.getBoundingClientRect(),screen=pane.querySelector('.xterm-screen')!.getBoundingClientRect();return screen.right<=host.right+1&&screen.bottom<=host.bottom+1;}))).toBe(true);expect(await page.evaluate(()=>document.body.scrollWidth<=innerWidth)).toBe(true);await page.screenshot({path:info.outputPath('multipane-narrow.png')});
});

test('a delayed zoom reply keeps a later keyboard focus on an inactive tab',async({page,soda})=>{
 await login(page,soda);await create(page,soda);const original=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!;
 await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await page.getByRole('button',{name:'作成して起動'}).click();await expect(input(page)).toBeFocused();
 const selected=(await state(page,soda)).snapshot.workspaces[0]!.tabs[1]!;
 await page.getByRole('button',{name:'右に分割',exact:true}).click();await page.getByRole('button',{name:'作成して起動'}).click();await expect(input(page)).toBeFocused();
 let held=false,release=()=>{};
 await page.route('**/api/v1/workspace-operations',async route=>{if((route.request().postDataJSON() as {op:string}).op!=='zoom_pane'){await route.continue();return;}const response=await route.fetch();held=true;await new Promise<void>(resolve=>{release=resolve;});await route.fulfill({response});});
 await page.getByRole('button',{name:'拡大',exact:true}).click();await expect.poll(()=>held).toBe(true);await expect(page.locator('.pane-surface')).toHaveCount(1);
 const selectedTab=page.locator(`#tab-${selected.id}`),originalTab=page.locator(`#tab-${original.id}`);
 await tabTo(page,selectedTab);await page.keyboard.press('Home');await expect(originalTab).toBeFocused();release();await expect(page.getByRole('button',{name:'分割表示に戻す',exact:true})).toBeEnabled();await expect(originalTab).toBeFocused();await expect(selectedTab).toHaveAttribute('aria-selected','true');
});

test('closing the selected pane retains the surviving terminal widget and its input ownership',async({page,soda})=>{
 const wire=frames(page);await login(page,soda);await create(page,soda);await command(page,"printf 'SURVIVING_PANE\\n'",'SURVIVING_PANE');
 const survivor=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id,widget=await input(page).elementHandle();
 await page.getByRole('button',{name:'下に分割',exact:true}).click();await page.getByRole('button',{name:'作成して起動'}).click();await expect(input(page)).toBeFocused();const closing=(await activePane(page).getAttribute('data-pane-id'))!;
 await page.setViewportSize({width:390,height:728});await input(page).press('Control+Shift+M');await tabTo(page,page.getByRole('button',{name:'ペインを閉じる',exact:true}));await page.keyboard.press('Enter');await page.keyboard.press('Escape');await page.keyboard.press('Enter');await page.keyboard.press('Tab');
 const before=wire.sent.length;await page.keyboard.press('Enter');await expect(page.getByRole('dialog')).not.toBeVisible();await expect(activePane(page)).toHaveAttribute('data-pane-id',survivor);await expect(input(page)).toBeFocused();
 await command(page,"printf 'SURVIVOR_''STILL_OWNED\\n'",'SURVIVOR_STILL_OWNED');
 expect(await widget!.evaluate(element=>element.isConnected)).toBe(true);
 const unsubscribed=wire.sent.slice(before).filter(frame=>frame.method==='pane_unsubscribe').map(frame=>(frame.params as {pane_id:string}).pane_id);
 expect(unsubscribed).toContain(closing);expect(unsubscribed).not.toContain(survivor);await expect(page.getByRole('alert')).toHaveCount(0);
});

test('an accepted resize reports its original pane and run after switching tabs',async({page,soda})=>{
 await login(page,soda);await create(page,soda);const old=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!,oldPane=old.panes[0]!.id;
 await page.getByRole('button',{name:'＋ タブ追加',exact:true}).click();await page.getByRole('button',{name:'作成して起動'}).click();await expect(input(page)).toBeFocused();const other=(await state(page,soda)).snapshot.workspaces[0]!.tabs[1]!,otherPane=other.panes[0]!.id;
 await page.locator(`#tab-${old.id}`).click();await expect(activePane(page)).toHaveAttribute('data-pane-id',oldPane);await expect(activePane(page).locator('.terminal-host')).toHaveAttribute('aria-busy','false');
 await expect.poll(()=>activePane(page).evaluate(pane=>{const host=pane.querySelector('.terminal-host')!.getBoundingClientRect(),screen=pane.querySelector('.xterm-screen')!.getBoundingClientRect();return screen.right<=host.right+1&&screen.bottom<=host.bottom+1;})).toBe(true);
 let held=false,release=()=>{},requests=0,run='';
 await page.route(`**/api/v1/panes/${oldPane}/resize`,async route=>{requests++;run=route.request().headers()['soda-run-id']!;const response=await route.fetch();expect(response.status()).toBe(200);held=true;await new Promise<void>(resolve=>{release=resolve;});await route.fulfill({status:503,contentType:'application/json',body:'{}'}).catch(()=>{});});
 await page.setViewportSize({width:1100,height:780});await expect.poll(()=>held).toBe(true);
 try{
  await page.locator(`#tab-${other.id}`).click();await expect(activePane(page)).toHaveAttribute('data-pane-id',otherPane);await expect(activePane(page).locator('.terminal-host')).toHaveAttribute('aria-busy','false');release();
  const alert=page.getByRole('alert');await expect(alert).toContainText(`端末 ${oldPane.slice(0,8)}（実行 ${run.slice(0,8)}）`);await expect(alert).toContainText('操作結果を確認できませんでした');await expect(activePane(page)).toHaveAttribute('data-pane-id',otherPane);
  await input(page).click();await command(page,"printf 'NEW_''PANE_OK\\n'",'NEW_PANE_OK');expect(requests).toBe(1);
 }finally{release();}
});

test('restored app content has no terminal renderer or terminal subscriptions',async({page,soda})=>{
 await soda.stop();
 const workspace=randomUUID(),tab=randomUUID(),app=randomUUID(),terminal=randomUUID();
 const fixture:Document={schema_version:1,snapshot:{saved_ms:0,groups:[],focus:{workspace_id:workspace,tab_id:tab,pane_id:app},workspaces:[{
  id:workspace,label:'アプリの作業',cwd:soda.project,project_dir:null,group_id:null,active_tab_id:tab,tabs:[{
   id:tab,label:'混在',focused_pane_id:app,zoomed_pane_id:null,views:[],layout:{kind:'split',id:randomUUID(),direction:'right',ratio:0.5,first:{kind:'pane',pane_id:app},second:{kind:'pane',pane_id:terminal}},
   panes:[{id:app,label:'表示用アプリ',content:{kind:'app',binding:{id:randomUUID(),extension_key:'opaque:inactive-fixture'}}},{id:terminal,label:'通常の端末',content:{kind:'terminal',cwd:soda.project,shell:'/bin/sh'}}]
  }]
 }]}};
 // Seed current-format private state only while this test's server is stopped.
 await writeFile(join(soda.directory,'state/session.json'),JSON.stringify(fixture),{mode:0o600});await soda.start();
 const wire=frames(page),requests:string[]=[];page.on('request',request=>requests.push(new URL(request.url()).pathname));
 await login(page,soda);
 const appPane=page.getByRole('region',{name:`アプリ ${app.slice(0,8)}`,exact:true});
 const terminalPane=page.getByRole('region',{name:`端末 ${terminal.slice(0,8)}`,exact:true});
 await expect(appPane).toBeVisible();await expect(appPane.getByRole('status')).toContainText('拡張が停止中、または現在の対象外です。');
 await expect(appPane.locator('.terminal-host')).toHaveCount(0);
 await expect(page.getByRole('button',{name:'起動',exact:true})).toHaveCount(0);
 await page.getByRole('button',{name:`アプリ ${app.slice(0,8)} を選択`,exact:true}).focus();await page.keyboard.press('x');
 await expect(terminalPane).toBeVisible();
 await expect(terminalPane.locator('.pane-empty')).toContainText('端末は停止しています');
 expect(requests.some(path=>path.startsWith(`/api/v1/panes/${app}/`))).toBe(false);
 expect(wire.sent.some(frame=>frame.method==='pane_subscribe'&&(frame.params as {pane_id?:string})?.pane_id===app)).toBe(false);
 expect(wire.bytes().length).toBe(0);
 await page.setViewportSize({width:390,height:728});await expect(appPane).toBeVisible();await expect(appPane.locator('.terminal-host')).toHaveCount(0);
 await page.getByRole('button',{name:'ペインを閉じる',exact:true}).click();await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();
 await expect(appPane).toHaveCount(0);await expect(terminalPane).toBeVisible();
 await page.getByRole('button',{name:'ペインを閉じる',exact:true}).click();await page.getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.locator('.pane-surface')).toHaveCount(0);
 await expect(page.getByRole('button',{name:'アプリ/ビュー',exact:true})).toBeEnabled();await page.getByRole('button',{name:'アプリ/ビュー',exact:true}).click();const results=page.getByRole('dialog',{name:'アプリ/ビュー',exact:true});await expect(results.locator('[data-app-operation]')).toHaveCount(1);await results.getByRole('button',{name:'結果を確認',exact:true}).click();await expect(results).toContainText('処理の反映: 反映済み');
});

test('current row metadata is required by the embedded parser after real server rendering',async({page,soda})=>{
 let mutation: 'missing'|'type'|'contradiction'|null=null; let changed=0; const observed:boolean[]=[];
 await page.routeWebSocket('**/api/v1/ws',route=>{
  const server=route.connectToServer(); route.onMessage(message=>server.send(message));
  server.onMessage(message=>{
   const frame=JSON.parse(String(message));
   if(frame.event==='terminal_rows' && frame.rows.length){
    observed.push(frame.rows.every((r:Record<string,unknown>)=>typeof r.wide_wrap_pad==='boolean'));
    if(mutation){ const kind=mutation; mutation=null; changed++; const row=frame.rows[0];
     if(kind==='missing')delete row.wide_wrap_pad;
     else if(kind==='type')row.wide_wrap_pad='false';
     else {row.wide_wrap_pad=true;row.wrapped=false;}
     route.send(JSON.stringify(frame));return;
    }
   }
   route.send(message);
  });
 });
 await login(page,soda);await create(page,soda);await command(page,"printf '%s%s\\n' METADATA_ VISIBLE",'METADATA_VISIBLE');
 await expect.poll(()=>observed.length).toBeGreaterThan(0);expect(observed.every(Boolean)).toBe(true);
 for(const kind of ['missing','type','contradiction'] as const){
  await input(page).focus();await expect(input(page)).toBeFocused();mutation=kind;await page.keyboard.press('x');await expect(page.getByRole('banner').getByRole('status')).toHaveText('更新エラー');
  await expect(page.getByRole('alert')).toContainText('画面の更新を検証できませんでした');
  await page.getByRole('button',{name:'再接続',exact:true}).click();await expect(page.getByRole('banner').getByRole('status')).toHaveText('接続済み');await expect(input(page)).toBeFocused();await input(page).press('Control+U');
 }
 expect(changed).toBe(3);await input(page).press('Control+U');await command(page,"printf '%s%s\\n' METADATA_ RECOVERED",'METADATA_RECOVERED');
});
