// Real packaged server, ordinary PTY CLI, Node SDK and isolated OpenSSH.
// Browser DOM and that browser's own websocket frames are the acceptance observations.
import { randomUUID } from 'node:crypto';
import { spawn } from 'node:child_process';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { expect, type Page } from '@playwright/test';
import { activePane, binary, create, frames, input, login, output, root, state, status, test } from './harness';

const sodactl=process.env.SODA_TEST_SODACTL_BIN??join(root,'target/release/sodactl');
const quote=(value:string)=>"'"+value.replaceAll("'","'\\''")+"'";
const surface=(page:Page,title:string)=>page.getByRole('region',{name:title,exact:true});
async function displayCommand(page:Page,directory:string,...args:string[]){
 const path=join(directory,randomUUID()),script=path+'.sh',receipt=path+'.receipt';
 await writeFile(script,['#!/bin/sh',[sodactl,'display',...args].map(quote).join(' ')+' > '+quote(path+'.out')+' 2> '+quote(path+'.err'),'result=$?','printf "%s\\n" "$result" > '+quote(path+'.tmp'),'/bin/mv '+quote(path+'.tmp')+' '+quote(receipt)].join('\n')+'\n',{mode:0o700});
 await input(page).focus();await input(page).pressSequentially(quote(script)+' &',{delay:8});await input(page).press('Enter');
 return async()=>{try{const code=Number((await readFile(receipt,'utf8')).trim());return {code,value:JSON.parse(await readFile(path+(code===0?'.out':'.err'),'utf8'))};}catch(error){if((error as NodeJS.ErrnoException).code==='ENOENT')return null;throw error;}};
}
async function gatedDisplayCommand(page:Page,directory:string,...args:string[]){
 const path=join(directory,randomUUID()),script=path+'.sh',gate=path+'.gate',receipt=path+'.receipt';
 await writeFile(script,['#!/bin/sh','n=0','while [ ! -f '+quote(gate)+' ] && [ "$n" -lt 400 ]; do n=$((n + 1)); /bin/sleep .05; done','if [ ! -f '+quote(gate)+' ]; then printf "124\\n" > '+quote(receipt)+'; exit 124; fi',[sodactl,'display',...args].map(quote).join(' ')+' > '+quote(path+'.out')+' 2> '+quote(path+'.err'),'result=$?','printf "%s\\n" "$result" > '+quote(path+'.tmp'),'/bin/mv '+quote(path+'.tmp')+' '+quote(receipt)].join('\n')+'\n',{mode:0o700});
 await input(page).focus();await input(page).pressSequentially(quote(script)+' &',{delay:8});await input(page).press('Enter');
 return {release:()=>writeFile(gate,'go'),result:async()=>{try{const code=Number((await readFile(receipt,'utf8')).trim());if(code===124)return {code};return {code,value:JSON.parse(await readFile(path+(code===0?'.out':'.err'),'utf8'))};}catch(error){if((error as NodeJS.ErrnoException).code==='ENOENT')return null;throw error;}}};
}
async function selectPlacement(page:Page,title:string,placement:string){
 const pane=activePane(page),opener=pane.getByRole('button',{name:'表示面',exact:true});await opener.click();
 const row=pane.locator('.display-layout-menu > div').filter({hasText:title});await row.getByLabel('場所').selectOption(placement);await opener.click();
}
async function getPaneRun(page:Page,url:string,pane:string){const response=await page.request.get(url+`/api/v1/panes/${pane}/status`);expect(response.status()).toBe(200);return (await response.json() as {run_id:string}).run_id;}

// Ordinary CLI and extension are real authors; localStorage is inspected in the
// browser origin, while display IDs and run IDs come from current native replies.
test('CLI and Node author preferences stay isolated across panes and author runs; real clipboard stays with the PTY',async({page,soda})=>{
 test.setTimeout(100000);await page.setViewportSize({width:1500,height:1000});const wire=frames(page);
 await writeFile(join(soda.directory,'state','extensions.json'),JSON.stringify({schema_version:1,extensions:[{id:'layout-sdk',execution:{kind:'javascript',script:join(root,'packages/extension-sdk/examples/display.mjs'),args:[],node:process.env.SODA_TEST_NODE??process.execPath}}]}),{mode:0o600});
 await login(page,soda);expect((await page.request.post(soda.url+'/api/v1/extensions/reload')).status()).toBe(200);await create(page,soda);
 const first=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id,firstRun=(await status(page,soda,first)).run_id;
 await expect(surface(page,'Node SDK status').frameLocator('iframe').getByText('Node SDK count 0')).toBeVisible();
 const cli=await displayCommand(page,soda.directory,'set','same-name','--dock','right','--title','CLI first','--text','first author');await expect.poll(cli).toMatchObject({code:0});
 const id=(await cli())!.value.display.id as string;await expect(surface(page,'CLI first').frameLocator('iframe').getByText('first author')).toBeVisible();
 await selectPlacement(page,'CLI first','top');await selectPlacement(page,'Node SDK status','right');
 await expect(page.locator(`.ordinary-face[data-placement=top] [data-display-id="${id}"]`)).toBeVisible();await expect(page.locator('.ordinary-face[data-placement=right] [aria-label="Node SDK status"]')).toBeVisible();
 const saved=await page.evaluate(()=>JSON.parse(localStorage.getItem('soda.display-layout.v1')!)) as {faces:{pane:string;run:string;name:string;placement?:string}[]};
 const cliPref=saved.faces.find(row=>row.pane===first&&row.name==='same-name'),sdkPref=saved.faces.find(row=>row.pane===first&&row.name==='sdk-panel');expect(cliPref?.placement).toBe('top');expect(sdkPref?.placement).toBe('right');expect(cliPref?.run).toBe(firstRun);expect(sdkPref?.run).toBeTruthy();expect(sdkPref?.run).not.toBe(cliPref?.run);
 await page.getByRole('button',{name:'右に分割',exact:true}).click();await page.getByRole('dialog',{name:'右に端末を分割',exact:true}).getByRole('button',{name:'作成して起動',exact:true}).click();
 await expect(page.locator('.pane-surface')).toHaveCount(2);const all=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.panes;const second=all.find(p=>p.id!==first)!.id;
 await page.locator(`.pane-surface[data-pane-id="${second}"] .pane-heading button`).first().click();await expect(activePane(page)).toHaveAttribute('data-pane-id',second);await expect(input(page)).toBeFocused();
 const secondRun=(await status(page,soda,second)).run_id;expect(secondRun).toBeTruthy();const other=await displayCommand(page,soda.directory,'set','same-name','--dock','left','--title','CLI second','--text','second author');await expect.poll(other).toMatchObject({code:0});
 const otherId=(await other())!.value.display.id as string;await expect(activePane(page).locator(`.ordinary-face[data-placement=left] [data-display-id="${otherId}"]`)).toBeVisible();
 expect(secondRun).not.toBe(firstRun);expect(otherId).not.toBe(id);
 await selectPlacement(page,'CLI second','right');await input(page).pressSequentially('exit');await input(page).press('Enter');await expect(surface(page,'CLI second')).toHaveCount(0);
 await page.getByRole('button',{name:'起動',exact:true}).click();await expect(input(page)).toBeFocused();expect((await status(page,soda,second)).run_id).not.toBe(secondRun);
 const restarted=await displayCommand(page,soda.directory,'set','same-name','--dock','left','--title','CLI new run','--text','new author');await expect.poll(restarted).toMatchObject({code:0});
 const restartedId=(await restarted())!.value.display.id as string;await expect(activePane(page).locator(`.ordinary-face[data-placement=left] [data-display-id="${restartedId}"]`)).toBeVisible();
 await page.locator(`.pane-surface[data-pane-id="${first}"] .pane-heading button`).first().click();await expect(activePane(page)).toHaveAttribute('data-pane-id',first);
 await expect(activePane(page).locator(`.ordinary-face[data-placement=top] [data-display-id="${id}"]`)).toBeVisible();await expect(activePane(page).locator('.ordinary-layout')).not.toHaveClass(/ordinary-compact/);expect((await status(page,soda,first)).run_id).toBe(firstRun);
 // Use the OS/browser clipboard API and a real Ctrl+Shift+V, not a constructed paste event.
 const clipboardCommand="printf 'LIVE_%s\\n' CLIPBOARD_OK";await page.context().grantPermissions(['clipboard-read','clipboard-write'],{origin:soda.url});await page.evaluate(value=>navigator.clipboard.writeText(value),clipboardCommand);
 await input(page).focus();const clipboardOffset=wire.bytes().length;await input(page).press('Control+Shift+v');await expect.poll(()=>wire.bytes().subarray(clipboardOffset).toString()).toContain(clipboardCommand);await input(page).press('Enter');await expect.poll(()=>output(page).innerText()).toMatch(/^\s*LIVE_CLIPBOARD_OK\s*$/m);
 const divider=activePane(page).getByRole('separator',{name:'top の大きさ'});await expect(divider).toBeVisible();let boundary=wire.bytes().length;await divider.focus();await page.keyboard.press('ArrowDown');await page.keyboard.press('Escape');expect(wire.bytes().subarray(boundary)).toHaveLength(0);
 await selectPlacement(page,'CLI first','float');const paneMenu=activePane(page).getByRole('button',{name:'表示面',exact:true});await paneMenu.click();boundary=wire.bytes().length;await activePane(page).getByRole('button',{name:'窓を移動',exact:true}).click();await page.keyboard.press('ArrowRight');await page.keyboard.press('Escape');expect(wire.bytes().subarray(boundary)).toHaveLength(0);await paneMenu.click();
 const grip=surface(page,'CLI first').getByRole('button',{name:'表示面を移動'});await expect(grip).toBeVisible();await input(page).focus();
 await grip.evaluate(element=>element.addEventListener('pointerdown',event=>{(element as HTMLElement).dataset.testPointer=String((event as PointerEvent).pointerId);},{once:true}));const box=await grip.boundingBox();if(!box)throw Error('missing live drag grip');const before=wire.bytes().length;await page.mouse.move(box.x+box.width/2,box.y+box.height/2);await page.mouse.down();await expect.poll(()=>grip.evaluate(element=>{const id=(element as HTMLElement).dataset.testPointer;return id!==undefined&&element.hasPointerCapture(Number(id));})).toBe(true);
 await page.keyboard.type('x');await page.keyboard.press('Control+Shift+v');await page.keyboard.press('Escape');await page.mouse.up();expect(wire.bytes().subarray(before)).toHaveLength(0);
 await input(page).focus();await input(page).pressSequentially("printf 'AFTER_%s\\n' LAYOUT_OK");await input(page).press('Enter');await expect.poll(()=>output(page).innerText()).toMatch(/^\s*AFTER_LAYOUT_OK\s*$/m);expect((await status(page,soda,first)).run_id).toBe(firstRun);
});

interface MachineFixture {url:string;token:string;machine:string;workspace:string;aPane:string;bPane:string;aDirectory:string;bDirectory:string}
async function launchMachine(){
 const child=spawn('/usr/bin/python3',[join(root,'scripts/machine_question_fixture.py'),binary],{cwd:root,env:{PATH:'/usr/bin:/bin',LANG:'C.UTF-8',SODA_TEST_PYTHONPATH:process.env.SODA_TEST_PYTHONPATH??'',SODA_TEST_TCP_NODELAY:process.env.SODA_TEST_TCP_NODELAY??''},stdio:['pipe','pipe','pipe']});
 child.stdin.on('error',()=>{});let diagnostics='';child.stderr.on('data',chunk=>{diagnostics=(diagnostics+String(chunk)).slice(-8192);});const lines=createInterface({input:child.stdout});const exited=new Promise<number|null>(resolve=>{child.once('exit',resolve);child.once('error',()=>resolve(null));});
 let fixture:MachineFixture;try{fixture=await new Promise<MachineFixture>((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('isolated SSH fixture readiness timeout')),30000);lines.once('line',line=>{clearTimeout(timer);try{resolve(JSON.parse(line) as MachineFixture);}catch{reject(Error('invalid SSH readiness'));}});void exited.then(()=>{clearTimeout(timer);reject(Error('isolated SSH fixture exited before readiness'));});});}catch(error){child.stdin.end(JSON.stringify({action:'stop'})+'\n');const timer=setTimeout(()=>child.kill('SIGTERM'),12000);try{await exited;}finally{clearTimeout(timer);lines.close();}throw error;}
 return {fixture,async stop(){lines.close();child.stdin.end(JSON.stringify({action:'stop'})+'\n');const timer=setTimeout(()=>child.kill('SIGTERM'),12000);try{return {code:await exited,diagnostics};}finally{clearTimeout(timer);}}};
}
async function machineSwitch(page:Page,f:MachineFixture,remote:boolean){
 await page.locator('[data-machine-picker]').click();const dialog=page.getByRole('dialog',{name:'接続先を切り替える'}),machines=dialog.getByLabel('接続先',{exact:true}),workspaces=dialog.getByLabel('ワークスペース',{exact:true});
 if(remote){await expect(machines.locator(`option[value="${f.machine}"]`)).toBeEnabled({timeout:24000});await machines.selectOption(f.machine);await expect(workspaces.locator(`option[value="${f.workspace}"]`)).toHaveCount(1);await workspaces.selectOption(f.workspace);}else await machines.selectOption({label:'このPC'});
 await dialog.getByRole('button',{name:'切り替える',exact:true}).click();await expect(dialog).not.toBeVisible();await expect(page.locator(`.pane-surface[data-pane-id="${remote?f.bPane:f.aPane}"]`)).toBeVisible();await expect(input(page)).toBeEnabled();await expect(output(page)).toContainText('$');await input(page).focus();await expect(input(page)).toBeFocused();
}

test('real SSH machine switch excludes local displays and restores local run and layout',async({page})=>{
 test.setTimeout(100000);const owned=await launchMachine(),f=owned.fixture;let failed=false;
 try{
  await page.setViewportSize({width:1500,height:1000});const wire=frames(page);await page.goto(f.url);await page.getByLabel('ログイントークン').fill(f.token);await page.getByRole('button',{name:'ログイン',exact:true}).click();
  await expect(page.locator(`.pane-surface[data-pane-id="${f.aPane}"]`)).toBeVisible();await expect(input(page)).toBeEnabled();await expect(output(page)).toContainText('$');await input(page).focus();await expect(input(page)).toBeFocused();const run=await getPaneRun(page,f.url,f.aPane);
  const local=await displayCommand(page,f.aDirectory,'set','machine-layout','--dock','left','--title','Local machine face','--text','local-only body');await expect.poll(local).toMatchObject({code:0});const id=(await local())!.value.display.id as string;
  await expect(surface(page,'Local machine face').frameLocator('iframe').getByText('local-only body')).toBeVisible();await selectPlacement(page,'Local machine face','right');
  await expect(page.locator(`.ordinary-face[data-placement=right] [data-display-id="${id}"]`)).toBeVisible();
  await machineSwitch(page,f,true);await expect(surface(page,'Local machine face')).toHaveCount(0);await expect(page.locator('.display-surface')).toHaveCount(0);
  await expect(input(page)).toBeEnabled();const before=wire.sent.length;await input(page).pressSequentially("printf 'REMOTE_%s\\n' MACHINE_OK");await input(page).press('Enter');await expect.poll(()=>output(page).innerText()).toMatch(/^\s*REMOTE_MACHINE_OK\s*$/m);
  expect(wire.sent.slice(before).some(packet=>packet.method==='pane_input'&&(packet.params as {pane_id?:string})?.pane_id===f.bPane)).toBe(true);
  await machineSwitch(page,f,false);await expect(surface(page,'Local machine face').frameLocator('iframe').getByText('local-only body')).toBeVisible();await expect(page.locator(`.ordinary-face[data-placement=right] [data-display-id="${id}"]`)).toBeVisible();expect(await getPaneRun(page,f.url,f.aPane)).toBe(run);
  await input(page).focus();await input(page).pressSequentially("printf 'LOCAL_%s\\n' RESTORED_OK");await input(page).press('Enter');await expect.poll(()=>output(page).innerText()).toMatch(/^\s*LOCAL_RESTORED_OK\s*$/m);
 }catch(error){failed=true;throw error;}finally{const stopped=await owned.stop();if(!failed)expect(stopped.code,stopped.diagnostics).toBe(0);}
});

async function keyTo(page:Page,target:import('@playwright/test').Locator){
 await expect(target).toBeVisible();for(let i=0;i<100;i++){if(await target.evaluate(e=>document.activeElement===e))return;await page.keyboard.press('Tab');}await expect(target).toBeFocused();
}
async function localDefaults(page:Page,dock:string,edge:string){
 await page.getByRole('button',{name:'表示設定',exact:true}).click();const dialog=page.getByRole('dialog',{name:'表示設定',exact:true});
 await dialog.getByLabel('パネルの既定').selectOption(dock);await dialog.getByLabel('帯の既定').selectOption(edge);await dialog.getByRole('button',{name:'閉じる',exact:true}).click();
}

test('two real browsers keep local layout choices separate while author closure is shared',async({page,soda})=>{
 test.setTimeout(120000);await page.setViewportSize({width:1500,height:1000});await login(page,soda);await create(page,soda);const run=(await status(page,soda,(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id)).run_id;
 const browser=page.context().browser();if(!browser)throw Error('browser unavailable');const otherContext=await browser.newContext({viewport:{width:1500,height:1000}});const other=await otherContext.newPage();
 try{
  await login(other,soda);await localDefaults(page,'left','bottom');
  const plain=await displayCommand(page,soda.directory,'set','local-default','--title','Default face','--text','default body');await expect.poll(plain).toMatchObject({code:0});
  const authored=await displayCommand(page,soda.directory,'set','local-author','--dock','right','--title','Author face','--text','author body');await expect.poll(authored).toMatchObject({code:0});
  const band=await displayCommand(page,soda.directory,'set','local-band','--kind','band','--edge','top','--title','Author band','--text','band body');await expect.poll(band).toMatchObject({code:0});
  await expect(surface(page,'Default face').frameLocator('iframe').getByText('default body')).toBeVisible();await activePane(other).locator('.display-tray').getByRole('button',{name:'Author face',exact:true}).click();await expect(surface(other,'Author face').frameLocator('iframe').getByText('author body')).toBeVisible();
  await expect(surface(page,'Default face').locator('..')).toHaveAttribute('data-placement','left');await expect(surface(page,'Author face').locator('..')).toHaveAttribute('data-placement','right');
  await expect(surface(page,'Author band').locator('..').locator('..')).toHaveAttribute('data-edge','top');
  await surface(page,'Author face').getByRole('button',{name:'Author face',exact:true}).click();await expect(surface(page,'Author face')).not.toBeVisible();await expect(surface(other,'Author face').frameLocator('iframe').getByText('author body')).toBeVisible();
  await activePane(page).locator('.display-tray').getByRole('button',{name:'Author face',exact:true}).click();await expect(surface(page,'Author face').frameLocator('iframe').getByText('author body')).toBeVisible();
  await selectPlacement(page,'Author face','top');await page.getByRole('button',{name:'表示面',exact:true}).click();let row=page.locator('.display-layout-menu > div').filter({hasText:'Author face'});await row.getByLabel('側の大きさ').fill('180');await row.getByLabel('側の大きさ').press('Enter');await page.getByRole('button',{name:'表示面',exact:true}).click();
  await page.reload();await expect(surface(page,'Author face').frameLocator('iframe').getByText('author body')).toBeVisible();await expect(surface(page,'Author face').locator('..')).toHaveAttribute('data-placement','top');
  await page.setViewportSize({width:390,height:850});await expect(activePane(page).locator('.ordinary-layout')).toHaveClass(/ordinary-compact/);await activePane(page).locator('.display-tray').getByRole('button',{name:'Author face',exact:true}).click();await expect(surface(page,'Author face').frameLocator('iframe').getByText('author body')).toBeVisible();await expect(activePane(page).locator('.display-tray')).toBeInViewport();
  await page.setViewportSize({width:1500,height:1000});await expect(activePane(page).locator('.ordinary-layout')).not.toHaveClass(/ordinary-compact/);await expect(surface(page,'Author face').locator('..')).toHaveAttribute('data-placement','top');
  await page.getByRole('button',{name:'表示面',exact:true}).click();row=page.locator('.display-layout-menu > div').filter({hasText:'Author face'});await expect(row.getByLabel('側の大きさ')).toHaveValue('180');await row.getByRole('button',{name:'側の大きさを消去'}).click();await expect(row.getByLabel('側の大きさ')).not.toHaveValue('180');await row.getByRole('button',{name:'面の設定を消去'}).click();await expect(row.getByLabel('場所')).toHaveValue('right');await page.getByRole('button',{name:'表示面',exact:true}).click();
  await selectPlacement(page,'Author face','left');await page.evaluate(()=>{const original=Storage.prototype.setItem;Storage.prototype.setItem=function(key,value){if(key==='soda.display-layout.v1')throw new DOMException('fixture quota','QuotaExceededError');return original.call(this,key,value);};});
  await page.getByRole('button',{name:'表示面',exact:true}).click();row=page.locator('.display-layout-menu > div').filter({hasText:'Author face'});await row.getByLabel('場所').selectOption('bottom');await expect(page.locator('.display-layout-menu')).toContainText('保存できませんでした');await expect(row.getByLabel('場所')).toHaveValue('bottom');
  await page.reload();await expect.poll(()=>page.evaluate(()=>{const saved=JSON.parse(localStorage.getItem('soda.display-layout.v1')!);return saved.faces.find((row:{name:string})=>row.name==='local-author')?.placement;})).toBe('left');
  await activePane(page).locator('.display-tray').getByRole('button',{name:'Author face',exact:true}).click();await expect(surface(page,'Author face').frameLocator('iframe').getByText('author body')).toBeVisible();await expect(surface(page,'Author face').locator('..')).toHaveAttribute('data-placement','left');
  await page.getByRole('button',{name:'表示設定',exact:true}).click();const settings=page.getByRole('dialog',{name:'表示設定',exact:true});await settings.getByRole('button',{name:'保存した配置を消去'}).click();await settings.getByRole('button',{name:'閉じる',exact:true}).click();await activePane(page).locator('.display-tray').getByRole('button',{name:'Author face',exact:true}).click();await expect(surface(page,'Author face').locator('..')).toHaveAttribute('data-placement','right');
  // Exercise current-format invalid and excessive rows through the real browser store.
  await page.evaluate(()=>{const key='soda.display-layout.v1',saved=JSON.parse(localStorage.getItem(key)!);for(let i=0;i<260;i++)saved.faces.push({pane:crypto.randomUUID(),run:crypto.randomUUID(),kind:'panel',name:`extra${i}`,updated:i});for(let i=0;i<132;i++)saved.sides.push({pane:crypto.randomUUID(),run:crypto.randomUUID(),side:'left',size:200,updated:i});saved.faces.push({pane:crypto.randomUUID(),run:crypto.randomUUID(),kind:'panel',name:'invalid name!',updated:Number.MAX_SAFE_INTEGER});localStorage.setItem(key,JSON.stringify(saved));});
  await page.reload();await activePane(page).locator('.display-tray').getByRole('button',{name:'Author face',exact:true}).click();await expect(surface(page,'Author face').frameLocator('iframe').getByText('author body')).toBeVisible();
  await page.getByRole('button',{name:'表示設定',exact:true}).click();const boundedSettings=page.getByRole('dialog',{name:'表示設定',exact:true});await boundedSettings.getByLabel('パネルの既定').selectOption('top');await boundedSettings.getByRole('button',{name:'閉じる',exact:true}).click();
  const bounded=await page.evaluate(()=>JSON.parse(localStorage.getItem('soda.display-layout.v1')!)) as {faces:{name:string}[];sides:unknown[]};expect(bounded.faces.length).toBeLessThanOrEqual(256);expect(bounded.sides.length).toBeLessThanOrEqual(128);expect(bounded.faces.some(row=>row.name==='invalid name!')).toBe(false);
  const closed=await displayCommand(page,soda.directory,'close','local-author');await expect.poll(closed).toMatchObject({code:0});await expect(surface(page,'Author face')).toHaveCount(0);await expect(surface(other,'Author face')).toHaveCount(0);
  expect((await status(page,soda,(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id)).run_id).toBe(run);
 }finally{await otherContext.close();}
});

test('two real CLI float windows preserve frames and support keyboard-only return to the same PTY',async({page,soda})=>{
 test.setTimeout(120000);await page.setViewportSize({width:1500,height:1000});const wire=frames(page);await login(page,soda);await create(page,soda);const pane=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id,run=(await status(page,soda,pane)).run_id;
 const one=await displayCommand(page,soda.directory,'set','float-one','--dock','left','--title','Float one','--text','one body');await expect.poll(one).toMatchObject({code:0});const two=await displayCommand(page,soda.directory,'set','float-two','--dock','right','--title','Float two','--text','two body');await expect.poll(two).toMatchObject({code:0});
 await expect(surface(page,'Float one').frameLocator('iframe').getByText('one body')).toBeVisible();await expect(surface(page,'Float two').frameLocator('iframe').getByText('two body')).toBeVisible();await selectPlacement(page,'Float one','float');await selectPlacement(page,'Float two','float');
 const first=page.locator('.ordinary-face[data-placement=float]').filter({has:surface(page,'Float one')}),second=page.locator('.ordinary-face[data-placement=float]').filter({has:surface(page,'Float two')});await expect(first).toBeVisible();await expect(second).toBeVisible();
 await first.locator('iframe').evaluate(e=>{(window as any).floatFirstFrame=e;});const rect=await first.boundingBox(),grip=first.getByRole('button',{name:'表示面を移動'}).first(),start=await grip.boundingBox(),area=await activePane(page).locator('.ordinary-terminal').boundingBox();if(!rect||!start||!area)throw Error('float geometry unavailable');
 await page.mouse.move(start.x+start.width/2,start.y+start.height/2);await page.mouse.down();await page.mouse.move(start.x+start.width/2+24,start.y+start.height/2+24,{steps:4});await page.mouse.up();await expect.poll(async()=>Math.abs((await first.boundingBox())!.x-rect.x)).toBeGreaterThan(5);
 await expect.poll(async()=>Number(await first.evaluate(e=>getComputedStyle(e).zIndex))).toBeGreaterThan(Number(await second.evaluate(e=>getComputedStyle(e).zIndex)));expect(await first.locator('iframe').evaluate(e=>e===(window as any).floatFirstFrame)).toBe(true);
 const beforeResize=await first.boundingBox(),handle=first.locator('[data-handle=se]'),resizeAt=await handle.boundingBox();if(!beforeResize||!resizeAt)throw Error('float resize handle unavailable');await page.mouse.move(resizeAt.x+resizeAt.width/2,resizeAt.y+resizeAt.height/2);await page.mouse.down();await page.mouse.move(resizeAt.x+resizeAt.width/2-30,resizeAt.y+resizeAt.height/2-20,{steps:4});await page.mouse.up();await expect.poll(async()=>beforeResize.width-(await first.boundingBox())!.width).toBeGreaterThan(5);expect(await first.locator('iframe').evaluate(e=>e===(window as any).floatFirstFrame)).toBe(true);
 // A bounded real PTY child publishes a new version without moving focus away from the resize draft.
 const update=await gatedDisplayCommand(page,soda.directory,'set','float-one','--dock','left','--title','Float one','--text','updated one body');
 await activePane(page).getByRole('button',{name:'表示面',exact:true}).click();const row=activePane(page).locator('.display-layout-menu > div').filter({hasText:'Float one'}),before=await first.boundingBox();await row.getByRole('button',{name:'窓の大きさ',exact:true}).click();await page.keyboard.press('ArrowLeft');await expect.poll(async()=>Math.abs((await first.boundingBox())!.width-before!.width)).toBeGreaterThan(5);
 await update.release();await expect.poll(update.result).toMatchObject({code:0});await expect(surface(page,'Float one').frameLocator('iframe').getByText('updated one body')).toBeVisible();await expect.poll(async()=>Math.abs((await first.boundingBox())!.width-before!.width)).toBeLessThanOrEqual(1);
 await page.setViewportSize({width:390,height:850});await expect(activePane(page).locator('.ordinary-layout')).toHaveClass(/ordinary-compact/);await expect(activePane(page).locator('.display-tray')).toBeInViewport();await activePane(page).locator('.display-tray').getByRole('button',{name:'Float one',exact:true}).click();await expect(surface(page,'Float one').frameLocator('iframe').getByText('updated one body')).toBeVisible();
 await page.setViewportSize({width:1500,height:1000});await expect(activePane(page).locator('.ordinary-layout')).not.toHaveClass(/ordinary-compact/);await expect(surface(page,'Float one').frameLocator('iframe').getByText('updated one body')).toBeVisible();
 // Starting at the real terminal, all navigation through the display menu and
 // back to the PTY below uses actual keys; element queries only observe focus.
 const initialOpener=activePane(page).getByRole('button',{name:'表示面',exact:true});if(await initialOpener.getAttribute('aria-expanded')==='true')await initialOpener.click();await input(page).click();const offset=wire.bytes().length;await page.keyboard.press('Control+Shift+m');const opener=activePane(page).getByRole('button',{name:'表示面',exact:true});await keyTo(page,opener);await page.keyboard.press('Enter');
 let keyboardRow=activePane(page).locator('.display-layout-menu > div').filter({hasText:'Float one'});const collapse=keyboardRow.getByRole('button',{name:'たたむ',exact:true});await keyTo(page,collapse);await page.keyboard.press('Enter');
 keyboardRow=activePane(page).locator('.display-layout-menu > div').filter({hasText:'Float one'});const reopen=keyboardRow.getByRole('button',{name:'開く',exact:true});await keyTo(page,reopen);await page.keyboard.press('Enter');const move=keyboardRow.getByRole('button',{name:'窓を移動',exact:true});await keyTo(page,move);await page.keyboard.press('Enter');await page.keyboard.press('ArrowRight');await page.keyboard.press('Escape');
 const back=activePane(page).getByRole('button',{name:'端末に戻る',exact:true});await keyTo(page,back);await page.keyboard.press('Enter');await expect(input(page)).toBeFocused();expect(wire.bytes().subarray(offset)).toHaveLength(0);
 await page.keyboard.type("printf 'FLOAT_%s\\n' RETURN_OK");await page.keyboard.press('Enter');await expect.poll(()=>output(page).innerText()).toMatch(/^\s*FLOAT_RETURN_OK\s*$/m);expect((await status(page,soda,pane)).run_id).toBe(run);
});

test('wide band tray selection shows a later real CLI band without changing panel choice t5-regression',async({page,soda})=>{
 test.setTimeout(90000);await page.setViewportSize({width:1500,height:1000});await login(page,soda);await create(page,soda);
 const p1=await displayCommand(page,soda.directory,'set','panel-one','--dock','right','--title','Panel one','--text','panel one body');await expect.poll(p1).toMatchObject({code:0});const p2=await displayCommand(page,soda.directory,'set','panel-two','--dock','right','--title','Panel two','--text','panel two body');await expect.poll(p2).toMatchObject({code:0});
 const b1=await displayCommand(page,soda.directory,'set','band-one','--kind','band','--size','80','--title','Band one','--text','band one body');await expect.poll(b1).toMatchObject({code:0});const b2=await displayCommand(page,soda.directory,'set','band-two','--kind','band','--size','80','--title','Band two','--text','band two body');await expect.poll(b2).toMatchObject({code:0});
 const layout=activePane(page).locator('.ordinary-layout');await expect(layout).not.toHaveClass(/ordinary-compact/);
 await expect.poll(()=>layout.evaluate(element=>{const budget=Math.floor(element.getBoundingClientRect().height/3);return budget>=145&&budget<290;})).toBe(true);
 const tray=activePane(page).locator('.display-tray');await tray.getByRole('button',{name:'Panel two',exact:true}).click();await expect(surface(page,'Panel two').frameLocator('iframe').getByText('panel two body')).toBeVisible();await expect(surface(page,'Band one').frameLocator('iframe').getByText('band one body')).toBeVisible();
 await tray.getByRole('button',{name:'Band two',exact:true}).click();await expect(surface(page,'Band two').frameLocator('iframe').getByText('band two body')).toBeVisible();await expect(tray.getByRole('button',{name:'Band two',exact:true})).toHaveAttribute('aria-pressed','true');await expect(surface(page,'Band one')).not.toBeVisible();await expect(surface(page,'Panel two').frameLocator('iframe').getByText('panel two body')).toBeVisible();
 await activePane(page).getByRole('button',{name:'表示面',exact:true}).click();const hidden=activePane(page).locator('.display-layout-menu > div').filter({hasText:'Band one'});await hidden.getByRole('button',{name:'開く',exact:true}).click();await expect(surface(page,'Band one').frameLocator('iframe').getByText('band one body')).toBeVisible();await expect(surface(page,'Band two')).not.toBeVisible();await expect(surface(page,'Panel two').frameLocator('iframe').getByText('panel two body')).toBeVisible();
});

async function clickCompactBand(page:Page,edge:'top'|'bottom',title:string,label:string,id:string,actionName:string){
 const region=activePane(page).locator(`.ordinary-bands[data-edge="${edge}"]`);await region.scrollIntoViewIfNeeded({timeout:5000});await expect(region).toBeInViewport();const box=await region.boundingBox();if(!box||box.height<=0)throw Error('band region unavailable');await page.mouse.move(box.x+box.width/2,box.y+box.height/2);await page.mouse.wheel(0,90);
 const response=page.waitForResponse(result=>{if(!new URL(result.url()).pathname.endsWith('/api/v1/displays/action')||result.request().method()!=='POST')return false;try{const body=result.request().postDataJSON() as {id?:string;action?:string};return body.id===id&&body.action===actionName;}catch{return false;}},{timeout:5000});
 await surface(page,title).frameLocator('iframe').getByRole('button',{name:label}).click({timeout:5000});expect((await response).ok()).toBe(true);
}

test('compact bands share the height budget and a selected CLI band remains operable t5-regression',async({page,soda})=>{
 test.setTimeout(90000);await page.setViewportSize({width:390,height:650});await login(page,soda);await create(page,soda);
 const top=await displayCommand(page,soda.directory,'set','compact-top','--kind','band','--edge','top','--size','96','--title','Compact top','--format','html','--text','<button data-soda-action="top">Top action</button>');await expect.poll(top).toMatchObject({code:0});
 const bottom=await displayCommand(page,soda.directory,'set','compact-bottom','--kind','band','--edge','bottom','--size','96','--title','Compact bottom','--format','html','--text','<button data-soda-action="bottom">Bottom action</button>');await expect.poll(bottom).toMatchObject({code:0});
 await expect(activePane(page).locator('.ordinary-layout')).toHaveClass(/ordinary-compact/);const tray=activePane(page).locator('.display-tray');await tray.getByRole('button',{name:'Compact bottom',exact:true}).click();
 await clickCompactBand(page,'bottom','Compact bottom','Bottom action',(await bottom())!.value.display.id,'bottom');await expect(tray.getByRole('button',{name:'Compact bottom',exact:true})).toHaveAttribute('aria-pressed','true');
 const area=await activePane(page).locator('.ordinary-layout').evaluate(element=>{const area=element.getBoundingClientRect(),bands=[...element.querySelectorAll('.ordinary-bands')].map(e=>e.getBoundingClientRect().height);return {height:area.height,bands};});expect(area.bands.reduce((a,b)=>a+b,0)).toBeLessThanOrEqual(Math.floor(area.height/3)+1);
 await tray.getByRole('button',{name:'Compact top',exact:true}).click();await clickCompactBand(page,'top','Compact top','Top action',(await top())!.value.display.id,'top');await expect(tray.getByRole('button',{name:'Compact top',exact:true})).toHaveAttribute('aria-pressed','true');
 const after=await activePane(page).locator('.ordinary-layout').evaluate(element=>({height:element.getBoundingClientRect().height,total:[...element.querySelectorAll('.ordinary-bands')].reduce((sum,e)=>sum+e.getBoundingClientRect().height,0)}));expect(after.total).toBeLessThanOrEqual(Math.floor(after.height/3)+1);
});

test('compact panel with multiple CLI bands reserves a bounded band region t5-regression',async({page,soda})=>{
 test.setTimeout(90000);await page.setViewportSize({width:390,height:650});await login(page,soda);await create(page,soda);
 const panel=await displayCommand(page,soda.directory,'set','bounded-panel','--title','Bounded panel','--text','panel body');await expect.poll(panel).toMatchObject({code:0});
 const top=await displayCommand(page,soda.directory,'set','bounded-top','--kind','band','--edge','top','--size','96','--title','Bounded top','--text','top body');await expect.poll(top).toMatchObject({code:0});
 const bottom=await displayCommand(page,soda.directory,'set','bounded-bottom','--kind','band','--edge','bottom','--size','96','--title','Bounded bottom','--text','bottom body');await expect.poll(bottom).toMatchObject({code:0});
 const layout=activePane(page).locator('.ordinary-layout');await expect(layout).toHaveClass(/ordinary-compact/);
 const measure=()=>layout.evaluate(element=>({height:element.getBoundingClientRect().height,total:[...element.querySelectorAll('.ordinary-bands')].reduce((sum,e)=>sum+e.getBoundingClientRect().height,0)}));
 const before=await measure();expect(before.total).toBeLessThanOrEqual(Math.floor(before.height/3)+1);
 await activePane(page).locator('.display-tray').getByRole('button',{name:'Bounded bottom',exact:true}).click();await expect(surface(page,'Bounded bottom').frameLocator('iframe').getByText('bottom body')).toBeVisible();const after=await measure();expect(after.total).toBeLessThanOrEqual(Math.floor(after.height/3)+1);
});
