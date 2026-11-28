import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { open, readFile, stat, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { expect, test, type Page } from '@playwright/test';
import { binary, input, output, root } from './harness';

interface Fixture { url:string; token:string; machine:string; workspace:string; aPane:string; bPane:string; aDirectory:string; bDirectory:string }
async function digest(path:string): Promise<string> {
  const hash=createHash('sha256'); for await (const chunk of createReadStream(path)) hash.update(chunk); return hash.digest('hex');
}
async function launch() {
  const child=spawn('/usr/bin/python3',[join(root,'scripts/machine_question_fixture.py'),binary],{
    cwd:root, env:{PATH:'/usr/bin:/bin',LANG:'C.UTF-8',SODA_TEST_PYTHONPATH:process.env.SODA_TEST_PYTHONPATH??'',SODA_TEST_TCP_NODELAY:process.env.SODA_TEST_TCP_NODELAY??'',SODA_TEST_FILE_LINK_OBSERVE:'1'},stdio:['pipe','pipe','pipe'],
  });
  child.stdin.on('error',()=>{}); let diagnostics=''; child.stderr.on('data',chunk=>{diagnostics=(diagnostics+String(chunk)).slice(-8192);});
  const lines=createInterface({input:child.stdout});
  const exited=new Promise<number|null>(resolve=>{child.once('exit',resolve);child.once('error',()=>resolve(null));});
  const fixture=await new Promise<Fixture>((resolve,reject)=>{
    const timer=setTimeout(()=>reject(new Error('isolated SSH fixture did not start')),30000);
    lines.once('line',line=>{clearTimeout(timer);try{resolve(JSON.parse(line) as Fixture);}catch{reject(new Error('invalid fixture readiness'));}});
    void exited.then(()=>{clearTimeout(timer);reject(new Error('SSH fixture exited before readiness'));});
  });
  return {fixture,child,diagnostics:()=>diagnostics,async stop(){lines.close();child.stdin.end(JSON.stringify({action:'stop'})+'\n');const timer=setTimeout(()=>child.kill('SIGTERM'),12000);try{return await exited;}finally{clearTimeout(timer);}}};
}
const browserEvents = new WeakMap<Page,string[]>();
async function downloadOpenCount(f:Fixture):Promise<number> { return Number(await readFile(join(f.bDirectory,'terminal-file-download-opens'),'utf8')); }
async function selectRemote(page:Page,f:Fixture) {
  const events:string[]=[];browserEvents.set(page,events);

  page.on('websocket',ws=>{events.push(`socket ${new URL(ws.url()).pathname}`);ws.on('close',()=>events.push('socket closed'));ws.on('socketerror',()=>events.push('socket error'));});
  page.on('response',response=>{const path=new URL(response.url()).pathname;if(path.includes('terminal-files')||path.includes('machine-channels'))events.push(`response ${response.status()} ${path.replace(/[0-9a-f-]{36}/g,':id')}`);});
  await page.goto(f.url); await page.getByLabel('ログイントークン').fill(f.token);
  await page.getByRole('button',{name:'ログイン',exact:true}).click();
  await expect(page.locator(`.pane-surface[data-pane-id="${f.aPane}"]`)).toBeVisible();
  const picker=page.getByRole('dialog',{name:'接続先を切り替える'});
  await page.locator('[data-machine-picker]').click();
  const machines=picker.getByLabel('接続先',{exact:true}), workspaces=picker.getByLabel('ワークスペース',{exact:true});
  await expect(machines.locator('option',{hasText:'private native B'})).toBeEnabled();
  await machines.selectOption(f.machine); await expect(workspaces.locator(`option[value="${f.workspace}"]`)).toHaveCount(1);
  await workspaces.selectOption(f.workspace); await picker.getByRole('button',{name:'切り替える',exact:true}).click();
  await expect(page.locator(`.pane-surface[data-pane-id="${f.bPane}"]`)).toBeVisible();
  await expect(input(page)).toBeEnabled(); await expect(output(page)).toContainText('$'); await input(page).focus(); await expect(input(page)).toBeFocused();
}
async function showFiles(page:Page) {
  await input(page).pressSequentially("stty -echo; printf '%s\\n' './same.txt' './only-b.txt'; printf 'SSH_%s\\n' FILES_READY; cat",{delay:8});
  await input(page).press('Enter'); await expect(output(page)).toContainText('SSH_FILES_READY');
}
async function openLinks(page:Page) {
  await page.locator('.pane-surface[data-active=true]').getByRole('button',{name:'ファイルリンク',exact:true}).click();
  const dialog=page.getByRole('dialog',{name:'ファイルリンク'}); await expect(dialog).toBeVisible();
  await expect(dialog.getByLabel('候補').locator('option')).not.toHaveCount(0);
  return dialog;
}

test('SSH link downloads the selected B file through the pinned channel, and drops copy into the B FIFO',async({page})=>{
  test.setTimeout(100000); const owned=await launch(); const f=owned.fixture; let failed=false;
  try {
    const remote=Buffer.from('B content distinctly different');
    await writeFile(join(f.aDirectory,'same.txt'),'A content'); await writeFile(join(f.bDirectory,'same.txt'),remote);
    await writeFile(join(f.bDirectory,'only-b.txt'),'B only');
    const asset=await fetch(f.url+'/assets/app.js'); expect(Buffer.from(await asset.arrayBuffer()).equals(await readFile(join(root,'web/dist/assets/app.js')))).toBe(true);
    const paths:string[]=[], wsInput:string[]=[], prepares:{scope:string;physical:string|undefined}[]=[];
    page.on('request',request=>{const url=new URL(request.url());if(url.pathname.includes('terminal-files')||url.pathname.includes('terminal-file-download'))paths.push(url.pathname);
      if(url.pathname.endsWith('/terminal-files/prepare')) prepares.push({scope:url.pathname.split('/')[4]!,physical:request.headers()['soda-machine-connection-id']});
    });
    page.on('websocket',ws=>ws.on('framesent',event=>{try{const packet=JSON.parse(String(event.payload));if(packet.method==='pane_input')wsInput.push(Buffer.from(packet.params.data_base64,'base64url').toString());}catch{/* unrelated frames */}}));
    await selectRemote(page,f); await showFiles(page);
    const dialog=await openLinks(page); await dialog.getByLabel('候補').selectOption({label:'./same.txt'});
    const pending=page.waitForEvent('download'); await dialog.getByRole('button',{name:'ダウンロード',exact:true}).click();
    const download=await pending; expect(download.suggestedFilename()).toBe('same.txt');
    const saved=await download.path(); expect(saved).not.toBeNull();
    expect((await stat(saved!)).size).toBe(remote.length);
    expect(await digest(saved!)).toBe(createHash('sha256').update(remote).digest('hex'));
    const get=new URL(download.url()).pathname; expect(get).toMatch(/^\/api\/v1\/machine-channels\/[0-9a-f-]{36}\/terminal-file-download\/[0-9a-f-]{36}\/[0-9a-f-]{36}$/);
    expect(prepares).toHaveLength(1);const segments=get.split('/');
    expect(segments[4]).toBe(prepares[0]!.scope);expect(segments[6]).toBe(prepares[0]!.physical);
    await expect.poll(()=>downloadOpenCount(f)).toBe(1);
    expect(paths.some(path=>/terminal-files\/(open|info)$/.test(path))).toBe(false);
    await dialog.getByRole('button',{name:'閉じる',exact:true}).click();
    const only=await openLinks(page);await only.getByLabel('候補').selectOption({label:'./only-b.txt'});
    const onlyPending=page.waitForEvent('download');await only.getByRole('button',{name:'ダウンロード',exact:true}).click();
    const onlyDownload=await onlyPending;expect(onlyDownload.suggestedFilename()).toBe('only-b.txt');
    await expect.poll(()=>downloadOpenCount(f)).toBe(2);
    const onlyPath=await onlyDownload.path();expect(onlyPath).not.toBeNull();expect((await stat(onlyPath!)).size).toBe(6);
    expect(await digest(onlyPath!)).toBe(createHash('sha256').update('B only').digest('hex'));
    await only.getByRole('button',{name:'閉じる',exact:true}).click();await input(page).focus();
    const before=wsInput.length;
    await page.locator('.pane-surface[data-active=true] .terminal-host').evaluate((el,uri)=>{
      const data=new DataTransfer(); data.items.add(new File(['drop payload'],'same.txt')); data.setData('text/uri-list',uri);
      el.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
    },'file://'+join(f.bDirectory,'same.txt'));
    await input(page).pressSequentially('AFTER');
    await expect.poll(()=>wsInput.slice(before).join('')).toMatch(/dropped-files\/soda-drop-.*same\.txt' AFTER$/);
    expect(wsInput.slice(before).join('')).not.toContain('\r');
    const pasted=wsInput.slice(before).join(''); expect(pasted).not.toContain(f.bDirectory+'/same.txt');
    expect(await readFile(pasted.match(/'([^']+\/same\.txt)'/)![1]!, 'utf8')).toBe('drop payload');
    const after=wsInput.length, count=paths.length;
    const prevented=await page.locator('.pane-surface[data-active=true] .terminal-host').evaluate((el,uri)=>{
      const data=new DataTransfer();data.setData('text/uri-list',uri);
      return !el.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
    },'file://'+join(f.bDirectory,'same.txt'));
    expect(prevented).toBe(true);
    await expect(page.getByRole('alert')).toBeVisible();
    expect(wsInput.slice(after)).toEqual([]);
    expect(paths.slice(count).filter(path=>path.endsWith('/terminal-files/resolve'))).toEqual([]);
  } catch(error) {failed=true;test.info().annotations.push({type:'isolated SSH fixture',description:owned.diagnostics()+'\n'+(browserEvents.get(page)??[]).join('\n')});throw error;}
  finally {const exit=await owned.stop();if(!failed)expect(exit).toBe(0);}
});

test('a withdrawn SSH capability is explained without terminal-file RPC or download',async({page})=>{
  test.setTimeout(100000); const owned=await launch(); const f=owned.fixture;let failed=false;
  try {
    await writeFile(join(f.bDirectory,'same.txt'),'remote');
    const requests:string[]=[];
    page.on('request',request=>{const path=new URL(request.url()).pathname;if(path.includes('terminal-files')||path.includes('terminal-file-download'))requests.push(path);});
    await page.route('**/api/v1/machines/open',async route=>{
      const response=await route.fetch();const body=await response.json() as {capabilities:string[]};
      body.capabilities=body.capabilities.filter(item=>item!=='terminal-file-download-v1');
      await route.fulfill({response,json:body});
    });
    await selectRemote(page,f);await showFiles(page);
    await page.locator('.pane-surface[data-active=true]').getByRole('button',{name:'ファイルリンク',exact:true}).click();
    const dialog=page.getByRole('dialog',{name:'ファイルリンク'});await expect(dialog).toBeVisible();
    await expect(dialog.getByRole('status')).toContainText('対応していません');
    await expect(dialog.getByRole('button',{name:'ダウンロード',exact:true})).toBeDisabled();
    expect(requests).toEqual([]);expect(await downloadOpenCount(f)).toBe(0);
    await dialog.getByRole('button',{name:'閉じる',exact:true}).click();
  }catch(error){failed=true;test.info().annotations.push({type:'isolated SSH fixture',description:owned.diagnostics()+'\n'+(browserEvents.get(page)??[]).join('\n')});throw error;}
  finally{const exit=await owned.stop();if(!failed)expect(exit).toBe(0);}
});

test('a late SSH prepare cannot download after switching away from its original terminal',async({page})=>{
  test.setTimeout(100000);const owned=await launch();const f=owned.fixture;let failed=false;
  try {
    await writeFile(join(f.bDirectory,'same.txt'),'remote');
    const requests:string[]=[];let reached!:()=>void,release!:()=>void;
    const entered=new Promise<void>(resolve=>{reached=resolve;});
    const held=new Promise<void>(resolve=>{release=resolve;});
    page.on('request',request=>{const path=new URL(request.url()).pathname;if(path.includes('terminal-files')||path.includes('terminal-file-download'))requests.push(path);});
    await page.route('**/api/v1/terminal-files/prepare',async route=>{const response=await route.fetch();reached();await held;await route.fulfill({response});});
    await selectRemote(page,f);await showFiles(page);const dialog=await openLinks(page);
    await dialog.getByLabel('候補').selectOption({label:'./same.txt'});
    await dialog.getByRole('button',{name:'ダウンロード',exact:true}).click();await entered;
    await dialog.getByRole('button',{name:'取り消す',exact:true}).click();await expect(dialog).not.toBeVisible();
    const picker=page.getByRole('dialog',{name:'接続先を切り替える'});await page.locator('[data-machine-picker]').click();
    await picker.getByLabel('接続先',{exact:true}).selectOption({label:'このPC'});
    await picker.getByRole('button',{name:'切り替える',exact:true}).click();
    await expect(page.locator(`.pane-surface[data-pane-id="${f.aPane}"]`)).toBeVisible();
    await expect(input(page)).toBeEnabled();await expect(output(page)).toContainText('$');
    release();await input(page).focus();await expect(input(page)).toBeFocused();await input(page).pressSequentially("printf 'LOCAL_%s\\n' OK",{delay:8});await input(page).press('Enter');
    await expect(output(page)).toContainText('LOCAL_OK');
    expect(requests.filter(path=>path.endsWith('/terminal-files/prepare'))).toHaveLength(1);
    expect(await downloadOpenCount(f)).toBe(0);
    await expect(dialog).not.toBeVisible();
  }catch(error){failed=true;test.info().annotations.push({type:'isolated SSH fixture',description:owned.diagnostics()+'\n'+(browserEvents.get(page)??[]).join('\n')});throw error;}
  finally{const exit=await owned.stop();if(!failed)expect(exit).toBe(0);}
});

test('old SSH prepare cannot follow a rotated physical connection',async({page})=>{
  test.setTimeout(100000);const owned=await launch();const f=owned.fixture;let failed=false,release=()=>{};
  try {
    await writeFile(join(f.bDirectory,'same.txt'),'remote');
    const requests:string[]=[], sockets:string[]=[], acknowledged:string[]=[];let reached!:()=>void;
    const entered=new Promise<void>(resolve=>{reached=resolve;});const held=new Promise<void>(resolve=>{release=resolve;});
    page.on('request',request=>{const path=new URL(request.url()).pathname;if(path.includes('terminal-files')||path.includes('terminal-file-download'))requests.push(path);});
    page.on('websocket',socket=>{const path=new URL(socket.url()).pathname;if(path.includes('/machine-channels/')) { sockets.push(path); socket.on('framesent',frame=>{try{if(JSON.parse(String(frame.payload)).method==='pane_ack')acknowledged.push(path);}catch{/* non-JSON frame */}}); }});
    await page.route('**/api/v1/terminal-files/prepare',async route=>{const response=await route.fetch();reached();await held;try{await route.fulfill({response});}catch{/* original binding may already be closed */}});
    await selectRemote(page,f);await showFiles(page);const dialog=await openLinks(page);
    await dialog.getByLabel('候補').selectOption({label:'./same.txt'});
    await dialog.getByRole('button',{name:'ダウンロード',exact:true}).click();await entered;
    expect(sockets.length).toBeGreaterThan(0);const original=sockets.at(-1)!;
    owned.child.stdin.write(JSON.stringify({action:'disconnect'})+'\n');
    await expect.poll(()=>sockets.some(path=>path!==original),{timeout:25000}).toBe(true);
    await expect.poll(()=>acknowledged.some(path=>path!==original),{timeout:25000}).toBe(true);
    await expect(page.locator(`.pane-surface[data-pane-id="${f.bPane}"]`)).toBeVisible();
    await expect(input(page)).toBeEnabled();
    release();await expect(dialog).not.toBeVisible();
    await input(page).focus();await expect(input(page)).toBeFocused();await input(page).pressSequentially('REBOUND_OK',{delay:8});await input(page).press('Enter');
    await expect(output(page)).toContainText('REBOUND_OK');
    expect(requests.filter(path=>path.endsWith('/terminal-files/prepare'))).toHaveLength(1);
    expect(await downloadOpenCount(f)).toBe(0);
  }catch(error){failed=true;test.info().annotations.push({type:'isolated SSH fixture',description:owned.diagnostics()+'\n'+(browserEvents.get(page)??[]).join('\n')});throw error;}
  finally{release();const exit=await owned.stop();if(!failed)expect(exit).toBe(0);}
});

test('session revocation during SSH prepare cannot start a late download',async({page})=>{
  test.setTimeout(100000);const owned=await launch();const f=owned.fixture;let failed=false,release=()=>{};
  try {
    await writeFile(join(f.bDirectory,'same.txt'),'remote');
    const requests:string[]=[];let reached!:()=>void;
    const entered=new Promise<void>(resolve=>{reached=resolve;});const held=new Promise<void>(resolve=>{release=resolve;});
    page.on('request',request=>{const path=new URL(request.url()).pathname;if(path.includes('terminal-files')||path.includes('terminal-file-download'))requests.push(path);});
    await page.route('**/api/v1/terminal-files/prepare',async route=>{const response=await route.fetch();reached();await held;try{await route.fulfill({response});}catch{/* session was revoked */}});
    await selectRemote(page,f);await showFiles(page);const dialog=await openLinks(page);
    await dialog.getByLabel('候補').selectOption({label:'./same.txt'});
    await dialog.getByRole('button',{name:'ダウンロード',exact:true}).click();await entered;
    const status=await page.evaluate(async()=> (await fetch('/api/v1/logout',{method:'POST',credentials:'same-origin'})).status);
    expect(status).toBe(200);await expect(page.locator('.connection')).not.toHaveText('接続済み');release();
    await expect(dialog).not.toBeVisible();
    expect(requests.filter(path=>path.endsWith('/terminal-files/prepare'))).toHaveLength(1);
    expect(await downloadOpenCount(f)).toBe(0);
  }catch(error){failed=true;test.info().annotations.push({type:'isolated SSH fixture',description:owned.diagnostics()+'\n'+(browserEvents.get(page)??[]).join('\n')});throw error;}
  finally{release();const exit=await owned.stop();if(!failed)expect(exit).toBe(0);}
});

test('a streaming SSH download rejects different owners before the original UI cancels it',async({page})=>{
  test.setTimeout(100000);const owned=await launch();const f=owned.fixture;let failed=false;
  try {
    const file=await open(join(f.bDirectory,'slow.bin'),'w');try{await file.truncate(64*1024*1024);}finally{await file.close();}
    await selectRemote(page,f);
    await input(page).pressSequentially("stty -echo; printf '%s\\n' './slow.bin'; printf 'SLOW_%s\\n' READY; cat",{delay:8});
    await input(page).press('Enter');await expect(output(page)).toContainText('SLOW_READY');
    const dialog=await openLinks(page);await dialog.getByLabel('候補').selectOption({label:'./slow.bin'});
    const cdp=await page.context().newCDPSession(page);await cdp.send('Network.enable');
    await cdp.send('Network.emulateNetworkConditions',{offline:false,latency:0,downloadThroughput:256*1024,uploadThroughput:-1});
    const prepare=page.waitForRequest(request=>new URL(request.url()).pathname.endsWith('/terminal-files/prepare'));
    const pending=page.waitForEvent('download');await dialog.getByRole('button',{name:'ダウンロード',exact:true}).click();
    const request=await prepare, captured=request.postDataJSON() as {target:{workspace_id:string;pane_id:string;run_id:string}};
    const headers=await request.allHeaders();const download=await pending;
    const segments=new URL(download.url()).pathname.split('/');const scope=segments[4]!, physical=segments[6]!, action=segments[7]!;
    const requestCancel=async(target:typeof captured.target,ws:string)=>page.evaluate(async({scope,physical,action,target,ws})=>{
      const response=await fetch(`/api/v1/machine-channels/${scope}/api/v1/terminal-files/cancel`,{method:'POST',credentials:'same-origin',headers:{'content-type':'application/json','soda-machine-connection-id':physical,'soda-connection-id':ws},body:JSON.stringify({target,action_id:action})});
      return {status:response.status,body:await response.json()};
    },{scope,physical,action,target,ws});
    const wrong=await requestCancel({...captured.target,pane_id:crypto.randomUUID()},headers['soda-connection-id']!);expect(wrong.status).toBe(409);
    const other=await requestCancel(captured.target,crypto.randomUUID());expect(other.status).toBe(409);
    const cancel=page.waitForResponse(response=>new URL(response.url()).pathname.endsWith('/terminal-files/cancel')&&response.request().postData()?.includes(action)===true);
    await expect(dialog.getByRole('button',{name:'閉じる',exact:true})).toBeEnabled();
    await dialog.getByRole('button',{name:'閉じる',exact:true}).click();
    const cancelled=await cancel;expect(cancelled.status()).toBe(200);
    const result=await cancelled.json() as {transport:{state:string}|null};expect(result.transport?.state).toBe('interrupted');
    expect(await download.failure()).not.toBeNull();
    await cdp.send('Network.emulateNetworkConditions',{offline:false,latency:0,downloadThroughput:-1,uploadThroughput:-1});
  }catch(error){failed=true;test.info().annotations.push({type:'isolated SSH fixture',description:owned.diagnostics()+'\n'+(browserEvents.get(page)??[]).join('\n')});throw error;}
  finally{const exit=await owned.stop();if(!failed)expect(exit).toBe(0);}
});
