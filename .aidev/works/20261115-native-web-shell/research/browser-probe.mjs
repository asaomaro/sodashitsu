import { createRequire } from 'node:module';
import { spawn } from 'node:child_process';
import { mkdtemp,chmod,mkdir,writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
const root=process.cwd(),require=createRequire(root+'/web/package.json'),{chromium}=require('@playwright/test');
const directory=await mkdtemp(join(tmpdir(),'soda-native-web-'));await chmod(directory,0o700);await mkdir(join(directory,'project'),{mode:0o700});
const env={...process.env};for(const key of ['SODA_TOKEN','SODA_SESSION'])delete env[key];
const server=spawn(root+'/target/release/soda',['serve','--state-dir',join(directory,'state'),'--listen','127.0.0.1:0'],{env,stdio:['ignore','pipe','pipe']});
const line=stream=>new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('startup timeout')),8000);const reader=createInterface({input:stream});reader.once('line',value=>{clearTimeout(timer);resolve(JSON.parse(value));});});
let browser;
try {
 const [ready,issued]=await Promise.all([line(server.stdout),line(server.stderr)]);
 browser=await chromium.launch({headless:true});const page=await browser.newPage({viewport:{width:1280,height:820}}),errors=[];
 page.setDefaultTimeout(8000);const sentInputs=[];page.on('websocket',ws=>ws.on('framesent',event=>{try{const frame=JSON.parse(event.payload);if(frame.method==='pane_input')sentInputs.push(Buffer.from(frame.params.data_base64,'base64url').toString('utf8'));}catch{}}));
 page.on('pageerror',error=>errors.push(error.message));page.on('console',message=>{if(message.type()==='error')errors.push(message.text());});
 await page.goto(ready.url);await page.getByLabel('ログイントークン').fill(issued.token);await page.getByRole('button',{name:'ログイン',exact:true}).click();
 await page.getByRole('button',{name:'ワークスペースを作成',exact:true}).click();await page.getByLabel('作業フォルダ（絶対パス）').fill(join(directory,'project'));await page.getByRole('button',{name:'作成して起動'}).click();
 const input=page.getByLabel('端末への入力',{exact:true});await input.waitFor();await input.focus();await input.type("printf 'PROBE_日本語_🦀\\n'",{delay:15});await input.press('Enter');
 await page.waitForFunction(()=>document.querySelector('.xterm-accessibility-tree')?.textContent?.includes('PROBE_日本語_🦀'));
 await page.waitForFunction(()=>document.querySelector('.xterm-accessibility-tree')?.textContent?.split('PROBE_日本語_🦀').length>=3);
 await input.type("printf 'IME_",{delay:15});
 const cdp=await page.context().newCDPSession(page);
 await cdp.send('Input.imeSetComposition',{text:'仮',selectionStart:1,selectionEnd:1});
 await page.waitForFunction(()=>document.querySelector('.composition-view.active')?.textContent==='仮');
 if(process.env.SODA_PROBE_IME_SHORTCUT==='1') {
   await input.evaluate(element=>element.dispatchEvent(new KeyboardEvent('keydown',{key:'M',code:'KeyM',keyCode:77,ctrlKey:true,shiftKey:true,isComposing:true,bubbles:true})));
   await page.waitForFunction(()=>document.querySelector('.composition-view.active')?.textContent==='仮');
 }
 if(sentInputs.join('').includes('仮'))throw Error('uncommitted composition leaked');
 await cdp.send('Input.insertText',{text:'合成'});await input.type("\\n'",{delay:15});await input.press('Enter');
 await page.waitForFunction(()=>document.querySelector('.xterm-accessibility-tree')?.textContent?.split('IME_合成').length>=3);
 if(sentInputs.join('').split('合成').length!==2)throw Error('composition sent more than once');
 if(process.env.SODA_PROBE_FIT_LIMIT==='1') {
   await Promise.all([page.waitForResponse(response=>response.url().endsWith('/resize')&&response.status()===200),page.setViewportSize({width:390,height:728})]);
   await page.waitForFunction(()=>{const host=document.querySelector('.terminal-host'),screen=document.querySelector('.xterm-screen'),box=host.getBoundingClientRect(),grid=screen.getBoundingClientRect(),padding=getComputedStyle(host);return grid.right<=box.right-parseFloat(padding.paddingRight)&&grid.bottom<=box.bottom-parseFloat(padding.paddingBottom);});
 }
 await page.screenshot({path:join(directory,'screen.png'),fullPage:true});
 const text=await page.locator('.xterm-accessibility-tree').innerText();
 await writeFile(join(directory,'observed.json'),JSON.stringify({errors,text},null,2));
 console.log(JSON.stringify({directory,errors,text:text.slice(0,1000),title:await page.title()}));
} finally {if(browser){const pages=browser.contexts()[0]?.pages();if(pages?.[0]){await pages[0].screenshot({path:join(directory,'last-screen.png')});await writeFile(join(directory,'last-dom.txt'),await pages[0].locator('body').innerText());console.log(JSON.stringify({evidence:directory}));}}await browser?.close();server.kill('SIGTERM');await new Promise(resolve=>server.once('exit',resolve));}
