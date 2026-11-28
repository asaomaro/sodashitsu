import { mkdtemp, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { expect } from '@playwright/test';
import { activePane, create, frames, input, login, output, status, test } from './harness';
import { imageRows, operationMarker, painted, pixel, program, records, sample, visibleBounds, waitCommit } from './sixel-fixture';

const traces=new WeakMap<object,{direction:string;payload:string}[]>();
test.beforeEach(async({page})=>{const events:{direction:string;payload:string}[]=[];traces.set(page,events);page.on('websocket',ws=>{ws.on('framesent',e=>events.push({direction:'sent',payload:String(e.payload)}));ws.on('framereceived',e=>events.push({direction:'received',payload:String(e.payload)}));});});
test.afterEach(async({page},info)=>{const dir=await mkdtemp(join(process.env.SODA_TEST_SIXEL_LOGDIR!,'local-failure-'));if(info.status!==info.expectedStatus) await page.screenshot({path:join(dir,'screen.png')}).catch(()=>{});await writeFile(join(dir,'dom.html'),await page.content().catch(()=>''));await writeFile(join(dir,'ws.json'),JSON.stringify(traces.get(page)));});

test('real Chafa pixels and text remain owned by the current local run', async ({page,soda})=>{
  test.setTimeout(120000);
  const logdir=await mkdtemp(join(process.env.SODA_TEST_SIXEL_LOGDIR!,'local-'));
  const script=join(soda.directory,'sixel-terminal');await program(script,logdir);
  const wire=frames(page);await login(page,soda);await create(page,soda,script);
  const pane=(await activePane(page).getAttribute('data-pane-id'))!;
  const run=(await status(page,soda,pane)).run_id;
  const tile=activePane(page).locator('.terminal-image-tile');
  await expect.poll(async()=>(await records(logdir,'A')).some(v=>v.event==='ready')).toBe(true);
  const nonce=(await records(logdir,'A')).find(v=>v.event==='ready').nonce as string;await expect(output(page)).toContainText(`READY_A_${nonce}`);
  const marked=async(key:string,prefix:string)=>{const previous=(await records(logdir,'A')).filter(v=>v.event==='input'&&v.bytes?.[0]===key.charCodeAt(0)).length;const start=wire.received.length;
    await input(page).press(key);const marker=await operationMarker(logdir,'A',nonce,key,previous,prefix);await expect(output(page)).toContainText(marker);await waitCommit(wire.received,wire.sent,start,pane,run!,marker,false);return marker;};
  let count=0;const draw=async()=>{const start=wire.received.length;count++;await input(page).click();await input(page).press('p');const marker=`AFTER_A_${nonce}_${count}`;
    await expect(output(page)).toContainText(marker);await waitCommit(wire.received,wire.sent,start,pane,run!,marker,true);await imageRows(tile,logdir,'A',nonce,count);await painted(page,tile.first(),logdir,'A',nonce,count);};
  await draw();
  expect(wire.sent.some(v=>v.method==='pane_subscribe'&&(v.params as any).inline_images===true)).toBe(true);
  await expect.poll(()=>wire.received.some(v=>v.event==='terminal_commit'&&v.run_id===run&&v.graphics)).toBe(true);
  const commit=wire.received.find(v=>v.event==='terminal_commit'&&v.run_id===run&&v.graphics)!;
  await expect.poll(()=>wire.sent.some(v=>v.method==='pane_ack'&&(v.params as any)?.pane_id===pane&&(v.params as any)?.run_id===run&&(v.params as any)?.sequence===commit.sequence)).toBe(true);
  await input(page).press('c');await expect(tile.last()).toHaveCSS('opacity','0.55');
  const box=await visibleBounds(tile.first());
  await page.mouse.move(box.x+1,box.y+box.height/2);await page.mouse.down();await page.mouse.move(box.x+box.width-1,box.y+box.height/2,{steps:4});await page.mouse.up();
  await expect(activePane(page).locator('.xterm-selection div').first()).toBeVisible();
  await input(page).click();await expect(activePane(page).locator('.xterm-selection div')).toHaveCount(0);
  await input(page).press('a');count++;await expect(output(page)).toContainText(`AFTER_A_${nonce}_${count}`);await imageRows(tile,logdir,'A',nonce,count);await marked('n','NORMAL');await imageRows(tile,logdir,'A',nonce,1);
  await page.reload();await imageRows(tile,logdir,'A',nonce,1);await painted(page,tile.first(),logdir,'A',nonce,1);
  await expect.poll(()=>wire.received.some(v=>v.event==='terminal_begin'&&v.run_id===run&&v.base_sequence===null)).toBe(true);
  await marked('s','SCROLL_END');
  for(let i=0;i<30 && !(await output(page).allTextContents()).join('').includes(`DRAW_A_${nonce}_1`);i++) await input(page).press('Shift+PageUp');
  await expect(output(page)).toContainText(`DRAW_A_${nonce}_1`);await imageRows(tile,logdir,'A',nonce,1);await painted(page,tile.first(),logdir,'A',nonce,1);
  const bar=activePane(page).locator('.scrollbar.vertical');const slider=bar.locator('.slider');
  const remaining=async()=>{const a=await bar.boundingBox(),b=await slider.boundingBox();return a&&b?Math.abs(a.y+a.height-b.y-b.height):Infinity;};
  for(let i=0;i<30 && await remaining()>2;i++) await input(page).press('Shift+PageDown');
  await expect.poll(remaining).toBeLessThan(2);await marked('i','LIVE');
  await expect.poll(async()=>(await records(logdir,'A')).filter(v=>v.event==='input'&&v.bytes?.[0]===105).length).toBe(1);
  await draw();const beforeWidth=(await visibleBounds(tile.first())).width;await marked('x','OVERWRITE');
  await expect(output(page)).toContainText('Z');await expect.poll(async()=>(await visibleBounds(tile.first())).width).toBeLessThan(beforeWidth);
  const afterWidth=(await visibleBounds(tile.first())).width;expect(afterWidth).toBeCloseTo(beforeWidth*((await sample(logdir,'A',nonce,count)).cols-1)/(await sample(logdir,'A',nonce,count)).cols,0);await painted(page,tile.first(),logdir,'A',nonce,count);await marked('e','ERASED');await expect(tile).toHaveCount(0);
});

test('unfinished transfer leaves the same run responsive and cancellation allows real Chafa',async({page,soda})=>{
  const logdir=await mkdtemp(join(process.env.SODA_TEST_SIXEL_LOGDIR!,'pending-'));
  const script=join(soda.directory,'sixel-terminal');await program(script,logdir);const wire=frames(page);await login(page,soda);await create(page,soda,script);
  await expect.poll(async()=>(await records(logdir,'A')).some(v=>v.event==='ready')).toBe(true);const nonce=(await records(logdir,'A')).find(v=>v.event==='ready').nonce as string;await expect(output(page)).toContainText(`READY_A_${nonce}`);
  const pane=(await activePane(page).getAttribute('data-pane-id'))!,run=(await status(page,soda,pane)).run_id!;
  const heldStart=wire.received.length;await input(page).press('h');await expect(output(page)).toContainText(`HELD_A_${nonce}_1`);await waitCommit(wire.received,wire.sent,heldStart,pane,run,`HELD_A_${nonce}_1`,false);await expect.poll(async()=>(await records(logdir,'A')).filter(v=>v.event==='held').length).toBe(1);
  await expect(activePane(page).locator('.terminal-image-tile')).toHaveCount(0);
  await input(page).press('g');
  await expect.poll(async()=>(await records(logdir,'A')).some(v=>v.event==='gate_wait')).toBe(true);
  const screenBox=await visibleBounds(activePane(page).locator('.xterm-screen'));
  await page.mouse.move(screenBox.x+4,screenBox.y+8);await page.mouse.down();await page.mouse.move(screenBox.x+80,screenBox.y+8,{steps:4});await page.mouse.up();
  const selection=activePane(page).locator('.xterm-selection div');await expect(selection.first()).toBeVisible();
  const focus=page.getByRole('button',{name:'＋ タブ追加',exact:true});await focus.focus();await expect(focus).toBeFocused();await expect(selection.first()).toBeVisible();
  const beforeGate=wire.received.length;await writeFile(join(logdir,`A-${nonce}.gate`),'go');const gateMarker=`RELEASED_A_${nonce}_1`;
  await expect(output(page)).toContainText(gateMarker);await waitCommit(wire.received,wire.sent,beforeGate,pane,run,gateMarker,true);await expect(focus).toBeFocused();await expect(selection.first()).toBeVisible();
  await input(page).click();await expect(selection).toHaveCount(0);
  await imageRows(activePane(page).locator('.terminal-image-tile'),logdir,'A',nonce,1,true);await painted(page,activePane(page).locator('.terminal-image-tile').first(),logdir,'A',nonce,1,true);
  await input(page).click();const eraseStart=wire.received.length;await input(page).press('e');const erased=await operationMarker(logdir,'A',nonce,'e',0,'ERASED');await expect(output(page)).toContainText(erased);await waitCommit(wire.received,wire.sent,eraseStart,pane,run,erased,false);await input(page).press('u');const cancelStart=wire.received.length;await input(page).press('v');const cancelled=await operationMarker(logdir,'A',nonce,'v',0,'CANCELLED');await expect(output(page)).toContainText(cancelled);await waitCommit(wire.received,wire.sent,cancelStart,pane,run,cancelled,false);
  await input(page).press('h');await expect.poll(async()=>(await records(logdir,'A')).filter(v=>v.event==='held').length).toBe(2);
  await page.waitForTimeout(11000);const beforeRelease=wire.received.length;await input(page).press('f');const released=`RELEASED_A_${nonce}_2`;
  await expect(output(page)).toContainText(released);await waitCommit(wire.received,wire.sent,beforeRelease,pane,run,released,false);await expect(activePane(page).locator('.terminal-image-tile')).toHaveCount(0);
  const beforeDraw=wire.received.length;await input(page).press('p');const marker=`AFTER_A_${nonce}_1`;await expect(output(page)).toContainText(marker);await waitCommit(wire.received,wire.sent,beforeDraw,pane,run,marker,true);const tile=activePane(page).locator('.terminal-image-tile');await imageRows(tile,logdir,'A',nonce,1);await painted(page,tile.first(),logdir,'A',nonce,1);
});



test('Sixel asset budget rejects excess while terminal input continues',async({page,soda})=>{
 const logdir=await mkdtemp(join(process.env.SODA_TEST_SIXEL_LOGDIR!,'budget-'));
 const script=join(soda.directory,'sixel-terminal');await program(script,logdir);
 const wire=frames(page);await login(page,soda);await create(page,soda,script);
 await expect.poll(async()=>(await records(logdir,'A')).some(v=>v.event==='ready')).toBe(true);const nonce=(await records(logdir,'A')).find(v=>v.event==='ready').nonce as string;await expect(output(page)).toContainText(`READY_A_${nonce}`);
 const pane=(await activePane(page).getAttribute('data-pane-id'))!,run=(await status(page,soda,pane)).run_id!;
 const start=wire.received.length;await input(page).press('b');const marker=await operationMarker(logdir,'A',nonce,'b',0,'BUDGET');
 await expect(output(page)).toContainText(marker);await waitCommit(wire.received,wire.sent,start,pane,run,marker,true);
 const tiles=activePane(page).locator('.terminal-image-tile');await expect(tiles).toHaveCount(8);
 await expect.poll(()=>pixel(page,tiles.first()).catch(()=>[])).toEqual([0,102,204,255]);
 await expect.poll(()=>pixel(page,tiles.last()).catch(()=>[])).toEqual([179,102,204,255]);
 const liveStart=wire.received.length;await input(page).press('i');const live=await operationMarker(logdir,'A',nonce,'i',0,'LIVE');await expect(output(page)).toContainText(live);await waitCommit(wire.received,wire.sent,liveStart,pane,run,live,false);
});
