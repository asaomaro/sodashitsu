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
