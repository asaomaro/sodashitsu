import {test,login,type Harness} from './harness';
import {expect,type Page} from '@playwright/test';
import {build} from 'vite';
import vue from '@vitejs/plugin-vue';
import {resolve} from 'node:path';
import {waitPolicyResult} from './display-policy';
let code:string,css:string;
test.beforeAll(async()=>{
 const result=await build({configFile:false,logLevel:'silent',plugins:[vue()],define:{'process.env.NODE_ENV':'"production"'},build:{target:'es2022',lib:{entry:resolve('tests/fixtures/display-ui.ts'),name:'DisplayUIFixture',formats:['iife']},write:false}});
 const outputs=(Array.isArray(result)?result:[result]).flatMap(result=>'output' in result?result.output:[]);
 const chunks=outputs.filter(output=>output.type==='chunk');if(chunks.length!==1||chunks[0]?.type!=='chunk')throw Error('single fixture chunk required');code=chunks[0].code;
 css=outputs.filter(output=>output.type==='asset'&&output.fileName.endsWith('.css')).map(output=>output.type==='asset'?String(output.source):'').join('\n');
});
async function prepare(page:Page,soda:Harness){
 await page.goto(soda.url);
 await page.evaluate(()=>{document.body.innerHTML='<div id="fixture" style="height:700px;display:flex"></div>';});
 await page.evaluate(css=>{for(const link of document.querySelectorAll('link[rel=stylesheet]'))link.remove();const style=document.createElement('style');style.textContent=css;document.head.append(style);},css);
 await page.evaluate(code);
 await expect(page.locator('.terminal-host textarea')).toHaveCount(1);
 await call(page,'paint');
}
async function call(page:Page,method:string,...args:unknown[]){return page.evaluate(({method,args})=>(globalThis as any).ui[method](...args),{method,args});}
const tape=(page:Page,key:string)=>page.evaluate(key=>(globalThis as any).ui[key],key);
test('static panel and band preserve the terminal widget and focus through metadata and body changes',async({page,soda})=>{
 await page.setViewportSize({width:1500,height:1000});await prepare(page,soda);
 await page.locator('.terminal-host textarea').evaluate(element=>{(window as any).originalTerminal=element;(element as HTMLElement).focus();});
 await call(page,'add');await call(page,'add','band');
 await expect.poll(async()=>((await tape(page,'resizeObservations')) as unknown[]).length).toBeGreaterThan(0);await expect(page.locator('.ordinary-layout')).not.toHaveClass(/ordinary-compact/);
 await expect(page.frameLocator('.ordinary-face[data-placement="right"] iframe').getByRole('textbox',{name:'Title'})).toBeVisible();
 await expect(page.locator('.terminal-host textarea')).toBeFocused();
 const boxes=await page.evaluate(()=>({terminal:document.querySelector('.pane-terminal')!.getBoundingClientRect().toJSON(),panel:document.querySelector('.ordinary-face[data-placement=right]')!.getBoundingClientRect().toJSON(),bands:document.querySelector('.ordinary-bands[data-edge=top]')!.getBoundingClientRect().toJSON()}));
 expect(boxes.panel.x).toBeGreaterThanOrEqual(boxes.terminal.right);expect(boxes.bands.bottom).toBeLessThanOrEqual(boxes.terminal.y);
 await expect(page.locator('.display-owner').first()).toContainText('contract-fixture · 全体');
 await call(page,'refresh');await call(page,'update');
 await expect(page.frameLocator('.ordinary-face[data-placement="right"] iframe').getByText('Updated body')).toBeVisible();
 expect(await page.evaluate(()=>document.querySelector('.terminal-host textarea')===(window as any).originalTerminal)).toBe(true);
 await expect(page.locator('.terminal-host textarea')).toBeFocused();
});
test('native disclosure closes the frame and reopening reads the current body without optimistic dismiss',async({page,soda})=>{
 await prepare(page,soda);await call(page,'add');
 const disclosure=page.locator('.display-disclosure').filter({hasText:'作業パネル'});
 await expect(page.locator('.ordinary-face[data-placement="right"] iframe')).toHaveCount(1);
 await expect(disclosure).toHaveAttribute('aria-expanded','true');
 const id=await disclosure.getAttribute('aria-controls');expect(id).toBeTruthy();
 await disclosure.click();await expect(page.locator('.ordinary-face[data-placement="right"] iframe')).toHaveCount(0);
 await expect(page.locator('#'+id)).toBeHidden();
 await page.locator('.display-tray').getByRole('button',{name:'作業パネル',exact:true}).click();await expect(disclosure).toHaveAttribute('aria-expanded','true');await expect(page.frameLocator('iframe').getByRole('textbox',{name:'Title'})).toBeVisible();
 await expect.poll(()=>tape(page,'reads')).toHaveLength(2);
 await page.getByRole('button',{name:'表示を閉じる',exact:true}).click();
 await expect.poll(()=>tape(page,'mutations')).toHaveLength(1);await expect(page.locator('.display-surface')).toHaveCount(1);
 await call(page,'remove');await expect(page.locator('.display-surface')).toHaveCount(0);
});
test('static form Tab and Enter produce one current action and blocked frames accept no interaction',async({page,soda})=>{
 await prepare(page,soda);await call(page,'add');const frame=page.frameLocator('iframe');
 await expect(frame.getByRole('textbox',{name:'Title'})).toBeVisible();
 await page.getByRole('button',{name:'表示を閉じる',exact:true}).focus();
 await page.keyboard.press('Tab');await expect(frame.getByRole('textbox',{name:'Title'})).toBeFocused();
 await page.keyboard.type('new');await page.keyboard.press('Tab');await expect(frame.getByRole('button',{name:'保存'})).toBeFocused();await page.keyboard.press('Enter');
 await expect.poll(()=>tape(page,'mutations')).toHaveLength(1);
 const operations=await tape(page,'mutations');expect(operations[0].intent).toMatchObject({kind:'action',action:'save',data:{title:'new'}});
 await call(page,'block',true);await expect(page.locator('.display-frame')).toHaveAttribute('inert','');await expect(page.getByRole('button',{name:'表示を閉じる',exact:true})).toBeDisabled();
});
test('local body errors offer a read-only retry and narrow panes keep terminal and heads reachable',async({page,soda})=>{
 await prepare(page,soda);await call(page,'fail');await call(page,'add');
 await expect(page.getByRole('button',{name:'再読み込み',exact:true})).toBeVisible();
 await page.getByRole('button',{name:'再読み込み',exact:true}).click();await expect(page.frameLocator('iframe').getByRole('textbox',{name:'Title'})).toBeVisible();
 expect(await tape(page,'mutations')).toEqual([]);
 await page.setViewportSize({width:390,height:700});
 const boxes=await page.evaluate(()=>({terminal:document.querySelector('.pane-terminal')!.getBoundingClientRect().toJSON(),panel:document.querySelector('.ordinary-face[data-placement=right]')!.getBoundingClientRect().toJSON(),scroll:document.documentElement.scrollWidth,width:innerWidth}));
 expect(boxes.panel.y).toBeGreaterThanOrEqual(boxes.terminal.bottom);expect(boxes.scroll).toBeLessThanOrEqual(boxes.width);
 await expect(page.getByRole('button',{name:'表示を閉じる',exact:true})).toBeInViewport();
});

test('minimum-height pane keeps the terminal inside its actual available content height t2-regression',async({page,soda})=>{
 await prepare(page,soda);
 await page.locator('#fixture').evaluate(element=>{element.style.height='120px';});
 const boxes=await page.evaluate(()=>({content:document.querySelector('.ordinary-layout')!.getBoundingClientRect().toJSON(),terminal:document.querySelector('.terminal-host')!.getBoundingClientRect().toJSON()}));
 expect(boxes.terminal.height).toBeGreaterThan(20);expect(boxes.terminal.bottom).toBeLessThanOrEqual(boxes.content.bottom+.5);
});
test('narrow terminal without display panels uses the full available pane height t2-regression',async({page,soda})=>{
 await page.setViewportSize({width:390,height:700});await prepare(page,soda);
 const boxes=await page.evaluate(()=>({content:document.querySelector('.ordinary-layout')!.getBoundingClientRect().toJSON(),terminal:document.querySelector('.pane-terminal')!.getBoundingClientRect().toJSON()}));
 expect(boxes.terminal.height).toBeGreaterThan(600);expect(boxes.terminal.height).toBeCloseTo(boxes.content.height,0);
});

test('multiple band heights include chrome while reserving terminal rows t2-regression',async({page,soda})=>{
 await page.setViewportSize({width:1100,height:1400});await prepare(page,soda);
 await page.locator('#fixture').evaluate(element=>{element.style.height='1100px';});
 expect(await call(page,'paint')).toBe(true);await expect.poll(async()=>((await tape(page,'resizeObservations')) as unknown[]).length).toBeGreaterThan(0);
 await call(page,'add','band');await call(page,'add','band');await expect(page.locator('.ordinary-bands .display-surface:visible')).toHaveCount(2);
 const bounds=await page.evaluate(()=>{const rect=(q:string)=>document.querySelector(q)!.getBoundingClientRect();const area=rect('.ordinary-layout'),terminal=rect('.ordinary-terminal'),bands=[...document.querySelectorAll('.ordinary-bands .display-surface')].map(e=>e.getBoundingClientRect());const observations=(globalThis as any).ui.resizeObservations;const [cols,rows,pixelWidth,pixelHeight]=observations.at(-1).size;return {height:area.height,terminal:terminal.height,bands:bands.map(r=>r.height),cellHeight:pixelHeight/rows,cols,pixelWidth};});
 expect(bounds.bands).toEqual([145,145]);expect(bounds.bands.reduce((a,b)=>a+b,0)).toBeLessThanOrEqual(bounds.height/3+1);
 expect(bounds.terminal+1).toBeGreaterThanOrEqual(bounds.cellHeight*10);
});

test('held drag blocks terminal keys and paste even before threshold t3-regression',async({page,soda})=>{
 await page.setViewportSize({width:1100,height:900});await prepare(page,soda);expect(await call(page,'paint')).toBe(true);await call(page,'add');
 await expect.poll(async()=>((await tape(page,'resizeObservations')) as unknown[]).length).toBeGreaterThan(0);await expect(page.locator('.ordinary-layout')).not.toHaveClass(/ordinary-compact/);
 const terminal=page.locator('.terminal-host textarea');await terminal.focus();const grip=page.getByRole('button',{name:'表示面を移動'});await expect(grip).toBeVisible();
 await grip.evaluate(element=>{element.addEventListener('pointerdown',event=>{(element as HTMLElement).dataset.testPointer=String((event as PointerEvent).pointerId);},{once:true});});
 const box=await grip.boundingBox();if(!box)throw Error('missing drag grip');await page.mouse.move(box.x+box.width/2,box.y+box.height/2);await page.mouse.down();
 await expect.poll(()=>grip.evaluate(element=>{const id=(element as HTMLElement).dataset.testPointer;return id!==undefined&&element.hasPointerCapture(Number(id));})).toBe(true);
 await page.keyboard.type('x');const delivered=await page.evaluate(()=>{const data=new DataTransfer();data.setData('text/plain','pasted text');return document.activeElement!.dispatchEvent(new ClipboardEvent('paste',{bubbles:true,cancelable:true,clipboardData:data}));});expect(delivered).toBe(false);expect(await tape(page,'inputs')).toEqual([]);
 await page.keyboard.press('Escape');await page.mouse.up();await terminal.focus();await page.keyboard.type('y');await expect.poll(async()=>((await tape(page,'inputs')) as number[][]).flat()).toContain(121);
});
test('held drag blocks extended key releases and paste through escape t3-regression',async({page,soda})=>{
 await page.setViewportSize({width:1100,height:900});await prepare(page,soda);expect(await call(page,'paint',true)).toBe(true);await call(page,'add');
 await expect.poll(async()=>((await tape(page,'resizeObservations')) as unknown[]).length).toBeGreaterThan(0);await expect(page.locator('.ordinary-layout')).not.toHaveClass(/ordinary-compact/);
 const terminal=page.locator('.terminal-host textarea');await terminal.focus();const grip=page.getByRole('button',{name:'表示面を移動'});await expect(grip).toBeVisible();
 await grip.evaluate(element=>{element.addEventListener('pointerdown',event=>{(element as HTMLElement).dataset.testPointer=String((event as PointerEvent).pointerId);},{once:true});});
 const box=await grip.boundingBox();if(!box)throw Error('missing drag grip');await page.mouse.move(box.x+box.width/2,box.y+box.height/2);await page.mouse.down();
 await expect.poll(()=>grip.evaluate(element=>{const id=(element as HTMLElement).dataset.testPointer;return id!==undefined&&element.hasPointerCapture(Number(id));})).toBe(true);
 await page.keyboard.type('x');const delivered=await page.evaluate(()=>{const data=new DataTransfer();data.setData('text/plain','pasted text');return document.activeElement!.dispatchEvent(new ClipboardEvent('paste',{bubbles:true,cancelable:true,clipboardData:data}));});expect(delivered).toBe(false);
 await page.keyboard.press('Escape');await page.mouse.up();expect(await tape(page,'inputs')).toEqual([]);
 await terminal.focus();await page.keyboard.type('y');await expect.poll(async()=>((await tape(page,'inputs')) as number[][]).flat().length).toBeGreaterThan(0);
});

test('float redock uses the terminal edge and outside release cancels the move t3-regression',async({page,soda})=>{
 await page.setViewportSize({width:1200,height:900});await prepare(page,soda);expect(await call(page,'paint')).toBe(true);await call(page,'add');await call(page,'add');await expect(page.locator('.ordinary-layout')).not.toHaveClass(/ordinary-compact/);
 await page.getByRole('button',{name:'表示面',exact:true}).click();await page.locator('.display-layout-menu').getByLabel('場所').first().selectOption('float');
 const panel=page.locator('.ordinary-face[data-placement=float]'),grip=panel.getByRole('button',{name:'表示面を移動'});await expect(panel).toBeVisible();
 await expect.poll(async()=>{const p=await panel.boundingBox(),t=await page.locator('.ordinary-terminal').boundingBox();return p&&t?Math.max(Math.abs(p.width-(Math.max(320,Math.round((t.width-8)*.6))+2)),Math.abs(p.height-(Math.round((t.height-8)*.6)+2))):999;}).toBeLessThanOrEqual(3);
 const opened=await panel.boundingBox();if(!opened)throw Error('missing float');await page.getByRole('button',{name:'表示面',exact:true}).click();await expect.poll(async()=>{const current=await panel.boundingBox();return current?Math.max(Math.abs(current.width-opened.width),Math.abs(current.height-opened.height)):999;}).toBeLessThanOrEqual(1);
 const before=await panel.boundingBox();if(!before)throw Error('missing float');
 let box=await grip.boundingBox();if(!box)throw Error('missing grip');await page.mouse.move(box.x+box.width/2,box.y+box.height/2);await page.mouse.down();await page.mouse.move(box.x+box.width/2+20,box.y+box.height/2+20);await page.mouse.move(0,0);await page.mouse.up();
 const after=await panel.boundingBox();expect(after?.x).toBeCloseTo(before.x,0);expect(after?.y).toBeCloseTo(before.y,0);
 box=await grip.boundingBox();const terminal=await page.locator('.ordinary-terminal').boundingBox();if(!box||!terminal)throw Error('missing drop target');await page.mouse.move(box.x+box.width/2,box.y+box.height/2);await page.mouse.down();await page.mouse.move(terminal.x+terminal.width-8,terminal.y+terminal.height/2,{steps:4});await page.mouse.up();await expect(page.locator('.ordinary-face[data-placement=right]:visible')).toHaveCount(1);await expect(page.locator('.ordinary-face[data-placement=float]:visible')).toHaveCount(0);
});

test('float keyboard resize cancellation preserves geometry and iframe t3-regression',async({page,soda})=>{
 await page.setViewportSize({width:1200,height:900});await prepare(page,soda);expect(await call(page,'paint')).toBe(true);await call(page,'add');
 const opener=page.getByRole('button',{name:'表示面',exact:true});await opener.click();await page.locator('.display-layout-menu').getByLabel('場所').first().selectOption('float');const panel=page.locator('.ordinary-face[data-placement=float]');await expect(panel.locator('iframe')).toBeVisible();
 await expect.poll(async()=>{const p=await panel.boundingBox(),t=await page.locator('.ordinary-terminal').boundingBox();return p&&t?Math.max(Math.abs(p.width-(Math.max(320,Math.round((t.width-8)*.6))+2)),Math.abs(p.height-(Math.round((t.height-8)*.6)+2))):999;}).toBeLessThanOrEqual(3);
 await panel.locator('iframe').evaluate(element=>{(window as any).floatFrame=element;});const before=await panel.boundingBox();await page.getByRole('button',{name:'窓の大きさ',exact:true}).click();await page.keyboard.press('ArrowLeft');await page.keyboard.press('Escape');
 const after=await panel.boundingBox();expect(after?.width).toBeCloseTo(before!.width,0);expect(await panel.locator('iframe').evaluate(element=>element===(window as any).floatFrame)).toBe(true);
});

test('a replaced focused surface returns focus within the same pane t3-regression',async({page,soda})=>{
 await prepare(page,soda);expect(await call(page,'paint')).toBe(true);await call(page,'add');const input=page.frameLocator('.ordinary-face iframe').getByRole('textbox',{name:'Title'});await input.focus();await expect(input).toBeFocused();await call(page,'update','<form data-soda-action="save"><label>Title<input name="title"></label><button>保存</button></form>');await expect(page.locator('.display-disclosure')).toBeFocused();
 const input2=page.frameLocator('.ordinary-face iframe').getByRole('textbox',{name:'Title'});await expect(input2).toBeVisible();await input2.focus();await expect(input2).toBeFocused();await call(page,'remove');await expect(page.locator('.display-tray button').first().or(page.locator('.pane-heading button').first())).toBeFocused();
 await call(page,'add');const input3=page.frameLocator('.ordinary-face iframe').getByRole('textbox',{name:'Title'});await input3.focus();await page.locator('#settings-opener').focus();await call(page,'update');await expect(page.locator('#settings-opener')).toBeFocused();
});

test('right separator End stays within its current maximum and remains stable t3-regression',async({page,soda})=>{
 await page.setViewportSize({width:1200,height:900});await prepare(page,soda);expect(await call(page,'paint')).toBe(true);await call(page,'add');
 await expect.poll(async()=>((await tape(page,'resizeObservations')) as unknown[]).length).toBeGreaterThan(0);await expect(page.locator('.ordinary-layout')).not.toHaveClass(/ordinary-compact/);
 const separator=page.getByRole('separator',{name:'right の大きさ'});await expect(separator).toBeVisible();const initial=Number(await separator.getAttribute('aria-valuenow'));
 await page.locator('.terminal-host textarea').evaluate(element=>{(window as any).separatorTerminal=element;});await page.locator('.ordinary-face iframe').evaluate(element=>{(window as any).separatorFrame=element;});
 const observations=((await tape(page,'resizeObservations')) as unknown[]).length;await separator.focus();await page.keyboard.press('End');
 await expect.poll(async()=>((await tape(page,'resizeObservations')) as unknown[]).length).toBeGreaterThan(observations);
 let now=Number(await separator.getAttribute('aria-valuenow')),max=Number(await separator.getAttribute('aria-valuemax'));expect(now).toBeLessThanOrEqual(max);const first=now;
 await page.keyboard.press('End');now=Number(await separator.getAttribute('aria-valuenow'));max=Number(await separator.getAttribute('aria-valuemax'));expect(now).toBeLessThanOrEqual(max);expect(now).toBe(first);
 await page.keyboard.press('Escape');await expect(separator).toHaveAttribute('aria-valuenow',String(initial));
 await page.keyboard.press('End');await page.keyboard.press('Enter');await expect(separator).toHaveAttribute('aria-valuenow',String(first));
 expect(await page.locator('.terminal-host textarea').evaluate(element=>element===(window as any).separatorTerminal)).toBe(true);expect(await page.locator('.ordinary-face iframe').evaluate(element=>element===(window as any).separatorFrame)).toBe(true);
});

test('script interaction starts only after a trusted parent gesture and Escape restores the live head',async({page,soda})=>{
 await prepare(page,soda);await call(page,'body','<label>Script text<input></label><script>document.addEventListener("keydown",e=>{if(e.key==="Escape")e.stopImmediatePropagation()},true)</script>');await call(page,'add','panel',false,'script-html');
 const start=page.getByRole('button',{name:'操作を始める',exact:true}),head=page.locator('.display-disclosure').filter({hasText:'作業パネル'}),frame=page.frameLocator('iframe');
 await expect(start).toBeEnabled();await expect(page.locator('iframe')).toHaveAttribute('tabindex','-1');await expect(page.locator('.display-frame')).toHaveAttribute('inert','');
 await start.dispatchEvent('click');await expect(start).toBeVisible();await expect(page.locator('iframe')).toHaveAttribute('tabindex','-1');
 await start.click();await expect(start).toHaveCount(0);await expect(page.locator('iframe')).toHaveAttribute('tabindex','0');
 await frame.getByRole('textbox',{name:'Script text'}).fill('inside');await frame.getByRole('textbox',{name:'Script text'}).press('Escape');
 await expect(head).toBeFocused();await expect(start).toBeVisible();await expect(page.locator('iframe')).toHaveAttribute('tabindex','-1');
 expect(await tape(page,'mutations')).toEqual([]);
});
test('actual unauthorized DOM focus is restored and three attempts close the pane script until cooldown',async({page,soda})=>{
 await prepare(page,soda);await call(page,'body','<p>Focus fixture</p>');await call(page,'add','panel',false,'script-html');
 await expect(page.getByRole('button',{name:'操作を始める',exact:true})).toBeEnabled();
 await page.evaluate(()=>{const outside=document.createElement('button');outside.id='outside';outside.textContent='外側';document.body.prepend(outside);outside.focus();});
 for(let i=0;i<3;i++){
  // Deliberately remove only the parent inert barrier in this contract fixture to
  // exercise the remaining actual-DOM focus guard. Author code cannot remove it.
  await page.evaluate(()=>{document.querySelector('.display-frame')!.removeAttribute('inert');document.querySelector('iframe')!.focus();});
  await expect(page.locator('#outside')).toBeFocused();
 }
 await expect(page.locator('iframe')).toHaveCount(0);await expect(page.getByText(/5分間停止/)).toBeVisible();
 await expect.poll(()=>tape(page,'mutations')).toHaveLength(1);expect((await tape(page,'mutations'))[0].intent).toMatchObject({kind:'report',reason:'focus_steal'});
 await call(page,'add','panel',false,'script-html');const selected=page.locator('.display-tray').getByRole('button',{name:'作業パネル',exact:true}).last();await selected.click();await expect.poll(()=>tape(page,'mutations')).toHaveLength(2);await expect(page.locator('iframe')).toHaveCount(0);
 await expect(selected).toBeFocused();
});
test('leaving or blocking script engagement and controlled visibility invalidation never restore stale focus',async({page,soda})=>{
 await prepare(page,soda);await call(page,'body','<label>Script text<input></label>');await call(page,'add','panel',false,'script-html');
 const start=page.getByRole('button',{name:'操作を始める',exact:true});await expect(start).toBeEnabled();await start.click();
 await page.evaluate(()=>{const outside=document.createElement('button');outside.id='outside';outside.textContent='外側';document.body.prepend(outside);outside.focus();});
 await expect(start).toBeVisible();await start.click();await call(page,'block',true);await expect(start).toBeVisible();await expect(start).toBeDisabled();
 await page.locator('#outside').focus();await call(page,'block',false);await expect(page.locator('#outside')).toBeFocused();
 await start.click();
 // This controlled document-visibility signal tests the consumer lifetime rule;
 // it does not claim to test OS window minimization.
 await page.evaluate(()=>{Object.defineProperty(document,'visibilityState',{configurable:true,value:'hidden'});document.dispatchEvent(new Event('visibilitychange'));});
 await expect(start).toBeVisible();await page.locator('#outside').focus();
 await page.evaluate(()=>{Object.defineProperty(document,'visibilityState',{configurable:true,value:'visible'});document.dispatchEvent(new Event('visibilitychange'));});
 await expect(page.locator('#outside')).toBeFocused();await call(page,'update');await expect(page.frameLocator('iframe').getByText('Updated body')).toBeVisible();await expect(page.locator('#outside')).toBeFocused();
});

test('offscreen script frames cannot engage and scrolling away ends the current engagement',async({page,soda})=>{
 await prepare(page,soda);
 await page.evaluate(()=>{const fixture=document.querySelector<HTMLElement>('#fixture')!;const wrapper=document.createElement('div');wrapper.style.cssText='height:400px;overflow:auto';fixture.before(wrapper);wrapper.append(fixture);const spacer=document.createElement('div');spacer.style.height='600px';wrapper.append(spacer);});
 await call(page,'body','<label>Script text<input></label>');await call(page,'add','panel',false,'script-html');
 const panel=page.locator('.ordinary-face[data-placement="right"]'),start=panel.getByRole('button',{name:'操作を始める'});
 await expect(start).toBeEnabled();await start.click();await expect(start).toHaveCount(0);
 await page.locator('#fixture').evaluate(element=>{element.parentElement!.scrollTop=element.parentElement!.scrollHeight;});
 await expect(start).toBeVisible();await expect(start).toBeDisabled();await expect(panel.locator('iframe')).toHaveAttribute('tabindex','-1');await expect(panel.locator('.display-frame')).toHaveAttribute('inert','');
 await page.locator('#fixture').evaluate(element=>{element.parentElement!.scrollTop=0;});await expect(start).toBeEnabled();await start.click();await expect(start).toHaveCount(0);
});

test('a child window focus attempt returns to the live static frame that previously held keyboard focus',async({page,soda})=>{
 await page.setViewportSize({width:1500,height:1000});await prepare(page,soda);await call(page,'add');await expect.poll(async()=>((await tape(page,'resizeObservations')) as unknown[]).length).toBeGreaterThan(0);await expect(page.locator('.ordinary-layout')).not.toHaveClass(/ordinary-compact/);await expect(page.frameLocator('iframe').getByRole('textbox',{name:'Title'})).toBeVisible();await page.frameLocator('iframe').getByRole('textbox',{name:'Title'}).fill('unsent draft');await page.locator('iframe').evaluate(element=>{(window as any).preservedStaticFrame=element;});
 await call(page,'body','<p>Script focus target</p>');await call(page,'add','panel',false,'script-html');await page.getByRole('button',{name:'表示面',exact:true}).click();await page.locator('.display-layout-menu').getByLabel('場所').nth(1).selectOption('left');await page.getByRole('button',{name:'表示面',exact:true}).click();await expect(page.getByRole('button',{name:'操作を始める'})).toBeEnabled();await expect(page.frameLocator('.ordinary-face[data-placement=right] iframe').getByRole('textbox',{name:'Title'})).toHaveValue('unsent draft');expect(await page.locator('.ordinary-face[data-placement=right] iframe').evaluate(element=>element===(window as any).preservedStaticFrame)).toBe(true);
 const first=page.frameLocator('.ordinary-face[data-placement=right] iframe').getByRole('textbox',{name:'Title'});await first.click();await expect(first).toBeFocused();
 await page.evaluate(()=>new Promise(resolve=>setTimeout(resolve,0)));
 // Suppress later parent notifications in this fixture: the bounded fallback
 // must still observe real focus moving between child windows.
 await page.evaluate(()=>{window.addEventListener('blur',event=>event.stopImmediatePropagation(),true);window.addEventListener('focusin',event=>event.stopImmediatePropagation(),true);});
 await page.locator('.ordinary-face[data-placement=left] .display-frame').evaluate(element=>element.removeAttribute('inert'));
 const child=page.frames().find(frame=>frame.url().includes('/display/script.html'))!;
 // Real child Window.focus, with the fixture's inert barrier deliberately removed.
 await child.evaluate(()=>window.focus());await expect(first).toBeFocused();expect(await tape(page,'mutations')).toEqual([]);
});

async function openSettings(page:Page){await page.getByRole('button',{name:'表示設定',exact:true}).click();await expect(page.getByRole('dialog',{name:'表示設定',exact:true})).toBeVisible();}
async function confirmSetting(page:Page){const dialog=page.getByRole('dialog',{name:'表示設定',exact:true});await dialog.getByRole('checkbox',{name:'スクリプト表示を許可する'}).check();await dialog.getByRole('button',{name:'確認へ進む'}).click();return dialog;}
test('display settings require confirmation, support keyboard cancellation, and return to the live opener',async({page,soda})=>{
 await prepare(page,soda);await openSettings(page);const dialog=page.getByRole('dialog',{name:'表示設定',exact:true});
 await expect(dialog.getByRole('checkbox')).not.toBeChecked();await expect(dialog.getByRole('button',{name:'確認へ進む'})).toBeDisabled();
 await confirmSetting(page);await expect(dialog.getByRole('button',{name:'取り消し',exact:true})).toBeFocused();
 await dialog.getByRole('button',{name:'取り消し',exact:true}).click();await expect(dialog.getByRole('button',{name:'確認へ進む'})).toBeFocused();
 await page.keyboard.press('Escape');await expect(dialog).not.toBeVisible();await expect(page.getByRole('button',{name:'表示設定',exact:true})).toBeFocused();expect(await tape(page,'mutations')).toEqual([]);
});
test('accepted settings keep the same operation ID when closed before the response and are never resent on reopening',async({page,soda})=>{
 await prepare(page,soda);await call(page,'holdSend');await openSettings(page);const dialog=await confirmSetting(page);await dialog.getByRole('button',{name:'確認した設定を保存'}).click();
 await expect.poll(()=>tape(page,'mutations')).toHaveLength(1);const operation=(await tape(page,'mutations'))[0];await expect(dialog.locator('[data-display-operation]')).toHaveText(operation.id);
 await dialog.getByRole('button',{name:'閉じる',exact:true}).click();await call(page,'releaseSend');await openSettings(page);
 await expect(dialog.getByRole('checkbox')).toBeChecked();await expect(dialog.locator('[data-display-operation]')).toHaveText(operation.id);await expect(dialog).toContainText('処理の反映: 反映済み');expect(await tape(page,'mutations')).toHaveLength(1);
});
test('a lost settings response is observed by its known ID without resending the mutation',async({page,soda})=>{
 await prepare(page,soda);await call(page,'outcome','lost');await openSettings(page);const dialog=await confirmSetting(page);await dialog.getByRole('button',{name:'確認した設定を保存'}).click();
 await expect(dialog).toContainText('結果未確認');const id=(await tape(page,'mutations'))[0].id;await dialog.getByRole('button',{name:'結果を確認',exact:true}).click();
 await expect(dialog).toContainText('処理の反映: 反映済み');expect(await tape(page,'operationReads')).toEqual([id]);expect(await tape(page,'mutations')).toHaveLength(1);
});
test('actual saved preference and incomplete cleanup remain visible together for an uncertain settings result',async({page,soda})=>{
 await prepare(page,soda);await call(page,'outcome','uncertain');await openSettings(page);const dialog=await confirmSetting(page);await dialog.getByRole('button',{name:'確認した設定を保存'}).click();
 await expect(dialog).toContainText('結果に未確認の部分があります');await expect(dialog).toContainText('処理の反映: 反映済み');await expect(dialog).toContainText('保存したスクリプト表示: 許可');await expect(dialog).toContainText('処理後の回収を確認できませんでした。');
 const finish=dialog.getByRole('button',{name:'結果の追跡を終了',exact:true});
 await finish.click();await expect(dialog.getByRole('button',{name:'追跡を続ける'})).toBeFocused();
 await page.keyboard.press('Enter');await expect(finish).toBeFocused();
 await expect(dialog.locator('[data-display-operation]')).toHaveCount(1);
 await finish.click();await dialog.getByRole('button',{name:'追跡の終了を確定'}).click();
 await expect(dialog.locator('[data-display-operation]')).toHaveCount(0);
 await expect(dialog.getByRole('heading',{name:'表示設定'})).toBeFocused();
 expect(await tape(page,'mutations')).toHaveLength(1);expect(await tape(page,'operationReads')).toEqual([]);
});
test('late settings reads cannot overwrite a newer dialog lifetime',async({page,soda})=>{
 await prepare(page,soda);await call(page,'holdRead');await openSettings(page);const dialog=page.getByRole('dialog',{name:'表示設定',exact:true});await expect(dialog).toContainText('現在の設定を取得中…');
 await dialog.getByRole('button',{name:'閉じる',exact:true}).click();await call(page,'preferences',true);await openSettings(page);await expect(dialog.getByRole('checkbox')).toBeChecked();
 await call(page,'releaseRead');await expect(dialog.getByRole('checkbox')).toBeChecked();expect((await tape(page,'preferenceReads'))[0].cancelled).toBe(true);expect(await tape(page,'mutations')).toEqual([]);
});
test('a connection change invalidates unsubmitted settings confirmation and requires a fresh current read',async({page,soda})=>{
 await prepare(page,soda);await openSettings(page);const dialog=await confirmSetting(page);await call(page,'phase','reconnecting');await expect(dialog.getByRole('button',{name:'確認した設定を保存'})).toHaveCount(0);await expect(dialog.getByRole('checkbox')).toHaveCount(0);
 await call(page,'phase','ready');await expect(dialog.getByRole('checkbox')).toHaveCount(0);await dialog.getByRole('heading',{name:'表示設定',exact:true}).focus();await page.keyboard.press('Enter');expect(await tape(page,'mutations')).toEqual([]);
 await dialog.getByRole('button',{name:'現在の設定を読み直す'}).click();await confirmSetting(page);await dialog.getByRole('button',{name:'確認した設定を保存'}).click();await expect.poll(()=>tape(page,'mutations')).toHaveLength(1);
 const reads=await tape(page,'preferenceReads');expect((await tape(page,'mutations'))[0].intent.version).toBe(reads.at(-1).version);
});
test('settings trap real keyboard focus and stop controlled paste and wheel events at the dialog boundary',async({page,soda})=>{
 await prepare(page,soda);const opener=page.getByRole('button',{name:'表示設定',exact:true});await opener.focus();await page.keyboard.press('x');await opener.dispatchEvent('paste',{bubbles:true});await opener.dispatchEvent('wheel',{bubbles:true});const before=await tape(page,'boundary');expect(before).toEqual({keys:1,paste:1,wheel:1});
 await openSettings(page);const dialog=page.getByRole('dialog',{name:'表示設定',exact:true});await expect(dialog.getByRole('checkbox')).toBeVisible();
 for(let i=0;i<12;i++){await page.keyboard.press(i%3===0?'Shift+Tab':'Tab');expect(await dialog.evaluate(element=>element.contains(document.activeElement))).toBe(true);}
 // Controlled DOM notifications exercise this component boundary, not OS clipboard or actual PTY input.
 await dialog.dispatchEvent('paste',{bubbles:true});await dialog.dispatchEvent('wheel',{bubbles:true});expect(await tape(page,'boundary')).toEqual(before);
});
test('completed display actions remain observable after their face disappears without claiming handler completion',async({page,soda})=>{
 await prepare(page,soda);await call(page,'add');await page.frameLocator('iframe').getByRole('button',{name:'保存'}).click();await expect.poll(()=>tape(page,'mutations')).toHaveLength(1);const id=(await tape(page,'mutations'))[0].id;
 await call(page,'remove');await openSettings(page);const dialog=page.getByRole('dialog',{name:'表示設定',exact:true});await expect(dialog.locator('[data-display-operation]')).toHaveText(id);await expect(dialog).toContainText('受け付け済み（実行完了は未確認）');
 await dialog.getByRole('button',{name:'結果を確認',exact:true}).click();await expect(dialog).toContainText('結果不明や見つからない応答は、未実行の証明ではありません。');expect(await tape(page,'mutations')).toHaveLength(1);await expect(dialog).toContainText('受け付け済み（実行完了は未確認）');
});
test('settings automatic observation stops at thirty total reads across closing and reopening then permits only manual reads',async({page,soda})=>{
 await page.clock.install();await prepare(page,soda);await call(page,'outcome','lost');await call(page,'pendingResults');await openSettings(page);const dialog=await confirmSetting(page);await dialog.getByRole('button',{name:'確認した設定を保存'}).click();await expect(dialog).toContainText('結果未確認');
 await page.clock.runFor(30000);await expect.poll(()=>tape(page,'operationReads')).toHaveLength(15);await dialog.getByRole('button',{name:'閉じる',exact:true}).click();await openSettings(page);
 await page.clock.runFor(30000);await expect.poll(()=>tape(page,'operationReads')).toHaveLength(30);await expect(dialog).toContainText('自動照会 30 / 30回');await page.clock.runFor(10000);expect(await tape(page,'operationReads')).toHaveLength(30);
 await dialog.getByRole('button',{name:'結果を確認',exact:true}).click();await expect.poll(()=>tape(page,'operationReads')).toHaveLength(31);expect(await tape(page,'mutations')).toHaveLength(1);
});

test('disabling script settings confirms closure and submits the explicitly chosen false value',async({page,soda})=>{
 await prepare(page,soda);await call(page,'preferences',true);await openSettings(page);const dialog=page.getByRole('dialog',{name:'表示設定',exact:true});await dialog.getByRole('checkbox').uncheck();await dialog.getByRole('button',{name:'確認へ進む'}).click();await expect(dialog).toContainText('開いているスクリプト表示を閉じます。');
 await dialog.getByRole('button',{name:'確認した設定を保存'}).click();await expect(dialog).toContainText('保存したスクリプト表示: 禁止');expect((await tape(page,'mutations'))[0].intent.script_html_enabled).toBe(false);
});
test('a changed actual generation rejects an old settings confirmation before accepting an intent',async({page,soda})=>{
 await prepare(page,soda);await openSettings(page);const dialog=await confirmSetting(page);await call(page,'advanceEpoch');await dialog.getByRole('button',{name:'確認した設定を保存'}).click();await expect(dialog.getByRole('button',{name:'確認した設定を保存'})).toHaveCount(0);await expect(dialog).toContainText('接続または確認内容が変わりました。');await expect(dialog.getByRole('heading',{name:'表示設定',exact:true})).toBeFocused();expect(await tape(page,'mutations')).toEqual([]);
});

for(const outcome of ['rejected','unknown'])test(`settings ${outcome} effects do not label recorded preferences as saved`,async({page,soda})=>{
 await prepare(page,soda);await call(page,'outcome',outcome);await openSettings(page);const dialog=await confirmSetting(page);await dialog.getByRole('button',{name:'確認した設定を保存'}).click();await expect(dialog).toContainText(outcome==='rejected'?'処理の反映: 反映なし':'処理の反映: 反映されたか不明');
 expect(await dialog.textContent()).not.toContain('保存したスクリプト表示');await expect(dialog).toContainText('結果に記録されたスクリプト表示');expect(await tape(page,'mutations')).toHaveLength(1);
});

// Actual served App/header layout with an isolated authenticated connection;
// this is not the native SDK/renderer end-to-end acceptance reserved for the parent.
test('served header actions remain reachable at intermediate widths after adding display settings',async({page,soda})=>{
 await login(page,soda);
 for(const width of [681,700,720,390]){
  await page.setViewportSize({width,height:820});
  for(const name of ['再接続','拡張機能','拡張の登録','表示設定','ログアウト']){
   const button=page.getByRole('button',{name,exact:true});const rect=await button.boundingBox();expect(rect).not.toBeNull();expect(rect!.x).toBeGreaterThanOrEqual(0);expect(rect!.x+rect!.width).toBeLessThanOrEqual(width);await expect(button).toBeInViewport();
  }
 }
 await page.getByRole('button',{name:'表示設定',exact:true}).click();await expect(page.getByRole('dialog',{name:'表示設定',exact:true})).toBeVisible();await page.getByRole('dialog',{name:'表示設定',exact:true}).getByRole('button',{name:'閉じる',exact:true}).click();await expect(page.getByRole('button',{name:'表示設定',exact:true})).toBeFocused();
});

test('an actual generation change before confirmation returns focus to the live dialog heading',async({page,soda})=>{
 await prepare(page,soda);await openSettings(page);const dialog=page.getByRole('dialog',{name:'表示設定',exact:true});await dialog.getByRole('checkbox').check();await call(page,'advanceEpoch');await dialog.getByRole('button',{name:'確認へ進む'}).click();await expect(dialog).toContainText('接続が変わりました。');await expect(dialog.getByRole('heading',{name:'表示設定',exact:true})).toBeFocused();expect(await tape(page,'mutations')).toEqual([]);
});

test('policy result waiter observes the new operation among identical older saved preferences',async({page,soda})=>{
 await prepare(page,soda);await openSettings(page);const dialog=await confirmSetting(page);await dialog.getByRole('button',{name:'確認した設定を保存'}).click();await expect(dialog).toContainText('保存したスクリプト表示: 許可');const oldId=await dialog.locator('[data-display-operation]').innerText();
 await dialog.getByRole('button',{name:'閉じる',exact:true}).click();await call(page,'preferences',false);await call(page,'holdSend');await openSettings(page);await confirmSetting(page);await dialog.getByRole('button',{name:'確認した設定を保存'}).click();
 await expect(dialog.locator('[data-display-operation]')).toHaveCount(2);const id=(await dialog.locator('[data-display-operation]').allTextContents()).find(id=>id!==oldId)!;const current=dialog.getByRole('region',{name:'表示操作の結果',exact:true}).filter({hasText:id});await expect(current.getByRole('status')).toHaveText('表示設定 · 送信中');
 const waiting=waitPolicyResult(dialog,id,true);await call(page,'releaseSend');expect(await waiting).toBe(id);await expect(current.getByRole('status')).toHaveText('表示設定 · 完了');
});

test('author updates retain local disclosure and fetch the latest body only when explicitly opened',async({page,soda})=>{
 await prepare(page,soda);await call(page,'add');const disclosure=page.locator('.display-disclosure').filter({hasText:'作業パネル'}),tray=page.locator('.display-tray').getByRole('button',{name:'作業パネル',exact:true});await expect(page.frameLocator('iframe').getByRole('textbox',{name:'Title'})).toBeVisible();await disclosure.click();await expect(page.locator('iframe')).toHaveCount(0);const reads=(await tape(page,'reads')).length;
 await call(page,'update');await expect(page.locator('iframe')).toHaveCount(0);expect(await tape(page,'reads')).toHaveLength(reads);
 await tray.click();await expect(page.frameLocator('iframe').getByText('Updated body')).toBeVisible();await expect.poll(()=>tape(page,'reads')).toHaveLength(reads+1);
 await call(page,'remove');await call(page,'add','panel',true);await expect(page.frameLocator('iframe').getByText('Updated body')).toBeVisible();await call(page,'update');await expect(disclosure).toHaveAttribute('aria-expanded','true');await expect(page.frameLocator('iframe').getByText('Updated body')).toBeVisible();
});

test('same side selection closes the old renderer before restoring the same version',async({page,soda})=>{
 await prepare(page,soda);const first=await call(page,'add','panel',false,'script-html');await expect(page.getByRole('button',{name:'操作を始める'})).toBeEnabled();await page.getByRole('button',{name:'操作を始める'}).click();
 const second=await call(page,'add');const tray=page.locator('.display-tray');await tray.getByRole('button',{name:'作業パネル'}).nth(1).click();await expect(page.locator(`.display-surface[data-display-id="${first}"] iframe`)).toHaveCount(0);await expect(page.locator(`.display-surface[data-display-id="${second}"] iframe`)).toHaveCount(1);
 await tray.getByRole('button',{name:'作業パネル'}).first().click();const restored=page.locator(`.display-surface[data-display-id="${first}"]`);await expect(restored.getByRole('button',{name:'操作を始める'})).toBeEnabled();await expect(restored.locator('iframe')).toHaveAttribute('tabindex','-1');
 await expect.poll(async()=>{const events=(await tape(page,'resources')) as string[];const closed=events.lastIndexOf(`${first}:closed`),ready=events.lastIndexOf(`${first}:ready`);return closed>=0&&ready>closed;}).toBe(true);
});

test('version replacement cancels an unfinished drag and storage failure is visible',async({page,soda})=>{
 await prepare(page,soda);await call(page,'paint');await call(page,'add');const panel=page.locator('.ordinary-face[data-placement=right]'),grip=panel.getByRole('button',{name:'表示面を移動'});await expect(grip).toBeVisible();
 const from=await grip.boundingBox(),area=await page.locator('.ordinary-layout').boundingBox();if(!from||!area)throw Error('missing drag geometry');
 await page.mouse.move(from.x+from.width/2,from.y+from.height/2);await page.mouse.down();await page.mouse.move(area.x+5,area.y+area.height/2,{steps:4});
 await call(page,'update');await page.mouse.up();await expect(page.locator('.ordinary-face[data-placement=right]')).toBeVisible();
 await page.getByRole('button',{name:'表示面',exact:true}).click();await page.locator('.display-layout-menu').getByLabel('場所').first().selectOption('left');await expect(page.getByRole('status').filter({hasText:'保存できませんでした'})).toBeVisible();
});
