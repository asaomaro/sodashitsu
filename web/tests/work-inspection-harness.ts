import {test as base,expect,type Page} from '@playwright/test';
import {spawn,type ChildProcessWithoutNullStreams} from 'node:child_process';
import {createInterface} from 'node:readline';
import {mkdtemp,mkdir,chmod,readFile,writeFile,rm,lstat} from 'node:fs/promises';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {binary,root,login,create,type Harness} from './harness';
export const workText='---\nname: example\ndescription: private example\n---\n日本語本文\r\n<script>globalThis.__workScript=1</script>\n';
export const resourceText='# private resource\n日本語の資料\n<script>globalThis.__workResource=1</script>\n';
export const workDialog=(page:Page)=>page.getByRole('dialog',{name:'規約・スキルの参照',exact:true});
export const exampleButton=(page:Page)=>workDialog(page).getByRole('button',{name:/^スキル: example · 現在のプロジェクト/});
// This fixture starts even its first process with private roots. Existing helper
// functions below provide user interactions, never synthetic GUI/WS grants.
export const test=base.extend<{soda:Harness}>({soda:async({},use)=>{
 try {await lstat('/etc/codex/skills');throw Error('private browser fixture requires absent system Codex skills root');}catch(error){if((error as NodeJS.ErrnoException).code!=='ENOENT')throw error;}
 const directory=await mkdtemp(join(tmpdir(),'soda-work-browser-'));await chmod(directory,0o700);
 const project=join(directory,'project'),home=join(directory,'home'),codex=join(directory,'codex'),claude=join(directory,'claude');
 for(const path of [project,home,codex,claude])await mkdir(path,{mode:0o700});
 const env={HOME:home,CODEX_HOME:codex,CLAUDE_CONFIG_DIR:claude,PATH:'/usr/bin:/bin',LANG:'C.UTF-8',TMPDIR:directory,XDG_CONFIG_HOME:join(directory,'config'),XDG_DATA_HOME:join(directory,'data'),XDG_CACHE_HOME:join(directory,'cache')};
 let child:ChildProcessWithoutNullStreams|null=null;
 const soda:Harness={directory,project,url:'',token:'',async start(environment=env,cwd=directory){
  const process=spawn(binary,['serve','--state-dir',join(directory,'state'),'--listen','127.0.0.1:0'],{env:{...environment},cwd,stdio:['pipe','pipe','pipe']});child=process;
  const ready=new Promise<string>((yes,no)=>{const timer=setTimeout(()=>no(Error('private work server ready timeout')),8000);const lines=createInterface({input:process.stdout});lines.on('line',line=>{try{const record=JSON.parse(line);if(record.event==='ready'){clearTimeout(timer);yes(record.url);}}catch{clearTimeout(timer);no(Error('invalid private readiness record'));}});process.once('error',()=>{clearTimeout(timer);no(Error('private work server start failed'));});process.once('exit',()=>{clearTimeout(timer);no(Error('private work server exited before ready'));});});
  createInterface({input:process.stderr}).on('line',line=>{try{const record=JSON.parse(line);if(record.event==='token_created')soda.token=record.token;}catch{/* No raw private diagnostics or credentials in browser output. */}});
  soda.url=await ready;
  const asset=await fetch(soda.url+'/assets/app.js',{signal:AbortSignal.timeout(8000)});if(!asset.ok||!Buffer.from(await asset.arrayBuffer()).equals(await readFile(join(root,'web/dist/assets/app.js'))))throw Error('embedded browser asset differs from completed web build');
 },async stop(){const process=child;if(!process)return;child=null;if(process.exitCode!==null)return;const exited=new Promise<void>(yes=>process.once('exit',()=>yes()));const timer=setTimeout(()=>process.kill('SIGKILL'),10000);process.kill('SIGTERM');try{await exited;}finally{clearTimeout(timer);}if(process.exitCode!==0)throw Error('private work server shutdown incomplete');}};
 try{await soda.start();await use(soda);}finally{try{await soda.stop();}finally{await rm(directory,{recursive:true,force:true});}}
}});
export async function configuredWork(page:Page,soda:Harness,open=true){
 await mkdir(join(soda.project,'.git'));await mkdir(join(soda.project,'.agents/skills/example'),{recursive:true});await writeFile(join(soda.project,'.agents/skills/example/SKILL.md'),workText);await writeFile(join(soda.project,'.agents/skills/example/resource.md'),resourceText);
 await writeFile(join(soda.project,'AGENTS.md'),'private project rule\n');await writeFile(join(soda.directory,'codex/AGENTS.md'),'private engine rule\n');
 await mkdir(join(soda.project,'.claude/skills/claude'),{recursive:true});await writeFile(join(soda.project,'.claude/skills/claude/SKILL.md'),'---\nname: claude\ndescription: Claude fixture\n---\nClaude本文\n');await writeFile(join(soda.project,'CLAUDE.md'),'private Claude rule\n');
 await login(page,soda);await create(page,soda,'/bin/cat');
 await page.getByRole('button',{name:'アプリ/ビュー',exact:true}).click();const manager=page.getByRole('dialog',{name:'アプリ/ビュー',exact:true});await manager.getByLabel('プロジェクトフォルダ（空欄で解除）',{exact:true}).fill(soda.project);await manager.getByRole('button',{name:'プロジェクトの変更を確認',exact:true}).click();await expect(manager.getByRole('button',{name:'取消',exact:true})).toBeFocused();await manager.getByRole('button',{name:'確認した操作を実行',exact:true}).click();await expect(manager.getByText('ワークスペース:',{exact:false})).toContainText('プロジェクト: '+soda.project);await manager.getByRole('button',{name:'閉じる',exact:true}).click();if(open)await openWork(page);
}
export async function openWork(page:Page){await page.getByRole('button',{name:'規約・スキル',exact:true}).click();await expect(workDialog(page).getByRole('heading',{name:'規約・スキルの参照',exact:true})).toBeFocused();await expect(exampleButton(page)).toBeVisible();}
