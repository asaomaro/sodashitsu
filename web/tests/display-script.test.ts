import { beforeAll, afterAll, describe, expect, it } from 'vitest';
import { chromium, type Browser, type Page } from '@playwright/test';
import { build } from 'vite';
import { resolve } from 'node:path';

// Script DOM/API producer only. T4/T5 test actual opaque pages/CSP/one parent port.
let browser: Browser, code: string;
interface Fixture { renderer: { render(value: unknown): void; prefixState(value:boolean,request_id:number):void; data(value: unknown): void; close(): void }; events: unknown[]; receive(raw: string): void }
beforeAll(async () => {
  const entry = resolve('tests/.display-script-test-entry.js');
  const result = await build({ configFile: false, logLevel: 'silent',
    plugins: [{ name: 'test-entry', resolveId(id) { if (id === entry) return id; }, load(id) {
      if (id === entry) return `import {mountScript} from ${JSON.stringify(resolve('src/display-frame/script.ts'))};
        import {exactJSON} from ${JSON.stringify(resolve('src/display-frame/protocol.ts'))};
        globalThis.events=[];let nextPrefixId=0; globalThis.renderer=mountScript(window,document.getElementById('root'),{
          action: value=>events.push(value),escape:()=>events.push('escape'),prefixStart:()=>{events.push('prefix-start');return ++nextPrefixId},prefixKey:input=>{events.push({prefix:input});return ++nextPrefixId},directActivity:()=>events.push('activity'),viewportMaximize:value=>{events.push({maximized:value});return true},fail:()=>{events.push('failed');renderer.close();}});
        globalThis.receive=raw=>renderer.data(exactJSON(raw));`;
    } }], build: { lib: { entry, name: 'ScriptProducerFixture', formats: ['iife'] }, write: false, minify: false, target: 'es2022' },
  });
  const builds = Array.isArray(result) ? result : [result];
  if (builds.length !== 1 || !('output' in builds[0]!) || builds[0]!.output.length !== 1 || builds[0]!.output[0]?.type !== 'chunk') throw Error('expected one self-contained fixture');
  code = builds[0]!.output[0].code; browser = await chromium.launch({ headless: true });
}, 15000);
afterAll(async () => { await browser?.close(); });
async function fixture(run: (page: Page) => Promise<void>) {
  const page = await browser.newPage();
  try { await page.route('https://evil.test/**', route => route.abort()); await page.setContent('<main id="root"></main>'); await page.addScriptTag({ content: code }); await run(page); }
  finally { await page.close(); }
}
const render = (page: Page, content: string) => page.evaluate(content => {
  (window as unknown as Fixture).renderer.render({ type: 'render', appearance:{dark:true,vars:{'--soda-bg':'#123456'},buttonTheme:'none',buttonCss:'',scrollbarCss:''}, viewportMaximize:true, format: 'script-html', content });
}, content);
describe('script DOM/API producer', () => {
  it('installs only immutable soda.action before author inline execution in document order', async () => {
    await fixture(async page => {
      await render(page, '<p id="result"></p><script>document.getElementById("result").textContent=Object.keys(soda).join(",");soda.action("first",{a:"1"});</script><script>soda.action("second");</script>');
      expect(await page.locator('#result').textContent()).toBe('theme,features,maximize,onMessage,action');
      expect(await page.evaluate(() => (window as unknown as Fixture).events)).toEqual([{ action: 'first', data: { a: '1' } }, { action: 'second' }]);
      expect(await page.evaluate(() => ({ frozen: Object.isFrozen((window as unknown as { soda: unknown }).soda), descriptor: Object.getOwnPropertyDescriptor(window, 'soda')?.writable }))).toEqual({ frozen: true, descriptor: false });
    });
  });
  it('applies initial theme before script and preserves old frozen snapshots on update',async()=>{
    await fixture(async page=>{
      await render(page,'<script>window.first=soda.theme;events.push({initial:soda.theme.vars["--soda-bg"],feature:soda.features.viewportMaximize});soda.onMessage(m=>events.push(m));soda.maximize(true);</script>');
      expect(await page.evaluate(()=>(window as unknown as Fixture).events)).toContainEqual({initial:'#123456',feature:true});
      await page.evaluate(()=>{const r=(window as any).renderer;r.theme({dark:false,vars:{'--soda-bg':'#abcdef'},buttonTheme:'none',buttonCss:'',scrollbarCss:''});r.viewportState(true);});
      expect(await page.evaluate(()=>({old:(window as any).first.vars['--soda-bg'],current:(window as any).soda.theme.vars['--soda-bg'],frozen:Object.isFrozen((window as any).first)}))).toEqual({old:'#123456',current:'#abcdef',frozen:true});
      expect(await page.evaluate(()=>(window as unknown as Fixture).events)).toContainEqual({type:'viewport-state',maximized:true});
    });
  });
  it('uses captured theme setters even when the author changes their prototypes',async()=>{
    await fixture(async page=>{
      await render(page,'<p>author</p>');
      const result=await page.evaluate(()=>{
        const r=(window as any).renderer;
        const originalSet=CSSStyleDeclaration.prototype.setProperty;
        const originalFreeze=Object.freeze,originalKeys=Object.keys;
        try {
          CSSStyleDeclaration.prototype.setProperty=function(){throw Error('poisoned');};
          Object.freeze=()=>{throw Error('poisoned');};Object.keys=()=>{throw Error('poisoned');};
          r.theme({dark:false,vars:{'--soda-bg':'#fedcba'},buttonTheme:'none',buttonCss:'',scrollbarCss:''});
        } finally {CSSStyleDeclaration.prototype.setProperty=originalSet;Object.freeze=originalFreeze;Object.keys=originalKeys;}
        return {css:document.documentElement.style.getPropertyValue('--soda-bg'),snapshot:(window as any).soda.theme.vars['--soda-bg']};
      });
      expect(result).toEqual({css:'#fedcba',snapshot:'#fedcba'});
    });
  });
  it('direct script receives Escape while trusted prefix keys are consumed', async()=>{
    await fixture(async page=>{
      await page.evaluate(()=>{(window as unknown as Fixture).renderer.render({type:'render',appearance:{dark:true,vars:{'--soda-bg':'#123456'},buttonTheme:'none',buttonCss:'',scrollbarCss:''},viewportMaximize:true,format:'script-html',content:'<input id="field"><script>window.addEventListener("keydown",e=>{if(e.key==="Escape")events.push("author-escape")})</script>',direct:true,prefix:{key:'b',ctrl:true,alt:false,shift:false,meta:false}});});
      await page.locator('#field').focus();await page.keyboard.press('Escape');await page.keyboard.press('Control+b');await page.keyboard.press('n');
      const events=await page.evaluate(()=>(window as unknown as Fixture).events);
      expect(events).toContain('author-escape');expect(events).not.toContain('escape');expect(events).toContain('prefix-start');
      expect(events).toContainEqual({prefix:{key:'n',code:'KeyN',ctrl:false,alt:false,shift:false,meta:false}});
    });
  });
  it('does not let a delayed old state reply clear the next trusted prefix cycle',async()=>{
    await fixture(async page=>{
      await page.evaluate(()=>{(window as unknown as Fixture).renderer.render({type:'render',appearance:{dark:true,vars:{'--soda-bg':'#123456'},buttonTheme:'none',buttonCss:'',scrollbarCss:''},viewportMaximize:true,format:'script-html',content:'<input id="field"><script>window.addEventListener("keydown",e=>{if(e.key==="c")events.push("author-c")})</script>',direct:true,prefix:{key:'b',ctrl:true,alt:false,shift:false,meta:false}});});
      await page.locator('#field').focus();
      await page.keyboard.press('Control+b');await page.keyboard.press('n');
      await page.keyboard.press('Control+b');
      await page.evaluate(()=>(window as unknown as Fixture).renderer.prefixState(false,2));
      await page.keyboard.press('c');
      const events=await page.evaluate(()=>(window as unknown as Fixture).events);
      expect(events.filter(e=>e==='prefix-start')).toHaveLength(2);
      expect(events).toContainEqual({prefix:{key:'c',code:'KeyC',ctrl:false,alt:false,shift:false,meta:false}});
      expect(events).not.toContain('author-c');
    });
  });
  it('keeps a genuine prefix double press as a consumed prefix-key',async()=>{
    await fixture(async page=>{
      await page.evaluate(()=>{(window as unknown as Fixture).renderer.render({type:'render',appearance:{dark:true,vars:{'--soda-bg':'#123456'},buttonTheme:'none',buttonCss:'',scrollbarCss:''},viewportMaximize:true,format:'script-html',content:'<input id="field">',direct:true,prefix:{key:'b',ctrl:true,alt:false,shift:false,meta:false}});});
      await page.locator('#field').focus();await page.keyboard.press('Control+b');await page.keyboard.press('Control+b');
      const events=await page.evaluate(()=>(window as unknown as Fixture).events);
      expect(events.filter(e=>e==='prefix-start')).toHaveLength(1);
      expect(events).toContainEqual({prefix:{key:'b',code:'KeyB',ctrl:true,alt:false,shift:false,meta:false}});
    });
  });
  it('direct prefix uses captured event getters and Reflect.apply after author prototype edits',async()=>{
    await fixture(async page=>{
      await page.evaluate(()=>{(window as unknown as Fixture).renderer.render({type:'render',appearance:{dark:true,vars:{'--soda-bg':'#123456'},buttonTheme:'none',buttonCss:'',scrollbarCss:''},viewportMaximize:true,format:'script-html',content:`<input id="field"><script>
        const oldCall=Function.prototype.call;const oldKey=Object.getOwnPropertyDescriptor(KeyboardEvent.prototype,'key');
        window.addEventListener('keyup',()=>{Function.prototype.call=oldCall;if(oldKey)Object.defineProperty(KeyboardEvent.prototype,'key',oldKey)},{once:true});
        Object.defineProperty(KeyboardEvent.prototype,'key',{configurable:true,get(){return 'forged'}});
        Function.prototype.call=function(){throw Error('poisoned call')};
      </script>`,direct:true,prefix:{key:'b',ctrl:true,alt:false,shift:false,meta:false}});});
      await page.locator('#field').focus();await page.keyboard.press('Control+b');
      expect(await page.evaluate(()=>(window as unknown as Fixture).events)).toContain('prefix-start');
    });
  });
  it('rejects bad action names/fields and acts only between one render and close', async () => {
    await fixture(async page => {
      expect(await page.evaluate(() => (window as unknown as { soda: { action(name: string): boolean } }).soda.action('early'))).toBe(false);
      await render(page, '<p id="result"></p><script>document.getElementById("result").textContent=[soda.action("bad name"),soda.action("go",{x:1}),soda.action("go",{x:"界".repeat(2800)}),soda.action("ok",{x:"a"})].join(",");</script>');
      expect(await page.locator('#result').textContent()).toBe('false,false,false,true');
      expect(await page.evaluate(() => (window as unknown as Fixture).events)).toEqual([{ action: 'ok', data: { x: 'a' } }]);
      await expect(render(page, '<b>twice</b>')).rejects.toThrow('invalid current protocol');
      await page.evaluate(() => (window as unknown as Fixture).renderer.close());
      expect(await page.locator('#root').textContent()).toBe('');
      expect(await page.evaluate(() => (window as unknown as { soda: { action(name: string): boolean } }).soda.action('late'))).toBe(false);
    });
  });
  it('delivers exact BigInt as a message without host/source objects even after author replaces JSON/BigInt/Number helpers', async () => {
    await fixture(async page => {
      await render(page, '<p id="result"></p><script>addEventListener("message",event=>{document.getElementById("result").textContent=typeof event.data.x+":"+String(event.data.x)+":"+String(event.source);}); JSON.parse=()=>({x:0});window.BigInt=()=>0;Number.isSafeInteger=()=>true;Number.isFinite=()=>false;</script>');
      await page.evaluate(() => (window as unknown as Fixture).receive('{"x":18446744073709551615}'));
      expect(await page.locator('#result').textContent()).toBe('bigint:18446744073709551615:null');
    });
  });
  it('captures trusted Escape before author listeners and ignores synthetic key events', async () => {
    await fixture(async page => {
      await render(page, '<input aria-label="author"><script>addEventListener("keydown",event=>{if(event.key==="Escape")soda.action("author_escape");},{capture:true});</script>');
      await page.locator('input').evaluate(element => element.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })));
      expect(await page.evaluate(() => (window as unknown as Fixture).events)).toEqual([{ action: 'author_escape' }]);
      await page.locator('input').focus(); await page.keyboard.press('Escape');
      expect(await page.evaluate(() => (window as unknown as Fixture).events)).toEqual([{ action: 'author_escape' }, 'escape']);
    });
  });
  it('never turns external script references into a loader or exposes a host API', async () => {
    await fixture(async page => {
      const requests: string[] = []; page.on('request', request => requests.push(request.url()));
      await render(page, '<script src="https://evil.test/code.js">soda.action("unexpected");</script><p>inline only</p>');
      expect(await page.locator('p').textContent()).toBe('inline only'); expect(requests).toEqual([]);
      expect(await page.evaluate(() => (window as unknown as Fixture).events)).toEqual([]);
    });
  });
  it('reports fixed render failure on author errors, clears the DOM, and does not accept data after close', async () => {
    await fixture(async page => {
      await render(page, '<p>before</p><script>throw Error("private-author-text");</script><script>soda.action("after");</script>');
      expect(await page.evaluate(() => (window as unknown as Fixture).events)).toEqual(['failed']); expect(await page.locator('#root').textContent()).toBe('');
      await expect(page.evaluate(() => (window as unknown as Fixture).renderer.data({ x: 1 }))).rejects.toThrow('invalid current protocol');
    });
  });
});
