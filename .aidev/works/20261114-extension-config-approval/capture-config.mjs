import {readFile,writeFile,mkdir,symlink,mkdtemp,rm,chmod} from 'node:fs/promises';
import {checkOutputBoundary} from '../../../tools/compat/output.mjs';
import {createHash} from 'node:crypto';import {createRequire} from 'node:module';import {tmpdir} from 'node:os';import {resolve,join,dirname} from 'node:path';import {pathToFileURL} from 'node:url';import {execFileSync} from 'node:child_process';import assert from 'node:assert/strict';
const [reference,outputArg]=process.argv.slice(2);assert(reference&&outputArg,'capture-config REFERENCE OUTPUT');
const root=resolve(reference),output=resolve(outputArg);assert(!output.startsWith(root+'/'),'output must not be in reference');
await checkOutputBoundary(root,output);
const git=(...args)=>execFileSync('git',['-C',root,...args],{encoding:'utf8'});const head=git('rev-parse','HEAD').trim();assert.equal(head,'176b20258b2082fa92b70abebc07e08e3023caef');assert.equal(git('status','--porcelain','--untracked-files=no').trim(),'');
const ts=createRequire(join(root,'package.json'))('typescript');const sha=s=>createHash('sha256').update(s).digest('hex');
const files=git('ls-files','-z').split('\0').filter(p=>p.startsWith('packages/protocol/src/')&&p.endsWith('.ts')&&!p.endsWith('.test.ts')&&!p.endsWith('.d.ts'));
const source=new Map();const temp=await mkdtemp(join(tmpdir(),'soda-config-oracle-'));
try {
 await writeFile(join(temp,'package.json'),'{"type":"module"}\n');await symlink(join(root,'packages/protocol/node_modules'),join(temp,'node_modules'));
 const protocol=pathToFileURL(join(temp,'protocol/index.js')).href;
 const server=['extensions/extensionConfig.ts','extensions/approval.ts','extensions/ApprovalStore.ts','extensions/ExtensionStateStore.ts','persist/atomicFile.ts','extensions/projectRoot.ts','session/workspaceLabel.ts','session/withTimeout.ts'];
 for(const path of [...files,...server.map(p=>'packages/server/src/'+p)]) {
  const text=await readFile(join(root,path),'utf8');source.set(path,text);
  const target=join(temp,path.startsWith('packages/protocol')?'protocol/'+path.slice('packages/protocol/src/'.length):'server/'+path.slice('packages/server/src/'.length)).replace(/\.ts$/,'.js');
  const compiled=ts.transpileModule(text,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022},reportDiagnostics:true});assert(!compiled.diagnostics?.some(d=>d.category===ts.DiagnosticCategory.Error));
  await mkdir(dirname(target),{recursive:true});await writeFile(target,compiled.outputText.replace(/(["'])@sodashitsu\/protocol\1/g,JSON.stringify(protocol)));
 }
 const config=await import(pathToFileURL(join(temp,'server/extensions/extensionConfig.js')).href);
 const {resolveProjectRoot}=await import(pathToFileURL(join(temp,'server/extensions/projectRoot.js')).href);
 const {gitConfigValue}=await import(pathToFileURL(join(temp,'server/session/workspaceLabel.js')).href);
 const approval=await import(pathToFileURL(join(temp,'server/extensions/approval.js')).href);
 const {ApprovalStore,ApprovalSet}=await import(pathToFileURL(join(temp,'server/extensions/ApprovalStore.js')).href);
 const {ExtensionStateStore}=await import(pathToFileURL(join(temp,'server/extensions/ExtensionStateStore.js')).href);
 const constants=await import(protocol);
 const cases=[];const add=(name,text,scope='user')=>cases.push({name,text,scope,expected:config.parseExtensionsJson(text,scope)});
 const entry=(over={})=>({id:'hello',command:'echo synthetic',...over});const file=e=>JSON.stringify({extensions:e});
 for(const text of ['', 'x','null','[]','{}','{"extensions":null}','{"extensions":{}}','{"extensions":[]}', '\ufeff{"extensions":[]}'])add('syntax-'+cases.length,text);
 for(const field of ['id','command','description','enabled','allow','onUnresponsive','cwd','tabView','views'])for(const value of [null,false,1,[],{}])add(`${field}-type-${typeof value}-${cases.length}`,file([entry({[field]:value})]));
 for(const id of ['', 'a','0','a'.repeat(64),'a'.repeat(65),'A','-x','a.b','a\n'])add('id-'+cases.length,file([entry({id})]));
 for(const field of ['command','description','cwd'])for(const value of ['', ' ', ' echo','echo ', 'a'.repeat(field==='description'?200:1024), 'a'.repeat(field==='description'?201:1025),'日本語😀','line\nsecret','\t','\u200b','\u00a0','\uFEFF','\ud800','\u0378','\u{1F600}','/tmp/synthetic','relative'])add(field+'-value-'+cases.length,file([entry({[field]:value})]));
 for(const scope of ['user','project'])for(const e of [entry(),entry({description:''}),entry({enabled:false,allow:['desktop-agent','script-html','agent-start'],onUnresponsive:'block'}),entry({allow:['script-html','script-html']}),entry({allow:['unknown']}),entry({cwd:'/tmp/synthetic'}),entry({unknown:1}),entry({['secret\nvalue']:1})])add('scope-'+cases.length,file([e]),scope);
 add('duplicate-id',file([entry(),entry()]));add('entries-16',file(Array.from({length:16},(_,i)=>entry({id:'x'+i}))));add('entries-17',file(Array.from({length:17},(_,i)=>entry({id:'x'+i}))));
 add('unknown-root',JSON.stringify({extensions:[],unknown:1}));add('unknown-names',JSON.stringify({extensions:[entry({b:1,'2':1,a:1,'01':1,'secret\n':1})]}));
 add('duplicate-property','{"extensions":[{"id":"bad","id":"hello","command":"x","enabled":false,"enabled":true}]}');
 const tab={title:'Synthetic',display:'main'};const view={id:'view',title:'Synthetic',placements:['right']};
 for(const value of [tab,{...tab,title:''},{...tab,title:'a'.repeat(81)},{...tab,title:'\ud800'},{...tab,display:'bad.dot'},{...tab,mobileDisplay:'mobile',terminalDisplay:'terminal',requiresProject:false},{...tab,unknown:1}])add('tab-'+cases.length,file([entry({tabView:value})]));
 for(const value of [[],[view],[{...view,assistant:true,targets:['tab','pane'],terminal:{format:'html'},requiresProject:true}],[{...view,placements:[]}],[{...view,placements:['right','right']}],[{...view,placements:['unknown']}],[{...view,targets:[]}],[{...view,targets:['tab','tab']}],[{...view,terminal:{format:'unknown'}}],[{...view,unknown:1}],[view,view],Array.from({length:17},(_,i)=>({...view,id:'v'+i}))])add('views-'+cases.length,file([entry({views:value})]));
 const edgeCases=[];
 for(const [name,e] of [
  ['view-id-empty',entry({views:[{...view,id:''}]})],['view-id-type',entry({views:[{...view,id:1}]})],
  ['view-assistant-null',entry({views:[{...view,assistant:null}]})],['view-requires-null',entry({views:[{...view,requiresProject:null}]})],
  ['view-terminal-null',entry({views:[{...view,terminal:null}]})],['view-terminal-empty',entry({views:[{...view,terminal:{}}]})],
  ['view-target-number',entry({views:[{...view,targets:[1]}]})],['view-eight-placements',entry({views:[{...view,placements:Array(8).fill('right')}]})],
  ['tab-mobile-invalid',entry({tabView:{...tab,mobileDisplay:'x.y'}})],['tab-requires-null',entry({tabView:{...tab,requiresProject:null}})],
  ['views-before-enabled',entry({views:[{...view,id:''}],enabled:null})],['title-40-emoji',entry({views:[{...view,title:'😀'.repeat(40)}]})],
  ['description-100-emoji',entry({description:'😀'.repeat(100)})],['description-101-emoji',entry({description:'😀'.repeat(101)})],
  ['description-200-emoji',entry({description:'😀'.repeat(200)})],['description-201-emoji',entry({description:'😀'.repeat(201)})],
  ['title-80-emoji',entry({views:[{...view,title:'😀'.repeat(80)}]})],['title-81-emoji',entry({views:[{...view,title:'😀'.repeat(81)}]})],
  ['command-1024-points',entry({command:'x'.repeat(1023)+'😀'})],['command-1025-points',entry({command:'x'.repeat(1024)+'😀'})],
 ]) {const text=file([e]);edgeCases.push({name,text,scope:'user',expected:config.parseExtensionsJson(text,'user')});}
 const shimSource="import {win32} from 'node:path';export const {dirname,isAbsolute,join}=win32;";
 const pathShim=join(temp,'windows-path.js');await writeFile(pathShim,shimSource);
 const configCompiled=await readFile(join(temp,'server/extensions/extensionConfig.js'),'utf8');
 await writeFile(join(temp,'server/extensions/extensionConfigWindows.js'),configCompiled.replace(/(["'])node:path\1/g,JSON.stringify(pathToFileURL(pathShim).href)));
 const winConfig=await import(pathToFileURL(join(temp,'server/extensions/extensionConfigWindows.js')).href);
 const pathCases=[];for(const cwd of ['/', '/tmp/a','relative','C:\\temp\\a','C:temp','\\rooted','\\\\srv\\share','1:\\invalid','/tmp/\ud800'])for(const flavor of ['posix','windows']){const text=file([entry({cwd})]);pathCases.push({flavor,text,expected:(flavor==='windows'?winConfig:config).parseExtensionsJson(text,'user')});}
 // Ordering of zod issues and post-parse duplicate checks.
 add('invalid-elements-before-array-cap',file(Array(17).fill({})));
 add('all-fields-invalid',file([{id:null,command:null,description:null,enabled:null,allow:null,onUnresponsive:null,cwd:null,tabView:null,views:null,unknown:1}]));
 const units=s=>Array.from({length:s.length},(_,i)=>s.charCodeAt(i));
 const stringifyCases=[...Array.from({length:32},(_,i)=>String.fromCharCode(i)),String.fromCharCode(127),String.fromCharCode(0xd800),String.fromCharCode(0xdbff),String.fromCharCode(0xdc00),String.fromCharCode(0xdfff),'日本語😀','\u2028\u2029','"\\/','\ud800\ud800\udc00'].map(text=>({input:JSON.stringify(text),units:units(text),expected:JSON.stringify(text)}));
 const ranges=[];let start=null;for(let cp=0;cp<=0x10ffff;cp++){const forbidden=constants.hasForbiddenChars(String.fromCodePoint(cp));if(forbidden&&start===null)start=cp;if(!forbidden&&start!==null){ranges.push([start,cp-1]);start=null;}}if(start!==null)ranges.push([start,0x10ffff]);
 const digestCases=[];for(const r of ['', '/synthetic/project','/日本語😀'])for(const raw of [entry(),entry({enabled:false}),entry({description:'日本語😀',allow:['script-html','agent-start']}),entry({description:'line\n\ud800',cwd:'/tmp/synthetic'}),entry({tabView:tab,views:[view]})]) {
  const normalized={id:raw.id,command:raw.command,description:raw.description??null,enabled:raw.enabled??true,allow:raw.allow??[],onUnresponsive:raw.onUnresponsive??'pass',cwd:raw.cwd??null,...(raw.tabView?{tabView:raw.tabView}:{}),...(raw.views?{views:raw.views}:{})};
  digestCases.push({root:r,entry:normalized,expected:approval.entryDigest(r,normalized)});
 }
 const keys=[];for(const scope of ['user','project'])for(const r of [null,'','/synthetic/project','/日本語😀']){try{keys.push({scope,root:r,id:'hello',expected:approval.instanceKey(scope,r,'hello')});}catch{keys.push({scope,root:r,id:'hello',error:true});}}
 const base={id:'hello',command:'echo synthetic',description:null,enabled:true,allow:[],onUnresponsive:'pass',cwd:null};
 const record={root:'/synthetic/project',id:'hello',approved:{digest:'a'.repeat(64),at:'2026-01-01',entry:base},denied:{digest:'b'.repeat(64),at:'2026-01-02'}};
 const lookups=[];for(const recs of [[],[record],[{...record,denied:{digest:'a'.repeat(64),at:'2026-01-02'}}]])for(const digest of ['a','b','c'].map(c=>c.repeat(64))){const set=new ApprovalSet(recs,null);lookups.push({records:recs,root:record.root,id:'hello',digest,expected:set.lookup(record.root,'hello',digest),list:set.list()});}
 function fakeOpen(text,over={}){return async()=>({stat:async()=>({isFile:()=>true,size:Buffer.byteLength(text),uid:1234,mode:0o100600,...over}),read:async(buf,offset,length,position)=>{const data=Buffer.from(text);const n=Math.min(length,Math.max(0,data.length-position));data.copy(buf,offset,position,position+n);return {bytesRead:n};},close:async()=>{}});}
 const protocolRequire=createRequire(join(root,'packages/protocol/package.json'));
 const zodChecks=join(dirname(protocolRequire.resolve('zod/package.json')),'v4/core/checks.js');const zodUtil=join(dirname(protocolRequire.resolve('zod/package.json')),'v4/core/util.js');
 const libraries=[{package:'zod',version:'4.6.5',sources:await Promise.all([zodChecks,zodUtil].map(async p=>({path:p.slice(p.lastIndexOf('/zod/')+5),sha256:sha(await readFile(p))})))}];
 const storeReads=[];for(const raw of [{version:1,records:[]},{version:1,records:[record]},{version:1,records:[record,record]},{version:2,records:[]},{version:1,records:[{...record,unknown:1}]},{version:1,records:[{...record,root:'relative'}]},{version:1,records:[{...record,approved:{...record.approved,entry:{...base,command:'\u0000'}}}]},null,{}, {version:1,records:[{root:record.root,id:'hello'}]}]) {
  const text=JSON.stringify(raw);const set=await new ApprovalStore('/synthetic',{open:fakeOpen(text),getuid:()=>1234,platform:'linux'}).load();storeReads.push({text,expected:{records:set.records,problem:set.problem}});
 }
 const stateReads=[];for(const raw of [{version:1,disabled:[]},{version:1,disabled:['user:hello','user:hello','project:x:y']},{version:2,disabled:[]},{version:1,disabled:['']},{version:1,disabled:['\ud800']},{version:1,disabled:['a'.repeat(161)]},null,{}, {version:1,disabled:[],unknown:1}]) {
  const text=JSON.stringify(raw);const value=await new ExtensionStateStore('/synthetic',{open:fakeOpen(text),getuid:()=>1234,platform:'linux'}).load();stateReads.push({text,expected:value.ok?{ok:true,disabled:[...value.disabled]}:value});
 }
 // Primary-code probe: an atomic write already started can outlive the outer timeout.
 // Only the import of atomicFile is redirected; all ApprovalStore bodies stay unchanged.
 const probeDir=join(temp,'probe-state');await mkdir(probeDir);
 let entered,release;const enteredP=new Promise(r=>entered=r);const gateP=new Promise(r=>release=r);
 globalThis.__sodaConfigProbe={entered,gateP};
 const gateSource="import {writeFileAtomic as real} from './atomicFile.js';export async function writeFileAtomic(p,c){globalThis.__sodaConfigProbe.entered();await globalThis.__sodaConfigProbe.gateP;return real(p,c);}";
 await writeFile(join(temp,'server/persist/gatedAtomic.js'),gateSource);
 const compiledApproval=await readFile(join(temp,'server/extensions/ApprovalStore.js'),'utf8');
 await writeFile(join(temp,'server/extensions/ApprovalStoreGated.js'),compiledApproval.replace('../persist/atomicFile.js','../persist/gatedAtomic.js'));
 const {ApprovalStore:GatedStore}=await import(pathToFileURL(join(temp,'server/extensions/ApprovalStoreGated.js')).href);
 const gated=new GatedStore(probeDir,{timeoutMs:40,lockRetryMs:5});
 const decision=gated.decideApproved(record.root,'hello','a'.repeat(64),base).then(()=>({ok:true}),e=>({ok:false,code:e.code,message:e.message}));
 await enteredP;const returned=await decision;let existedAtReturn=true;try{await readFile(join(probeDir,'extension-approvals.json'));}catch(e){assert.equal(e.code,'ENOENT');existedAtReturn=false;}
 const pending=gated.writing;release();await pending;delete globalThis.__sodaConfigProbe;
 const after=await gated.load();const atomicTimeoutProbe={transformation:'Only atomicFile import redirected to a gate before original writeFileAtomic; no ApprovalStore body edits.',gateSourceSha256:sha(gateSource),returned,existedAtReturn,lookupAfterRelease:after.lookup(record.root,'hello','a'.repeat(64))};
 assert.equal(returned.ok,false);assert.equal(existedAtReturn,false);assert.equal(atomicTimeoutProbe.lookupAfterRelease.status,'approved');

 await writeFile(join(temp,'server/extensions/ApprovalStoreTrim.js'),compiledApproval+'\nexport {trim};\n');
 const {trim:originalTrim}=await import(pathToFileURL(join(temp,'server/extensions/ApprovalStoreTrim.js')).href);
 const trimTree=ts.createSourceFile('ApprovalStore.ts',source.get('packages/server/src/extensions/ApprovalStore.ts'),ts.ScriptTarget.Latest,true);
 const trimSource=trimTree.statements.find(n=>ts.isFunctionDeclaration(n)&&n.name.text==='trim').getText(trimTree);
 const retentionCases=[];for(const name of ['iso','legacy','unused-legacy']) {
  const records=Array.from({length:257},(_,i)=>({...record,id:'r'+i,approved:{...record.approved,at:`2026-11-14T00:00:00.${String(i%9).padStart(3,'0')}Z`},...(i%3===0?{denied:{...record.denied,at:`2026-11-14T00:00:00.${String(10+i%9).padStart(3,'0')}Z`}}:{denied:undefined})}));
  if(name==='legacy')records[0].approved.at='legacy';
  if(name==='unused-legacy')records[0].approved.at='!legacy';
  retentionCases.push({name,records,expectedIds:originalTrim(records).map(r=>r.id),rustPolicy:name==='legacy'?'reject-and-preserve':'match'});
 }
 const mutationDir=join(temp,'approval-mutations');await mkdir(mutationDir);
 const at='2026-11-14T00:00:00.000Z',mutationStore=new ApprovalStore(mutationDir,{now:()=>new Date(at)});
 const approvalMutations=[];const approvalOps=[{kind:'approve',digest:'a'.repeat(64)},{kind:'deny',digest:'b'.repeat(64)},{kind:'revokeApproved'},{kind:'approve',digest:'c'.repeat(64)},{kind:'revoke'}];
 for(const op of approvalOps){if(op.kind==='approve')await mutationStore.decideApproved(record.root,base.id,op.digest,base);else if(op.kind==='deny')await mutationStore.decideDenied(record.root,base.id,op.digest);else if(op.kind==='revokeApproved')await mutationStore.revokeApprovedOnly(record.root,base.id);else await mutationStore.revoke(record.root,base.id);approvalMutations.push({op,at,root:record.root,entry:base,expectedRecords:(await mutationStore.load()).records});}
 const stateMutations=[];const many=Array.from({length:256},(_,i)=>'project:old:'+i),knownMany=Array.from({length:256},(_,i)=>'user:k'+i);
 const stateOps=[
 {name:'prune-user-keep-project',before:{version:1,disabled:['user:gone','project:old:id','user:kept']},key:'user:new',disabled:true,known:['user:kept','user:new']},
 {name:'enable-kept',before:{version:1,disabled:['project:old:id','user:kept','user:new']},key:'user:kept',disabled:false,known:['user:new']},
 {name:'enable-project',before:{version:1,disabled:['project:old:id','user:new']},key:'project:old:id',disabled:false,known:['user:new']},
 {name:'rebuild-corrupt',before:'x',key:'user:new',disabled:true,known:['user:new']},
 {name:'rebuild-future',before:{version:2,disabled:[]},key:'user:new',disabled:true,known:['user:new']},
 {name:'evict-old-project',before:{version:1,disabled:many},key:'user:new',disabled:true,known:['user:new']},
 {name:'refuse-known-over-limit',before:{version:1,disabled:knownMany},key:'user:new',disabled:true,known:[...knownMany,'user:new']},
 ];
 for(const [i,op] of stateOps.entries()){const dir=join(temp,'state-mutation-'+i);await mkdir(dir);const path=join(dir,'extension-state.json');await writeFile(path,typeof op.before==='string'?op.before:JSON.stringify(op.before),{mode:0o600});const store=new ExtensionStateStore(dir);let result;try{await store.setDisabled(op.key,op.disabled,new Set(op.known));result={ok:true};}catch(e){result={ok:false,code:e.code,message:e.message};}stateMutations.push({...op,result,after:JSON.parse(await readFile(path,'utf8'))});}

 const fileInputs=[];
 for(const scope of ['user','project']) {
  for(const kind of ['valid','missing','symlink','directory','fifo','bad-utf8','bom','too-large','readable','group-write','other-write'])fileInputs.push({name:`${scope}-${kind}`,scope,kind});
 }
 for(const kind of ['soda-missing','soda-symlink','soda-file','soda-group-write','soda-other-write','root-group-write','root-other-write','ancestor-group-write','ancestor-other-write','ancestor-sticky'])fileInputs.push({name:kind,scope:'project',kind});
 const fileLoads=[];
 for(const input of fileInputs) {
  const parent=join(temp,'file-cases',input.name),dir=join(parent,'root');await mkdir(dir,{recursive:true,mode:0o700});await chmod(parent,0o700);await chmod(dir,0o700);
  const soda=join(dir,'.soda'),path=join(input.scope==='user'?dir:soda,'extensions.json');
  if(input.scope==='project'&&input.kind!=='soda-missing') {
   if(input.kind==='soda-file')await writeFile(soda,'file');
   else if(input.kind==='soda-symlink'){await mkdir(join(dir,'actual'),{mode:0o700});await symlink('actual',soda);}
   else await mkdir(soda,{mode:0o700});
  }
  const body=Buffer.from(JSON.stringify({extensions:[{id:'hello',command:'echo hello'}]}));
  if(!['missing','soda-file','soda-missing'].includes(input.kind)) {
   if(input.kind==='symlink'){await writeFile(join(dir,'actual-file'),body,{mode:0o600});await symlink(join(dir,'actual-file'),path);}
   else if(input.kind==='directory')await mkdir(path,{mode:0o700});
   else if(input.kind==='fifo')execFileSync('mkfifo',['-m','600',path]);
   else await writeFile(path,input.kind==='bad-utf8'?Buffer.from([0xff]):input.kind==='bom'?Buffer.concat([Buffer.from([0xef,0xbb,0xbf]),body]):input.kind==='too-large'?Buffer.alloc(65537,32):body,{mode:0o600});
  }
  if(input.kind==='readable')await chmod(path,0o644);
  if(input.kind==='group-write')await chmod(path,0o620);
  if(input.kind==='other-write')await chmod(path,0o602);
  if(input.kind==='soda-group-write')await chmod(soda,0o720);
  if(input.kind==='soda-other-write')await chmod(soda,0o702);
  if(input.kind==='root-group-write')await chmod(dir,0o720);
  if(input.kind==='root-other-write')await chmod(dir,0o702);
  if(input.kind==='ancestor-group-write')await chmod(parent,0o720);
  if(input.kind==='ancestor-other-write')await chmod(parent,0o702);
  if(input.kind==='ancestor-sticky')await chmod(parent,0o1777);
  const result=input.scope==='user'?await config.loadUserExtensionsFile(path):await config.loadProjectExtensionsFile(dir);
  fileLoads.push({input,expected:{ids:result.entries.map(e=>e.id),problem:result.problem,warning:result.warning??null,...(input.scope==='project'?{groupWritable:result.groupWritable}:{})}});
 }
 const rootInputs=['git-dir','nested','cwd-file','gitdir-relative','gitdir-absolute','gitdir-bom','gitdir-oversized','git-missing-head','malformed-git','bare-true','bare-false','explicit','cwd-symlink'];
 const projectRoots=[];
 for(const name of rootInputs) {
  const base=join(temp,'root-cases',name),dir=join(base,'root'),shared=join(base,'shared');await mkdir(dir,{recursive:true,mode:0o700});
  let cwd=dir;const explicit=name==='explicit';
  if(['git-dir','nested','cwd-file','cwd-symlink','git-missing-head'].includes(name)){await mkdir(join(dir,'.git'));if(name!=='git-missing-head')await writeFile(join(dir,'.git/HEAD'),'ref: refs/heads/main\n');}
  if(name.startsWith('gitdir-')){await mkdir(shared);await writeFile(join(shared,'HEAD'),'ref: refs/heads/main\n');await writeFile(join(dir,'.git'),(name==='gitdir-bom'?'\ufeff':'')+'gitdir: '+(name==='gitdir-absolute'?shared:'../shared')+(name==='gitdir-oversized'?' '.repeat(65537):'')+'\n');}
  if(name==='malformed-git')await writeFile(join(dir,'.git'),'wrong');
  if(name.startsWith('bare-')){await mkdir(join(dir,'objects'));await mkdir(join(dir,'refs'));await writeFile(join(dir,'HEAD'),'ref: refs/heads/main\n');await writeFile(join(dir,'config'),'[core]\n bare = '+(name==='bare-true'?'TRUE # yes':'false')+'\n');}
  if(name==='nested'){cwd=join(dir,'deep/sub');await mkdir(cwd,{recursive:true});}
  if(name==='cwd-file'){cwd=join(dir,'file');await writeFile(cwd,'file');}
  if(name==='cwd-symlink'){cwd=join(base,'link');await symlink(dir,cwd);}
  const result=await resolveProjectRoot(cwd,{},explicit);
  projectRoots.push({name,expected:result===null?null:result.replaceAll(base,'<CASE>'),explicit});
 }
 const gitConfigInputs=['[core]\nbare=true','[CORE]\nBARE = TRUE ; hi','[core]\nbare=false\nbare=true','[core]\n[remote "x"]\nbare=true','[core]\n[broken\nbare=true','[core]junk\nbare=true','[core]\nbare=true ; comment # later','[core]\nbare=true#comment','\ufeff[core]\nbare=\u00a0true\u00a0','[core]\nbare=\u0085true'];
 const gitConfigCases=gitConfigInputs.map(text=>({text,expected:gitConfigValue(text,'core','bare')}));
 await writeFile(output,JSON.stringify({schemaVersion:1,sourceCommit:head,runtime:{node:process.version,typescript:ts.version,zod:createRequire(join(root,'packages/protocol/package.json'))('zod/package.json').version,unicode:process.versions.unicode,icu:process.versions.icu},sources:[...source].map(([path,text])=>({path,sha256:sha(text)})),transformation:'TypeScript erasure only; bare protocol import replaced with compiled original index in an isolated temporary directory. No server entrypoints. Store load uses bounded synthetic fd stubs; atomic timeout probe writes only inside the temporary probe-state directory. Windows pathCases redirect only node:path to a win32 export shim. Pure retention export, approval/state mutations and timeout probes use only temporary owned directories. Actual file/root cases write only owned temporary directories; root discovery and git config helpers are imported without entrypoints. No extension execution.',stringNormalization:'Ill-formed UTF16 strings in oracle metadata/expected values use {$utf16:[code units]}; JSON source text strings are unchanged.',fileLoads,projectRoots,gitConfigCases,retentionCases,trimSourceSha256:sha(trimSource),approvalMutations,stateMutations,libraries,atomicTimeoutProbe,stringifyCases,cases,edgeCases,pathCases,pathShimSourceSha256:sha(shimSource),forbiddenRanges:ranges,digestCases,instanceKeys:keys,approvalLookups:lookups,approvalReads:storeReads,stateReads},(_key,value)=>typeof value==='string'&&!value.isWellFormed()?{$utf16:units(value)}:value,2)+'\n');console.log(`config oracle: ${cases.length} parser cases, ${ranges.length} Unicode ranges, ${digestCases.length} digests, ${keys.length} keys, ${lookups.length} lookups, ${storeReads.length}+${stateReads.length} reads`);
}finally{await rm(temp,{recursive:true,force:true});}
