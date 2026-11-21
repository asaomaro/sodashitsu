import {expect} from '@playwright/test';
import {copyFile,chmod,writeFile,mkdir} from 'node:fs/promises';
import {join} from 'node:path';
import {test} from './work-inspection-harness';
import {login,create,frames,state,output,tabTo,status} from './harness';
const dialog=(page:import('@playwright/test').Page)=>page.getByRole('dialog',{name:'担当情報',exact:true});
const opener=(page:import('@playwright/test').Page)=>page.getByRole('button',{name:'担当情報',exact:true});
test('actual native foreground and VT idle evidence reach the served readonly dialog',async({page,soda})=>{
 const program=join(soda.project,'codex'),shell=join(soda.project,'screen-fixture');await copyFile('/bin/cat',program);await chmod(program,0o700);
 // Only private fixture paths are embedded. Native executable identity is cat;
 // terminal glyphs are real PTY output, not an intercepted HTTP response.
 expect(program).toMatch(/^\/[a-zA-Z0-9_./-]+$/);
 await writeFile(shell,`#!/bin/sh\n/usr/bin/stty -echo -icanon\n/usr/bin/printf '\\033[2J\\033[22;1H› \\033[23;1H  ? for shortcuts\\033[22;3H'\nexec '${program}'\n`);await chmod(shell,0o700);
 await login(page,soda);await create(page,soda,shell);await expect(output(page)).toContainText('for shortcuts');await opener(page).click();const d=dialog(page),body=d.getByLabel('確認結果',{exact:true});
 await expect(body).toHaveValue(/種類: Codex/);await expect(body).toHaveValue(/状態: 待機と推定/);await expect(body).toHaveValue(/根拠: 現在の画面の待機表示/);await expect(d.getByRole('heading')).toBeFocused();
});
test('the served dialog shows Cursor and its actual terminal working evidence', async ({page, soda}) => {
 const program = join(soda.project, 'cursor-agent');
 const screen = join(soda.project, 'working-screen');
 const shell = join(soda.project, 'cursor-fixture');
 for (const path of [program, screen]) expect(path).toMatch(/^\/[a-zA-Z0-9_./-]+$/);
 await copyFile('/bin/cat', program);
 await chmod(program, 0o700);
 await writeFile(screen, '\x1b[2J\x1b[22;1Hctrl+c to stop\x1b[23;1H');
 await writeFile(shell, `#!/bin/sh\nexec '${program}' '${screen}' -\n`, {mode: 0o700});
 await login(page, soda);
 await create(page, soda, shell);
 await expect(output(page)).toContainText('ctrl+c to stop');
 await opener(page).click();
 const body = dialog(page).getByLabel('確認結果', {exact: true});
 await expect(body).toHaveValue(/種類: Cursor Agent/);
 await expect(body).toHaveValue(/状態: 作業中と推定/);
 await expect(body).toHaveValue(/根拠: 現在の画面の作業表示/);
 await expect(body).not.toHaveValue(/ctrl\+c to stop/);
});
test('unrelated publication preserves snapshot focus clipboard and terminal; Space explicitly refreshes',async({page,context,soda})=>{
 const wire=frames(page);let calls=0;page.on('request',r=>{if(r.url().endsWith('/api/v1/agents/observe'))calls++;});await login(page,soda);await create(page,soda,'/bin/cat');await opener(page).click();const d=dialog(page),body=d.getByLabel('確認結果',{exact:true});await expect(body).toBeVisible();const text=await body.inputValue();await body.focus();
 await context.grantPermissions(['clipboard-read','clipboard-write']);await page.evaluate(()=>navigator.clipboard.writeText('private agent clipboard'));const before=wire.bytes().length,count=calls,doc=await state(page,soda),pane=doc.snapshot.workspaces[0]!.tabs[0]!.panes[0]!,run=(await status(page,soda,pane.id)).run_id;
 await page.locator('.terminal-host').evaluate(e=>{(globalThis as any).__agentTerminal=e;});const other=join(soda.directory,'other');await mkdir(other);expect((await page.request.post(soda.url+'/api/v1/workspaces',{data:{cwd:other,shell:'/bin/cat'}})).status()).toBe(201);
 await expect(page.locator('.workspace-group')).toHaveCount(2);await expect(body).toBeFocused();await expect(body).toHaveValue(text);expect(await page.evaluate(()=>navigator.clipboard.readText())).toBe('private agent clipboard');expect(calls).toBe(count);expect(wire.bytes().length).toBe(before);expect((await status(page,soda,pane.id)).run_id).toBe(run);
 const refresh=d.getByRole('button',{name:'更新',exact:true});await tabTo(page,refresh);const reply=page.waitForResponse(r=>r.url().endsWith('/api/v1/agents/observe'));await page.keyboard.press('Space');expect([200,429]).toContain((await reply).status());await expect(refresh).toBeFocused();expect(calls).toBe(count+1);expect(wire.bytes().length).toBe(before);expect(await page.locator('.terminal-host').first().evaluate(e=>(globalThis as any).__agentTerminal===e)).toBe(true);
});
test('actual selected target removal closes a delayed result and focuses an existing current action',async({page,soda})=>{
 let release!:()=>void,enter!:()=>void,finish!:()=>void;const held=new Promise<void>(r=>{release=r;}),started=new Promise<void>(r=>{enter=r;}),done=new Promise<void>(r=>{finish=r;});let calls=0;
 await login(page,soda);await create(page,soda,'/bin/cat');const doc=await state(page,soda),workspace=doc.snapshot.workspaces[0]!.id;const other=join(soda.directory,'other');await mkdir(other);expect((await page.request.post(soda.url+'/api/v1/workspaces',{data:{cwd:other,shell:'/bin/cat'}})).status()).toBe(201);await expect(page.locator('.workspace-group')).toHaveCount(2);
 const pattern='**/api/v1/agents/observe';const handler=async(route:import('@playwright/test').Route)=>{calls++;try{const response=await route.fetch();enter();await held;try{await route.fulfill({response});}catch{/* actual browser cancellation */}}finally{finish();}};await page.route(pattern,handler);
 try{await opener(page).click();await started;expect((await page.request.delete(soda.url+`/api/v1/workspaces/${workspace}`)).status()).toBe(200);await expect(page.locator('.workspace-group')).toHaveCount(1);await expect(dialog(page)).not.toBeVisible();await expect(opener(page)).toBeFocused();release();await done;await expect(dialog(page)).not.toBeVisible();expect(calls).toBe(1);}finally{release();await page.unroute(pattern,handler);}
});
