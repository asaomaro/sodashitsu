import { test, expect, type Locator, type Page } from '@playwright/test';
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { binary, input, output, root } from './harness';
import { join } from 'node:path';
import { readFile, writeFile } from 'node:fs/promises';

interface Ready {
  url:string; token:string; machine:string; workspace:string; pane:string;
  otherWorkspace:string; otherPane:string;
  images:{localRGBA:number[]; remoteRGBA:number[]; localMarker:string; remoteMarker:string};
}
interface Wire { path:string; physical:string; sent:Record<string, any>[]; received:Record<string, any>[] }
const tiles = (page:Page) => page.locator('.pane-surface:visible .terminal-image-tile');
async function pixel(page:Page, tile:Locator):Promise<number[]> {
  const bytes = (await tile.screenshot()).toString('base64');
  return page.evaluate(async encoded => {
    const image = await createImageBitmap(new Blob([Uint8Array.from(atob(encoded), c => c.charCodeAt(0))], {type:'image/png'}));
    try { const canvas = document.createElement('canvas'); canvas.width=image.width; canvas.height=image.height;
      const context=canvas.getContext('2d')!; context.drawImage(image,0,0);
      return Array.from(context.getImageData(Math.floor(image.width/2),Math.floor(image.height/2),1,1).data);
    } finally { image.close(); }
  },bytes);
}

test('remote PNG remains owned by its machine, run and actual SSH connection', async ({page}) => {
  test.setTimeout(240_000);
  const child=spawn('/usr/bin/python3',[join(root,'scripts/machine_web_fixture.py'),binary,'--images'],{
    cwd:root,env:{PATH:'/usr/bin:/bin',LANG:'C.UTF-8',SODA_TEST_PYTHONPATH:process.env.SODA_TEST_PYTHONPATH??''},stdio:['pipe','pipe','pipe'],
  });
  const diagnostics:Buffer[]=[]; let diagnosticBytes=0;
  child.stderr.on('data',(chunk:Buffer)=>{const part=chunk.subarray(0,Math.max(0,16384-diagnosticBytes));diagnostics.push(part);diagnosticBytes+=part.length;});
  child.stdin.on('error',()=>{});
  const reader=createInterface({input:child.stdout});
  const queue:Record<string, any>[]=[]; reader.on('line',line=>{try{queue.push(JSON.parse(line));}catch{queue.push({invalid:line});}});
  const exited=new Promise<number|null>(resolve=>{child.once('exit',resolve);child.once('error',()=>resolve(null));});
  let failed=false; const wires:Wire[]=[]; const events:{event:string;payload?:string;[key:string]:unknown}[]=[];
  page.on('pageerror',error=>events.push({event:'pageerror',message:error.message}));
  page.on('websocket',ws=>{events.push({event:'open',url:ws.url()});ws.on('framesent',f=>events.push({event:'sent',payload:String(f.payload)}));ws.on('framereceived',f=>events.push({event:'received',payload:String(f.payload)}));ws.on('close',()=>events.push({event:'close',url:ws.url()}));ws.on('socketerror',error=>events.push({event:'socketerror',error}));});
  try {
    await expect.poll(()=>queue.length,{timeout:40000}).toBeGreaterThan(0);
    const ready=queue.shift() as unknown as Ready;
    expect(ready.images).toBeTruthy();
    const asset=await fetch(ready.url+'/assets/app.js');
    expect(Buffer.from(await asset.arrayBuffer()).equals(await readFile(join(root,'web/dist/assets/app.js')))).toBe(true);
    const command=async (name:string,event:string)=>{
      child.stdin.write(name+'\n');
      await expect.poll(()=>queue.some(item=>item.event===event&&item.status==='succeeded'),{timeout:25000}).toBe(true);
    };
    let holdGraphics=false, held:(()=>void)|undefined;
    await page.routeWebSocket('**/api/v1/machine-channels/**/ws/**', route=>{
      const url=new URL(route.url()), match=url.pathname.match(/^(.*\/ws)\/([^/]+)$/);
      const wire:Wire={path:match?.[1]??url.pathname,physical:match?.[2]??'',sent:[],received:[]}; wires.push(wire);
      const server=route.connectToServer();
      route.onMessage(message=>{try{wire.sent.push(JSON.parse(String(message)));}catch{} server.send(message);});
      server.onMessage(message=>{
        let packet:Record<string, any>|undefined; try{packet=JSON.parse(String(message));}catch{}
        if(packet) wire.received.push(packet);
        if(holdGraphics&&packet?.event==='terminal_commit'&&packet.graphics){holdGraphics=false;held=()=>route.send(message);return;}
        route.send(message);
      });
    });
    const external:string[]=[];
    page.on('request',request=>{const u=new URL(request.url());if((u.protocol==='http:'||u.protocol==='https:')&&u.origin!==new URL(ready.url).origin)external.push(request.url());});
    const remote=async (workspace=ready.workspace)=>{
      await page.locator('[data-machine-picker]').click();
      const dialog=page.getByRole('dialog',{name:'接続先を切り替える'});
      const machines=dialog.getByLabel('接続先',{exact:true}), workspaces=dialog.getByLabel('ワークスペース',{exact:true});
      await expect(machines.locator(`option[value="${ready.machine}"]`)).toBeEnabled({timeout:24000});
      await machines.selectOption(ready.machine);
      await expect(workspaces.locator(`option[value="${workspace}"]`)).toHaveCount(1);
      await workspaces.selectOption(workspace);
      await dialog.getByRole('button',{name:'切り替える',exact:true}).click();
      await expect(page.locator('[data-machine-picker]')).toHaveText(/private native B/);
      await expect(page.locator('.connection')).toHaveText('接続済み');
      await expect(page.locator(`.pane-surface[data-pane-id="${workspace===ready.workspace?ready.pane:ready.otherPane}"]`)).toBeVisible();
    };
    const startIfStopped=async (marker:string)=>{
      const start=page.getByRole('button',{name:'起動',exact:true});
      const state=async()=>{const text=(await output(page).allTextContents()).join('');const buttons=await start.evaluateAll(items=>items.map(item=>!(item as HTMLButtonElement).disabled));return text.includes(marker)?'ready':buttons.includes(true)?'start':'waiting';};
      await expect.poll(state).not.toBe('waiting');
      if(await state()==='start') await start.click();
      await expect(output(page)).toContainText(marker);
    };
    const latestRun=()=>wires.flatMap(w=>w.received).filter(v=>v.event==='terminal_commit'&&v.pane_id===ready.pane).at(-1)?.run_id as string|undefined;
    const press=async (key:string,marker:string)=>{
      await input(page).click();const before=events.length;
      await input(page).press(key);
      const packets=(kind:string)=>events.slice(before).filter(e=>e.event===kind&&e.payload).map(e=>{try{return JSON.parse(e.payload!);}catch{return {};}});
      await expect.poll(()=>packets('received').some(v=>v.event==='terminal_commit'&&v.pane_id===ready.pane)).toBe(true);
      await expect(output(page)).toContainText(marker);
      await expect.poll(()=>packets('received').filter(v=>v.event==='terminal_commit'&&v.pane_id===ready.pane).some(commit=>packets('sent').some(v=>v.method==='pane_ack'&&v.params?.pane_id===ready.pane&&v.params?.run_id===commit.run_id&&v.params?.sequence===commit.sequence))).toBe(true);
    };
    const live=async()=>{
      const track=page.locator('.pane-surface:visible .xterm .scrollbar.vertical');
      const slider=track.locator('.slider');
      await page.locator('.pane-surface:visible .xterm-screen').hover();
      const remaining=async()=>{const t=await track.boundingBox(),s=await slider.boundingBox();return t&&s?Math.abs(t.y+t.height-s.y-s.height):Number.POSITIVE_INFINITY;};
      for(let i=0;i<20 && await remaining()>2;i++) await input(page).press('Shift+PageDown');
      await expect.poll(remaining).toBeLessThan(2);
    };
    const counts=new Map<string,number>();
    const draw=async (marker:string,rgba:number[])=>{
      const count=(counts.get(marker)??0)+1;counts.set(marker,count);const currentMarker=`${marker}_${count}`;
      const previous=events.length;
      await press('p',currentMarker);
      const packets=(kind:string)=>events.slice(previous).filter(e=>e.event===kind&&e.payload).map(e=>{try{return JSON.parse(e.payload!);}catch{return {};}});
      const markerFrame=()=>packets('received').find(v=>v.event==='terminal_rows'&&v.pane_id===ready.pane&&v.rows?.some((row:{text:string})=>row.text.includes(currentMarker)));
      await expect.poll(()=>!!markerFrame()).toBe(true);
      const markerEvent=markerFrame()!;
      const currentCommit=()=>packets('received').find(v=>v.event==='terminal_commit'&&v.pane_id===ready.pane&&v.run_id===markerEvent.run_id&&v.graphics&&BigInt(v.sequence)>=BigInt(markerEvent.sequence));
      await expect.poll(()=>!!currentCommit()).toBe(true);
      const commit=currentCommit()!;
      await expect.poll(()=>packets('sent').some(v=>v.method==='pane_ack'&&v.params?.pane_id===ready.pane&&v.params?.run_id===commit.run_id&&v.params?.sequence===commit.sequence)).toBe(true);
      await live();
      await expect(output(page)).toContainText(currentMarker);
      await expect(tiles(page)).toHaveCount(2);
      await expect.poll(()=>pixel(page,tiles(page).first()).catch(()=>[])).toEqual(rgba);
      const screen=page.locator('.pane-surface:visible .xterm-screen');
      // Wait for the accepted image's scheduled viewport redraw after xterm finishes scrolling.
      await expect.poll(async()=>{const s=await screen.boundingBox(),t=await tiles(page).first().boundingBox();return s&&t?t.y-s.y:0;}).toBeGreaterThan(0);
      const screenBox=(await screen.boundingBox())!,tile=(await tiles(page).first().boundingBox())!;
      // The two-cell PNG begins at column three; infer cell width from its two-column tile.
      expect(Math.abs(tile.x-screenBox.x-tile.width)).toBeLessThan(2);
      expect(Math.abs(tile.y-screenBox.y-tile.height)).toBeLessThan(2);
    };
    await page.goto(ready.url);
    await page.getByLabel('ログイントークン').fill(ready.token);
    await page.getByRole('button',{name:'ログイン',exact:true}).click();
    await expect(page.locator('.connection')).toHaveText('接続済み');
    await startIfStopped('INLINE_A_READY');
    await draw(ready.images.localMarker,ready.images.localRGBA);
    await remote(); await startIfStopped('INLINE_B_READY');
    await draw(ready.images.remoteMarker,ready.images.remoteRGBA);
    let run=latestRun(); expect(run).toBeTruthy();
    expect(wires.some(w=>w.sent.some(v=>v.method==='pane_subscribe'&&v.params?.inline_images===true))).toBe(true);
    expect(wires.some(w=>w.received.some(v=>v.event==='terminal_commit'&&v.run_id===run&&v.graphics))).toBe(true);
    await expect.poll(()=>wires.some(w=>w.sent.some(v=>v.method==='pane_ack'&&v.params?.run_id===run))).toBe(true);
    await page.locator('[data-machine-picker]').click();
    const localPicker=page.getByRole('dialog',{name:'接続先を切り替える'});
    await localPicker.getByLabel('接続先',{exact:true}).selectOption('');
    await localPicker.getByRole('button',{name:'切り替える',exact:true}).click();
    await expect(input(page)).toBeEnabled();
    // A restored viewport may still be reading history; return to live before inspecting new output.
    await live();
    await draw(ready.images.localMarker,ready.images.localRGBA);
    await remote(ready.otherWorkspace); await expect(tiles(page)).toHaveCount(0);
    await remote(); await expect(tiles(page)).toHaveCount(2);
    await expect.poll(()=>pixel(page,tiles(page).first()).catch(()=>[])).toEqual(ready.images.remoteRGBA);
    await press('c',ready.images.remoteMarker);
    const box=(await tiles(page).first().boundingBox())!;
    await page.mouse.move(box.x+1,box.y+box.height/2);await page.mouse.down();await page.mouse.move(box.x+box.width-1,box.y+box.height/2,{steps:4});await page.mouse.up();
    await expect(page.locator('.pane-surface:visible .xterm-selection div').first()).toBeVisible();
    await input(page).click();await expect(page.locator('.pane-surface:visible .xterm-selection div')).toHaveCount(0);
    const originalWidth=(await tiles(page).first().boundingBox())!.width;
    await press('x','Z'); await expect(tiles(page)).toHaveCount(2);
    await expect.poll(async()=>(await tiles(page).first().boundingBox())!.width).toBeLessThan(originalWidth);
    await expect.poll(()=>pixel(page,tiles(page).first()).catch(()=>[])).toEqual(ready.images.remoteRGBA);
    await press('e','ERASED_B');await expect(tiles(page)).toHaveCount(0);
    await draw(ready.images.remoteMarker,ready.images.remoteRGBA);
    await press('a','ALT_B');await expect(tiles(page)).toHaveCount(2);await expect.poll(()=>pixel(page,tiles(page).first()).catch(()=>[])).toEqual(ready.images.remoteRGBA);
    await press('n',ready.images.remoteMarker);await expect(tiles(page)).toHaveCount(2);
    await press('s','SCROLL_END_B');await expect(tiles(page)).toHaveCount(0);
    const bar=page.locator('.pane-surface:visible .xterm .scrollbar.vertical .slider');
    const liveThumb=(await bar.boundingBox())!;
    await page.locator('.pane-surface:visible .xterm-screen').hover();
    await page.mouse.wheel(0,-300);
    await expect.poll(async()=> (await bar.boundingBox())!.y).toBeLessThan(liveThumb.y);
    await input(page).click();
    for(let i=0;i<20 && !(await output(page).allTextContents()).join('').includes(ready.images.remoteMarker);i++) await input(page).press('Shift+PageUp');
    await expect(output(page)).toContainText(ready.images.remoteMarker);await expect(tiles(page)).toHaveCount(2);
    await expect.poll(()=>pixel(page,tiles(page).first()).catch(()=>[])).toEqual(ready.images.remoteRGBA);
    expect((await bar.boundingBox())!.y).toBeLessThan(liveThumb.y);
    for(let i=0;i<20 && !(await output(page).allTextContents()).join('').includes('SCROLL_END_B');i++) await input(page).press('Shift+PageDown');
    await expect(output(page)).toContainText('SCROLL_END_B');
    await live();
    await expect.poll(async()=>Math.abs((await bar.boundingBox())!.y-liveThumb.y)).toBeLessThan(2);
    const priorInputs=wires.flatMap(w=>w.sent).filter(v=>v.method==='pane_input'&&Buffer.from(v.params.data_base64,'base64url').toString()==='i').length;
    await press('i','LIVE_RECEIVED_B');
    await expect.poll(()=>wires.flatMap(w=>w.sent).filter(v=>v.method==='pane_input'&&Buffer.from(v.params.data_base64,'base64url').toString()==='i').length).toBe(priorInputs+1);
    await draw(ready.images.remoteMarker,ready.images.remoteRGBA);
    const previous=wires.at(-1)!.physical;
    await command('disconnect','image-disconnected');
    await expect.poll(()=>wires.some(w=>w.physical!==previous&&w.received.some(v=>v.event==='terminal_commit'&&v.run_id===run)),{timeout:25000}).toBe(true);
    await expect.poll(()=>wires.some(w=>w.physical!==previous&&w.sent.some(v=>v.method==='pane_ack'&&v.params?.run_id===run))).toBe(true);
    await expect(tiles(page)).toHaveCount(2);await expect.poll(()=>pixel(page,tiles(page).first()).catch(()=>[])).toEqual(ready.images.remoteRGBA);
    const reconnectedInputs=wires.flatMap(w=>w.sent).filter(v=>v.method==='pane_input'&&Buffer.from(v.params.data_base64,'base64url').toString()==='i').length;
    await press('i','LIVE_RECEIVED_B');
    await expect.poll(()=>wires.flatMap(w=>w.sent).filter(v=>v.method==='pane_input'&&Buffer.from(v.params.data_base64,'base64url').toString()==='i').length).toBe(reconnectedInputs+1);
    await draw(ready.images.remoteMarker,ready.images.remoteRGBA);
    const beforeReload=wires.flatMap(w=>w.received).length;
    await page.reload();await expect(page.locator('.connection')).toHaveText('接続済み');
    if(!(await page.locator('[data-machine-picker]').textContent())?.includes('private native B')) await remote();
    await expect(tiles(page)).toHaveCount(2);await expect.poll(()=>pixel(page,tiles(page).first()).catch(()=>[])).toEqual(ready.images.remoteRGBA);
    await expect.poll(()=>latestRun()).toBe(run);
    await expect.poll(()=>wires.flatMap(w=>w.received).slice(beforeReload).some(v=>v.event==='terminal_begin'&&v.run_id===run&&v.base_sequence===null)).toBe(true);
    await press('e','ERASED_B');await expect(tiles(page)).toHaveCount(0);
    await press('u','INVALID_CONTINUED_B');await expect(tiles(page)).toHaveCount(0);
    await page.getByRole('button',{name:'停止',exact:true}).click();await page.getByRole('button',{name:'停止する',exact:true}).click();
    await page.getByRole('button',{name:'起動',exact:true}).click();await expect(output(page)).toContainText('INLINE_B_READY');
    await expect.poll(()=>latestRun()).not.toBe(run);run=latestRun();counts.set(ready.images.remoteMarker,0);
    await press('b','BUDGET_CONTINUED_B');await expect(tiles(page)).toHaveCount(8);
    await expect.poll(()=>wires.flatMap(w=>w.received).some(v=>v.event==='terminal_commit'&&v.run_id===run&&v.graphics?.assets?.length===8)).toBe(true);
    await press('i','LIVE_RECEIVED_B');
    await page.getByRole('button',{name:'停止',exact:true}).click();await page.getByRole('button',{name:'停止する',exact:true}).click();
    await page.getByRole('button',{name:'起動',exact:true}).click();await expect(output(page)).toContainText('INLINE_B_READY');
    await expect(tiles(page)).toHaveCount(0);await expect.poll(()=>latestRun()).not.toBe(run);
    counts.set(ready.images.remoteMarker,0);
    await draw(ready.images.remoteMarker,ready.images.remoteRGBA);
    const beforeRestart=latestRun();
    await command('restart-image-peer','image-peer-restarted');
    const returnLocal=page.getByRole('button',{name:'このPCへ戻る',exact:true});
    await expect(returnLocal).toBeVisible({timeout:25000});await returnLocal.click();
    await page.getByRole('dialog',{name:'接続先を切り替える'}).getByRole('button',{name:'切り替える',exact:true}).click();
    await expect(page.locator('.connection')).toHaveText('接続済み');await remote();
    await expect(tiles(page)).toHaveCount(0);await startIfStopped('INLINE_B_READY');
    await expect(tiles(page)).toHaveCount(0);await expect.poll(()=>latestRun()).not.toBe(beforeRestart);
    await press('i','LIVE_RECEIVED_B');
    // Hold an actual commit while a normal button owns focus; forward the original frame promptly.
    holdGraphics=true;await input(page).click();await input(page).press('p');
    await expect.poll(()=>!!held,{timeout:1500}).toBe(true);
    const button=page.locator('[data-machine-picker]');await button.focus();expect(await button.evaluate(e=>document.activeElement===e)).toBe(true);
    held!();held=undefined;
    await expect(tiles(page)).toHaveCount(2);await expect.poll(()=>pixel(page,tiles(page).first()).catch(()=>[])).toEqual(ready.images.remoteRGBA);
    await expect(button).toBeFocused();
    expect(external).toEqual([]);
  } catch(error){failed=true;const dom=await page.evaluate(()=>({text:document.querySelector('.pane-surface[data-active=true] .xterm-accessibility-tree')?.textContent, tiles:[...document.querySelectorAll('.terminal-image-tile')].map(e=>({rect:e.getBoundingClientRect().toJSON(),style:(e as HTMLElement).style.cssText})), rows:[...document.querySelectorAll('.xterm-rows>div')].map(e=>({text:e.textContent,rect:e.getBoundingClientRect().toJSON()})), scrollbar:[...document.querySelectorAll('.scrollbar.vertical,.scrollbar.vertical .slider')].map(e=>({cls:e.className,rect:e.getBoundingClientRect().toJSON()}))})).catch(()=>null);if(process.env.T3_EVENTS_PATH) await writeFile(process.env.T3_EVENTS_PATH+'.dom.json',JSON.stringify(dom));console.error(JSON.stringify({wires:wires.map(w=>({path:w.path,physical:w.physical,sent:w.sent.map(v=>({method:v.method,params:v.params&&{pane_id:v.params.pane_id,run_id:v.params.run_id,sequence:v.params.sequence}})),received:w.received.map(v=>({event:v.event,error:v.error,run_id:v.run_id,sequence:v.sequence,graphics:!!v.graphics}))}))}));throw error;}
  finally {
    if(process.env.T3_EVENTS_PATH) await writeFile(process.env.T3_EVENTS_PATH,JSON.stringify(events));
    child.stdin.write('stop\n'); child.stdin.end();
    const code=await Promise.race([exited,new Promise<null>(resolve=>setTimeout(()=>resolve(null),10000))]);
    if(code===null){child.kill('SIGTERM');await exited;}
    reader.close();
    if(!failed) expect(code,Buffer.concat(diagnostics).toString()).toBe(0);
  }
});
