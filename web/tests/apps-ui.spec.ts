import {test,type Harness} from './harness';
import {expect,type Page} from '@playwright/test';
import {build} from 'vite';
import vue from '@vitejs/plugin-vue';
import {resolve} from 'node:path';
let code:string,css:string;
test.beforeAll(async()=>{
 const result=await build({configFile:false,logLevel:'silent',plugins:[vue()],define:{'process.env.NODE_ENV':'"production"'},build:{target:'es2022',lib:{entry:resolve('tests/fixtures/apps-ui.ts'),name:'AppsUIFixture',formats:['iife']},write:false}});
 const outputs=(Array.isArray(result)?result:[result]).flatMap(r=>'output' in r?r.output:[]);
 const chunks=outputs.filter(o=>o.type==='chunk');if(chunks.length!==1||chunks[0]?.type!=='chunk')throw Error('single fixture chunk required');code=chunks[0].code;
 css=outputs.filter(o=>o.type==='asset'&&o.fileName.endsWith('.css')).map(o=>o.type==='asset'?String(o.source):'').join('\n');
});
async function prepare(page:Page,soda:Harness){await page.goto(soda.url);await page.evaluate(()=>{document.body.innerHTML='<div id="fixture"></div>';for(const link of document.querySelectorAll('link[rel=stylesheet]'))link.remove();});await page.evaluate(css=>{const style=document.createElement('style');style.textContent=css;document.head.append(style);},css);await page.evaluate(code);}
async function call(page:Page,method:string,...args:unknown[]){return page.evaluate(({method,args})=>(globalThis as any).appsUI[method](...args),{method,args});}
const tape=(page:Page,key:string)=>page.evaluate(key=>(globalThis as any).appsUI[key],key);
test('selected main and UUID view mount once; unselected mobile never reads or becomes ready',async({page,soda})=>{
 await prepare(page,soda);await call(page,'load');await expect(page.locator('iframe')).toHaveCount(2);await expect(page.frameLocator('.app-region-center iframe').getByLabel('App input')).toBeVisible();
 await expect.poll(()=>tape(page,'reads')).toHaveLength(2);expect(await tape(page,'reads')).not.toContain('sdk-mobile');
 await call(page,'narrow',true);await expect.poll(()=>tape(page,'reads')).toHaveLength(3);expect(await tape(page,'reads')).toContain('sdk-mobile');await expect(page.locator('iframe')).toHaveCount(2);
 await page.getByRole('button',{name:'ビューを閉じる',exact:true}).click();expect(await tape(page,'closes')).toEqual(['view']);expect(await tape(page,'mutations')).toEqual([]);await expect(page.locator('iframe')).toHaveCount(2);
});
test('disclosure releases the frame and explicit opening reads it again; inactive closes all resources',async({page,soda})=>{
 await prepare(page,soda);await call(page,'load');const heading=page.getByRole('button',{name:'アプリ例',exact:true});await expect(page.locator('iframe')).toHaveCount(2);
 await heading.click();await expect(page.locator('iframe')).toHaveCount(1);await expect(heading).toHaveAttribute('aria-expanded','false');await heading.click();await expect(page.locator('iframe')).toHaveCount(2);await expect.poll(()=>tape(page,'reads')).toHaveLength(3);
 await call(page,'inactive');await expect(page.locator('iframe')).toHaveCount(0);await expect(page.getByText('拡張が停止中、または現在の対象外です。')).toHaveCount(2);
});
test('all fixed placements keep headings and the center reachable at desktop and narrow widths',async({page,soda})=>{
 await prepare(page,soda);
 for(const width of [1100,390]){await page.setViewportSize({width,height:820});for(const position of ['left','right','top','bottom','float','band-top','band-bottom']){
  await call(page,'placement',position);await expect(page.locator(`.app-view-host[data-placement="${position}"]`)).toBeVisible();await expect(page.getByRole('button',{name:'ビューを閉じる',exact:true})).toBeInViewport();
  const boxes=await page.evaluate(()=>({center:document.querySelector('.app-region-center')!.getBoundingClientRect().toJSON(),scroll:document.documentElement.scrollWidth,width:innerWidth}));expect(boxes.center.width).toBeGreaterThanOrEqual(120);expect(boxes.center.height).toBeGreaterThanOrEqual(120);expect(boxes.scroll).toBeLessThanOrEqual(boxes.width);
 }}
});
test('script engagement uses the shared trusted focus owner and Escape restores its live heading',async({page,soda})=>{
 await prepare(page,soda);await call(page,'script');const center=page.locator('.app-region-center'),start=center.getByRole('button',{name:'操作を始める',exact:true}),head=center.getByRole('button',{name:'アプリ例',exact:true});
 await expect(start).toBeEnabled();await start.dispatchEvent('click');await expect(start).toBeVisible();await start.click();await expect(start).toHaveCount(0);const input=page.frameLocator('.app-region-center iframe').getByLabel('App input');await input.fill('inside');await input.press('Escape');await expect(head).toBeFocused();await expect(start).toBeVisible();
 await call(page,'blocked',true);await expect(head).toBeDisabled();await expect(center.locator('.display-frame')).toHaveAttribute('inert','');
});
