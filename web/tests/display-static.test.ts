import { beforeAll, afterAll, describe, expect, it } from 'vitest';
import { chromium, type Browser, type Page } from '@playwright/test';
import { build } from 'vite';
import { resolve } from 'node:path';

// DOM producer tests only. Actual served sandbox/CSP/parent channel is tested at T4/T5.
let browser: Browser, code: string;
beforeAll(async () => {
  const entry = resolve('tests/.display-static-test-entry.js');
  const result = await build({ configFile: false, logLevel: 'silent',
    plugins: [{ name: 'test-entry', resolveId(id) { if (id === entry) return id; }, load(id) {
      if (id === entry) return `import {mountStatic} from ${JSON.stringify(resolve('src/display-frame/static.ts'))}; globalThis.fixture={mountStatic};`;
    } }],
    build: { lib: { entry, name: 'StaticProducerFixture', formats: ['iife'] }, write: false, minify: false, target: 'es2022' },
  });
  const builds = Array.isArray(result) ? result : [result];
  if (builds.length !== 1 || !('output' in builds[0]!)) throw Error('expected one fixture build');
  const output = builds[0]!.output;
  if (output.length !== 1 || output[0]?.type !== 'chunk') throw Error('expected one self-contained fixture bundle');
  code = output[0].code;
  browser = await chromium.launch({ headless: true });
}, 15000);
afterAll(async () => { await browser?.close(); });
async function fixture(run: (page: Page) => Promise<void>) {
  const page = await browser.newPage();
  try {
    await page.route('https://evil.test/**', route => route.abort());
    await page.setContent('<main id="root"></main>');
    await page.addScriptTag({ content: code });
    await page.evaluate(() => {
      const w = window as unknown as Fixture;
      w.events = [];
      w.renderer = w.fixture.mountStatic(window, document.getElementById('root')!, value => w.events.push(value));
    });
    await run(page);
  } finally { await page.close(); }
}
interface Fixture {
  fixture: { mountStatic(window: Window, root: HTMLElement, send: (value: unknown) => void): { render(value: unknown): void; close(): void } };
  renderer: { render(value: unknown): void; close(): void }; events: unknown[];
}
const render = (page: Page, content: string, format = 'html') => page.evaluate(({ content, format }) => {
  (window as unknown as Fixture).renderer.render({ type: 'render', appearance:{dark:true,vars:{'--soda-bg':'#123456'},buttonTheme:'none',buttonCss:'',scrollbarCss:''}, content, format });
}, { content, format });
describe('static DOM producer', () => {
  it('renders text literally and Markdown through the sanitizer with current headings/tables/code', async () => {
    await fixture(async page => {
      await render(page, '<img src=x onerror="window.leak=1">', 'text');
      expect(await page.locator('#root').textContent()).toBe('<img src=x onerror="window.leak=1">');
      expect(await page.locator('#root img').count()).toBe(0);
      expect(await page.locator('#root > pre.soda-text').textContent()).toBe('<img src=x onerror="window.leak=1">');
    });
    await fixture(async page => {
      await render(page, '# 見出し\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n\n```js\nconst x = 1;\n```\n<img src="https://evil.test/x" onerror="window.leak=1">', 'markdown');
      expect(await page.locator('h1').textContent()).toBe('見出し'); expect(await page.locator('td').allTextContents()).toEqual(['1', '2']);
      expect(await page.locator('pre code').textContent()).toContain('const x = 1;'); expect(await page.locator('img').getAttribute('src')).toBeNull();
    });
  });
  it('removes active tags, foreign namespaces, external URLs/resources/handlers/autofocus and unsafe CSS', async () => {
    await fixture(async page => {
      const requests: string[] = []; page.on('request', request => requests.push(request.url()));
      await render(page, `<script>window.leak=1</script><iframe src="https://evil.test/frame"></iframe><object data="https://evil.test/obj"></object><embed src="https://evil.test/embed"><meta http-equiv="refresh" content="0;url=https://evil.test"><base href="https://evil.test"><link rel="stylesheet" href="https://evil.test/a.css"><style>@import 'https://evil.test/css';</style><svg><a href="javascript:alert(1)">svg</a></svg><math><mi>x</mi></math>
        <video src="https://evil.test/movie"><source src="https://evil.test/source"></video><meter value="1">meter</meter>
        <p id="safe" style="color: red; padding: 4px; background-image:url(https://evil.test/img);position:fixed;inset:0;--x:url(https://evil.test/custom);width:var(--x)" onclick="window.leak=1">safe</p>
        <img id="remote" src="https://evil.test/img" srcset="https://evil.test/b 2x" onerror="window.leak=1"><img id="svg" src="data:image/svg+xml;base64,PHN2Zz4=">
        <a href="https://evil.test/a" ping="https://evil.test/ping" target="_top">external</a><a href="#safe">local</a><input autofocus formaction="https://evil.test" type="file"><form action="https://evil.test"><button>submit</button></form>`);
      expect(await page.locator('#root').locator('script,iframe,object,embed,meta,base,link,style,svg,math,video,source,meter').count()).toBe(0);
      const state = await page.locator('#safe').evaluate(element => ({ color: (element as HTMLElement).style.color, padding: (element as HTMLElement).style.padding,
        background: (element as HTMLElement).style.backgroundImage, position: (element as HTMLElement).style.position, onclick: element.getAttribute('onclick') }));
      expect(state).toEqual({ color: 'red', padding: '4px', background: '', position: '', onclick: null });
      expect(await page.locator('[autofocus],[formaction],[action],[srcset],[onerror],[ping],[target]').count()).toBe(0);
      expect(await page.locator('#remote').getAttribute('src')).toBeNull(); expect(await page.locator('#svg').getAttribute('src')).toBeNull();
      expect(await page.locator('input').getAttribute('type')).toBe('text'); expect(await page.locator('a').first().getAttribute('href')).toBeNull();
      expect(requests).toEqual([]); expect(await page.evaluate(() => 'leak' in window)).toBe(false);
    });
  });
  it('keeps raster data images and safe styles without permitting author data or fake host objects', async () => {
    await fixture(async page => {
      await render(page, '<img alt="pixel" src="data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw=="><div id="soda" data-host="admin" style="display:flex;gap:8px;font-weight:bold">hello</div><button data-soda-action="go" data-author="x">go</button>');
      expect(await page.locator('img').getAttribute('src')).toMatch(/^data:image\/gif;/);
      expect(await page.locator('#soda').getAttribute('data-host')).toBeNull(); expect(await page.locator('#soda').getAttribute('style')).toContain('display: flex');
      expect(await page.locator('button').getAttribute('data-soda-action')).toBe('go'); expect(await page.locator('button').getAttribute('data-author')).toBeNull();
      expect(await page.evaluate(() => 'soda' in window && typeof (window as unknown as { soda: unknown }).soda === 'function')).toBe(false);
    });
  });
  it('emits only trusted explicit button/form actions, includes submitter strings and prevents navigation', async () => {
    await fixture(async page => {
      await render(page, '<button data-soda-action="go" value="prod">run</button><form data-soda-action="save" action="https://evil.test"><label>Name<input name="name" value="before"></label><button name="submit" value="yes">save</button></form><a href="#safe">local</a>');
      await page.locator('button').first().evaluate(element => element.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true })));
      expect(await page.evaluate(() => (window as unknown as Fixture).events)).toEqual([]);
      await page.getByRole('button', { name: 'run', exact: true }).click();
      await page.getByRole('textbox', { name: 'Name' }).fill('after'); await page.getByRole('button', { name: 'save', exact: true }).click();
      expect(await page.evaluate(() => (window as unknown as Fixture).events)).toEqual([{ action: 'go', data: { value: 'prod' } }, { action: 'save', data: { name: 'after', submit: 'yes' } }]);
      await page.getByRole('link').click(); expect(page.url()).toBe('about:blank');
      await page.evaluate(() => (window as unknown as Fixture).renderer.close()); expect(await page.locator('#root').textContent()).toBe('');
    });
  });
  it('rejects duplicate/over-budget fields and invalid actions without coercion or last-value wins', async () => {
    await fixture(async page => {
      await render(page, '<form data-soda-action="save"><input name="x" value="one"><input name="x" value="two"><button>duplicate</button></form><form data-soda-action="large"><input name="big"><button>large</button></form><button data-soda-action="bad name">bad</button><button data-soda-action="off" disabled>off</button>');
      await page.getByRole('button', { name: 'duplicate', exact: true }).click();
      await page.locator('input[name=big]').fill('界'.repeat(2800)); await page.getByRole('button', { name: 'large', exact: true }).click();
      await page.getByRole('button', { name: 'bad', exact: true }).click(); expect(await page.evaluate(() => (window as unknown as Fixture).events)).toEqual([]);
    });
  });
  it('preserves literal control names without letting form names shadow trusted DOM methods', async () => {
    await fixture(async page => {
      await render(page, '<form data-soda-action="keys"><input name="getAttribute" value="a"><input name="attributes" value="b"><input name="constructor" value="c"><input name="__proto__" value="d"><button name="submit" value="yes">keys</button></form>');
      // Playwright's ARIA query itself calls form.getAttribute; exercise a real pointer
      // gesture by geometry so the hostile field name cannot break the test driver.
      const button = await page.locator('button').boundingBox();
      expect(button).not.toBeNull(); await page.mouse.click(button!.x + button!.width / 2, button!.y + button!.height / 2);
      // Preserve __proto__ through the test driver's own object serialization, too.
      expect(JSON.parse(await page.evaluate(() => JSON.stringify((window as unknown as Fixture).events)))).toEqual([{ action: 'keys', data: JSON.parse('{"getAttribute":"a","attributes":"b","constructor":"c","__proto__":"d","submit":"yes"}') }]);
    });
  });
  it('bounds the resulting DOM at 10000 nodes/depth64 before insertion and refuses reuse', async () => {
    await fixture(async page => {
      await render(page, '<span></span>'.repeat(10000)); expect(await page.locator('#root span').count()).toBe(10000);
      await expect(render(page, 'twice')).rejects.toThrow('invalid current protocol');
    });
    await fixture(async page => {
      await expect(render(page, '<span></span>'.repeat(10001))).rejects.toThrow('invalid current protocol'); expect(await page.locator('#root').textContent()).toBe('');
    });
    await fixture(async page => {
      await render(page, '<div>'.repeat(64) + '</div>'.repeat(64)); expect(await page.locator('#root div').count()).toBe(64);
    });
    await fixture(async page => {
      await expect(render(page, '<div>'.repeat(65) + '</div>'.repeat(65))).rejects.toThrow('invalid current protocol'); expect(await page.locator('#root div').count()).toBe(0);
    });
  });
});
