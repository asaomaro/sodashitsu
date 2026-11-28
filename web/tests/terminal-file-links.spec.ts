import { createHash, randomUUID } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { chmod, mkdir, open, readFile, stat, writeFile } from 'node:fs/promises';
import { join, relative } from 'node:path';
import { pathToFileURL } from 'node:url';
import { expect, type Locator, type Page } from '@playwright/test';
import { activePane, command, create, frames, input, login, output, state, status, test, type Harness } from './harness';

const quote=(s:string)=>"'"+s.replaceAll("'","'\\''")+"'";
async function isolated(soda:Harness){
 await soda.stop();const bin=join(soda.directory,'bin'),log=join(soda.directory,'opener.log');await mkdir(bin);
 await writeFile(join(bin,'xdg-open'),'#!/bin/sh\nprintf "%s\\n" "$1" >> "$SODA_TEST_OPEN_LOG"\n',{mode:0o700});
 const env=Object.fromEntries(Object.entries(process.env).filter((v):v is [string,string]=>v[1]!==undefined));
 env.PATH=bin+':/usr/bin:/bin';env.DISPLAY=':isolated-soda-test';delete env.WAYLAND_DISPLAY;env.SODA_TEST_OPEN_LOG=log;
 await soda.start(env);return log;
}
async function locality(page:Page, mode:'auto'|'local'|'remote'){
 await page.getByRole('button',{name:'表示設定',exact:true}).click();const dialog=page.getByRole('dialog',{name:'表示設定'});
 await dialog.getByLabel('端末のファイルを開く場所').selectOption(mode);await dialog.getByRole('button',{name:'閉じる'}).click();await expect(dialog).not.toBeVisible();
}
async function showLinks(page:Page,scope:Locator=activePane(page)){
 await scope.getByRole('button',{name:'ファイルリンク',exact:true}).click();const dialog=page.getByRole('dialog',{name:'ファイルリンク'});await expect(dialog).toBeVisible();return dialog;
}
async function settleWindow(page:Page,pane:string,width:number){const resized=page.waitForResponse(response=>response.url().includes(`/panes/${pane}/resize`)&&response.status()===200);await page.setViewportSize({width,height:820});await resized;}
async function selectLink(dialog:Locator,label:string){const select=dialog.getByLabel('候補');await expect(select.locator('option',{hasText:label})).toHaveCount(1);await select.selectOption({label});}
async function printPath(page:Page,path:string,marker:string){const suffix=randomUUID(),done='READY_'+suffix;await command(page,`printf '\\033[2J\\033[H%s\\n' ${quote(path)}; printf 'READY_%s\\n' ${quote(suffix)}`,done);await expect(output(page)).toContainText(marker);}
async function hash(path:string){const digest=createHash('sha256');for await(const chunk of createReadStream(path))digest.update(chunk);return digest.digest('hex');}
async function uriDrop(target:Locator,uris:string[],files:{name:string;content:string}[]=[]){return target.evaluate((element,{uris,files})=>{const transfer=new DataTransfer();transfer.setData('text/uri-list',uris.join('\r\n'));for(const file of files)transfer.items.add(new File([file.content],file.name));return ['dragover','drop'].map(type=>!element.dispatchEvent(new DragEvent(type,{dataTransfer:transfer,bubbles:true,cancelable:true})));},{uris,files});}

test('local opener, accessible selection, owned focus and fixed agent window',async({page,context,soda})=>{
 const log=await isolated(soda);const file=join(soda.project,'notes.txt'),dir=join(soda.project,'folder');await writeFile(file,'local contents');await mkdir(dir);
 const wire=frames(page);await login(page,soda);await create(page,soda);await locality(page,'auto');
 await printPath(page,file,'notes.txt');const dialog=await showLinks(page);await selectLink(dialog,file);
 const before=wire.bytes().length;await expect(dialog.getByRole('button',{name:'開く',exact:true})).toBeEnabled();
 await dialog.getByLabel('候補').focus();await page.keyboard.press('Shift+Tab');await expect(dialog.getByRole('button',{name:'閉じる'})).toBeFocused();await page.keyboard.press('Tab');await expect(dialog.getByLabel('候補')).toBeFocused();
 expect(wire.bytes().length).toBe(before);await dialog.getByRole('button',{name:'開く',exact:true}).click();await expect.poll(async()=>await readFile(log,'utf8').catch(()=>'' )).toContain(file+'\n');
 await dialog.getByRole('button',{name:'閉じる'}).click();await expect(dialog).not.toBeVisible();
 await locality(page,'local');await printPath(page,dir,'folder');const folder=await showLinks(page);await selectLink(folder,dir);await folder.getByRole('button',{name:'開く',exact:true}).click();await expect.poll(async()=>await readFile(log,'utf8')).toContain(dir+'\n');await page.keyboard.press('Escape');await expect(folder).not.toBeVisible();
 const pane=(await activePane(page).getAttribute('data-pane-id'))!,workspace=(await state(page,soda)).snapshot.workspaces[0]!.id,run=(await status(page,soda,pane)).run_id!;
 const agent=await context.newPage();await agent.goto(soda.url+'/#soda-native-agent='+workspace+'&pane='+pane+'&run='+run);await expect(agent.locator('.terminal-host')).toHaveAttribute('aria-busy','false');
 await settleWindow(agent,pane,1000);const suffix=randomUUID(),done='READY_'+suffix;const terminal=agent.getByLabel('端末への入力',{exact:true});await terminal.focus();await terminal.pressSequentially(`printf '\\033[2J\\033[H%s\\n' ${quote(dir)}; printf 'READY_%s\\n' ${quote(suffix)}`);await terminal.press('Enter');await expect(agent.locator('.xterm-accessibility-tree')).toContainText(done);await expect(agent.locator('.xterm-accessibility-tree')).toContainText(dir);
 const agentDialog=await showLinks(agent,agent.locator('body'));await selectLink(agentDialog,dir);await expect(agentDialog.getByRole('button',{name:'開く',exact:true})).toBeEnabled();await agent.keyboard.press('Escape');await expect(agentDialog).not.toBeVisible();await agent.close();
 const executable=join(soda.project,'program.sh');await writeFile(executable,'#!/bin/sh\nexit 0\n');await chmod(executable,0o755);await printPath(page,executable,'program.sh');const denied=await showLinks(page);await selectLink(denied,executable);await denied.getByRole('button',{name:'開く',exact:true}).click();await expect(denied.getByRole('status')).toContainText('操作を完了できませんでした');expect(await readFile(log,'utf8')).not.toContain(executable);await denied.getByRole('button',{name:'閉じる'}).click();
});

test('remote setting downloads native files once including empty, HTML and 256 MiB',async({page,soda})=>{
 test.setTimeout(180_000);await isolated(soda);const files=[['empty.txt',0],['page.html',34],['large.bin',256*1024*1024]] as const;
 await writeFile(join(soda.project,'empty.txt'),'');await writeFile(join(soda.project,'page.html'),'<script>window.bad=1</script>');const handle=await open(join(soda.project,'large.bin'),'w');try{await handle.truncate(256*1024*1024);}finally{await handle.close();}
 let downloads=0;page.on('download',()=>{downloads++;});await login(page,soda);await create(page,soda);await locality(page,'remote');
 for(const [index,[name]] of files.entries()){const path=join(soda.project,name);await printPath(page,path,name);const dialog=await showLinks(page);await selectLink(dialog,path);
  const downloaded=page.waitForEvent('download',{timeout:120_000});await dialog.getByRole('button',{name:'ダウンロード',exact:true}).click();const download=await downloaded;
  expect(new URL(download.url()).pathname).toMatch(/\/api\/v1\/terminal-files\/download\/[0-9a-f-]+$/);expect(download.suggestedFilename()).toBe(name);const saved=join(soda.directory,'saved-'+name);await download.saveAs(saved);expect((await stat(saved)).size).toBe((await stat(path)).size);expect(await hash(saved)).toBe(await hash(path));expect(downloads).toBe(index+1);expect(await page.evaluate(()=>('bad' in window))).toBe(false);await dialog.getByRole('button',{name:'閉じる'}).click();
 }
});

test('local URI-only directory pastes the original path without Enter; mismatched contents use a copy',async({page,soda})=>{
 await isolated(soda);const dir=join(soda.project,'original dir');await mkdir(dir);const file=join(soda.project,'source.txt');await writeFile(file,'source');
 const wire=frames(page);await login(page,soda);await create(page,soda,'/bin/cat');await locality(page,'local');await input(page).focus();const baseline=wire.bytes().length;
 expect(await uriDrop(activePane(page).locator('.terminal-host'),[pathToFileURL(dir).href])).toEqual([true,true]);
 await expect.poll(()=>wire.bytes().subarray(baseline).toString()).toBe(quote(dir)+' ');expect(wire.bytes().subarray(baseline).toString()).not.toContain('\r');await expect(output(page)).toContainText(dir);
 const before=wire.bytes().length;const upload=page.waitForResponse(response=>/\/dropped-file$/.test(response.url())&&response.status()===201);
 await uriDrop(activePane(page).locator('.terminal-host'),[pathToFileURL(file).href],[{name:'source.txt',content:'different size'}]);const response=await upload;const copied=(await response.json() as {path:string}).path;
 await expect.poll(()=>wire.bytes().subarray(before).toString()).toBe(quote(copied)+' ');expect(await readFile(copied,'utf8')).toBe('different size');expect(wire.bytes().subarray(before).toString()).not.toContain('\r');
 const one=join(soda.project,'one'),two=join(soda.project,'two');await mkdir(one);await mkdir(two);const a=join(one,'same.txt'),b=join(two,'same.txt');await writeFile(a,'AA');await writeFile(b,'BB');
 const copies:string[]=[];page.on('response',async response=>{if(/\/dropped-file$/.test(response.url())&&response.status()===201)copies.push((await response.json() as {path:string}).path);});
 const previous=wire.bytes().length;await uriDrop(activePane(page).locator('.terminal-host'),[pathToFileURL(a).href,pathToFileURL(b).href],[{name:'same.txt',content:'XX'},{name:'same.txt',content:'YY'}]);
 await expect.poll(()=>copies.length).toBe(2);await expect.poll(()=>wire.bytes().subarray(previous).toString()).toBe(copies.map(value=>quote(value)+' ').join(''));expect(await readFile(copies[0]!,'utf8')).toBe('XX');expect(await readFile(copies[1]!,'utf8')).toBe('YY');expect(wire.bytes().subarray(previous).toString()).not.toContain('\r');
 const outside=page.locator('.app-header');expect(await uriDrop(outside,[pathToFileURL(file).href])).toEqual([false,true]);const http=await uriDrop(outside,['https://example.com/path']);expect(http[1]).toBe(false);await expect(page).toHaveURL(soda.url+'/');
});

test('closing during delayed prepare cancels the original action without opening it',async({page,soda})=>{
 const log=await isolated(soda),file=join(soda.project,'waiting.txt');await writeFile(file,'pending');await login(page,soda);await create(page,soda);await locality(page,'local');await printPath(page,file,'waiting.txt');
 let release!:()=>void,prepared='';const gate=new Promise<void>(resolve=>{release=resolve;});
 await page.route('**/api/v1/terminal-files/prepare',async route=>{const response=await route.fetch();prepared=(await response.json() as {action_id:string}).action_id;await gate;await route.fulfill({response}).catch(()=>{});});
 const dialog=await showLinks(page);await selectLink(dialog,file);const cancelled=page.waitForRequest(request=>request.url().endsWith('/api/v1/terminal-files/cancel')&&request.postDataJSON().action_id===prepared);
 try {await dialog.getByRole('button',{name:'開く',exact:true}).click();await expect.poll(()=>prepared).not.toBe('');await expect(dialog.getByRole('button',{name:'取り消す'})).toBeVisible();await dialog.getByRole('button',{name:'取り消す'}).click();await expect(dialog).not.toBeVisible();} finally {release();}
 await cancelled;expect(await readFile(log,'utf8').catch(()=>'' )).toBe('');await expect(input(page)).not.toBeFocused();
});

test('visible relative, diff, positioned, OSC 8 and wide wrapped paths resolve without treating an HTTP URL as a file',async({page,soda})=>{
 await isolated(soda);await writeFile(join(soda.project,'notes.txt'),'contents');await writeFile(join(soda.project,'幅広.txt'),'wide');await writeFile(join(soda.project,'123'),'numeric');
 await login(page,soda);await create(page,soda);await locality(page,'remote');
 const uri=pathToFileURL(join(soda.project,'notes.txt')).href, homeRelative='~/'+relative(process.env.HOME!,join(soda.project,'notes.txt'));
 const script=`printf '\\033[2J\\033[H'; printf '%s\\n' './notes.txt:4:2' './123' 'a/notes.txt' ${quote(homeRelative)} 'https://example.com/not-a-file.txt'; printf '\\033]8;;%s\\033\\\\%s\\033]8;;\\033\\\\\\n' ${quote(uri)} 'OSC_LINK'; printf '%200s%s\\n' '' './幅広.txt'; printf 'READY_%s\\n' DONE`;
 await writeFile(join(soda.project,'emit-fixture.sh'),script+'\n');await command(page,'sh ./emit-fixture.sh','READY_DONE');await expect(output(page)).toContainText('./notes.txt:4:2');await expect(output(page)).toContainText('幅広.txt');const dialog=await showLinks(page);const select=dialog.getByLabel('候補');
 await expect(select.locator('option',{hasText:'./notes.txt:4:2'})).toHaveCount(1);await expect(select.locator('option',{hasText:'./123'})).toHaveCount(1);await expect(select.locator('option',{hasText:'a/notes.txt'})).toHaveCount(1);await expect(select.locator('option',{hasText:homeRelative})).toHaveCount(1);await expect(select.locator('option',{hasText:'OSC_LINK'})).toHaveCount(1);await expect(select.locator('option',{hasText:'./幅広.txt'})).toHaveCount(1);await expect(select.locator('option',{hasText:'https://example.com'})).toHaveCount(0);
 await dialog.getByRole('button',{name:'閉じる'}).click();
});

test('ordinary terminal selection stays local, modified file click confirms, and HTTP OSC 8 opens a browser page',async({page,context,soda})=>{
 const log=await isolated(soda),file=join(soda.project,'click.txt');await writeFile(file,'click');const wire=frames(page);await login(page,soda);await create(page,soda);await locality(page,'local');
 const url=soda.url+'/owned-link';await context.route('**/owned-link',route=>route.fulfill({status:200,contentType:'text/html',body:'<title>Owned link</title>'}));
 const script=`printf '\\033[2J\\033[H'; printf '%s\\n' ${quote(file)}; printf '\\033]8;;%s\\033\\\\%s\\033]8;;\\033\\\\\\n' ${quote(url)} 'WEB_LINK'; printf 'READY_%s\\n' CLICK`;
 await writeFile(join(soda.project,'click-fixture.sh'),script+'\n');await command(page,'sh ./click-fixture.sh','READY_CLICK');await expect(output(page)).toContainText(file);await expect(output(page)).toContainText('WEB_LINK');
 async function position(value:string){
  const row=page.locator('.xterm-rows > div').filter({hasText:value}).first();await expect(row).toBeVisible();return row.evaluate((element,value)=>{
   const walker=document.createTreeWalker(element,NodeFilter.SHOW_TEXT);while(walker.nextNode()){const node=walker.currentNode as Text;const index=node.data.indexOf(value);if(index<0)continue;const range=document.createRange();range.setStart(node,index);range.setEnd(node,index+value.length);const rect=range.getBoundingClientRect();return {x:rect.x,y:rect.y,width:rect.width,height:rect.height};}throw new Error('terminal text not found');
  },value);
 }
 const point=await position(file),before=wire.bytes().length;let downloads=0;page.on('download',()=>downloads++);const resolve=page.waitForResponse(response=>response.url().endsWith('/terminal-files/resolve'));
 await page.mouse.move(point.x+2,point.y+point.height/2);await page.mouse.down();await page.mouse.move(point.x+point.width-2,point.y+point.height/2,{steps:5});await page.mouse.up();
 await expect(activePane(page).locator('.xterm-selection div').first()).toBeVisible();expect(downloads).toBe(0);expect(await readFile(log,'utf8').catch(()=>'' )).toBe('');
 await resolve;await page.mouse.move(point.x+point.width/2,point.y+point.height/2);
 await page.keyboard.down('Control');await page.mouse.click(point.x+point.width/2,point.y+point.height/2);await page.keyboard.up('Control');
 const dialog=page.getByRole('dialog',{name:'ファイルリンク'});await expect(dialog).toBeVisible();await selectLink(dialog,file);expect(wire.bytes().length).toBe(before);expect(await readFile(log,'utf8').catch(()=>'' )).toBe('');
 await dialog.getByRole('button',{name:'開く',exact:true}).click();await expect.poll(async()=>await readFile(log,'utf8').catch(()=>'' )).toContain(file+'\n');await dialog.getByRole('button',{name:'閉じる'}).click();
 const web=await position('WEB_LINK');const popup=page.waitForEvent('popup');await page.mouse.move(web.x+web.width/2,web.y+web.height/2);await page.keyboard.down('Control');await page.mouse.click(web.x+web.width/2,web.y+web.height/2);await page.keyboard.up('Control');const opened=await popup;await expect(opened).toHaveURL(url);await expect(opened).toHaveTitle('Owned link');await opened.close();expect(downloads).toBe(0);
});

test('a new painted terminal frame invalidates a held prepare and cancels its old action',async({page,context,soda})=>{
 const log=await isolated(soda),file=join(soda.project,'paint.txt');await writeFile(file,'pending');await login(page,soda);await create(page,soda);await locality(page,'local');await printPath(page,file,'paint.txt');
 const pane=(await activePane(page).getAttribute('data-pane-id'))!,workspace=(await state(page,soda)).snapshot.workspaces[0]!.id,run=(await status(page,soda,pane)).run_id!;
 const agent=await context.newPage();await agent.goto(soda.url+'/#soda-native-agent='+workspace+'&pane='+pane+'&run='+run);await expect(agent.locator('.terminal-host')).toHaveAttribute('aria-busy','false');
 let release!:()=>void,prepared='';const gate=new Promise<void>(resolve=>{release=resolve;});await page.route('**/api/v1/terminal-files/prepare',async route=>{const response=await route.fetch();prepared=(await response.json() as {action_id:string}).action_id;await gate;await route.fulfill({response}).catch(()=>{});});
 await page.bringToFront();await settleWindow(page,pane,1100);await printPath(page,file,'paint.txt');const dialog=await showLinks(page);await selectLink(dialog,file);const cancelled=page.waitForRequest(request=>request.url().endsWith('/api/v1/terminal-files/cancel')&&request.postDataJSON().action_id===prepared);
 try{await dialog.getByRole('button',{name:'開く',exact:true}).click();await expect.poll(()=>prepared).not.toBe('');await agent.bringToFront();const terminal=agent.getByLabel('端末への入力',{exact:true});await terminal.focus();await terminal.pressSequentially("printf 'CHANGED_%s\\n' FRAME");await terminal.press('Enter');await expect(agent.locator('.xterm-accessibility-tree')).toContainText('CHANGED_FRAME');await expect(dialog).not.toBeVisible();}finally{release();}
 await cancelled;expect(await readFile(log,'utf8').catch(()=>'' )).toBe('');await expect(agent.getByLabel('端末への入力',{exact:true})).toBeFocused();await agent.close();
});

test('unreadable files are excluded while readable files outside the project can be opened',async({page,soda})=>{
 const log=await isolated(soda),denied=join(soda.directory,'private.txt'),deniedDir=join(soda.directory,'private-dir'),allowed=join(soda.directory,'outside.txt');await writeFile(denied,'private');await chmod(denied,0);await mkdir(deniedDir);await chmod(deniedDir,0);await writeFile(allowed,'outside');
 await login(page,soda);await create(page,soda);await locality(page,'local');
 const script=`printf '\\033[2J\\033[H'; printf '%s\\n' ${quote(denied)} ${quote(deniedDir)} ${quote(allowed)}; printf 'READY_%s\\n' PERMISSIONS`;
 await writeFile(join(soda.project,'permissions-fixture.sh'),script+'\n');await command(page,'sh ./permissions-fixture.sh','READY_PERMISSIONS');await expect(output(page)).toContainText(denied);await expect(output(page)).toContainText(allowed);
 let actions=0;page.on('request',request=>{if(/\/terminal-files\/(prepare|open|download)(?:\/|$)/.test(new URL(request.url()).pathname))actions++;});let downloads=0;page.on('download',()=>downloads++);
 const dialog=await showLinks(page),select=dialog.getByLabel('候補');await expect(select.locator('option',{hasText:allowed})).toHaveCount(1);await expect(select.locator('option',{hasText:denied})).toHaveCount(0);await expect(select.locator('option',{hasText:deniedDir})).toHaveCount(0);expect(actions).toBe(0);expect(downloads).toBe(0);expect(await readFile(log,'utf8').catch(()=>'' )).toBe('');
 await selectLink(dialog,allowed);await dialog.getByRole('button',{name:'開く',exact:true}).click();await expect.poll(async()=>await readFile(log,'utf8').catch(()=>'' )).toBe(allowed+'\n');expect(downloads).toBe(0);await dialog.getByRole('button',{name:'閉じる'}).click();
 const wire=frames(page),before=wire.bytes().length;await uriDrop(activePane(page).locator('.terminal-host'),[pathToFileURL(deniedDir).href]);await expect(page.getByRole('alert').locator('span').getByText('保存先を確認できなかったため、端末に貼り付けられませんでした。')).toBeVisible();expect(wire.bytes().length).toBe(before);
});
