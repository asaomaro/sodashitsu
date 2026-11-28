import { test as base, expect, type Page, type Locator } from '@playwright/test';
import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';
import { chmod, mkdtemp, mkdir, readFile, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { resolve, join } from 'node:path';
import { createInterface } from 'node:readline';
import type { Document, PaneStatus } from '../src/protocol';
export const root=resolve(import.meta.dirname,'../..'),binary=process.env.SODA_SERVER_BIN??join(root,'target/release/soda');
export interface Harness { directory:string;project:string;url:string;token:string;start:(environment?:Readonly<Record<string,string>>,cwd?:string)=>Promise<void>;stop:()=>Promise<void> }
export const test=base.extend<{soda:Harness}>({soda:async({},use)=>{
 const directory=await mkdtemp(join(tmpdir(),'soda-browser-e2e-'));await chmod(directory,0o700);const project=join(directory,'project');await mkdir(project,{mode:0o700});
 let processHandle:ChildProcessWithoutNullStreams|null=null;
 const soda:Harness={directory,project,url:'',token:'',async start(environment?:Readonly<Record<string,string>>,cwd?:string){
  const env=environment?{...environment}:{...process.env};delete env.SODA_TOKEN;delete env.SODA_SESSION;
  const child=spawn(binary,['serve','--state-dir',join(directory,'state'),'--listen','127.0.0.1:0'],{env,cwd:cwd??directory,stdio:['pipe','pipe','pipe']});processHandle=child;
  const ready=new Promise<string>((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('isolated server ready timeout')),8000);const lines=createInterface({input:child.stdout});lines.on('line',line=>{const record=JSON.parse(line);if(record.event==='ready'){clearTimeout(timer);resolve(record.url as string);}});child.once('error',reject);child.once('exit',()=>{clearTimeout(timer);reject(Error('isolated server exited before ready'));});});
  // Tokens never enter a URL, trace, screenshot text, console, or failed assertion.
  const lines=createInterface({input:child.stderr});lines.on('line',line=>{try{const record=JSON.parse(line);if(record.event==='token_created')soda.token=record.token;}catch{/* private process diagnostics are not echoed */}});
  soda.url=await ready;
  const asset=await fetch(soda.url+'/assets/app.js',{signal:AbortSignal.timeout(8000)});if(!asset.ok||(!process.env.SODA_TEST_ASSET_OVERRIDE && !Buffer.from(await asset.arrayBuffer()).equals(await readFile(join(root,'web/dist/assets/app.js')))))throw Error('embedded browser asset differs from current compiled web/dist');
 },async stop(){const child=processHandle;if(!child)return;processHandle=null;if(child.exitCode!==null)return;const ended=new Promise<void>(resolve=>child.once('exit',()=>resolve()));child.kill('SIGTERM');await ended;}};
 try{await soda.start();await use(soda);}finally{await soda.stop();await rm(directory,{recursive:true,force:true});}
}});
export async function login(page:Page,soda:Harness){await page.goto(soda.url);await page.getByLabel('ログイントークン').fill(soda.token);await page.getByRole('button',{name:'ログイン',exact:true}).click();await expect(page.locator('.connection')).toHaveText('接続済み');}
export async function create(page:Page,soda:Harness,shell='/bin/sh'){
 await page.getByRole('button',{name:'ワークスペースを作成',exact:true}).click();await expect(page.getByRole('dialog')).toBeVisible();
 await page.getByLabel('作業フォルダ（絶対パス）').fill(soda.project);await page.getByLabel('起動するプログラム').fill(shell);await page.getByRole('button',{name:'作成して起動'}).click();
 await expect(page.getByRole('dialog')).not.toBeVisible();await expect(page.getByLabel('端末への入力',{exact:true})).toBeFocused();
}
export const activePane=(page:Page)=>page.locator('.pane-surface[data-active=true]');
export const input=(page:Page)=>activePane(page).getByLabel('端末への入力',{exact:true});
export const output=(page:Page)=>activePane(page).locator('.xterm-accessibility-tree');
export async function state(page:Page,soda:Harness):Promise<Document>{const response=await page.request.get(soda.url+'/api/v1/state');expect(response.status()).toBe(200);return response.json();}
export async function status(page:Page,soda:Harness,pane:string):Promise<PaneStatus>{const response=await page.request.get(soda.url+`/api/v1/panes/${pane}/status`);expect(response.status()).toBe(200);return response.json();}
export function frames(page:Page){const sent:Record<string,unknown>[]=[],received:Record<string,unknown>[]=[];page.on('websocket',ws=>{ws.on('framesent',event=>{try{sent.push(JSON.parse(String(event.payload)));}catch{}});ws.on('framereceived',event=>{try{received.push(JSON.parse(String(event.payload)));}catch{}});});return {sent,received,bytes:()=>sent.filter(f=>f.method==='pane_input').map(f=>Buffer.from((f.params as {data_base64:string}).data_base64,'base64url')).reduce((a,b)=>Buffer.concat([a,b]),Buffer.alloc(0))};}
export async function command(page:Page,command:string,marker:string){await input(page).pressSequentially(command,{delay:8});await input(page).press('Enter');await expect(output(page)).toContainText(marker);}
export async function tabTo(page:Page,target:Locator){await expect(target).toBeVisible();for(let i=0;i<40;i++){if(await target.evaluate(element=>document.activeElement===element))return;await page.keyboard.press('Tab');}await expect(target).toBeFocused();}
