import { mkdtemp, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { expect } from '@playwright/test';
import { activePane, create, frames, input, login, output, status, test } from './harness';
import { painted, pixel, program, records, waitCommit } from './kitty-fixture';

const traces=new WeakMap<object,{direction:string;payload:string}[]>();
test.beforeEach(async({page})=>{const events:{direction:string;payload:string}[]=[];traces.set(page,events);page.on('websocket',ws=>{ws.on('framesent',e=>events.push({direction:'sent',payload:String(e.payload)}));ws.on('framereceived',e=>events.push({direction:'received',payload:String(e.payload)}));});});
test.afterEach(async({page},info)=>{if(info.status===info.expectedStatus)return;const dir=await mkdtemp(join(process.env.SODA_TEST_KITTY_LOGDIR!,'local-failure-'));await page.screenshot({path:join(dir,'screen.png')}).catch(()=>{});await writeFile(join(dir,'dom.html'),await page.content().catch(()=>''));await writeFile(join(dir,'ws.json'),JSON.stringify(traces.get(page)));});

test('real Chafa pixels and text remain owned by the current local run', async ({page,soda})=>{
  test.setTimeout(120000);
  const logdir=await mkdtemp(join(process.env.SODA_TEST_KITTY_LOGDIR!,'local-'));
  const script=join(soda.directory,'kitty-terminal');await program(script,logdir);
  const wire=frames(page);await login(page,soda);await create(page,soda,script);
  await expect(output(page)).toContainText('READY_A_');
  const pane=(await activePane(page).getAttribute('data-pane-id'))!;
  const run=(await status(page,soda,pane)).run_id;
  const tile=activePane(page).locator('.terminal-image-tile');
  const nonce=(await records(logdir,'A')).find(v=>v.event==='ready').nonce as string;
  let count=0;const draw=async()=>{const start=wire.received.length;count++;await input(page).click();await input(page).press('p');const marker=`AFTER_A_${nonce}_${count}`;
    await expect(output(page)).toContainText(marker);await waitCommit(wire.received,wire.sent,start,pane,run!,marker,true);await expect(tile).toHaveCount(2);await painted(page,tile.first(),logdir,'A',nonce,count);};
  await draw();
  expect(wire.sent.some(v=>v.method==='pane_subscribe'&&(v.params as any).inline_images===true)).toBe(true);
  await expect.poll(()=>wire.received.some(v=>v.event==='terminal_commit'&&v.run_id===run&&v.graphics)).toBe(true);
  const commit=wire.received.find(v=>v.event==='terminal_commit'&&v.run_id===run&&v.graphics)!;
  await expect.poll(()=>wire.sent.some(v=>v.method==='pane_ack'&&(v.params as any)?.pane_id===pane&&(v.params as any)?.run_id===run&&(v.params as any)?.sequence===commit.sequence)).toBe(true);
  await input(page).press('c');await expect(tile.last()).toHaveCSS('opacity','0.55');
  const box=await tile.first().boundingBox();expect(box).not.toBeNull();
  if(!box)throw Error('image tile has no visible bounds');
  await page.mouse.move(box.x+1,box.y+box.height/2);await page.mouse.down();await page.mouse.move(box.x+box.width-1,box.y+box.height/2,{steps:4});await page.mouse.up();
  await expect(activePane(page).locator('.xterm-selection div').first()).toBeVisible();
  await input(page).click();await expect(activePane(page).locator('.xterm-selection div')).toHaveCount(0);
  await input(page).press('a');count++;await expect(output(page)).toContainText(`AFTER_A_${nonce}_${count}`);await expect(tile).toHaveCount(2);await input(page).press('n');await expect(tile).toHaveCount(2);
  await page.reload();await expect(tile).toHaveCount(2);await painted(page,tile.first(),logdir,'A',nonce,1);
  await expect.poll(()=>wire.received.some(v=>v.event==='terminal_begin'&&v.run_id===run&&v.base_sequence===null)).toBe(true);
  await input(page).press('s');await expect(output(page)).toContainText('SCROLL_END_A_');
  for(let i=0;i<30 && !(await output(page).allTextContents()).join('').includes('DRAW_A_');i++) await input(page).press('Shift+PageUp');
  await expect(output(page)).toContainText('DRAW_A_');await expect(tile).toHaveCount(2);await painted(page,tile.first(),logdir,'A',nonce,1);
  const bar=activePane(page).locator('.scrollbar.vertical');const slider=bar.locator('.slider');
  const remaining=async()=>{const a=await bar.boundingBox(),b=await slider.boundingBox();return a&&b?Math.abs(a.y+a.height-b.y-b.height):Infinity;};
  for(let i=0;i<30 && await remaining()>2;i++) await input(page).press('Shift+PageDown');
  await expect.poll(remaining).toBeLessThan(2);await input(page).press('i');await expect(output(page)).toContainText('LIVE_A_');
  await expect.poll(async()=>(await records(logdir,'A')).filter(v=>v.event==='input'&&v.bytes?.[0]===105).length).toBe(1);
  await draw();const beforeWidth=(await tile.first().boundingBox())!.width;await input(page).press('x');
  await expect(output(page)).toContainText('Z');await expect.poll(async()=>{const b=await tile.first().boundingBox();return b?.width??Infinity;}).toBeLessThan(beforeWidth);
  const afterWidth=(await tile.first().boundingBox())!.width;expect(afterWidth).toBeCloseTo(beforeWidth*0.75,0);await painted(page,tile.first(),logdir,'A',nonce,count);await input(page).press('e');await expect(tile).toHaveCount(0);
});

test('unfinished transfer leaves the same run responsive and cancellation allows real Chafa',async({page,soda})=>{
  const logdir=await mkdtemp(join(process.env.SODA_TEST_KITTY_LOGDIR!,'pending-'));
  const script=join(soda.directory,'kitty-terminal');await program(script,logdir);const wire=frames(page);await login(page,soda);await create(page,soda,script);
  await expect(output(page)).toContainText('READY_A_');const nonce=(await records(logdir,'A')).find(v=>v.event==='ready').nonce as string;
  const pane=(await activePane(page).getAttribute('data-pane-id'))!,run=(await status(page,soda,pane)).run_id!;
  await input(page).press('h');await expect(output(page)).toContainText(`PENDING_A_${nonce}_1`);
  await expect(activePane(page).locator('.terminal-image-tile')).toHaveCount(0);
  await input(page).press('i');await expect(output(page)).toContainText('LIVE_A_');await input(page).press('q');await expect(output(page)).toContainText(/QUERY_A_.*_OK/);await input(page).press('g');
  await expect.poll(async()=>(await records(logdir,'A')).some(v=>v.event==='gate_wait')).toBe(true);
  const focus=page.getByRole('button',{name:'＋ タブ追加',exact:true});await focus.focus();await expect(focus).toBeFocused();
  const beforeGate=wire.received.length;await writeFile(join(logdir,`A-${nonce}.gate`),'go');const gateMarker=`RELEASED_A_${nonce}_1`;
  await expect(output(page)).toContainText(gateMarker);await waitCommit(wire.received,wire.sent,beforeGate,pane,run,gateMarker,true);await expect(focus).toBeFocused();
  await expect(activePane(page).locator('.terminal-image-tile')).toHaveCount(2);await painted(page,activePane(page).locator('.terminal-image-tile').first(),logdir,'A',nonce,1,true);
  await input(page).click();await input(page).press('e');await input(page).press('u');await expect(output(page)).toContainText('PENDING_A_');await input(page).press('v');await expect(output(page)).toContainText('CANCELLED_A_');
  await input(page).press('h');await expect.poll(async()=>(await records(logdir,'A')).filter(v=>v.event==='held').length).toBe(2);
  await page.waitForTimeout(11000);const beforeRelease=wire.received.length;await input(page).press('f');const released=`RELEASED_A_${nonce}_2`;
  await expect(output(page)).toContainText(released);await waitCommit(wire.received,wire.sent,beforeRelease,pane,run,released,false);await expect(activePane(page).locator('.terminal-image-tile')).toHaveCount(0);
  const beforeDraw=wire.received.length;await input(page).press('p');const marker=`AFTER_A_${nonce}_1`;await expect(output(page)).toContainText(marker);await waitCommit(wire.received,wire.sent,beforeDraw,pane,run,marker,true);const tile=activePane(page).locator('.terminal-image-tile');await expect(tile).toHaveCount(2);await painted(page,tile.first(),logdir,'A',nonce,1);
});


test('a fresh run caps assets at eight and remains responsive',async({page,soda})=>{
 const logdir=await mkdtemp(join(process.env.SODA_TEST_KITTY_LOGDIR!,'budget-'));const script=join(soda.directory,'kitty-terminal');
 await program(script,logdir);const wire=frames(page);await login(page,soda);await create(page,soda,script);await expect(output(page)).toContainText('READY_A_');
 await input(page).press('b');await expect(output(page)).toContainText('BUDGET_A_');const tiles=activePane(page).locator('.terminal-image-tile');await expect(tiles).toHaveCount(8);
 await expect.poll(()=>wire.received.some(v=>v.event==='terminal_commit'&&(v.graphics as any)?.assets?.length===8)).toBe(true);
 const boxes=await Promise.all((await tiles.all()).map(t=>t.boundingBox()));expect(boxes.every(Boolean)).toBe(true);
 const left=boxes[0]!,right=boxes.at(-1)!;const screen=await activePane(page).locator('.xterm-screen').boundingBox();expect(screen).not.toBeNull();if(!screen)throw Error('screen has no bounds');
 expect(Math.abs(left.x-screen.x)).toBeLessThan(2);expect(Math.abs(left.y-screen.y-3*left.height)).toBeLessThan(2);
 for(let i=0;i<8;i++){const box=boxes[i]!;expect(Math.abs(box.x-(screen.x+i*left.width))).toBeLessThan(2);expect(Math.abs(box.y-left.y)).toBeLessThan(2);}
 expect(right.x+right.width).toBeLessThanOrEqual(screen.x+8*left.width+2);
 await expect.poll(()=>pixel(page,tiles.first()).catch(()=>[])).toEqual([0,110,230,255]);await expect.poll(()=>pixel(page,tiles.last()).catch(()=>[])).toEqual([161,117,223,255]);
 await input(page).press('i');await expect(output(page)).toContainText('LIVE_A_');
});
