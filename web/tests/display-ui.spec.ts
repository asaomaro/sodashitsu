import {test,type Harness} from './harness';
import {expect,type Page} from '@playwright/test';
import {build} from 'vite';
import vue from '@vitejs/plugin-vue';
import {resolve} from 'node:path';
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
}
async function call(page:Page,method:string,...args:unknown[]){return page.evaluate(({method,args})=>(globalThis as any).ui[method](...args),{method,args});}
const tape=(page:Page,key:string)=>page.evaluate(key=>(globalThis as any).ui[key],key);
test('static panel and band preserve the terminal widget and focus through metadata and body changes',async({page,soda})=>{
 await prepare(page,soda);
 await page.locator('.terminal-host textarea').evaluate(element=>{(window as any).originalTerminal=element;(element as HTMLElement).focus();});
 await call(page,'add');await call(page,'add','band');
 await expect(page.frameLocator('.display-panels iframe').getByRole('textbox',{name:'Title'})).toBeVisible();
 await expect(page.locator('.terminal-host textarea')).toBeFocused();
 const boxes=await page.evaluate(()=>({terminal:document.querySelector('.pane-terminal')!.getBoundingClientRect().toJSON(),panel:document.querySelector('.display-panels')!.getBoundingClientRect().toJSON(),bands:document.querySelector('.display-bands')!.getBoundingClientRect().toJSON()}));
 expect(boxes.panel.x).toBeGreaterThanOrEqual(boxes.terminal.right);expect(boxes.bands.bottom).toBeLessThanOrEqual(boxes.terminal.y);
 await expect(page.locator('.display-owner').first()).toContainText('contract-fixture · 全体');
 await call(page,'refresh');await call(page,'update');
 await expect(page.frameLocator('.display-panels iframe').getByText('Updated body')).toBeVisible();
 expect(await page.evaluate(()=>document.querySelector('.terminal-host textarea')===(window as any).originalTerminal)).toBe(true);
 await expect(page.locator('.terminal-host textarea')).toBeFocused();
});
test('native disclosure closes the frame and reopening reads the current body without optimistic dismiss',async({page,soda})=>{
 await prepare(page,soda);await call(page,'add');
 const disclosure=page.getByRole('button',{name:'作業パネル',exact:true});
 await expect(page.locator('.display-panels iframe')).toHaveCount(1);
 await expect(disclosure).toHaveAttribute('aria-expanded','true');
 const id=await disclosure.getAttribute('aria-controls');expect(id).toBeTruthy();
 await disclosure.click();await expect(disclosure).toHaveAttribute('aria-expanded','false');await expect(page.locator('.display-panels iframe')).toHaveCount(0);
 await expect(page.locator('#'+id)).toBeHidden();
 await disclosure.click();await expect(disclosure).toHaveAttribute('aria-expanded','true');await expect(page.frameLocator('iframe').getByRole('textbox',{name:'Title'})).toBeVisible();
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
 const boxes=await page.evaluate(()=>({terminal:document.querySelector('.pane-terminal')!.getBoundingClientRect().toJSON(),panel:document.querySelector('.display-panels')!.getBoundingClientRect().toJSON(),scroll:document.documentElement.scrollWidth,width:innerWidth}));
 expect(boxes.panel.y).toBeGreaterThanOrEqual(boxes.terminal.bottom);expect(boxes.scroll).toBeLessThanOrEqual(boxes.width);
 await expect(page.getByRole('button',{name:'表示を閉じる',exact:true})).toBeInViewport();
});

test('minimum-height pane keeps the terminal inside its actual available content height',async({page,soda})=>{
 await prepare(page,soda);
 await page.locator('#fixture').evaluate(element=>{element.style.height='120px';});
 const boxes=await page.evaluate(()=>({content:document.querySelector('.pane-content')!.getBoundingClientRect().toJSON(),terminal:document.querySelector('.terminal-host')!.getBoundingClientRect().toJSON()}));
 expect(boxes.terminal.height).toBeGreaterThan(20);expect(boxes.terminal.bottom).toBeLessThanOrEqual(boxes.content.bottom+.5);
});
test('narrow terminal without display panels uses the full available pane height',async({page,soda})=>{
 await page.setViewportSize({width:390,height:700});await prepare(page,soda);
 const boxes=await page.evaluate(()=>({content:document.querySelector('.pane-content')!.getBoundingClientRect().toJSON(),terminal:document.querySelector('.pane-terminal')!.getBoundingClientRect().toJSON()}));
 expect(boxes.terminal.height).toBeGreaterThan(600);expect(boxes.terminal.height).toBeCloseTo(boxes.content.height,0);
});

test('script interaction starts only after a trusted parent gesture and Escape restores the live head',async({page,soda})=>{
 await prepare(page,soda);await call(page,'body','<label>Script text<input></label><script>document.addEventListener("keydown",e=>{if(e.key==="Escape")e.stopImmediatePropagation()},true)</script>');await call(page,'add','panel',false,'script-html');
 const start=page.getByRole('button',{name:'操作を始める',exact:true}),head=page.getByRole('button',{name:'作業パネル',exact:true}),frame=page.frameLocator('iframe');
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
 await call(page,'add','panel',false,'script-html');await expect.poll(()=>tape(page,'mutations')).toHaveLength(2);await expect(page.locator('iframe')).toHaveCount(0);
 await expect(page.locator('#outside')).toBeFocused();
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
 await prepare(page,soda);await call(page,'body','<label>Script text<input></label>');for(let i=0;i<4;i++)await call(page,'add','panel',false,'script-html');
 const last=page.locator('.display-panels .display-surface').last(),start=last.getByRole('button',{name:'操作を始める'});
 await expect(last.frameLocator('iframe').getByRole('textbox',{name:'Script text'})).toHaveCount(1);await expect(start).toBeDisabled();await page.locator('.display-panels').evaluate(element=>{element.scrollTop=element.scrollHeight;});await expect(start).toBeEnabled();await start.click();await expect(start).toHaveCount(0);
 await page.locator('.display-panels').evaluate(element=>{element.scrollTop=0;});await expect(start).toBeVisible();await expect(start).toBeDisabled();await expect(last.locator('iframe')).toHaveAttribute('tabindex','-1');
});

test('a child window focus attempt returns to the live static frame that previously held keyboard focus',async({page,soda})=>{
 await prepare(page,soda);await call(page,'add');await expect(page.frameLocator('iframe').getByRole('textbox',{name:'Title'})).toBeVisible();
 await call(page,'body','<p>Script focus target</p>');await call(page,'add','panel',false,'script-html');await expect(page.getByRole('button',{name:'操作を始める'})).toBeEnabled();
 const first=page.frameLocator('iframe').first().getByRole('textbox',{name:'Title'});await first.click();await expect(first).toBeFocused();
 await page.evaluate(()=>new Promise(resolve=>setTimeout(resolve,0)));
 // Suppress later parent notifications in this fixture: the bounded fallback
 // must still observe real focus moving between child windows.
 await page.evaluate(()=>{window.addEventListener('blur',event=>event.stopImmediatePropagation(),true);window.addEventListener('focusin',event=>event.stopImmediatePropagation(),true);});
 await page.locator('.display-frame').last().evaluate(element=>element.removeAttribute('inert'));
 const child=page.frames().find(frame=>frame.url().includes('/display/script.html'))!;
 // Real child Window.focus, with the fixture's inert barrier deliberately removed.
 await child.evaluate(()=>window.focus());await expect(first).toBeFocused();expect(await tape(page,'mutations')).toEqual([]);
});
