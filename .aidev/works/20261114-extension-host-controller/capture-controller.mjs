import {readFile,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import {resolve,join} from 'node:path';
import {execFileSync} from 'node:child_process';
import assert from 'node:assert/strict';
import {checkOutputBoundary} from '../../../tools/compat/output.mjs';
const [refArg,outArg]=process.argv.slice(2);assert(refArg&&outArg);
const ref=resolve(refArg),out=resolve(outArg);await checkOutputBoundary(ref,out);
const git=(...a)=>execFileSync('git',['-C',ref,...a],{encoding:'utf8'});
const head=git('rev-parse','HEAD').trim();assert.equal(head,'176b20258b2082fa92b70abebc07e08e3023caef');assert.equal(git('status','--porcelain','--untracked-files=no').trim(),'');
const files=['packages/server/src/extensions/ExtensionHost.ts','packages/protocol/src/extension.ts','packages/server/src/extensions/approval.ts','packages/protocol/src/display.ts'];
const texts=await Promise.all(files.map(f=>readFile(join(ref,f),'utf8')));
const ts=createRequire(join(ref,'package.json'))('typescript');
const trees=texts.map((t,i)=>ts.createSourceFile(files[i],t,ts.ScriptTarget.Latest,true));
const cls=trees[0].statements.find(n=>ts.isClassDeclaration(n)&&n.name?.text==='ExtensionHost');
const names=['defaultInScope','setStatus','resetStatus','finishRun','onExit','afterPass','startOne','enforceApprovals','approvalState'];
const bodies=names.map(name=>{const m=cls.members.find(m=>m.name?.getText(trees[0])===name);assert(m,name);return m.getText(trees[0]);});
const constants=[];
for(const name of ['EXTENSION_CRASH_MAX','EXTENSION_RETRY_AFTER_TIMEOUT'])for(const s of trees[1].statements)if(ts.isVariableStatement(s))for(const d of s.declarationList.declarations)if(d.name.getText(trees[1])===name)constants.push(`const ${name}=${d.initializer.getText(trees[1])};`);
const digestSource=trees[2].statements.filter(n=>(ts.isFunctionDeclaration(n)&&n.name?.text==='entryDigest')||(ts.isVariableStatement(n)&&n.declarationList.declarations.some(d=>d.name.getText(trees[2])==='sha256'))).map(n=>n.getText(trees[2])).join('\n');
const displayFn=trees[3].statements.find(n=>ts.isFunctionDeclaration(n)&&n.name?.text==='displayLimits').getText(trees[3]);
const displayVars=new Map();for(const statement of trees[3].statements)if(ts.isVariableStatement(statement))for(const d of statement.declarationList.declarations)displayVars.set(d.name.getText(trees[3]),d.initializer.getText(trees[3]));
const selected=new Set();function selectDisplay(text){for(const name of text.match(/[A-Z][A-Z_0-9]+/g)??[])if(displayVars.has(name)&&!selected.has(name)){selected.add(name);selectDisplay(displayVars.get(name));}}
selectDisplay(displayFn);const displaySource=[...selected].reverse().map(n=>`const ${n}=${displayVars.get(n)};`).join('\n')+'\n'+displayFn;
const entry={id:'fixture',command:'node fixture.mjs',description:null,enabled:true,allow:[],onUnresponsive:'pass',cwd:null};
const wrapper=`import {createHash} from 'node:crypto';\n${constants.join('\n')}\n${digestSource}
${displaySource}
const buildExtensionEnv=()=>({});
const loadUserExtensionsFile=async(_p,deps)=>deps.load();
const loadProjectExtensionsFile=async(_p,deps)=>deps.load();
const workspaceFolderKey=ws=>JSON.stringify([!!ws.projectDir,ws.projectDir??ws.cwd]);
class ExtensionProcess { constructor(_spec,_env,_handler,_deps){this.lines=[];this.settled=Promise.resolve();this.exited=new Promise(()=>{});} start(){} send(line){this.lines.push(line);} log(){return {lines:[],dropped:0};} }
export class Oracle {
 constructor(entry,scope='user') {
  this.notes=[];this.pluginOperations={stopped(){}};
  this.clock={now:()=>0,setTimeout:(_f,ms)=>({ms}),clearTimeout:()=>{}};
  this.timings={stableMs:60000,backoffMinMs:1000,backoffMaxMs:60000};
  this.status=new Map();this.runs=new Map();this.closing=new Set();this.desired=new Map();this.workspaceFolders=new Map();this.workspaceRoots=new Map();
  this.stopped=false;this.disposed=false;this.epoch=0;this.runningMax=32;this.retryTimer=null;this.timeoutRetries=0;this.sawTimeout=false;this.reconcileQueued=false;
  this.userConfigPath='/state/extensions.json';this.newId=()=> '00000000-0000-4000-8000-000000000001';this.platform='linux';
  this.entry=entry;this.root=scope==='user'?null:'/project';this.key=scope+':fixture';this.digest=entryDigest(this.root??'',entry);
  this.opts={session:{hasPane:()=>true,commandContext:()=>({workspaceId:'ws'}),snapshot:()=>({workspaces:[{id:'ws',cwd:'/project'}]})},displays:{closeOwned:()=>[]},baseEnv:{},homeDir:'/home',deps:{file:{load:()=>({entries:[this.entry],problem:null})},projectFile:{load:()=>({entries:[this.entry],problem:null})}}};
  this.stateStore={load:async()=>({ok:true,disabled:new Set()})};this.approvals={load:async()=>({lookup:()=>({status:'approved'})})};
  this.api={helloLine:()=>({type:'ext.hello'})};this.totalBytes={};
  this.desired.set(this.key,{entry,key:this.key,digest:this.digest,scope,root:this.root,decision:'eligible'});
 }
 note(level,msg,fields){this.notes.push({level,msg,fields});} emitChanged(){} scheduleReconcile(){this.reconcileQueued=true;} sendPanes(run){run.proc.send({type:'ext.panes'});} async enqueue(fn){return fn();} async stopRun(key){const r=this.runs.get(key);if(r)this.finishRun(key,r.runId,'stopped');} async readTimed(_slot,fn){try{return {ok:true,value:await fn()};}catch{return {ok:false};}}
 ${bodies.join('\n')}
}
export {entryDigest};`;
const compiled=ts.transpileModule(wrapper,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022},reportDiagnostics:true});assert(!compiled.diagnostics?.some(d=>d.category===ts.DiagnosticCategory.Error));
const {Oracle,displayLimits}=await import('data:text/javascript;base64,'+Buffer.from(compiled.outputText).toString('base64'));
const exits=[];
for(const failures of [0,1,3,4,7])for(const uptimeMs of [0,59999,60000,60001])for(const reason of ['exited','crashed','spawn_failed','bad_lines','not_reading']){
 const h=new Oracle(entry);await h.startOne(h.key);h.status.get(h.key).failures=failures;
 h.onExit(h.key,h.newId(),{code:reason==='exited'?0:1,signal:null,reason,uptimeMs});const s=h.status.get(h.key);assert(!h.notes.some(n=>n.msg==='extension exit handling failed'),JSON.stringify(h.notes));
 exits.push({failures,uptimeMs,reason,expected:{state:s.state,failures:s.failures,nextRetryAt:s.nextRetryAt??null,timerMs:s.timer?.ms??null}});
}
const gates=[];
for(const scope of ['user','project'])for(const scenario of ['ok','stopped','pending','already-running','over-limit','config-timeout','config-absent','digest-changed','approval-timeout','approval-missing','state-timeout','state-corrupt','disabled','stop-during-read']){
 const h=new Oracle({...entry},scope);let release,entered;
 switch(scenario){
 case 'stopped':h.stopped=true;break;
 case 'pending':h.desired.get(h.key).decision='pending';break;
 case 'already-running':await h.startOne(h.key);break;
 case 'over-limit':h.runningMax=0;break;
 case 'config-timeout':h.opts.deps.file.load=h.opts.deps.projectFile.load=()=>{throw Error('fixture');};break;
 case 'config-absent':h.opts.deps.file.load=h.opts.deps.projectFile.load=()=>({entries:[],problem:null});break;
 case 'digest-changed':h.entry={...entry,command:'node changed.mjs'};break;
 case 'approval-timeout':h.approvals.load=async()=>{throw Error('fixture');};break;
 case 'approval-missing':h.approvals.load=async()=>({lookup:()=>({status:'none'})});break;
 case 'state-timeout':h.stateStore.load=async()=>{throw Error('fixture');};break;
 case 'state-corrupt':h.stateStore.load=async()=>({ok:false});break;
 case 'disabled':h.stateStore.load=async()=>({ok:true,disabled:new Set([h.key])});break;
 case 'stop-during-read':{const gate=new Promise(r=>release=r);const enter=new Promise(r=>entered=r);h.opts.deps.file.load=h.opts.deps.projectFile.load=async()=>{entered();await gate;return {entries:[entry],problem:null};};h.enter=enter;break;}
 }
 const p=h.startOne(h.key);if(h.enter){await h.enter;h.stopped=true;h.epoch++;release();}await p;
 gates.push({scope,scenario,expected:{runs:h.runs.size,status:h.status.get(h.key)?.state??null,reconcileQueued:h.reconcileQueued,lines:h.runs.get(h.key)?.proc.lines.map(l=>l.type)??[]}});
}
const scopes=[];
for(const scope of ['user','project'])for(const hasPane of [false,true])for(const folder of ['same','changed','missing'])for(const root of ['/project','/other',null]){
 const h=new Oracle(entry,scope);h.opts.session.hasPane=()=>hasPane;if(folder!=='missing')h.workspaceFolders.set('ws',JSON.stringify([false,folder==='same'?'/project':'/changed']));h.workspaceRoots.set('ws',root);
 scopes.push({scope,hasPane,folder,root,expected:h.defaultInScope({scope,root:'/project'},'pane')});
}
const retries=[];for(const previous of [0,1,2,3,4])for(const saw of [false,true])for(const stopped of [false,true]){const h=new Oracle(entry);h.timeoutRetries=previous;h.sawTimeout=saw;h.stopped=stopped;h.afterPass();retries.push({previous,saw,stopped,expected:{retries:h.timeoutRetries,sawTimeout:h.sawTimeout,timerMs:h.retryTimer?.ms??null}});}
const timestamps=[0,1,999,1000,86400000,951782400000,4107542400000,253402300799999]; for(let i=0;i<1024;i++)timestamps.push(Number(BigInt(i)*247463184123n%253402300800000n));
const dates=timestamps.map(ms=>({ms,expected:new Date(ms).toISOString()}));
const sha=s=>createHash('sha256').update(s).digest('hex');
await writeFile(out,JSON.stringify({head,node:process.version,typescript:ts.version,sources:Object.fromEntries(files.map((f,i)=>[f,sha(texts[i])])),extraction:{methods:names,methodHashes:Object.fromEntries(names.map((n,i)=>[n,sha(bodies[i])])),wrapperHash:sha(wrapper),note:'Original method bodies unchanged, TS erased. Fixed stores/clock/process/snapshot ports. No server entrypoint, filesystem writes or extension command execution.'},exits,gates,scopes,retries,dates,displayLimits:displayLimits()},null,2)+'\n');
console.log(`controller oracle: ${exits.length} exit, ${gates.length} gate, ${scopes.length} scope, ${retries.length} retry`);
