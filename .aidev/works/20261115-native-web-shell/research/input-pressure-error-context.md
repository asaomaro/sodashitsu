# Instructions

- Following Playwright test failed.
- Explain why, be concise, respect Playwright best practices.
- Provide a snippet of code with the fix, if possible.

# Test info

- Name: browser.spec.ts >> keyboard alone reaches dialogs, pane selection, history and copy after process exit
- Location: tests/browser.spec.ts:141:1

# Error details

```
Error: expect(locator).toContainText(expected) failed

Locator: locator('.xterm-accessibility-tree')
Expected substring: "KEY_HISTORY_99"
Received string:    "$ i=0; while [ $i -lt 100 ]; do printf \"KEY_HISTORY_%s\\n\" \"$i\" i=(1);de                                                 /bin/sh: 1: Syntax error: \"(\" unexpected (expecting \"done\")                                                             $                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       "
Timeout: 8000ms

Call log:
  - Expect "toContainText" locator('.xterm-accessibility-tree') with timeout 8000ms
  - waiting for locator('.xterm-accessibility-tree')
    6 × locator resolved to <div role="list" class="xterm-accessibility-tree">…</div>
      - unexpected value "$ i=0; while [ $i -lt 100 ]; do printf                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  "
    14 × locator resolved to <div role="list" class="xterm-accessibility-tree">…</div>
       - unexpected value "$ i=0; while [ $i -lt 100 ]; do printf "KEY_HISTORY_%s\n" "$i" i=(1);de                                                 /bin/sh: 1: Syntax error: "(" unexpected (expecting "done")                                                             $                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       "

```

```yaml
- list:
  - listitem: $ i=0; while [ $i -lt 100 ]; do printf "KEY_HISTORY_%s\n" "$i" i=(1);de
  - listitem: "/bin/sh: 1: Syntax error: \"(\" unexpected (expecting \"done\")"
  - listitem: $
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
  - listitem
```

# Test source

```ts
  1   | import { test as base, expect, type Page, type WebSocketRoute } from '@playwright/test';
  2   | import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';
  3   | import { chmod, mkdtemp, mkdir, readFile, writeFile, rm } from 'node:fs/promises';
  4   | import { tmpdir } from 'node:os';
  5   | import { resolve, join } from 'node:path';
  6   | import { createInterface } from 'node:readline';
  7   | import type { Document, PaneStatus } from '../src/protocol';
  8   | const root=resolve(import.meta.dirname,'../..'),binary=process.env.SODA_SERVER_BIN??join(root,'target/release/soda');
  9   | interface Harness { directory:string;project:string;url:string;token:string;start:()=>Promise<void>;stop:()=>Promise<void> }
  10  | const test=base.extend<{soda:Harness}>({soda:async({},use)=>{
  11  |  const directory=await mkdtemp(join(tmpdir(),'soda-browser-e2e-'));await chmod(directory,0o700);const project=join(directory,'project');await mkdir(project,{mode:0o700});
  12  |  let processHandle:ChildProcessWithoutNullStreams|null=null;
  13  |  const soda:Harness={directory,project,url:'',token:'',async start(){
  14  |   const env={...process.env};delete env.SODA_TOKEN;delete env.SODA_SESSION;
  15  |   const child=spawn(binary,['serve','--state-dir',join(directory,'state'),'--listen','127.0.0.1:0'],{env,stdio:['pipe','pipe','pipe']});processHandle=child;
  16  |   const ready=new Promise<string>((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('isolated server ready timeout')),8000);const lines=createInterface({input:child.stdout});lines.on('line',line=>{const record=JSON.parse(line);if(record.event==='ready'){clearTimeout(timer);resolve(record.url as string);}});child.once('error',reject);child.once('exit',()=>{clearTimeout(timer);reject(Error('isolated server exited before ready'));});});
  17  |   // Tokens never enter a URL, trace, screenshot text, console, or failed assertion.
  18  |   const lines=createInterface({input:child.stderr});lines.on('line',line=>{try{const record=JSON.parse(line);if(record.event==='token_created')soda.token=record.token;}catch{/* private process diagnostics are not echoed */}});
  19  |   soda.url=await ready;
  20  |  },async stop(){const child=processHandle;if(!child)return;processHandle=null;if(child.exitCode!==null)return;const ended=new Promise<void>(resolve=>child.once('exit',()=>resolve()));child.kill('SIGTERM');await ended;}};
  21  |  try{await soda.start();await use(soda);}finally{await soda.stop();await rm(directory,{recursive:true,force:true});}
  22  | }});
  23  | async function login(page:Page,soda:Harness){await page.goto(soda.url);await page.getByLabel('ログイントークン').fill(soda.token);await page.getByRole('button',{name:'ログイン',exact:true}).click();await expect(page.getByRole('status')).toHaveText('接続済み');}
  24  | async function create(page:Page,soda:Harness,shell='/bin/sh'){
  25  |  await page.getByRole('button',{name:'ワークスペースを作成',exact:true}).click();await expect(page.getByRole('dialog')).toBeVisible();
  26  |  await page.getByLabel('作業フォルダ（絶対パス）').fill(soda.project);await page.getByLabel('起動するプログラム').fill(shell);await page.getByRole('button',{name:'作成して起動'}).click();
  27  |  await expect(page.getByRole('dialog')).not.toBeVisible();await expect(page.getByLabel('端末への入力',{exact:true})).toBeFocused();
  28  | }
  29  | const input=(page:Page)=>page.getByLabel('端末への入力',{exact:true});
  30  | const output=(page:Page)=>page.locator('.xterm-accessibility-tree');
  31  | async function state(page:Page,soda:Harness):Promise<Document>{const response=await page.request.get(soda.url+'/api/v1/state');expect(response.status()).toBe(200);return response.json();}
  32  | async function status(page:Page,soda:Harness,pane:string):Promise<PaneStatus>{const response=await page.request.get(soda.url+`/api/v1/panes/${pane}/status`);expect(response.status()).toBe(200);return response.json();}
  33  | function frames(page:Page){const sent:Record<string,unknown>[]=[],received:Record<string,unknown>[]=[];page.on('websocket',ws=>{ws.on('framesent',event=>{try{sent.push(JSON.parse(String(event.payload)));}catch{}});ws.on('framereceived',event=>{try{received.push(JSON.parse(String(event.payload)));}catch{}});});return {sent,received,bytes:()=>sent.filter(f=>f.method==='pane_input').map(f=>Buffer.from((f.params as {data_base64:string}).data_base64,'base64url')).reduce((a,b)=>Buffer.concat([a,b]),Buffer.alloc(0))};}
> 34  | async function command(page:Page,command:string,marker:string){await input(page).pressSequentially(command,{delay:8});await input(page).press('Enter');await expect(output(page)).toContainText(marker);}
      |                                                                                                                                                                                   ^ Error: expect(locator).toContainText(expected) failed
  35  | 
  36  | test('login, cancel, shell, native Unicode/IME/clipboard, focus and narrow geometry',async({page,context,soda},info)=>{
  37  |  const wire=frames(page);await login(page,soda);
  38  |  await page.getByRole('button',{name:'ワークスペースを作成',exact:true}).click();await expect(page.getByLabel('作業フォルダ（絶対パス）')).toBeFocused();await page.getByLabel('作業フォルダ（絶対パス）').fill('/never-submitted');await page.keyboard.press('Escape');
  39  |  expect((await state(page,soda)).snapshot.workspaces).toHaveLength(0);await expect(page.getByRole('button',{name:'ワークスペースを作成',exact:true})).toBeFocused();
  40  |  await create(page,soda);await command(page,"printf 'UNICODE_日本語_🦀\\n'",'UNICODE_日本語_🦀');
  41  |  await expect.poll(()=>wire.bytes().toString('utf8')).toContain("UNICODE_日本語_🦀");
  42  |  await input(page).pressSequentially("printf 'IME_",{delay:8});const cdp=await context.newCDPSession(page);
  43  |  await cdp.send('Input.imeSetComposition',{text:'仮',selectionStart:1,selectionEnd:1});await expect(page.locator('.composition-view.active')).toHaveText('仮');
  44  |  await input(page).evaluate(element=>element.dispatchEvent(new KeyboardEvent('keydown',{key:'M',code:'KeyM',keyCode:77,ctrlKey:true,shiftKey:true,isComposing:true,bubbles:true})));
  45  |  await expect(page.locator('.composition-view.active')).toHaveText('仮');expect(wire.bytes().toString('utf8')).not.toContain('仮');
  46  |  await cdp.send('Input.insertText',{text:'合成'});await input(page).pressSequentially("\\n'",{delay:8});await input(page).press('Enter');await expect(output(page)).toContainText('IME_合成');
  47  |  await expect.poll(()=>wire.bytes().toString('utf8').split('合成').length).toBe(2);
  48  |  await input(page).press('Control+Shift+M');await expect(page.getByRole('button',{name:'＋ 新規作成',exact:true})).toBeFocused();
  49  |  await context.grantPermissions(['clipboard-read','clipboard-write']);
  50  |  const screen=await page.locator('.xterm-screen').boundingBox();expect(screen).not.toBeNull();
  51  |  // Select the actual rendered output row; native clipboard text is observed in the browser.
  52  |  await page.mouse.move(screen!.x+1,screen!.y+27);await page.mouse.down();await page.mouse.move(screen!.x+240,screen!.y+27,{steps:12});await page.mouse.up();await input(page).press('Control+Shift+C');
  53  |  await expect.poll(()=>page.evaluate(()=>navigator.clipboard.readText())).toContain('UNICODE_日本語_🦀');
  54  |  await page.evaluate(()=>navigator.clipboard.writeText("printf 'PASTE_DONE\\n'\r"));await input(page).press('Control+Shift+V');await expect(output(page)).toContainText('PASTE_DONE');
  55  |  await Promise.all([page.waitForResponse(r=>r.url().endsWith('/resize')&&r.ok()),page.setViewportSize({width:390,height:728})]);
  56  |  await expect.poll(()=>page.evaluate(()=>{const host=document.querySelector('.terminal-host')!,screen=document.querySelector('.xterm-screen')!,h=host.getBoundingClientRect(),s=screen.getBoundingClientRect();return s.bottom<=h.bottom&&s.right<=h.right&&document.body.scrollWidth<=innerWidth;})).toBe(true);
  57  |  await expect(page.getByLabel('ワークスペース・端末')).toBeVisible();await expect(page.getByRole('button',{name:'停止',exact:true})).toBeVisible();
  58  |  await page.screenshot({path:info.outputPath('narrow.png')});
  59  |  expect(wire.sent.some(frame=>frame.method==='pane_ack')).toBe(true);
  60  | });
  61  | 
  62  | test('stop/cancel/new run/delete and normal restart keep UUIDs without adopting a process',async({page,soda})=>{
  63  |  await login(page,soda);await create(page,soda);const first=await state(page,soda),workspace=first.snapshot.workspaces[0]!,pane=workspace.tabs[0]!.panes[0]!.id;
  64  |  const run=(await status(page,soda,pane)).run_id;expect(run).not.toBeNull();
  65  |  await page.getByRole('button',{name:'停止',exact:true}).click();await expect(page.getByRole('button',{name:'取り消し',exact:true})).toBeFocused();await page.keyboard.press('Escape');expect((await status(page,soda,pane)).run_id).toBe(run);
  66  |  await page.getByRole('button',{name:'停止',exact:true}).click();await page.getByRole('button',{name:'停止する',exact:true}).click();await expect(page.getByRole('button',{name:'起動',exact:true})).toBeEnabled();
  67  |  await page.getByRole('button',{name:'起動',exact:true}).click();await expect(input(page)).toBeFocused();expect((await status(page,soda,pane)).run_id).not.toBe(run);
  68  |  await page.getByRole('button',{name:'削除',exact:true}).click();await expect(page.getByRole('button',{name:'取り消し',exact:true})).toBeFocused();await page.getByRole('button',{name:'取り消し',exact:true}).click();expect((await state(page,soda)).snapshot.workspaces[0]!.id).toBe(workspace.id);
  69  |  await soda.stop();await soda.start();await page.goto(soda.url);await expect(page.getByRole('status')).toHaveText('接続済み');await expect(page.getByRole('button',{name:'起動',exact:true})).toBeEnabled();
  70  |  const restored=await state(page,soda);expect(restored.snapshot.workspaces[0]!.id).toBe(workspace.id);expect(restored.snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id).toBe(pane);expect((await status(page,soda,pane)).status).toBe('not_running');
  71  |  await page.getByRole('button',{name:'削除',exact:true}).click();await page.getByRole('button',{name:'削除する',exact:true}).click();await expect(page.getByRole('button',{name:'＋ 新規作成',exact:true})).toBeFocused();expect((await state(page,soda)).snapshot.workspaces).toHaveLength(0);
  72  | });
  73  | 
  74  | test('network reconnect gets a new connection and never replays an old input batch',async({page,soda})=>{
  75  |  const wire=frames(page),observedInputs:string[]=[];let intercepted:WebSocketRoute|null=null,drop=false,held=0;
  76  |  await page.routeWebSocket('**/api/v1/ws',route=>{intercepted=route;const server=route.connectToServer();route.onMessage(message=>{const frame=JSON.parse(String(message));if(frame.method==='pane_input')observedInputs.push(Buffer.from(frame.params.data_base64,'base64url').toString('utf8'));if(drop&&frame.method==='pane_input'){held++;drop=false;route.close({code:1013,reason:'isolated test disconnect'});return;}server.send(message);});server.onMessage(message=>route.send(message));});
  77  |  await login(page,soda);await create(page,soda);const old=wire.received.find(frame=>frame.event==='welcome')!.connection_id;
  78  |  drop=true;await input(page).press('x');await expect.poll(()=>held).toBe(1);await expect(page.getByRole('status')).toHaveText('接続済み');await expect.poll(()=>wire.received.filter(frame=>frame.event==='welcome').length).toBeGreaterThan(1);
  79  |  await expect(input(page)).toBeFocused();expect(wire.received.filter(frame=>frame.event==='welcome').at(-1)!.connection_id).not.toBe(old);
  80  |  await command(page,"printf 'RECONNECTED\\n'",'RECONNECTED');expect(observedInputs.join('').split('x').length).toBe(2);expect(intercepted).not.toBeNull();
  81  | });
  82  | 
  83  | test('malformed current frames stop input until explicit reconnect; logout revokes the other tab',async({page,context,soda})=>{
  84  |  let malformed=false;
  85  |  await page.routeWebSocket('**/api/v1/ws',route=>{const server=route.connectToServer();route.onMessage(message=>server.send(message));server.onMessage(message=>{const frame=JSON.parse(String(message));if(malformed&&frame.event==='terminal_begin'){malformed=false;route.send(JSON.stringify({...frame,cols:'bad'}));}else route.send(message);});});
  86  |  await login(page,soda);await create(page,soda);malformed=true;await input(page).press('a');await expect(page.getByRole('status')).toHaveText('更新エラー');await expect(page.getByRole('alert')).toContainText('画面の更新を検証できませんでした');
  87  |  await page.getByRole('button',{name:'再接続',exact:true}).click();await expect(page.getByRole('status')).toHaveText('接続済み');await expect(input(page)).toBeFocused();
  88  |  const other=await context.newPage();await other.goto(soda.url);await expect(other.getByRole('status')).toHaveText('接続済み');await page.getByRole('button',{name:'ログアウト',exact:true}).click();
  89  |  await expect(page.getByLabel('ログイントークン')).toBeFocused();await expect(other.getByLabel('ログイントークン')).toBeFocused();
  90  | });
  91  | 
  92  | test('failed start and oversized paste are visible failures without an implicit fallback',async({page,soda})=>{
  93  |  await login(page,soda);await page.getByRole('button',{name:'ワークスペースを作成',exact:true}).click();await page.getByLabel('作業フォルダ（絶対パス）').fill(soda.project);await page.getByLabel('起動するプログラム').fill(join(soda.directory,'does-not-exist'));await page.getByRole('button',{name:'作成して起動'}).click();await expect(page.getByRole('alert')).toBeVisible();await expect(page.getByRole('dialog')).toBeVisible();await page.getByRole('button',{name:'取り消し',exact:true}).click();
  94  |  expect((await state(page,soda)).snapshot.workspaces).toHaveLength(0);await create(page,soda);const wire=frames(page),before=wire.sent.filter(f=>f.method==='pane_input').length;
  95  |  await input(page).evaluate(element=>{const data=new DataTransfer();data.setData('text/plain','A'.repeat(65537));element.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}));});
  96  |  await expect(page.getByRole('alert')).toContainText('入力が上限を超えています');expect(wire.sent.filter(f=>f.method==='pane_input')).toHaveLength(before);
  97  | });
  98  | 
  99  | test('actual VT history, attributes, alternate screen and enhanced input reach the same raw process',async({page,soda},info)=>{
  100 |  const program=join(soda.directory,'raw-terminal.py'),log=join(soda.directory,'input.ndjson');
  101 |  const source=`#!/usr/bin/env python3
  102 | import os,sys,tty,base64,json
  103 | log=${JSON.stringify(log)}
  104 | tty.setraw(0)
  105 | def out(value): os.write(1,value.encode('utf8'))
  106 | for i in range(100): out('HISTORY_%03d\\r\\n'%i)
  107 | out('\\x1b[31;4:3mRED_UNDERLINE_界é🦀\\x1b[0m\\r\\nRAW_READY\\r\\n')
  108 | while True:
  109 |  data=os.read(0,8192)
  110 |  if not data: break
  111 |  with open(log,'a') as f: f.write(json.dumps({'data':base64.b64encode(data).decode()})+'\\n')
  112 |  if data==b'a': out('\\x1b[?1049hALT_VISIBLE')
  113 |  elif data==b'n': out('\\x1b[?1049lNORMAL_RETURNED')
  114 |  elif data==b'k': out('\\x1b[>31uKITTY_READY')
  115 |  elif data==b'm': out('\\x1b[?1003h\\x1b[?1006hMOUSE_READY')
  116 |  elif data==b'h': out('\\x1b[3jHISTORY_CLEARED')
  117 |  elif data==b'q': break
  118 | `;await writeFile(program,source,{mode:0o700});
  119 |  const wire=frames(page);await login(page,soda);await create(page,soda,program);await expect(output(page)).toContainText('RAW_READY');
  120 |  // The canvas is inspected in the screenshot; accessible DOM and browser frames are
  121 |  // additional observations, never a separate WS client's ready signal.
  122 |  await expect(output(page)).toContainText('RED_UNDERLINE_界é🦀');await page.screenshot({path:info.outputPath('native-attributes.png')});
  123 |  expect(wire.received.some(frame=>frame.event==='terminal_begin'&&(frame.normal as {history:number}).history>0)).toBe(true);
  124 |  await page.locator('.xterm-screen').hover();await page.mouse.wheel(0,-1200);await expect(output(page)).toContainText('HISTORY_');
  125 |  await input(page).press('a');await expect(output(page)).toContainText('ALT_VISIBLE');expect(await output(page).innerText()).not.toContain('RAW_READY');
  126 |  await input(page).press('n');await expect(output(page)).toContainText('NORMAL_RETURNED');
  127 |  await input(page).press('m');await expect(output(page)).toContainText('MOUSE_READY');const screen=await page.locator('.xterm-screen').boundingBox();await page.mouse.click(screen!.x+50,screen!.y+20);
  128 |  const received=async()=>{try{return (await readFile(log,'utf8')).trim().split('\n').map(line=>Buffer.from((JSON.parse(line) as {data:string}).data,'base64')).reduce((a,b)=>Buffer.concat([a,b]),Buffer.alloc(0)).toString('utf8');}catch{return '';}};
  129 |  await expect.poll(received).toContain('\x1b[<');
  130 |  await input(page).press('k');await expect(output(page)).toContainText('KITTY_READY');await input(page).press('Control+a');await expect.poll(received).toContain('\x1b[97;5:1u');
  131 |  await input(page).press('Shift+A');await expect.poll(received).toContain('\x1b[97:65;2:1;65u');
  132 | });
  133 | 
  134 | test('repeated subscription failures stop automatic reconnect after six attempts',async({page,soda})=>{
```