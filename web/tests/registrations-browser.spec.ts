import { expect,type Page } from '@playwright/test';
import { mkdir,readFile,writeFile,chmod,stat,access } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { join } from 'node:path';
import { test,root,login,create,state,frames,tabTo,type Harness } from './harness';
const editor=(page:Page)=>page.getByRole('dialog',{name:'拡張の登録',exact:true});
const result=(page:Page)=>editor(page).getByRole('region',{name:'登録の保存結果'});
function native(id='rust',enabled=true){const program=process.env.SODA_TEST_EXTENSION_BIN;if(!program)throw Error('native peer binary required');return {id,execution:{kind:'native',program,args:['server']},enabled,description:'日本語🦀',allow:[],views:[{id:'info',title:'情報🦀',placements:['right'],targets:['pane'],assistant:false,requires_project:false,terminal:'markdown'}]};}
async function configure(soda:Harness,entries:unknown[]){await writeFile(join(soda.directory,'state/extensions.json'),JSON.stringify({schema_version:1,extensions:entries}),{mode:0o600});}
async function saved(soda:Harness){return JSON.parse(await readFile(join(soda.directory,'state/extensions.json'),'utf8'));}
async function open(page:Page){await page.getByRole('button',{name:'拡張の登録',exact:true}).click();await expect(editor(page)).toBeVisible();await expect(editor(page).getByRole('heading',{name:'拡張の登録',exact:true})).toBeFocused();}
async function fill(page:Page,value:unknown,kind='Rust'){await editor(page).getByRole('button',{name:kind==='Rust'?'Rustの登録を追加':'Node.jsの登録を追加',exact:true}).click();await editor(page).getByLabel('登録内容（JSON・全項目）').fill(typeof value==='string'?value:JSON.stringify(value,null,2));}
async function confirm(page:Page){await editor(page).getByRole('button',{name:'確認へ進む',exact:true}).click();await expect(editor(page).getByRole('button',{name:'取消',exact:true})).toBeFocused();await editor(page).getByRole('button',{name:'確認した登録を保存',exact:true}).click();}
async function succeeded(page:Page){await expect(result(page)).toContainText('succeeded');}
async function acknowledge(page:Page){await editor(page).getByRole('button',{name:'現在の登録を読み直す',exact:true}).click();await expect(editor(page).getByRole('button',{name:'Rustの登録を追加',exact:true})).toBeEnabled();}
async function close(page:Page){await editor(page).getByRole('button',{name:'拡張の登録を閉じる',exact:true}).click();await expect(editor(page)).not.toBeVisible();}

test('current managed metadata survives actual screen read confirmation and save',async({page,soda})=>{
 const reference={storage_version:1,install_id:'12345678-1234-4234-8234-123456789abc',digest:'a'.repeat(64),registration_digest:'b'.repeat(64)};
 await configure(soda,[{...native('managed',false),package:reference}]);await login(page,soda);await open(page);
 await editor(page).getByRole('button',{name:'編集 managed',exact:true}).click();
 const input=editor(page).getByLabel('登録内容（JSON・全項目）');const raw=JSON.parse(await input.inputValue());expect(raw.package).toEqual(reference);
 raw.description='current metadata preserved';await input.fill(JSON.stringify(raw,null,2));
 let submitted:unknown=null;page.on('request',request=>{if(request.url().endsWith('/extension-registrations/edit'))submitted=request.postDataJSON();});
 await confirm(page);await succeeded(page);expect(JSON.stringify(submitted)).toContain(reference.install_id);
 await acknowledge(page);await editor(page).getByRole('button',{name:'編集 managed',exact:true}).click();
 const reread=JSON.parse(await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue());expect(reread.package).toEqual(reference);expect(reread.description).toBe('current metadata preserved');
 expect((await saved(soda)).extensions[0].package).toEqual(reference);
});

test('actual Rust and Node registrations save through the UI, preserve complete fields and order, remove and restart',async({page,soda})=>{
 test.setTimeout(60000);
 await login(page,soda);await open(page);await expect(editor(page)).toContainText('ready（未作成）');
 await fill(page,native());await confirm(page);await succeeded(page);await acknowledge(page);
 const node=execFileSync('node',['-p','process.execPath'],{encoding:'utf8'}).trim();
 await fill(page,{id:'node',execution:{kind:'javascript',script:join(root,'fixtures/process/server-extension.mjs'),args:[],node},enabled:true},'Node');await confirm(page);await succeeded(page);await acknowledge(page);
 await editor(page).getByRole('button',{name:'編集 rust',exact:true}).click();const json=JSON.parse(await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue());
 expect(json.views[0].terminal).toBe('markdown');expect(json.views[0].title).toBe('情報🦀');expect(json.cwd).toBeNull();json.description='保存した日本語🦀';
 await editor(page).getByLabel('登録内容（JSON・全項目）').fill(JSON.stringify(json,null,2));await confirm(page);await succeeded(page);await acknowledge(page);
 expect((await saved(soda)).extensions.map((e:{id:string})=>e.id)).toEqual(['rust','node']);
 await editor(page).getByRole('button',{name:'削除 node',exact:true}).click();await expect(editor(page).getByRole('heading',{name:'削除する登録（全項目）'})).toBeVisible();await expect(editor(page).locator('pre')).toContainText('server-extension.mjs');
 await editor(page).getByRole('button',{name:'確認した登録を保存'}).click();await succeeded(page);await close(page);
 await page.getByRole('button',{name:'拡張機能',exact:true}).click();await expect(page.getByRole('dialog',{name:'拡張機能',exact:true}).locator('[data-extension-key="user:rust"]')).toContainText('running');
 await page.keyboard.press('Escape');await soda.stop();await soda.start();await page.goto(soda.url);await expect(page.getByRole('status')).toHaveText('接続済み');await open(page);
 await expect(editor(page).getByRole('button',{name:'編集 rust',exact:true})).toBeVisible();await editor(page).getByRole('button',{name:'編集 rust',exact:true}).click();
 const restored=JSON.parse(await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue());expect(restored.description).toBe('保存した日本語🦀');expect(restored.views[0].terminal).toBe('markdown');expect((await saved(soda)).extensions).toHaveLength(1);
});

test('project registration shows the resolved destination and still needs separate approval',async({page,soda})=>{
 await mkdir(join(soda.project,'.git'));await writeFile(join(soda.project,'.git/HEAD'),'ref: refs/heads/main\n');
 await login(page,soda);await create(page,soda);const workspace=(await state(page,soda)).snapshot.workspaces[0]!;
 await open(page);await editor(page).getByLabel('保存する範囲').selectOption(workspace.id);await expect(editor(page).locator('.extension-details')).toContainText(soda.project);
 await fill(page,native('project-peer'));await editor(page).getByRole('button',{name:'確認へ進む'}).click();await expect(editor(page)).toContainText('自動承認されません');await editor(page).getByRole('button',{name:'確認した登録を保存'}).click();await succeeded(page);await close(page);
 await page.getByRole('button',{name:'拡張機能',exact:true}).click();const manager=page.getByRole('dialog',{name:'拡張機能',exact:true});
 const row=manager.getByRole('button').filter({has:page.getByText('project-peer',{exact:true})});await expect(row).toContainText('pending');await row.click();await manager.getByRole('button',{name:'承認',exact:true}).click();await expect(manager.locator('.extension-details')).toContainText(soda.project);
 await manager.getByRole('button',{name:'確認した内容で確定'}).click();await expect(manager.getByRole('region',{name:'変更結果'})).toContainText('succeeded');
 await page.keyboard.press('Escape');await open(page);await acknowledge(page);await editor(page).getByRole('button',{name:'編集 project-peer',exact:true}).click();const entry=JSON.parse(await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue());entry.description='new digest';await editor(page).getByLabel('登録内容（JSON・全項目）').fill(JSON.stringify(entry));await confirm(page);await succeeded(page);await close(page);
 await page.getByRole('button',{name:'拡張機能',exact:true}).click();await expect(manager.getByRole('button').filter({has:page.getByText('project-peer',{exact:true})})).toContainText('pending');
});

test('manual source changes conflict without overwrite or replay and retain the submitted input for copying',async({page,soda})=>{
 const initial=native('sample',false);await configure(soda,[initial]);await login(page,soda);await open(page);await editor(page).getByRole('button',{name:'編集 sample',exact:true}).click();
 const value=JSON.parse(await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue());value.description='my draft';await editor(page).getByLabel('登録内容（JSON・全項目）').fill(JSON.stringify(value));
 const manual={...initial,description:'manual writer'};await configure(soda,[manual]);let edits=0;page.on('request',r=>{if(r.url().endsWith('/extension-registrations/edit'))edits++;});
 await confirm(page);await expect(result(page)).toContainText('configuration_changed');expect((await saved(soda)).extensions[0].description).toBe('manual writer');
 await result(page).getByText('送信した登録内容（コピー用）').click();await expect(result(page).locator('pre')).toContainText('my draft');expect(edits).toBe(1);
 await acknowledge(page);await editor(page).getByRole('button',{name:'編集 sample',exact:true}).click();const fresh=JSON.parse(await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue());expect(fresh.description).toBe('manual writer');expect(edits).toBe(1);
});

test('duplicate keys reach native validation unchanged and a malformed source is never repaired by the UI',async({page,soda})=>{
 const path=join(soda.directory,'state/extensions.json');await configure(soda,[native('sample',false)]);const original=await readFile(path,'utf8');
 await login(page,soda);await open(page);await editor(page).getByRole('button',{name:'編集 sample',exact:true}).click();const raw='{"id":"sample","execution":{"kind":"native","program":"/tmp/peer"},"enabled":false,"enabled":true}';
 await editor(page).getByLabel('登録内容（JSON・全項目）').fill(raw);let sent='';page.on('request',r=>{if(r.url().endsWith('/extension-registrations/edit'))sent=r.postData()??'';});await confirm(page);
 await expect(result(page)).toContainText('送信拒否');expect(sent).toContain('"entry":'+raw);expect(await readFile(path,'utf8')).toBe(original);
 await close(page);await writeFile(path,'{"schema_version":999,"extensions":[]}');await open(page);await editor(page).getByRole('button',{name:'現在の登録を読み直す',exact:true}).click();await expect(editor(page)).toContainText('configuration_invalid');await expect(editor(page).getByRole('button',{name:'Rustの登録を追加',exact:true})).toBeDisabled();expect(await readFile(path,'utf8')).toBe('{"schema_version":999,"extensions":[]}');
});

test('an accepted edit survives close, reopen and lost reply with only known-ID reads and no late focus steal',async({page,soda})=>{
 await login(page,soda);await open(page);await fill(page,native('accepted',false));let held=false,release!:()=>void,edits=0;
 await page.route('**/api/v1/extension-registrations/edit',async route=>{edits++;await route.fetch();held=true;await new Promise<void>(resolve=>{release=resolve;});await route.abort('failed');});
 await confirm(page);await expect.poll(()=>held).toBe(true);const id=await result(page).locator('[data-registration-operation]').innerText();await close(page);await open(page);await expect(result(page)).toContainText(id);
 await editor(page).getByRole('button',{name:'拡張の登録を閉じる',exact:true}).focus();release();await succeeded(page);await expect(editor(page).getByRole('button',{name:'拡張の登録を閉じる',exact:true})).toBeFocused();expect(edits).toBe(1);expect((await saved(soda)).extensions[0].id).toBe('accepted');
});

test('keyboard cancellation, narrow layout and text input stay inside the editor without PTY keys',async({page,soda},info)=>{
 const wire=frames(page);await login(page,soda);await create(page,soda);expect(wire.sent.some(frame=>frame.method==='state_read')).toBe(true);await page.setViewportSize({width:390,height:844});await open(page);
 const before=wire.bytes();await tabTo(page,editor(page).getByRole('button',{name:'Rustの登録を追加',exact:true}));await page.keyboard.press('Space');const input=editor(page).getByLabel('登録内容（JSON・全項目）');await expect(input).toBeFocused();await input.fill(JSON.stringify(native('cancelled',false),null,2));await page.keyboard.press('Enter');await expect(input).toBeFocused();
 await tabTo(page,editor(page).getByRole('button',{name:'確認へ進む',exact:true}));await page.keyboard.press('Enter');await expect(editor(page).getByRole('button',{name:'取消',exact:true})).toBeFocused();await page.keyboard.press('Space');await expect(editor(page).getByRole('button',{name:'確認へ進む',exact:true})).toBeFocused();
 const closeButton=editor(page).getByRole('button',{name:'拡張の登録を閉じる',exact:true});await closeButton.focus();await page.keyboard.press('Shift+Tab');await expect(editor(page).getByRole('button',{name:'確認へ進む',exact:true})).toBeFocused();
 const geometry=await editor(page).evaluate(e=>({left:e.getBoundingClientRect().left,right:e.getBoundingClientRect().right,width:innerWidth,scroll:e.scrollWidth,client:e.clientWidth}));expect(geometry.left).toBeGreaterThanOrEqual(0);expect(geometry.right).toBeLessThanOrEqual(geometry.width);expect(geometry.scroll).toBeLessThanOrEqual(geometry.client+1);
 await page.screenshot({path:info.outputPath('registration-editor-narrow.png')});expect(wire.bytes()).toEqual(before);await page.keyboard.press('Escape');await expect(editor(page)).not.toBeVisible();await expect(page.getByRole('button',{name:'拡張の登録',exact:true})).toBeFocused();
 await open(page);await expect(editor(page).getByLabel('登録内容（JSON・全項目）')).not.toBeVisible();expect(wire.bytes()).toEqual(before);
});

test('connection renewal keeps a copyable draft but invalidates its old source and never rebinds a new version',async({page,soda})=>{
 const wire=frames(page);let connection:import('@playwright/test').WebSocketRoute|null=null;
 await page.routeWebSocket('**/api/v1/ws',route=>{connection=route;const server=route.connectToServer();route.onMessage(message=>server.send(message));server.onMessage(message=>route.send(message));});
 await configure(soda,[native('sample',false)]);await login(page,soda);await open(page);await editor(page).getByRole('button',{name:'編集 sample',exact:true}).click();
 const raw=JSON.stringify({...native('sample',false),description:'unconfirmed private draft'});await editor(page).getByLabel('登録内容（JSON・全項目）').fill(raw);let edits=0;page.on('request',r=>{if(r.url().endsWith('/extension-registrations/edit'))edits++;});
 (connection as import('@playwright/test').WebSocketRoute|null)?.close({code:1012,reason:'isolated renewal'});
 await expect.poll(()=>wire.received.filter(f=>f.event==='welcome').length).toBeGreaterThanOrEqual(2);await expect(page.locator('.connection')).toHaveText('接続済み');
 await expect(editor(page).getByLabel('登録内容（JSON・全項目）')).toHaveValue(raw);await expect(editor(page).getByRole('button',{name:'確認へ進む'})).toBeDisabled();await expect(editor(page)).toContainText('現在の登録を読み直してください');
 await editor(page).getByRole('button',{name:'入力を破棄して読み直す'}).click();await editor(page).getByRole('button',{name:'編集 sample',exact:true}).click();expect(await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue()).not.toContain('unconfirmed');expect(edits).toBe(0);
});

test('a closed pending source read is aborted and cannot overwrite a later draft or steal focus',async({page,soda})=>{
 await configure(soda,[native('sample',false)]);await login(page,soda);let held=false,release!:()=>void,aborted=false,reads=0;
 page.on('requestfailed',r=>{if(r.url().endsWith('/extension-registrations/read'))aborted=true;});
 await page.route('**/api/v1/extension-registrations/read',async route=>{reads++;if(reads!==1){await route.continue();return;}const response=await route.fetch();held=true;await new Promise<void>(resolve=>{release=resolve;});await route.fulfill({response}).catch(()=>{});});
 await open(page);await expect.poll(()=>held).toBe(true);await close(page);await configure(soda,[{...native('sample',false),description:'new source'}]);await open(page);await editor(page).getByRole('button',{name:'編集 sample',exact:true}).click();
 const input=editor(page).getByLabel('登録内容（JSON・全項目）');await expect(input).toBeFocused();release();await expect.poll(()=>aborted).toBe(true);expect(await input.inputValue()).toContain('new source');await expect(input).toBeFocused();
});

test('automatic result reads stop cumulatively at thirty across reopening and manual reads never restart them',async({page,soda})=>{
 test.setTimeout(95000);
 await login(page,soda);await open(page);await fill(page,native('bounded',false));let reads=0,edits=0,missing=false;
 // UI transport fault only: a real accepted intent executes once, while its
 // browser observations are held in a valid nonterminal shape for this budget.
 await page.route('**/api/v1/extension-registrations/edit',async route=>{edits++;const response=await route.fetch(),value=await response.json();await route.fulfill({json:{...value,status:'queued',write_id:null,changed:null,error:null,effect:'none',cleanup_incomplete:false}});});
 await page.route('**/api/v1/extension-registrations/operation',async route=>{reads++;if(missing){await route.fulfill({status:404,contentType:'application/json',body:'{}'});return;}const response=await route.fetch(),value=await response.json();await route.fulfill({json:{...value,status:'running',changed:null,error:null,effect:'unknown',cleanup_incomplete:false}});});
 await confirm(page);await expect.poll(()=>reads).toBeGreaterThan(0);const id=await result(page).locator('[data-registration-operation]').innerText();await close(page);await open(page);await expect(result(page)).toContainText(id);
 await expect(result(page)).toContainText('累計30回',{timeout:75000});expect(reads).toBe(30);await close(page);await open(page);await expect(result(page)).toContainText('自動照会は停止しています');expect(reads).toBe(30);
 await editor(page).getByRole('button',{name:'結果を再確認',exact:true}).click();await expect.poll(()=>reads).toBe(31);await expect(result(page)).toContainText('running');await page.waitForTimeout(2200);expect(reads).toBe(31);
 missing=true;await editor(page).getByRole('button',{name:'結果を再確認',exact:true}).click();await expect(result(page)).toContainText('未実行の証明ではありません');expect(reads).toBe(32);expect(edits).toBe(1);expect((await saved(soda)).extensions[0].id).toBe('bounded');
});

test('session revocation removes private draft and retained registration outcomes before a new login',async({page,context,soda})=>{
 await login(page,soda);await open(page);await fill(page,native('private',false));await confirm(page);await succeeded(page);const id=await result(page).locator('[data-registration-operation]').innerText();
 const other=await context.newPage();await other.goto(soda.url);await expect(other.locator('.connection')).toHaveText('接続済み');await other.getByRole('button',{name:'ログアウト',exact:true}).click();
 await expect(page.getByLabel('ログイントークン')).toBeVisible();await expect(page.locator('body')).not.toContainText(id);await expect(page.locator('body')).not.toContainText('コピー用');await expect(page.getByLabel('ログイントークン')).toBeFocused();
 await page.getByLabel('ログイントークン').fill(soda.token);await page.getByRole('button',{name:'ログイン',exact:true}).click();await expect(page.locator('.connection')).toHaveText('接続済み');await open(page);await expect(result(page)).not.toBeVisible();await expect(editor(page).getByLabel('登録内容（JSON・全項目）')).not.toBeVisible();await other.close();
});

test('acknowledging a result or discarding a draft leaves keyboard focus inside the editor',async({page,soda})=>{
 await login(page,soda);await open(page);await fill(page,native('focus',false));await confirm(page);await succeeded(page);
 await acknowledge(page);expect(await editor(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);
 await editor(page).getByRole('button',{name:'編集 focus',exact:true}).click();await editor(page).getByRole('button',{name:'入力を破棄して読み直す',exact:true}).click();await expect(editor(page).getByRole('button',{name:'Rustの登録を追加',exact:true})).toBeEnabled();expect(await editor(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);
});

test('a manual result read keeps focus inside while its button is disabled and the reply is delayed',async({page,soda})=>{
 await login(page,soda);await open(page);await fill(page,native('manual-focus',false));let reads=0,held=false,release!:()=>void;
 await page.route('**/api/v1/extension-registrations/edit',async route=>{const response=await route.fetch(),value=await response.json();await route.fulfill({json:{...value,status:'queued',write_id:null,changed:null,error:null,effect:'none',cleanup_incomplete:false}});});
 await page.route('**/api/v1/extension-registrations/operation',async route=>{reads++;if(reads===1){await route.fulfill({status:404,contentType:'application/json',body:'{}'});return;}const response=await route.fetch();held=true;await new Promise<void>(resolve=>{release=resolve;});await route.fulfill({response});});
 await confirm(page);await expect(result(page)).toContainText('未実行の証明ではありません');await editor(page).getByRole('button',{name:'結果を再確認',exact:true}).click();await expect.poll(()=>held).toBe(true);expect(await editor(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);release();await succeeded(page);expect(reads).toBe(2);
});

test('connection loss during confirmation returns to a disabled copyable draft with focus still inside',async({page,soda})=>{
 const wire=frames(page);let connection:import('@playwright/test').WebSocketRoute|null=null;
 await page.routeWebSocket('**/api/v1/ws',route=>{connection=route;const server=route.connectToServer();route.onMessage(message=>server.send(message));server.onMessage(message=>route.send(message));});
 await configure(soda,[native('sample',false)]);await login(page,soda);await open(page);await editor(page).getByRole('button',{name:'編集 sample',exact:true}).click();await editor(page).getByRole('button',{name:'確認へ進む'}).click();await expect(editor(page).getByRole('button',{name:'取消',exact:true})).toBeFocused();
 (connection as import('@playwright/test').WebSocketRoute|null)?.close({code:1012,reason:'isolated confirmation renewal'});
 await expect(editor(page).getByLabel('登録内容（JSON・全項目）')).toBeVisible();await expect.poll(()=>wire.received.filter(f=>f.event==='welcome').length).toBeGreaterThanOrEqual(2);await expect(editor(page).getByRole('button',{name:'確認へ進む'})).toBeDisabled();expect(await editor(page).evaluate(d=>d.contains(document.activeElement))).toBe(true);
});

test('changing the destination discards an unsubmitted confirmation and read never creates the missing project folder',async({page,soda})=>{
 await mkdir(join(soda.project,'.git'));await writeFile(join(soda.project,'.git/HEAD'),'ref: refs/heads/main\n');await login(page,soda);await create(page,soda);const workspace=(await state(page,soda)).snapshot.workspaces[0]!;
 let edits=0;page.on('request',r=>{if(r.url().endsWith('/extension-registrations/edit'))edits++;});await open(page);await editor(page).getByLabel('保存する範囲').selectOption(workspace.id);await fill(page,native('not-submitted',false));await editor(page).getByRole('button',{name:'確認へ進む'}).click();await expect(editor(page).getByRole('button',{name:'確認した登録を保存'})).toBeVisible();
 await editor(page).getByLabel('保存する範囲').selectOption('user');await expect(editor(page).getByRole('button',{name:'Rustの登録を追加'})).toBeEnabled();await expect(editor(page).getByRole('button',{name:'確認した登録を保存'})).not.toBeVisible();await expect(editor(page)).not.toContainText('not-submitted');
 await expect(access(join(soda.project,'.soda'))).rejects.toThrow();await expect(access(join(soda.directory,'state/extensions.json'))).rejects.toThrow();expect(edits).toBe(0);
});

test('saving identical current content reports no change and preserves original file bytes and permissions',async({page,soda})=>{
 const path=join(soda.directory,'state/extensions.json');await configure(soda,[native('noop',false)]);await chmod(path,0o644);const bytes=await readFile(path),before=await stat(path);
 await login(page,soda);await open(page);await editor(page).getByRole('button',{name:'編集 noop',exact:true}).click();await confirm(page);await succeeded(page);await expect(result(page)).toContainText('なし（同じ内容）');await expect(result(page)).toContainText('ファイル保存: none');expect(await readFile(path)).toEqual(bytes);const after=await stat(path);expect(after.ino).toBe(before.ino);expect(after.mode&0o777).toBe(0o644);
});

test('a full 64KiB current document crosses the read envelope intact and every entry remains editable',async({page,soda})=>{
 const entries=['first','second'].map(id=>({id,execution:{kind:'native',program:'/tmp/not-executed',args:Array(4).fill('x'.repeat(8192))},description:null,enabled:false,allow:[],main_view:null,views:[],on_unresponsive:'pass',cwd:null}));
 const doc={schema_version:1,extensions:entries},excess=Buffer.byteLength(JSON.stringify(doc))-65536;expect(excess).toBeGreaterThan(0);expect(excess).toBeLessThan(8192);entries[1]!.execution.args[3]='x'.repeat(8192-excess);expect(Buffer.byteLength(JSON.stringify(doc))).toBe(65536);
 await configure(soda,entries);await login(page,soda);
 // Own one browser response through body completion before editing invalidates
 // the read owner. An all-response floating body reader races later aborts.
 const reading=page.waitForResponse(r=>r.url().endsWith('/extension-registrations/read'));
 await open(page);const response=await reading,responseBytes=(await response.body()).length;
 await editor(page).getByRole('button',{name:'編集 second',exact:true}).click();const value=JSON.parse(await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue());expect(value.execution.args[3]).toHaveLength(8192-excess);expect(value.enabled).toBe(false);expect(responseBytes).toBeGreaterThan(65536);expect((await saved(soda)).extensions).toHaveLength(2);
});

test('one full document-sized entry remains editable when pretty printing would exceed the raw input limit',async({page,soda})=>{
 const entry={id:'large',execution:{kind:'native',program:'/tmp/not-executed',args:Array(4).fill('\\'.repeat(8192))},description:null,enabled:false,allow:[],main_view:null,views:[],on_unresponsive:'pass',cwd:null};
 const doc={schema_version:1,extensions:[entry]},excess=Buffer.byteLength(JSON.stringify(doc))-65536;expect(excess).toBeGreaterThan(0);entry.execution.args[3]='\\'.repeat(8192-Math.ceil(excess/2));if(Buffer.byteLength(JSON.stringify(doc))<65536)entry.execution.args[3]+='x';expect(Buffer.byteLength(JSON.stringify(doc))).toBe(65536);expect(Buffer.byteLength(JSON.stringify(entry,null,2))).toBeGreaterThan(65536);
 await configure(soda,[entry]);await login(page,soda);await open(page);await editor(page).getByRole('button',{name:'編集 large',exact:true}).click();const raw=await editor(page).getByLabel('登録内容（JSON・全項目）').inputValue();expect(Buffer.byteLength(raw)).toBeLessThanOrEqual(65536);expect(JSON.parse(raw)).toEqual(entry);
 await confirm(page);await succeeded(page);await expect(result(page)).toContainText('なし（同じ内容）');expect((await saved(soda)).extensions).toEqual([entry]);
 await acknowledge(page);await editor(page).getByRole('button',{name:'削除 large',exact:true}).click();const removed=await editor(page).locator('.registration-content .extension-registration').innerText();expect(Buffer.byteLength(removed)).toBeLessThanOrEqual(65536);expect(JSON.parse(removed)).toEqual(entry);await editor(page).getByRole('button',{name:'取消',exact:true}).click();await expect(editor(page).getByRole('button',{name:'削除 large',exact:true})).toBeFocused();expect((await saved(soda)).extensions).toEqual([entry]);
});
