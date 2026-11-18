// Parent integration: native process/VT/core/runtime/auth/current Vue and restart.
import {expect} from '@playwright/test';
import {copyFile,chmod,writeFile} from 'node:fs/promises';
import {join} from 'node:path';
import {test} from './work-inspection-harness';
import {login,create,state,status,output} from './harness';
test('family stop new run and native server restart retain workspace IDs without reusing a former agent',async({page,context,soda})=>{
 const program=join(soda.project,'codex'),shell=join(soda.project,'screen-fixture');await copyFile('/bin/cat',program);await chmod(program,0o700);expect(program).toMatch(/^\/[a-zA-Z0-9_./-]+$/);
 await writeFile(shell,`#!/bin/sh\n/usr/bin/stty -echo -icanon\n/usr/bin/printf '\\033[2J\\033[22;1H› \\033[23;1H  ? for shortcuts\\033[22;3H'\nexec '${program}'\n`);await chmod(shell,0o700);
 let calls=0;page.on('request',r=>{if(r.url().endsWith('/api/v1/agents/observe'))calls++;});
 const d=page.getByRole('dialog',{name:'担当情報',exact:true}),opener=page.getByRole('button',{name:'担当情報',exact:true});
 async function observe(){await expect(output(page)).toContainText('for shortcuts');const response=page.waitForResponse(r=>r.url().endsWith('/api/v1/agents/observe'));await opener.click();const reply=await response;expect(reply.status()).toBe(200);const value=await reply.json();expect(value.agent.kind).toBe('codex');const body=d.getByLabel('確認結果',{exact:true});await expect(body).toHaveValue(/種類: Codex/);await expect(body).toHaveValue(new RegExp('担当 UUID: '+value.agent.id));await expect(body).toHaveValue(/状態: 待機と推定/);return value;}
 await login(page,soda);await create(page,soda,shell);const initial=await state(page,soda),w=initial.snapshot.workspaces[0]!,pane=w.tabs[0]!.panes[0]!,first=await observe();
 await d.getByRole('button',{name:'閉じる',exact:true}).click();await page.getByRole('button',{name:'停止',exact:true}).click();await page.getByRole('dialog',{name:'端末を停止しますか？',exact:true}).getByRole('button',{name:'停止する',exact:true}).click();await expect(page.getByRole('button',{name:'起動',exact:true})).toBeEnabled();
 await page.getByRole('button',{name:'起動',exact:true}).click();const second=await observe();expect(second.run_id).not.toBe(first.run_id);expect(second.agent.id).not.toBe(first.agent.id);
 await soda.stop();await expect(d).not.toBeVisible();await soda.start();await context.clearCookies();await login(page,soda);const restored=await state(page,soda);expect(restored.snapshot.workspaces[0]!.id).toBe(w.id);expect(restored.snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id).toBe(pane.id);expect((await status(page,soda,pane.id)).run_id).toBeNull();await expect(page.getByRole('button',{name:'起動',exact:true})).toBeEnabled();
 const before=calls;await opener.click();await expect(d).toContainText('端末は停止しています。観測は行いません。');expect(calls).toBe(before);await d.getByRole('button',{name:'閉じる',exact:true}).click();
 const old=await page.request.post(soda.url+'/api/v1/agents/observe',{data:{workspace_id:w.id,pane_id:pane.id,run_id:second.run_id}});expect(old.status()).toBe(409);expect(await old.json()).toEqual({error:{code:'agent_changed'}});
 await page.getByRole('button',{name:'起動',exact:true}).click();const third=await observe();expect(new Set([first.run_id,second.run_id,third.run_id]).size).toBe(3);expect(new Set([first.agent.id,second.agent.id,third.agent.id]).size).toBe(3);expect(third.workspace_id).toBe(w.id);expect(third.pane_id).toBe(pane.id);expect(calls).toBe(3);await d.getByRole('button',{name:'閉じる',exact:true}).click();await expect(opener).toBeFocused();
});
