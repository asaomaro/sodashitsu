import {expect, type Page} from '@playwright/test';
import {appendFile, chmod, copyFile, mkdir, readFile, writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {randomUUID} from 'node:crypto';
import {test} from './work-inspection-harness';
import {command, create, frames, input, login, state, status} from './harness';

const q=(s:string)=>"'"+s.replaceAll("'", "'\\''")+"'";
const notes=(page:Page)=>page.getByRole('dialog',{name:'セッションのメモ',exact:true});
const todos=(page:Page)=>page.getByRole('dialog',{name:'エージェントの ToDo',exact:true});
const snapshot=(rows:unknown[])=>JSON.stringify({message:{content:[{type:'tool_use',name:'TodoWrite',input:{todos:rows}}]}})+'\n';

// Auxiliary socket is only used to send input to the private actor. All UI
// readiness and correctness assertions below observe the served browser DOM.
async function actorInput(page:Page,url:string,pane:string,run:string,text:string){
 await page.evaluate(({url,pane,run,text})=>new Promise<void>((resolve,reject)=>{
  const ws=new WebSocket(url.replace(/^http/,'ws')+'/api/v1/ws','soda.v1');
  const timer=setTimeout(()=>{ws.close();reject(Error('fixture input timeout'));},5000);
  ws.onmessage=e=>{const r=JSON.parse(String(e.data));if(r.event==='welcome')ws.send(JSON.stringify({id:1,method:'pane_input',params:{pane_id:pane,run_id:run,data_base64:btoa(text).replaceAll('+','-').replaceAll('/','_').replaceAll('=','')}}));if(r.id===1){clearTimeout(timer);ws.close();r.error?reject(Error('fixture input rejected')):resolve();}};
  ws.onerror=()=>{clearTimeout(timer);reject(Error('fixture socket failed'));};
 }),{url,pane,run,text});
}

test('served modal notes CRUD, draft guards, focus and live ToDo snapshots',async({page,soda})=>{
 test.setTimeout(150_000);
 const fixed=process.env.SODA_TEST_FIXED_BIN_DIR;if(!fixed||!fixed.startsWith('/'))throw Error('absolute SODA_TEST_FIXED_BIN_DIR required');
 const session=randomUUID(),recordDir=join(soda.directory,'claude','projects','private');await mkdir(recordDir,{recursive:true});
 const record=join(recordDir,session+'.jsonl');await writeFile(record,snapshot([{content:'First task',status:'pending'}]));
 const actor=join(soda.project,'claude'),script=join(soda.project,'actor.py'),received=join(soda.directory,'received');
 await copyFile('/usr/bin/python3',actor);await chmod(actor,0o700);
 await writeFile(script,`import json,subprocess,sys\nfrom pathlib import Path\ncli,session,received=sys.argv[1:]\ndef report(s,source):\n subprocess.run([cli,'agent','report-hook','--engine','claude'],input=json.dumps({'hook_event_name':'SessionStart','session_id':s,'source':source}),text=True,check=True,capture_output=True)\nreport(session,'startup')\nprint('SESSION_TOOLS_ACTOR_READY',flush=True)\nfor line in sys.stdin:\n if line.startswith('clear '): report(line.split()[1],'clear')\n else:\n  with open(received,'a') as f: f.write(line)\n`);
 let holdSave=false, holdDelete=false, held:(()=>void)|undefined, disconnect:(()=>void)|undefined, lastNoteId="", saveCount=0, deleteCount=0;
 await page.routeWebSocket('**/api/v1/ws',route=>{const server=route.connectToServer();let saveId:unknown;
  route.onMessage(message=>{const f=JSON.parse(String(message));if(f.method==='agent_session_tools_watch')disconnect=()=>route.close({code:1013,reason:'private connection interruption'});if(f.method==='agent_session_note_save'){saveCount++;if(holdSave)saveId=f.id;}if(f.method==='agent_session_note_delete'){deleteCount++;if(holdDelete)saveId=f.id;}server.send(message);});
  server.onMessage(message=>{const f=JSON.parse(String(message));if(typeof f.result?.saved_id==='string')lastNoteId=f.result.saved_id;if((holdSave||holdDelete)&&saveId!==undefined&&f.id===saveId){holdSave=false;holdDelete=false;held=()=>route.send(message);}else route.send(message);});
 });
 const traffic=frames(page);await login(page,soda);await create(page,soda,'/bin/sh');
 const doc=await state(page,soda),pane=doc.snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id,run=(await status(page,soda,pane)).run_id!;
 await command(page,[actor,script,join(fixed,'sodactl'),session,received].map(q).join(' '),'SESSION_TOOLS_ACTOR_READY');
 const opener=page.getByRole('button',{name:'セッションのメモ',exact:true});await opener.click();
 const d=notes(page);await expect(d.getByRole('heading',{name:'セッションのメモ'})).toBeFocused();
 await expect(d.getByRole('button',{name:'新しいメモ'})).toBeEnabled();
 await d.getByLabel('タイトル',{exact:true}).fill('Alpha');await d.getByLabel('グループ',{exact:true}).fill('Project');await d.getByLabel('タグ（カンマ区切り）').fill('red, blue');await d.getByLabel('メモ',{exact:true}).fill('Line one\nLine two');
 const before=traffic.bytes();await d.getByLabel('メモ',{exact:true}).press('Enter');await d.getByLabel('メモ',{exact:true}).press('Control+s');
 await expect(d.getByText('保存済み',{exact:true})).toBeVisible();await expect(d.getByRole('button',{name:/Alpha/})).toBeVisible();expect(traffic.bytes().equals(before)).toBeTruthy();
 await d.getByLabel('メモを検索').fill('Line two');await expect(d.getByRole('button',{name:/Alpha/})).toBeVisible();await d.getByLabel('メモを検索').fill('absent');await expect(d.getByText('メモはありません。')).toBeVisible();await d.getByLabel('メモを検索').fill('');
 await d.getByLabel('グループで絞り込み').selectOption({label:'Project'});await d.getByLabel('タグで絞り込み').selectOption({label:'red'});await expect(d.getByRole('button',{name:/Alpha/})).toBeVisible();
 await d.getByLabel('タイトル',{exact:true}).fill('Changed');page.once('dialog',dialog=>dialog.dismiss());await d.getByRole('button',{name:'新しいメモ'}).click();await expect(d.getByLabel('タイトル',{exact:true})).toHaveValue('Changed');
 page.once('dialog',dialog=>dialog.dismiss());await d.getByRole('button',{name:'削除',exact:true}).click();await expect(d.getByLabel('タイトル',{exact:true})).toHaveValue('Changed');
 page.once('dialog',dialog=>dialog.dismiss());await page.keyboard.press('Escape');await expect(d).toBeVisible();
 await d.getByRole('button',{name:'保存',exact:true}).click();await expect(d.getByText('保存済み',{exact:true})).toBeVisible();
 page.once('dialog',dialog=>dialog.accept());await d.getByRole('button',{name:'削除',exact:true}).click();await expect(d.getByText('メモはありません。')).toBeVisible();
 await d.getByLabel('タイトル',{exact:true}).fill('Changed');await d.getByLabel('メモ',{exact:true}).fill('Replacement');await d.getByRole('button',{name:'保存',exact:true}).click();await expect(d.getByText('保存済み',{exact:true})).toBeVisible();
 await d.getByRole('button',{name:'閉じる',exact:true}).click();await expect(opener).toBeFocused();
 await page.getByRole('button',{name:'エージェントの ToDo',exact:true}).click();const t=todos(page);await expect(t.getByText('First task')).toBeVisible();
 await appendFile(record,snapshot([{content:'Latest task',status:'completed'}]));await t.getByRole('button',{name:'再読込'}).click();await expect(t.getByText('Latest task')).toBeVisible();await expect(t.getByText('First task')).not.toBeVisible();
 await appendFile(record,snapshot([]));await t.getByRole('button',{name:'再読込'}).click();await expect(t.getByText('このセッションには記録された ToDo がありません。')).toBeVisible();
 await appendFile(record,snapshot([{content:'Valid task',status:'pending'},{content:'Bad task',status:'invalid'}]));await t.getByRole('button',{name:'再読込'}).click();await expect(t.getByText('Valid task')).toBeVisible();await expect(t.getByText('記録の一部のみを参照しています。')).toBeVisible();
 await t.getByRole('button',{name:'閉じる',exact:true}).click();await opener.click();await expect(d.getByLabel('タイトル',{exact:true})).toHaveValue('Changed');
 // Suppress the actual save reply without closing the socket. After the
 // client's deadline, read the current committed record; no save is resent.
 await d.getByLabel('メモ',{exact:true}).fill('unknown outcome body');
 held=undefined;holdSave=true;const beforeUnknown=saveCount;
 await d.getByRole('button',{name:'保存',exact:true}).click();
 await expect.poll(()=>Boolean(held)).toBeTruthy();
 await expect(d.getByRole('alert')).toContainText('保存結果を確認できません', {timeout:12_000});
 await expect(d.getByLabel('メモ',{exact:true})).toHaveValue('unknown outcome body');
 const uncertain=d.getByLabel('結果不明の操作');await expect(uncertain).toContainText('unknown outcome body');await expect(uncertain).toContainText(session);
 await expect(page.locator('.connection')).toHaveText('接続済み',{timeout:20_000});
 await d.getByRole('button',{name:'再読込'}).click();
 await expect(d.getByRole('alert')).toContainText('現在の内容を読み込みました');
 await expect(d.getByLabel('メモ',{exact:true})).toHaveValue('unknown outcome body');
 await expect(d.getByLabel('メモ',{exact:true})).toHaveAttribute('readonly','');
 await expect(d.getByRole('button',{name:/Changed/})).toBeDisabled();
 await expect(d.getByRole('button',{name:'保存',exact:true})).toBeDisabled();
 await expect(uncertain).toContainText('unknown outcome body');expect(saveCount).toBe(beforeUnknown+1);
 page.once('dialog',dialog=>dialog.accept());await d.getByRole('button',{name:'現在の一覧を使う'}).click();
 await expect(d.getByText('保存済み',{exact:true})).toBeVisible();expect(saveCount).toBe(beforeUnknown+1);
 // Delete a saved, unedited note; the retained attempt must identify the
 // exact deleted row and its content after the real reply is withheld.
 held=undefined;holdDelete=true;const beforeDelete=deleteCount;
 page.once('dialog',dialog=>dialog.accept());await d.getByRole('button',{name:'削除',exact:true}).click();
 await expect.poll(()=>Boolean(held)).toBeTruthy();
 await expect(d.getByRole('alert')).toContainText('保存結果を確認できません',{timeout:12_000});
 await expect(uncertain).toContainText('削除結果が不明なメモ');await expect(uncertain).toContainText('Changed');
 await expect(uncertain).toContainText('unknown outcome body');await expect(uncertain).toContainText(session);
 expect(lastNoteId).toMatch(/^[0-9a-f-]{36}$/);expect(lastNoteId).not.toBe(session);await expect(uncertain).toContainText(lastNoteId);
 await expect(page.locator('.connection')).toHaveText('接続済み',{timeout:20_000});
 await d.getByRole('button',{name:'再読込'}).click();await expect(d.getByRole('alert')).toContainText('現在の内容を読み込みました');
 await expect(d.getByText('メモはありません。')).toBeVisible();await expect(uncertain).toContainText('削除結果が不明なメモ');
 expect(deleteCount).toBe(beforeDelete+1);await d.getByRole('button',{name:'現在の一覧を使う'}).click();
 await d.getByLabel('タイトル',{exact:true}).fill('Changed');await d.getByLabel('メモ',{exact:true}).fill('replacement');
 await d.getByRole('button',{name:'保存',exact:true}).click();await expect(d.getByText('保存済み',{exact:true})).toBeVisible();
 await d.getByLabel('メモ',{exact:true}).fill('private unsaved draft');held=undefined;holdSave=true;await d.getByRole('button',{name:'保存',exact:true}).click();
 await expect.poll(()=>Boolean(held)).toBeTruthy();await actorInput(page,soda.url,pane,run,'clear '+randomUUID()+'\n');await expect(d.getByRole('alert')).toContainText('保存結果を確認できません');await expect(d.getByLabel('メモ',{exact:true})).toHaveValue('private unsaved draft');await expect(d.getByRole('button',{name:/Changed/})).not.toBeVisible();await expect(d.getByRole('button',{name:'保存',exact:true})).toBeDisabled();held!();await expect(d.getByLabel('メモ',{exact:true})).toHaveValue('private unsaved draft');
 await d.getByRole('button',{name:'再読込'}).click();await expect(d.getByRole('alert')).toContainText('元の会話を確認できません');
 await expect(d.getByLabel('メモ',{exact:true})).toHaveValue('private unsaved draft');await expect(d.getByRole('button',{name:'現在の一覧を使う'})).not.toBeVisible();
 page.once('dialog',dialog=>dialog.accept());await d.getByRole('button',{name:'閉じる',exact:true}).click();await expect(d).not.toBeVisible();
 await opener.click();await expect(d.getByRole('button',{name:'新しいメモ'})).toBeEnabled();
 await d.getByLabel('タイトル',{exact:true}).fill('connection draft');
 disconnect!();await expect(d.getByRole('alert')).toContainText('変わりました');
 await expect(d.getByLabel('タイトル',{exact:true})).toHaveValue('connection draft');
 await expect(d.getByRole('button',{name:'保存',exact:true})).toBeDisabled();
 page.once('dialog',dialog=>dialog.accept());await d.getByRole('button',{name:'閉じる',exact:true}).click();
 await expect(page.locator('.connection')).toHaveText('接続済み');
 // The actor has received only the explicit fixture source-change command.
 await expect.poll(async()=>{try{return await readFile(received,'utf8');}catch{return '';}}).toBe('');
 await input(page).fill('AFTER_DIALOG');await input(page).press('Enter');await expect.poll(async()=>{try{return await readFile(received,'utf8');}catch{return '';}}).toContain('AFTER_DIALOG');
});
