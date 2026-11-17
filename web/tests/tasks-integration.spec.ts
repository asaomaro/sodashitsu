// Actual Rust/Node authors -> actual current Authority/Hub -> native PTY -> served Vue.
// Private fake interactive CLIs only. No fabricated grant/result/frame-ready/test route.
import {expect,type Page,type Locator,type Route} from '@playwright/test';
import {chmod,mkdir,readFile,writeFile,access} from 'node:fs/promises';
import {isAbsolute,join} from 'node:path';
import {test,root,login,create,frames,input,command,state,type Harness} from './harness';
const body="Follow the private fixture task literally: ' $(touch NEVER) 日本語\n";
const manager=(page:Page)=>page.getByRole('dialog',{name:'アプリ/ビュー',exact:true});
async function open(page:Page){await page.getByRole('button',{name:'アプリ/ビュー',exact:true}).click();await expect(manager(page)).toBeVisible();return manager(page);}
async function submit(page:Page){await manager(page).getByRole('button',{name:'確認した操作を実行',exact:true}).click();await expect(manager(page).getByRole('button',{name:'確認した操作を実行',exact:true})).toHaveCount(0);}
async function close(page:Page){await manager(page).getByRole('button',{name:'閉じる',exact:true}).click();await expect(manager(page)).not.toBeVisible();}
interface Run {kind:string;flag:boolean;snapshot:boolean;cwd:boolean;tty:boolean;home:boolean;no_secret:boolean}
async function runs(soda:Harness):Promise<Run[]>{try{return(await readFile(join(soda.directory,'runs.jsonl'),'utf8')).trim().split('\n').filter(Boolean).map(line=>JSON.parse(line) as Run);}catch(error){if(error&&typeof error==='object'&&'code'in error&&error.code==='ENOENT')return[];throw Error('private task audit is invalid');}}
async function privateAgents(soda:Harness){
 await soda.stop();const bin=join(soda.directory,'bin'),home=join(soda.directory,'home');await mkdir(bin,{mode:0o700});await mkdir(home,{mode:0o700});await writeFile(join(soda.directory,'expected.txt'),body,{mode:0o600});await writeFile(join(soda.project,'task.md'),body,{mode:0o600});
 const script=`#!/usr/bin/python3
from pathlib import Path
import os,sys,json
root=Path(__file__).parent.parent
kind=Path(__file__).name
args=sys.argv[1:]
flags={'agy':'--prompt-interactive','copilot':'-i'}
prompt=args[-1] if args else ''
result={'kind':kind,'flag':len(args)==2 and args[0]==flags[kind] if kind in flags else len(args)==1,'snapshot':prompt.startswith('Carry out') and prompt.endswith((root/'expected.txt').read_text()),'cwd':os.path.samefile('.',root/'project'),'tty':all(os.isatty(i) for i in range(3)),'home':os.environ.get('HOME')==str(root/'home'),'no_secret':'SODA_TOKEN' not in os.environ and 'SODA_SESSION' not in os.environ}
with (root/'runs.jsonl').open('a') as output:output.write(json.dumps(result)+'\\n')
print('TASK_AGENT_READY '+kind,flush=True)
print('TASK_SNAPSHOT_OK' if all(v for k,v in result.items() if k!='kind') else 'TASK_FIXTURE_INVALID',flush=True)
for line in sys.stdin:
 if line.strip()=='quit':break
`;
 for(const kind of ['claude','codex','muse','agy','copilot']){const path=join(bin,kind);await writeFile(path,script,{mode:0o700});await chmod(path,0o700);}
 const environment={PATH:bin,HOME:home,LANG:'C.UTF-8'};await soda.start(environment);return environment;
}
async function configure(page:Page,soda:Harness,kind:'Rust'|'Node',allowed=true){
 const environment=await privateAgents(soda);await login(page,soda);await create(page,soda);
 const program=process.env.SODA_TEST_TASK_BIN;if(kind==='Rust'&&(!program||!isAbsolute(program)))throw Error('absolute current Rust task example required');
 const execution=kind==='Rust'?{kind:'native',program,args:[]}:{kind:'javascript',script:join(root,'packages/extension-sdk/examples/task.mjs'),args:[],node:process.env.SODA_TEST_NODE??process.execPath};
 await writeFile(join(soda.directory,'state/extensions.json'),JSON.stringify({schema_version:1,extensions:[{id:`${kind.toLowerCase()}-task`,execution,allow:allowed?['agent-start']:[],main_view:{title:`${kind} task`,display:'sdk-task',mobile_display:null,terminal_display:null,requires_project:true},views:[{id:'task',title:`${kind} task view`,placements:['right'],targets:['pane'],assistant:false,requires_project:true,terminal:null}]}]}),{mode:0o600});
 try{const response=await page.request.post(soda.url+'/api/v1/extensions/reload');expect(response.status()).toBe(200);}catch{throw Error('private extension reload failed');}
 let dialog=await open(page);await dialog.getByLabel('プロジェクトフォルダ（空欄で解除）',{exact:true}).fill(soda.project);await dialog.getByRole('button',{name:'プロジェクトの変更を確認',exact:true}).click();await submit(page);
 await dialog.getByRole('radio',{name:'ペイン',exact:true}).check();await dialog.getByLabel('配置',{exact:true}).selectOption('right');await dialog.getByRole('button',{name:`ビューを追加: ${kind} task view`,exact:true}).click();await submit(page);await close(page);return environment;
}
async function prepare(page:Page,region:Locator,kind='codex',keyboard=false){
 const form=region.frameLocator('iframe'),select=form.getByLabel('エージェントの種類',{exact:true}),file=form.getByLabel('指示ファイル（プロジェクト相対）',{exact:true});
 await expect(form.getByRole('button',{name:'指示を準備',exact:true})).toBeEnabled();
 if(keyboard){await select.click();await select.press('Home');await select.press('ArrowDown');await select.press('ArrowDown');await select.press('Enter');await expect(select).toHaveValue('codex');await page.keyboard.press('Tab');await expect(file).toBeFocused();await file.pressSequentially('task');await page.context().grantPermissions(['clipboard-read','clipboard-write']);await page.evaluate(()=>navigator.clipboard.writeText('.md'));await page.keyboard.press('Control+v');await expect(file).toHaveValue('task.md');await file.hover();await page.mouse.wheel(0,120);await page.keyboard.press('Tab');await expect(form.getByRole('button',{name:'指示を準備',exact:true})).toBeFocused();await page.keyboard.press('Enter');}
 else{await select.selectOption(kind);await file.fill('task.md');await form.getByRole('button',{name:'指示を準備',exact:true}).click();}
 await expect(form.getByRole('status')).toContainText('準備完了');await expect(form.getByRole('button',{name:'新しい作業ペインで開始',exact:true})).toBeEnabled();return form;
}
async function pauseStartedResponse(page:Page){
 let armed=true,arrived!:()=>void,release!:()=>void;const reached=new Promise<void>(resolve=>arrived=resolve),gate=new Promise<void>(resolve=>release=resolve);
 const handler=async(route:Route)=>{
  let response;try{response=await route.fetch();}catch{try{await route.abort();}catch{}return;}
  if(armed&&response.status()===200&&(await response.text()).includes('起動指示済み')){armed=false;arrived();await gate;}
  try{await route.fulfill({response});}catch{/* A genuinely cancelled old version must not be turned into success. */}
 };
 await page.route('**/api/v1/displays/content',handler);return{reached,release,async close(){release();await page.unroute('**/api/v1/displays/content',handler);}};
}
for(const kind of ['Rust','Node'] as const)test(`actual ${kind} task view and main prepare confirm cancel spawn and preserve terminal focus`,async({page,soda})=>{
 const wire=frames(page);const environment=await configure(page,soda,kind);const before=await state(page,soda),original=before.snapshot.workspaces[0]!.tabs[0]!.panes[0]!.id;
 const region=page.getByRole('region',{name:`${kind} task view`,exact:true}),form=region.frameLocator('iframe');await expect(form.getByRole('button',{name:'指示を準備',exact:true})).toBeEnabled();
 await command(page,'printf "TASK_BEFORE\\n"','TASK_BEFORE');const bytes=wire.bytes().length;
 await prepare(page,region,'codex',true);expect((await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.panes).toHaveLength(1);expect(await runs(soda)).toEqual([]);
 await form.getByRole('button',{name:'準備を取り消す',exact:true}).press('Space');await expect(form.getByRole('status')).toContainText('取消済み');expect(await runs(soda)).toEqual([]);
 await form.getByRole('button',{name:'新しい依頼を入力',exact:true}).click();await prepare(page,region);
 await writeFile(join(soda.project,'task.md'),'changed after preparation\n',{mode:0o600});await form.getByRole('button',{name:'新しい作業ペインで開始',exact:true}).press('Enter');
 await expect(page.locator('.xterm-accessibility-tree').filter({hasText:'TASK_AGENT_READY codex'})).toBeVisible();
 const created=(await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.panes.find(p=>p.id!==original)!;expect(created.content).toEqual({kind:'terminal',cwd:soda.project,shell:'/bin/sh'});
 await expect(page.locator(`[data-pane-id="${created.id}"] .xterm-accessibility-tree`)).toContainText('TASK_SNAPSHOT_OK');await expect(page.locator(`[data-pane-id="${original}"]`)).toHaveAttribute('data-active','true');
 const late=await pauseStartedResponse(page);try{await form.getByRole('button',{name:'状態を確認',exact:true}).click();await late.reached;await input(page).click();await expect(input(page)).toBeFocused();late.release();await expect(form.getByRole('status')).toContainText('起動指示済み');await expect(input(page)).toBeFocused();}finally{await late.close();}
 expect(wire.bytes().length).toBe(bytes);expect(await runs(soda)).toEqual([{kind:'codex',flag:true,snapshot:true,cwd:true,tty:true,home:true,no_secret:true}]);await expect(form.getByRole('button',{name:'新しい作業ペインで開始',exact:true})).toBeDisabled();
 await region.getByRole('button',{name:`${kind} task view`,exact:true}).click();await expect(region.locator('iframe')).toHaveCount(0);await region.getByRole('button',{name:`${kind} task view`,exact:true}).click();await expect(form.getByRole('status')).toContainText('起動指示済み');expect(await runs(soda)).toHaveLength(1);
 await form.getByRole('button',{name:'状態を確認',exact:true}).press('Escape');await expect(region.getByRole('button',{name:`${kind} task view`,exact:true})).toBeFocused();expect(wire.bytes().length).toBe(bytes);await input(page).click();await command(page,'printf "TASK_AFTER\\n"','TASK_AFTER');
 // Removing a view retains the created terminal. A new main is a different instance.
 let dialog=await open(page);await dialog.getByRole('heading',{name:/^追加ビュー task · /}).locator('..').getByRole('button',{name:/^ビューを削除 /}).click();await submit(page);await expect(region).toHaveCount(0);await dialog.getByRole('button',{name:`アプリを開く: ${kind} task`,exact:true}).click();await submit(page);await close(page);await page.getByRole('tab').last().click();
 await writeFile(join(soda.project,'task.md'),body,{mode:0o600});const main=page.getByRole('region',{name:`${kind} task`,exact:true}),mainForm=await prepare(page,main,'agy');await mainForm.getByRole('button',{name:'新しい作業ペインで開始',exact:true}).click();await expect(page.locator('.xterm-accessibility-tree').filter({hasText:'TASK_AGENT_READY agy'})).toContainText('TASK_SNAPSHOT_OK');await mainForm.getByRole('button',{name:'状態を確認',exact:true}).click();await expect(mainForm.getByRole('status')).toContainText('起動指示済み');expect(await runs(soda)).toHaveLength(2);expect((await runs(soda)).every(r=>r.flag&&r.snapshot&&r.cwd&&r.tty&&r.home&&r.no_secret)).toBe(true);expect(await access(join(soda.project,'NEVER')).then(()=>true,()=>false)).toBe(false);
 const saved=(await state(page,soda)).snapshot.workspaces.flatMap(w=>w.tabs.flatMap(t=>t.panes.map(p=>p.id))).sort();await soda.stop();await soda.start(environment);await page.goto(soda.url);await expect(page.locator('.connection')).toHaveText('接続済み');await expect(main.frameLocator('iframe').getByRole('button',{name:'指示を準備',exact:true})).toBeEnabled();expect((await state(page,soda)).snapshot.workspaces.flatMap(w=>w.tabs.flatMap(t=>t.panes.map(p=>p.id))).sort()).toEqual(saved);expect(await runs(soda)).toHaveLength(2);
});
for(const kind of ['Rust','Node'] as const)test(`actual ${kind} task author without permission stays unavailable and creates no work`,async({page,soda})=>{
 await configure(page,soda,kind,false);const region=page.getByRole('region',{name:`${kind} task view`,exact:true}),form=region.frameLocator('iframe');await expect(form.getByRole('status')).toContainText('タスク起動を利用できません');await expect(form.getByRole('button',{name:'指示を準備',exact:true})).toBeDisabled();await expect(form.getByRole('button',{name:'新しい作業ペインで開始',exact:true})).toBeDisabled();await expect(form.getByRole('button',{name:'種類を確認',exact:true})).toBeDisabled();expect(await runs(soda)).toEqual([]);expect((await state(page,soda)).snapshot.workspaces[0]!.tabs[0]!.panes).toHaveLength(1);
});
