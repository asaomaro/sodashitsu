// Actual current Entry/Authority/session/grant, unmodified SDK examples and real CLI.
// Private fixture state only. No fake success, grant, FrameHost-ready or SDK result.
import {expect,type Page} from '@playwright/test';
import {writeFile} from 'node:fs/promises';
import {spawn} from 'node:child_process';
import {isAbsolute,join} from 'node:path';
import {test,root,login,create,state,status,type Harness} from './harness';
const positions=['left','right','top','bottom','float','band-top','band-bottom'] as const;
const manager=(page:Page)=>page.getByRole('dialog',{name:'アプリ/ビュー',exact:true});
async function open(page:Page){await page.getByRole('button',{name:'アプリ/ビュー',exact:true}).click();await expect(manager(page)).toBeVisible();return manager(page);}
async function submit(page:Page){await expect(manager(page).getByRole('button',{name:'取消',exact:true})).toBeFocused();await manager(page).getByRole('button',{name:'確認した操作を実行',exact:true}).click();await expect(manager(page).getByRole('button',{name:'確認した操作を実行',exact:true})).toHaveCount(0);}
async function close(page:Page){await manager(page).getByRole('button',{name:'閉じる',exact:true}).click();await expect(manager(page)).not.toBeVisible();}
async function cli(page:Page,soda:Harness,args:string[],failure=false){
 const binary=process.env.SODA_TEST_SODACTL_BIN;if(!binary||!isAbsolute(binary))throw Error('current absolute sodactl fixture required');
 const cookie=(await page.context().cookies(soda.url)).find(c=>c.name==='soda_rust_session');if(!cookie)throw Error('private fixture session missing');
 const result=await new Promise<{exit:number|null;stdout:string;stderr:string}>((resolve,reject)=>{
  const child=spawn(binary,[...args,'--url',soda.url],{cwd:soda.directory,env:{PATH:process.env.PATH,HOME:soda.directory,SODA_SESSION:cookie.value},stdio:['ignore','pipe','pipe']});let stdout='',stderr='';const timeout=setTimeout(()=>{child.kill('SIGTERM');reject(Error('private CLI fixture timed out'));},15000);
  child.stdout.on('data',chunk=>{stdout+=chunk;if(stdout.length>600000)child.kill('SIGTERM');});child.stderr.on('data',chunk=>{stderr+=chunk;if(stderr.length>600000)child.kill('SIGTERM');});child.once('error',error=>{clearTimeout(timeout);reject(error);});child.once('exit',exit=>{clearTimeout(timeout);resolve({exit,stdout,stderr});});
 });
 if(failure){expect(result.exit).not.toBe(0);expect(result.stdout).toBe('');return JSON.parse(result.stderr);}
 expect(result.exit).toBe(0);expect(result.stderr).toBe('');return JSON.parse(result.stdout);
}
async function configured(page:Page,soda:Harness,kind:'Rust'|'Node'){
 const program=process.env.SODA_TEST_APP_BIN;if(kind==='Rust'&&(!program||!isAbsolute(program)))throw Error('current absolute Rust app example required');
 const execution=kind==='Rust'?{kind:'native',program,args:[]}:{kind:'javascript',script:join(root,'packages/extension-sdk/examples/app.mjs'),args:[],node:process.env.SODA_TEST_NODE??process.execPath};
 await writeFile(join(soda.directory,'state/extensions.json'),JSON.stringify({schema_version:1,extensions:[{id:`${kind.toLowerCase()}-integrated-app`,execution,main_view:{title:`${kind} integrated`,display:'sdk-app',mobile_display:null,terminal_display:null,requires_project:true},views:[{id:'details',title:`${kind} details`,placements:positions,targets:['tab','pane'],assistant:false,requires_project:true,terminal:null}]}]}),{mode:0o600});
 await login(page,soda);expect((await page.request.post(soda.url+'/api/v1/extensions/reload')).status()).toBe(200);await create(page,soda);
}
for(const kind of ['Rust','Node'] as const)test(`actual ${kind} app connects project, all placements, semantic UI and CLI, restart and run invalidation`,async({page,soda})=>{
 await configured(page,soda,kind);let dialog=await open(page);
 const createApp=dialog.getByRole('button',{name:`アプリを開く: ${kind} integrated`,exact:true});await expect(createApp).toBeDisabled();
 await dialog.getByLabel('プロジェクトフォルダ（空欄で解除）',{exact:true}).fill(soda.project);await dialog.getByRole('button',{name:'プロジェクトの変更を確認',exact:true}).click();await submit(page);await expect(createApp).toBeEnabled();await createApp.click();await submit(page);await close(page);
 await expect(page.getByRole('tab')).toHaveCount(2);await page.getByRole('tab').last().click();const main=page.getByRole('region',{name:`${kind} integrated`,exact:true});await expect(main.frameLocator('iframe').getByText('SDK app count 0',{exact:true})).toBeVisible();await expect(page.locator('.terminal-host')).toHaveCount(1);
 await main.frameLocator('iframe').getByRole('button',{name:'増やす',exact:true}).click();await expect(main.frameLocator('iframe').getByText('SDK app count 1',{exact:true})).toBeVisible();
 let doc=await state(page,soda);const workspace=doc.snapshot.workspaces[0]!,tab=workspace.tabs.at(-1)!;
 const appPanes=tab.panes.filter(p=>p.content.kind==='app'),workers=tab.panes.filter(p=>p.content.kind==='terminal');
 expect(appPanes).toHaveLength(1);expect(workers).toHaveLength(1);const pane=appPanes[0]!,worker=workers[0]!;
 if(pane.content.kind!=='app')throw Error('actual app binding missing');const instance=pane.content.binding.id,key=pane.content.binding.extension_key;
 await expect(page.locator(`[data-pane-id="${pane.id}"] .terminal-host`)).toHaveCount(0);
 await expect(page.locator(`[data-pane-id="${worker.id}"] .terminal-host`)).toHaveCount(1);
 await expect.poll(async()=> (await status(page,soda,worker.id)).status).toBe('running');
 dialog=await open(page);await dialog.getByRole('button',{name:`操作を選ぶ ${instance.slice(0,8)}`,exact:true}).click();await dialog.getByRole('combobox',{name:/^操作/}).selectOption('echo');await dialog.getByLabel('引数（JSON object）',{exact:true}).fill('{"max":18446744073709551615}');await dialog.getByRole('button',{name:'公開操作の実行を確認',exact:true}).click();await submit(page);
 const echoId=(await dialog.locator('[data-app-operation]').allTextContents()).at(-1)!;const echo=dialog.getByRole('region',{name:'アプリ操作の結果',exact:true}).filter({hasText:echoId});await expect(echo.locator('pre')).toHaveText('{"max":18446744073709551615}');await close(page);
 const list=await cli(page,soda,['plugin','operations',key,'--instance',instance]);expect(list.target.instance_id).toBe(instance);expect(list.operations.map((o:{name:string})=>o.name)).toEqual(['increment','echo']);
 const callId=crypto.randomUUID(),accepted=await cli(page,soda,['plugin','call',key,'increment','--instance',instance,'--params','{"amount":4}','--operation-id',callId]);expect(accepted.operation_id).toBe(callId);
 await expect.poll(async()=>{const result=await cli(page,soda,['plugin','operation',callId]);return result.status;}).toBe('succeeded');await expect(main.frameLocator('iframe').getByText('SDK app count 5',{exact:true})).toBeVisible();
 // Main + two view panels respect the shared per-pane panel quota (four).
 // Cover every placement by moving the same persisted pane view; keep a tab view too.
 for(const [index,placement] of ['left','right'].entries()){
  dialog=await open(page);await dialog.getByRole('radio',{name:index?'タブ':'ペイン',exact:true}).check();await dialog.getByLabel('配置',{exact:true}).selectOption(placement);await dialog.getByRole('button',{name:`ビューを追加: ${kind} details`,exact:true}).click();await submit(page);await close(page);
  const view=page.locator(`.${index?'tab':'pane'}-app-regions>.app-region .app-view-host[data-placement="${placement}"]`);await expect(view.frameLocator('iframe').getByText('SDK app count 5',{exact:true})).toBeVisible();await expect(page.locator('.app-view-host')).toHaveCount(index+1);
 }
 doc=await state(page,soda);const paneView=doc.snapshot.workspaces[0]!.tabs.find(t=>t.id===tab.id)!.views.find(v=>v.target==='pane')!;
 for(const placement of positions.slice(1)){
  dialog=await open(page);const card=dialog.getByRole('heading',{name:`追加ビュー details · ${paneView.id.slice(0,8)}`,exact:true}).locator('..');await card.getByRole('combobox').selectOption(placement);await submit(page);await close(page);
  const view=page.locator(`.pane-app-regions>.app-region .app-view-host[data-placement="${placement}"]`);await expect(view.frameLocator('iframe').getByText('SDK app count 5',{exact:true})).toBeVisible();await expect(page.locator('.app-view-host')).toHaveCount(2);
 }
 await expect(page.locator('.display-surface')).toHaveCount(0);doc=await state(page,soda);const saved=doc.snapshot.workspaces[0]!.tabs.find(t=>t.id===tab.id)!.views;expect(saved).toHaveLength(2);
 await soda.stop();await soda.start();await page.goto(soda.url);await expect(page.locator('.connection')).toHaveText('接続済み');await expect(main.frameLocator('iframe').getByText('SDK app count 0',{exact:true})).toBeVisible();await expect(page.locator('.app-view-host')).toHaveCount(2);await expect(page.locator('.terminal-host')).toHaveCount(1);
 const restored=await state(page,soda);expect(restored.snapshot.workspaces[0]!.project_dir).toBe(soda.project);const restoredTab=restored.snapshot.workspaces[0]!.tabs.find(t=>t.id===tab.id)!;expect(restoredTab.panes.find(p=>p.id===pane.id)?.content).toEqual(pane.content);expect(restoredTab.panes.find(p=>p.id===worker.id)?.content).toEqual(worker.content);expect(restoredTab.panes.filter(p=>p.content.kind==='app')).toHaveLength(1);expect(restoredTab.panes.filter(p=>p.content.kind==='terminal')).toHaveLength(1);await expect.poll(async()=> (await status(page,soda,worker.id)).status).toBe('running');expect(restoredTab.views).toEqual(saved);
 const expired=await cli(page,soda,['plugin','operation',callId],true);expect(expired.operation_id).toBe(callId);expect(expired.effect).toBe('unknown');
 await page.getByRole('button',{name:'拡張機能',exact:true}).click();let extensions=page.getByRole('dialog',{name:'拡張機能',exact:true});await extensions.getByRole('button').filter({has:page.getByText(`${kind.toLowerCase()}-integrated-app`,{exact:true})}).click();await extensions.getByRole('button',{name:'無効にする',exact:true}).click();await extensions.getByRole('button',{name:'確認した内容で確定',exact:true}).click();await expect(extensions.getByRole('region',{name:'変更結果'})).toContainText('succeeded');await extensions.getByRole('button',{name:'拡張機能を閉じる',exact:true}).click();await expect(page.locator('iframe')).toHaveCount(0);await expect(page.locator(`[data-pane-id="${pane.id}"] .pane-terminal>.app-face`).getByRole('status')).toContainText('停止中');
 await page.getByRole('button',{name:'拡張機能',exact:true}).click();extensions=page.getByRole('dialog',{name:'拡張機能',exact:true});await extensions.getByRole('button').filter({has:page.getByText(`${kind.toLowerCase()}-integrated-app`,{exact:true})}).click();await extensions.getByRole('button',{name:'結果表示を閉じる',exact:true}).click();await extensions.getByRole('button',{name:'有効にする',exact:true}).click();await extensions.getByRole('button',{name:'確認した内容で確定',exact:true}).click();await expect(extensions.getByRole('region',{name:'変更結果'})).toContainText('succeeded');await extensions.getByRole('button',{name:'拡張機能を閉じる',exact:true}).click();await expect(main.frameLocator('iframe').getByText('SDK app count 0',{exact:true})).toBeVisible();
 await page.getByRole('button',{name:'タブを閉じる',exact:true}).click();await page.getByRole('dialog',{name:'タブを閉じますか？',exact:true}).getByRole('button',{name:'終了して閉じる',exact:true}).click();await expect(page.getByRole('tab')).toHaveCount(1);await expect(page.locator('.app-view-host')).toHaveCount(0);expect((await state(page,soda)).snapshot.workspaces[0]!.tabs.every(t=>t.views.length===0&&t.panes.every(p=>p.content.kind==='terminal'))).toBe(true);
});
