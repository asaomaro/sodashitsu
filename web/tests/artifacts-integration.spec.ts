// Actual SDK processes -> current Authority/Source -> native bearer HTTP -> served Vue.
// No fabricated ConnectionGrant, successful reply, display readiness, or public test route.
import {expect,type Page} from '@playwright/test';
import {writeFile} from 'node:fs/promises';
import {isAbsolute,join} from 'node:path';
import {submitPolicy} from './display-policy';
import {test,root,login,create,frames,input,command,state,type Harness} from './harness';
// Preserve the status assertion while keeping private bearer URLs/session
// headers out of Playwright's transport exception diagnostics.
async function referenceHead(page:Page,soda:Harness,path:string){
 try{return await page.request.head(soda.url+path);}
 catch{throw Error('artifact HEAD transport failed; private URL omitted');}
}
const manager=(page:Page)=>page.getByRole('dialog',{name:'アプリ/ビュー',exact:true});
async function openManager(page:Page){await page.getByRole('button',{name:'アプリ/ビュー',exact:true}).click();await expect(manager(page)).toBeVisible();return manager(page);}
async function submit(page:Page){await manager(page).getByRole('button',{name:'確認した操作を実行',exact:true}).click();await expect(manager(page).getByRole('button',{name:'確認した操作を実行',exact:true})).toHaveCount(0);}
async function closeManager(page:Page){await manager(page).getByRole('button',{name:'閉じる',exact:true}).click();await expect(manager(page)).not.toBeVisible();}
async function policy(page:Page,enabled:boolean){
 await page.getByRole('button',{name:'表示設定',exact:true}).click();const dialog=page.getByRole('dialog',{name:'表示設定',exact:true});
 await dialog.getByRole('checkbox').setChecked(enabled);await dialog.getByRole('button',{name:'確認へ進む',exact:true}).click();await submitPolicy(dialog,enabled);await dialog.getByRole('button',{name:'閉じる',exact:true}).click();await expect(dialog).not.toBeVisible();
}
async function configure(page:Page,soda:Harness,kind:'Rust'|'Node'){
 await login(page,soda);await create(page,soda);await policy(page,true);
 const program=process.env.SODA_TEST_ARTIFACT_BIN;if(kind==='Rust'&&(!program||!isAbsolute(program)))throw Error('current artifact Rust executable required');
 const execution=kind==='Rust'?{kind:'native',program,args:[]}:{kind:'javascript',script:join(root,'packages/extension-sdk/examples/artifact.mjs'),args:[],node:process.env.SODA_TEST_NODE??process.execPath};
 await writeFile(join(soda.directory,'state/extensions.json'),JSON.stringify({schema_version:1,extensions:[{id:`${kind.toLowerCase()}-artifact`,execution,allow:['script-html'],main_view:{title:`${kind} artifact`,display:'sdk-artifact',mobile_display:null,terminal_display:null,requires_project:true},views:[{id:'artifact',title:`${kind} artifact view`,placements:['right'],targets:['pane'],assistant:false,requires_project:true,terminal:null}]},...(kind==='Rust'?[{id:'rust-artifact-peer',execution,allow:['script-html'],views:[{id:'peer',title:'Rust artifact peer',placements:['right'],targets:['pane'],assistant:false,requires_project:true,terminal:null}]}]:[])]}),{mode:0o600});
 expect((await page.request.post(soda.url+'/api/v1/extensions/reload')).status()).toBe(200);
 let dialog=await openManager(page);await dialog.getByLabel('プロジェクトフォルダ（空欄で解除）',{exact:true}).fill(soda.project);await dialog.getByRole('button',{name:'プロジェクトの変更を確認',exact:true}).click();await submit(page);
 await dialog.getByRole('radio',{name:'ペイン',exact:true}).check();await dialog.getByLabel('配置',{exact:true}).selectOption('right');await dialog.getByRole('button',{name:`ビューを追加: ${kind} artifact view`,exact:true}).click();await submit(page);await closeManager(page);
}
for(const kind of ['Rust','Node'] as const)test(`actual ${kind} artifact SDK displays large project HTML, isolates ordinary networking, closes and revokes`,async({page,soda})=>{
 const wire=frames(page);
 const content=`<h1>成果物の実配信</h1><label>成果物の入力<input></label><p id="security"></p><script>
 const marks=new Set();const mark=x=>{marks.add(x);document.getElementById('security').textContent=Array.from(marks).sort().join(',');};
 addEventListener('securitypolicyviolation',e=>{if(e.effectiveDirective==='frame-src')mark('frame-blocked');if(e.effectiveDirective==='worker-src')mark('worker-blocked');if(e.effectiveDirective==='connect-src'&&e.blockedURI.startsWith('ws'))mark('ws-denied');});
 try{void parent.document;mark('parent-open')}catch{mark('parent-denied')}
 try{eval('1');mark('eval-open')}catch{mark('eval-denied')}
 fetch('/api/v1/state').then(()=>mark('api-open'),()=>mark('api-denied'));
 fetch(location.href).then(()=>mark('artifact-fetch-open'),()=>mark('artifact-fetch-denied'));
 try{const socket=new WebSocket(location.origin.replace('http','ws')+'/ws');socket.onopen=()=>mark('ws-open')}catch{}
 try{new Worker('data:application/javascript,postMessage(1)')}catch{}
 const child=document.createElement('iframe');child.src=location.href;document.body.append(child);
 </script><!--${'x'.repeat(5*1024*1024)}-->`;
 await writeFile(join(soda.project,'report.html'),content,{mode:0o600});
 await configure(page,soda,kind);
 const region=page.getByRole('region',{name:`${kind} artifact view`,exact:true});
 const outer=region.frameLocator('iframe'),open=outer.getByRole('button',{name:'成果物を開く',exact:true}),close=outer.getByRole('button',{name:'成果物を閉じる',exact:true});
 await expect(open).toBeVisible();await command(page,'printf "ARTIFACT_BEFORE\\n"','ARTIFACT_BEFORE');
 await page.context().grantPermissions(['clipboard-read','clipboard-write'],{origin:soda.url});await page.evaluate(()=>navigator.clipboard.writeText(' PASTE'));
 await region.getByRole('button',{name:'操作を始める',exact:true}).click();const before=wire.bytes().length;
 await open.press('Enter');const artifact=outer.frameLocator('iframe[title="成果物"]');
 await expect(artifact.getByRole('heading',{name:'成果物の実配信',exact:true})).toBeVisible();
 await expect(artifact.locator('#security')).toHaveText('api-denied,artifact-fetch-denied,eval-denied,frame-blocked,parent-denied,worker-blocked,ws-denied');
 let path=await outer.locator('iframe[title="成果物"]').getAttribute('src');if(!path||!/^\/display-artifacts\/[0-9a-f]{64}$/.test(path))throw Error('current artifact reference missing');
 if(kind==='Rust'){
  await openManager(page);await manager(page).getByRole('button',{name:'ビューを追加: Rust artifact peer',exact:true}).click();await submit(page);await closeManager(page);
  const peer=page.getByRole('region',{name:'Rust artifact peer',exact:true});await peer.getByRole('button',{name:'操作を始める',exact:true}).click();await peer.frameLocator('iframe').getByRole('button',{name:'成果物を開く',exact:true}).click();await expect(peer.frameLocator('iframe').frameLocator('iframe[title="成果物"]').getByRole('heading',{name:'成果物の実配信',exact:true})).toBeVisible();
  const peerPath=await peer.frameLocator('iframe').locator('iframe[title="成果物"]').getAttribute('src');if(!peerPath)throw Error('peer reference missing');
  // Configuration changes invalidate consumer frames. Explicitly open in the
  // new current frame; do not reuse the old frame's pending local state.
  await region.getByRole('button',{name:'操作を始める',exact:true}).click();await open.click();await expect(artifact.getByRole('heading',{name:'成果物の実配信',exact:true})).toBeVisible();
  path=await outer.locator('iframe[title="成果物"]').getAttribute('src');if(!path)throw Error('current artifact reference missing');
  const child=await (await outer.locator('iframe[title="成果物"]').elementHandle())!.contentFrame();if(!child)throw Error('artifact frame missing');
  expect(await child.evaluate(async path=>{try{await fetch(path);return false;}catch{return true;}},peerPath)).toBe(true);
  expect(await child.evaluate(path=>new Promise<boolean>(resolve=>{
   const listener=(event:SecurityPolicyViolationEvent)=>{if(event.effectiveDirective==='frame-src'){removeEventListener('securitypolicyviolation',listener);resolve(true);}};
   addEventListener('securitypolicyviolation',listener);const frame=document.createElement('iframe');frame.src=path;document.body.append(frame);
  }),peerPath)).toBe(true);
  // The known bearer remains directly readable, despite fetch/child-frame denial.
  expect((await referenceHead(page,soda,peerPath)).status()).toBe(200);
  await child.evaluate(path=>location.assign(path),peerPath);await expect.poll(()=>child.url()===soda.url+peerPath).toBe(true);await expect(artifact.getByRole('heading',{name:'成果物の実配信',exact:true})).toBeVisible();
 }
 const head=await referenceHead(page,soda,path);expect(head.status()).toBe(200);expect(Number(head.headers()['content-length'])).toBe(Buffer.byteLength(content));expect((await head.body()).length).toBe(0);expect(head.headers()['cache-control']).toBe('no-store');expect(head.headers()['content-security-policy']).not.toContain('allow-same-origin');
 await artifact.getByRole('textbox',{name:'成果物の入力',exact:true}).fill('inside');await artifact.getByRole('textbox').press('End');await page.keyboard.type(' text');await expect(artifact.getByRole('textbox')).toHaveValue('inside text');
 await artifact.getByRole('textbox').hover();await page.mouse.wheel(0,120);await artifact.getByRole('textbox').click();await page.keyboard.press('Control+v');await expect(artifact.getByRole('textbox')).toHaveValue('inside text PASTE');expect(wire.bytes().length).toBe(before);
 // Opaque nested Escape cannot bubble. Move out with real keyboard traversal.
 await page.keyboard.press('Shift+Tab');await expect(close).toBeFocused();await page.keyboard.press('Space');await expect(outer.locator('iframe[title="成果物"]')).toHaveCount(0);await expect(outer.getByRole('status')).toHaveText('閉じています');
 await expect.poll(async()=> (await referenceHead(page,soda,path)).status()).toBe(404);
 await page.keyboard.press('Escape');await expect(region.getByRole('button',{name:'操作を始める',exact:true})).toBeVisible();expect(wire.bytes().length).toBe(before);
 await input(page).click();await command(page,'printf "ARTIFACT_AFTER\\n"','ARTIFACT_AFTER');
 // A current main app uses the same real producer on a different instance.
 let dialog=await openManager(page);await dialog.getByRole('heading',{name:/^追加ビュー artifact · /}).locator('..').getByRole('button',{name:/^ビューを削除 /}).click();await submit(page);await expect(region).toHaveCount(0);await dialog.getByRole('button',{name:`アプリを開く: ${kind} artifact`,exact:true}).click();await submit(page);await closeManager(page);await page.getByRole('tab').last().click();
 const main=page.getByRole('region',{name:`${kind} artifact`,exact:true}),mainOuter=main.frameLocator('iframe');await expect(mainOuter.getByRole('button',{name:'成果物を開く',exact:true})).toBeVisible();await main.getByRole('button',{name:'操作を始める',exact:true}).click();await mainOuter.getByRole('button',{name:'成果物を開く',exact:true}).click();
 await expect(mainOuter.frameLocator('iframe[title="成果物"]').getByRole('heading',{name:'成果物の実配信',exact:true})).toBeVisible();
 const mainPath=await mainOuter.locator('iframe[title="成果物"]').getAttribute('src');if(!mainPath)throw Error('main artifact reference missing');
 await policy(page,false);await expect(main.locator('iframe')).toHaveCount(0);await expect.poll(async()=> (await referenceHead(page,soda,mainPath)).status()).toBe(404);
 const doc=await state(page,soda);expect(doc.snapshot.workspaces[0]!.project_dir).toBe(soda.project);
});
