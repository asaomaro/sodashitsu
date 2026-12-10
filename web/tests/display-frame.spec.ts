import { test, type Harness } from './harness';
import { expect, type Page } from '@playwright/test';
import { build } from 'vite';
import { resolve } from 'node:path';
import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import type { FrameHost } from '../src/display-frame/host';

interface Fixture { host: FrameHost; events: unknown[]; frameFactory(mode: 'static' | 'script', dropPing?: boolean, holdHello?: boolean): void; tape: { type: string; id: string }[];
  heldHello: Record<string, unknown> | null; holdHello: boolean; loadSeen: boolean; probes: number; channelCount: number; closeOnAction: boolean }
let code: string;
test.beforeAll(async () => {
  const entry = resolve('tests/.display-frame-host-entry.js');
  const result = await build({ configFile: false, logLevel: 'silent', plugins: [{ name: 'host-fixture', resolveId(id) { if (id === entry) return id; }, load(id) {
    if (id === entry) return `import {FrameHost} from ${JSON.stringify(resolve('src/display-frame/host.ts'))};
      const NativeChannel=window.MessageChannel;
      globalThis.frameFactory=(mode,dropPing=false,hold=false)=>{
        globalThis.events=[];globalThis.tape=[];globalThis.heldHello=null;globalThis.holdHello=hold;
        globalThis.loadSeen=false;globalThis.probes=0;globalThis.channelCount=0;
        window.addEventListener('message',event=>{
          if(event.data?.type==='probe-done'){globalThis.probes++;return;}
          if(globalThis.holdHello && event.origin==='null' && event.source===globalThis.host.element.contentWindow && event.data?.type==='soda.display.hello' && event.data.protocol===1 && event.data.mode===mode && event.data.nonce===new URL(host.element.src).hash.slice(1)){
            globalThis.heldHello=event.data;event.stopImmediatePropagation();
          }
        },true);
        window.MessageChannel=class extends NativeChannel {constructor(){super();
          globalThis.channelCount++;
          const post=this.port1.postMessage.bind(this.port1);
          this.port1.postMessage=message=>{if(message.type==='ping'){tape.push(message);if(dropPing)return;}post(message);};
          this.port1.addEventListener('message',event=>{if(event.data.type==='pong')tape.push(event.data);});
        }};
        globalThis.host=new FrameHost(document.getElementById('frames'),mode,{
          ready:()=>events.push('ready'),action:value=>{events.push(value);if(globalThis.closeOnAction){globalThis.closeOnAction=false;host.close();}},
          escape:()=>{events.push('escape');document.getElementById('head').focus();},failed:reason=>events.push(reason)});
        host.element.addEventListener('load',()=>{globalThis.loadSeen=true;});
      };`;
  } }], build: { target: 'es2022', lib: { entry, name: 'HostFixture', formats: ['iife'] }, write: false } });
  const builds = Array.isArray(result) ? result : [result];
  if (builds.length !== 1 || !('output' in builds[0]!) || builds[0]!.output.length !== 1 || builds[0]!.output[0]?.type !== 'chunk') throw Error('expected self-contained host fixture');
  code = builds[0]!.output[0].code;
});
async function prepare(page: Page, soda: Harness, mode: 'static' | 'script', dropPing = false) {
  await page.goto(soda.url);
  // CDP fixture setup evaluates this current compiled producer; no test endpoint or
  // author body is added to the product/public URL, and native HTTP serves the frame.
  await page.evaluate(() => { document.body.innerHTML = '<button id="head">表示の見出し</button><div id="frames"></div>'; document.getElementById('head')!.focus(); });
  await page.evaluate(code);
  await page.evaluate(({ mode, dropPing }) => (window as unknown as Fixture).frameFactory(mode, dropPing), { mode, dropPing });
  await expect.poll(() => page.evaluate(() => (window as unknown as Fixture).events)).toEqual(['ready']);
}
const render = (page: Page, content: string, format: 'text' | 'markdown' | 'html' | 'script-html') => page.evaluate(({ content, format }) => (window as unknown as Fixture).host.render(format, content, {dark:true,vars:{'--soda-bg':'#123456'},buttonTheme:'none',buttonCss:'',scrollbarCss:''}, true), { content, format });
const events = (page: Page) => page.evaluate(() => (window as unknown as Fixture).events);

test('fixed public pages have distinct CSP/sandbox/permissions and no external script bridge entry', async ({ page, soda }) => {
  const main = await page.request.get(soda.url);
  expect(main.headers()['content-security-policy']).toContain("frame-src 'self'");
  expect(main.headers()['content-security-policy']!.split(';').map(s => s.trim()).find(s => s.startsWith('script-src '))).toBe("script-src 'self'");
  expect(main.headers()['x-frame-options']).toBe('DENY');
  for (const mode of ['static', 'script']) {
    const response = await page.request.get(soda.url + `/display/${mode}.html`);
    expect(response.status()).toBe(200);
    const headers = response.headers(), csp = headers['content-security-policy']!;
    expect(headers['cache-control']).toBe('no-store'); expect(headers['x-content-type-options']).toBe('nosniff'); expect(headers['referrer-policy']).toBe('no-referrer');
    expect(headers['permissions-policy']).toContain('clipboard-read=()'); expect(headers['x-frame-options']).toBeUndefined();
    expect(csp).toContain("frame-ancestors 'self'"); expect(csp).toContain("form-action 'none'"); expect(csp).not.toContain('allow-same-origin'); expect(csp).not.toContain('unsafe-eval');
    const directives = csp.split(';').map(s => s.trim());
    if (mode === 'static') {
      expect(directives.find(s => s.startsWith('sandbox '))).toBe('sandbox allow-scripts allow-forms');
      const scripts = [...(await response.text()).matchAll(/<script>([\s\S]*?)<\/script>/g)];
      expect(scripts).toHaveLength(1);
      const digest = createHash('sha256').update(scripts[0]![1]!, 'utf8').digest('base64');
      expect(directives.find(s => s.startsWith('script-src '))).toBe("script-src 'sha256-" + digest + "'");
    }
    else { expect(directives.find(s => s.startsWith('sandbox '))).toBe('sandbox allow-scripts'); expect(directives.find(s => s.startsWith('script-src '))).toBe("script-src 'unsafe-inline'"); }
  }
  for (const path of ['/assets/display-script.js', '/assets/display-static.js', '/display/static.sha256', '/display/author.html', '/display/static.html?nonce=x']) expect((await page.request.get(soda.url + path)).ok()).toBe(false);
});

test('actual static text preserves line breaks and spaces with original pre-wrap style', async ({page,soda})=>{
  await prepare(page,soda,'static');
  const value='first  spaced\n    indented\nlast';
  expect(await render(page,value,'text')).toBe(true);
  const pre=page.frameLocator('iframe').locator('#display-root > pre.soda-text');
  await expect(pre).toHaveText(value);
  expect(await pre.evaluate(el=>getComputedStyle(el).whiteSpace)).toBe('pre-wrap');
});

test('actual static opaque frame binds blank once, renders sanitized Markdown, and submits trusted string fields', async ({ page, soda }) => {
  await prepare(page, soda, 'static');
  const frame = page.frameLocator('iframe');
  await expect(frame.locator('#display-root')).toBeEmpty(); await expect(page.locator('#head')).toBeFocused();
  expect(await render(page, '# Hello\n\n<form data-soda-action="save"><label>Title<input name="title" value="before"></label><button name="save" value="yes">保存</button></form>\n<script>window.leak=1</script><img src="https://evil.test/x" onerror="window.leak=1">', 'markdown')).toBe(true);
  await expect(frame.getByRole('heading', { name: 'Hello' })).toBeVisible(); await expect(frame.locator('img')).not.toHaveAttribute('src');
  const child = page.frames().find(f => f.url().includes('/display/static.html'))!;
  expect(await child.evaluate(() => { try { void parent.document; return false; } catch { return self.origin === 'null'; } })).toBe(true);
  expect(await child.evaluate(() => 'leak' in window)).toBe(false);
  await frame.getByRole('textbox', { name: 'Title' }).fill('after'); await frame.getByRole('button', { name: '保存' }).click();
  await expect.poll(() => events(page)).toEqual(['ready', { action: 'save', data: { title: 'after', save: 'yes' } }]);
  expect(await render(page, 'duplicate', 'text')).toBe(false);
  expect(await page.evaluate(() => (window as unknown as Fixture).host.data('{}'))).toBe(false);
});

test('parent rejects real opaque wrong-window/wrong-nonce/wrong-protocol bootstrap before accepting one current port', async ({ page, soda }) => {
  await page.goto(soda.url);
  await page.evaluate(() => { document.body.innerHTML = '<button id="head">表示の見出し</button><div id="frames"></div>'; });
  await page.evaluate(code); await page.evaluate(() => (window as unknown as Fixture).frameFactory('static', false, true));
  await expect.poll(() => page.evaluate(() => { const f = window as unknown as Fixture; return !!f.heldHello && f.loadSeen; })).toBe(true);
  const hello = await page.evaluate(() => (window as unknown as Fixture).heldHello!);
  const child = page.frames().find(frame => frame.url().includes('/display/static.html'))!;
  await page.evaluate(() => { const frame = document.createElement('iframe'); frame.id = 'rogue'; frame.sandbox.add('allow-scripts', 'allow-forms'); frame.src = '/display/static.html#22222222-2222-4222-8222-222222222222'; document.body.append(frame); });
  const rogue = await page.locator('#rogue').elementHandle(); const rogueFrame = (await rogue!.contentFrame())!; await rogueFrame.waitForLoadState('load');
  let probes = 0;
  for (const [source, data] of [[rogueFrame, hello], [child, { ...hello, nonce: '33333333-3333-4333-8333-333333333333' }], [child, { ...hello, protocol: 2 }], [child, { ...hello, mode: 'script' }]] as const) {
    await source.evaluate(data => { parent.postMessage(data, new URL(location.href).origin); parent.postMessage({ type: 'probe-done' }, new URL(location.href).origin); }, data);
    await expect.poll(() => page.evaluate(() => (window as unknown as Fixture).probes)).toBe(++probes);
    expect(await page.evaluate(() => (window as unknown as Fixture).channelCount)).toBe(0);
  }
  await page.evaluate(hello => { const f = window as unknown as Fixture; window.dispatchEvent(new MessageEvent('message', { source: f.host.element.contentWindow, origin: 'https://wrong.test', data: hello })); }, hello);
  expect(await page.evaluate(() => (window as unknown as Fixture).channelCount)).toBe(0);
  await page.evaluate(() => { (window as unknown as Fixture).holdHello = false; });
  await child.evaluate(hello => parent.postMessage(hello, new URL(location.href).origin), hello);
  await expect.poll(() => events(page)).toEqual(['ready']); expect(await page.evaluate(() => (window as unknown as Fixture).channelCount)).toBe(1);
  await child.evaluate(hello => parent.postMessage(hello, new URL(location.href).origin), hello);
  expect(await page.evaluate(() => (window as unknown as Fixture).channelCount)).toBe(1);
});

test('actual script frame preserves 64bit data, blocks parent/auth networking/eval, and ignores public-window action forgeries', async ({ page, soda }) => {
  await prepare(page, soda, 'script');
  expect(await render(page, `<p id="value">waiting</p><p id="security"></p><button onclick="soda.action('go',{value:'ok'})">実行</button><script>
    addEventListener('message',event=>document.getElementById('value').textContent=typeof event.data.x+':'+String(event.data.x));
    let safe=[];try{void parent.document;safe.push('parent-open')}catch{safe.push('parent-denied')}
    try{eval('1');safe.push('eval-open')}catch{safe.push('eval-denied')}
    fetch('/api/v1/state').then(()=>safe.push('fetch-open'),()=>safe.push('fetch-denied')).finally(()=>document.getElementById('security').textContent=safe.join(','));
    parent.postMessage({type:'action',action:'forged'},'*');
    </script>`, 'script-html')).toBe(true);
  const frame = page.frameLocator('iframe');
  await expect(frame.locator('#security')).toHaveText('parent-denied,eval-denied,fetch-denied');
  expect(await page.evaluate(() => (window as unknown as Fixture).host.data('{"x":18446744073709551615}'))).toBe(true);
  await expect(frame.locator('#value')).toHaveText('bigint:18446744073709551615');
  await frame.getByRole('button', { name: '実行' }).click(); await expect.poll(() => events(page)).toEqual(['ready', { action: 'go', data: { value: 'ok' } }]);
});

test('static form is reachable from the parent head with Tab and submits with Enter', async ({ page, soda }) => {
  await prepare(page, soda, 'static');
  expect(await render(page, '<form data-soda-action="keyboard"><label>入力<input name="text" value=""></label><button>送信</button></form>', 'html')).toBe(true);
  const field = page.frameLocator('iframe').getByRole('textbox', { name: '入力' });
  await expect(page.locator('#head')).toBeFocused();
  for (let i = 0; i < 4; i++) {
    if (await field.evaluate(element => element.ownerDocument.activeElement === element)) break;
    await page.keyboard.press('Tab');
  }
  await expect(field).toBeFocused(); await page.keyboard.insertText('keyboard'); await page.keyboard.press('Enter');
  await expect.poll(() => events(page)).toEqual(['ready', { action: 'keyboard', data: { text: 'keyboard' } }]);
});

test('actual trusted Escape is captured before author code and returns focus to the live parent head', async ({ page, soda }) => {
  await prepare(page, soda, 'script');
  expect(await render(page, '<input aria-label="作者入力"><script>addEventListener("keydown",event=>{if(event.key==="Escape")soda.action("author_escape");},{capture:true});</script>', 'script-html')).toBe(true);
  await expect(page.locator('#head')).toBeFocused();
  await page.frameLocator('iframe').getByRole('textbox', { name: '作者入力' }).click(); await page.keyboard.press('Escape');
  await expect(page.locator('#head')).toBeFocused(); await expect.poll(() => events(page)).toEqual(['ready', 'escape']);
});

test('second iframe load closes the current realm and rejects old renderer/data observations', async ({ page, soda }) => {
  await prepare(page, soda, 'script');
  expect(await render(page, '<button onclick="location.href=\'about:blank\'">移動</button>', 'script-html')).toBe(true);
  await page.frameLocator('iframe').getByRole('button', { name: '移動' }).click();
  await expect(page.locator('iframe')).toHaveCount(0); await expect.poll(() => events(page)).toEqual(['ready', 'navigated']);
  expect(await page.evaluate(() => (window as unknown as Fixture).host.data('{}'))).toBe(false);
  expect(await render(page, 'stale', 'script-html')).toBe(false);
});

test('queued old port actions are discarded on close and cannot affect a replacement frame', async ({ page, soda }) => {
  await prepare(page, soda, 'script'); await page.evaluate(() => { (window as unknown as Fixture).closeOnAction = true; });
  expect(await render(page, '<script>soda.action("first");soda.action("stale");</script>', 'script-html')).toBe(true);
  await expect(page.locator('iframe')).toHaveCount(0); await expect.poll(() => events(page)).toEqual(['ready', { action: 'first' }]);
  await page.evaluate(() => (window as unknown as Fixture).frameFactory('script'));
  await expect.poll(() => events(page)).toEqual(['ready']); expect(await render(page, '<script>soda.action("current");</script>', 'script-html')).toBe(true);
  await expect.poll(() => events(page)).toEqual(['ready', { action: 'current' }]);
});

test('static excessive DOM reports only fixed render_failed and removes the frame', async ({ page, soda }) => {
  await prepare(page, soda, 'static');
  expect(await render(page, '<span></span>'.repeat(10001), 'html')).toBe(true);
  await expect(page.locator('iframe')).toHaveCount(0); await expect.poll(() => events(page)).toEqual(['ready', 'render_failed']);
});

test('visible frame ping has one pending ID, exact pong progress, and cleanup on close', async ({ page, soda }) => {
  test.setTimeout(25000);
  await prepare(page, soda, 'script'); await render(page, '<p>alive</p>', 'script-html');
  await expect.poll(() => page.evaluate(() => (window as unknown as Fixture).tape.filter(e => e.type === 'pong').length), { timeout: 16000 }).toBeGreaterThanOrEqual(6);
  const tape = await page.evaluate(() => (window as unknown as Fixture).tape);
  expect(tape.filter(e => e.type === 'pong').every(e => tape.some(p => p.type === 'ping' && p.id === e.id))).toBe(true);
  await expect(page.frameLocator('iframe').locator('p')).toHaveText('alive'); expect(await events(page)).toEqual(['ready']);
  await page.evaluate(() => (window as unknown as Fixture).host.close()); await expect(page.locator('iframe')).toHaveCount(0);
});

test('visible unanswered ping closes after the real deadline while hidden host keeps no pending ping', async ({ page, soda }) => {
  test.setTimeout(25000);
  await prepare(page, soda, 'script', true); await render(page, '<p>hidden</p>', 'script-html');
  await page.evaluate(() => (window as unknown as Fixture).host.setVisible(false));
  // A browser-side interval observes multiple real timer ticks rather than declaring
  // success after a sleep; the host should not send any ping while explicitly hidden.
  await page.evaluate(() => new Promise<void>(resolve => { let ticks = 0; const timer = setInterval(() => { if (++ticks === 3) { clearInterval(timer); resolve(); } }, 2000); }));
  expect(await page.evaluate(() => (window as unknown as Fixture).tape)).toEqual([]); await expect(page.locator('iframe')).toHaveCount(1);
  await page.evaluate(() => (window as unknown as Fixture).host.setVisible(true));
  await expect.poll(() => events(page), { timeout: 14000 }).toEqual(['ready', 'unresponsive']); await expect(page.locator('iframe')).toHaveCount(0);
  expect(await page.evaluate(() => (window as unknown as Fixture).tape.filter(e => e.type === 'ping').length)).toBe(1);
});

// Consumer-only timing proof: actual current FrameHost and served opaque script
// page, with explicit simulated author data. Actual SDK/Authority/artifact content
// acceptance is owned by artifacts-integration.spec.ts, not this fixture.
test('artifact example discards late closed epochs and old frame replies without stealing focus', async ({page,soda})=>{
 await prepare(page,soda,'script');
 await render(page,await readFile(resolve('../packages/extension-sdk/examples/artifact.html'),'utf8'),'script-html');
 const frame=page.frameLocator('iframe');
 const open=frame.getByRole('button',{name:'成果物を開く',exact:true}),close=frame.getByRole('button',{name:'成果物を閉じる',exact:true});
 await open.press('Enter');
 await expect.poll(async()=> (await events(page)).length).toBe(2);
 const action=(await events(page))[1] as {action:string;data:{nonce:string;epoch:string}};
 expect(action.action).toBe('open');
 await close.press('Space');
 await expect.poll(async()=> (await events(page)).length).toBe(3);
 await page.locator('#head').focus();
 const deliver=async(data:unknown)=>page.evaluate(data=>(window as unknown as Fixture).host.data(JSON.stringify(data)),data);
 const valid={...action.data,status:'opened',path:'/display-artifacts/'+'a'.repeat(64)};
 expect(await deliver(valid)).toBe(true);
 // The synchronous bridge data is observed through DOM, not a fixed sleep.
 await expect(frame.getByRole('status')).toHaveText('閉じています');
 await expect(frame.locator('iframe')).toHaveCount(0);await expect(page.locator('#head')).toBeFocused();
 await open.press('Enter');await expect.poll(async()=> (await events(page)).length).toBe(4);
 const current=(await events(page))[3] as typeof action;
 expect(await deliver({...valid,...current.data,nonce:'c'.repeat(32)})).toBe(true);
 expect(await deliver({...valid,...current.data,path:'/api/v1/state'})).toBe(true);
 await expect(frame.locator('iframe')).toHaveCount(0);
 await close.focus();
 expect(await deliver({...current.data,status:'error'})).toBe(true);
 await expect(frame.getByRole('status')).toHaveText('成果物を開けませんでした');
 await expect(frame.locator('iframe')).toHaveCount(0);await expect(close).toBeFocused();
 await close.press('Enter');await expect(frame.getByRole('status')).toHaveText('閉じています');
 await page.keyboard.press('Escape');await expect(page.locator('#head')).toBeFocused();
 await page.evaluate(()=>(window as unknown as Fixture).host.close());
 expect(await deliver(valid)).toBe(false);await expect(page.locator('iframe')).toHaveCount(0);await expect(page.locator('#head')).toBeFocused();
});

test('static trusted Escape returns to its current head while synthetic Escape stays inside',async({page,soda})=>{
 await prepare(page,soda,'static');expect(await render(page,'<label>静的な入力<input aria-label="静的な入力"></label><button>操作</button>','html')).toBe(true);
 const field=page.frameLocator('iframe').getByRole('textbox',{name:'静的な入力',exact:true});await field.click();await field.dispatchEvent('keydown',{key:'Escape',bubbles:true});await expect(field).toBeFocused();expect(await events(page)).toEqual(['ready']);
 await field.press('Escape');await expect(page.locator('#head')).toBeFocused();await expect.poll(()=>events(page)).toEqual(['ready','escape']);await page.evaluate(()=>(window as unknown as Fixture).host.close());await expect(page.locator('iframe')).toHaveCount(0);await expect(page.locator('#head')).toBeFocused();
});
