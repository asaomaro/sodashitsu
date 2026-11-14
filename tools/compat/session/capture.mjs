import {readFile,writeFile} from 'node:fs/promises';
import {createRequire} from 'node:module';
import {createHash} from 'node:crypto';
import {execFileSync} from 'node:child_process';
import {resolve,join} from 'node:path';
import assert from 'node:assert/strict';
import {checkOutputBoundary} from '../output.mjs';
const [reference,destination]=process.argv.slice(2),ref=resolve(reference),out=resolve(destination);
await checkOutputBoundary(ref,out);
const git=(...args)=>execFileSync('git',['-C',ref,...args],{encoding:'utf8'}).trim();
assert.equal(git('rev-parse','HEAD'),'176b20258b2082fa92b70abebc07e08e3023caef');
assert.equal(git('status','--porcelain','--untracked-files=no'),'');
const require=createRequire(join(ref,'package.json')),ts=require('typescript');
const z=createRequire(join(ref,'packages/server/package.json'))('zod').z;
const sources=[];let code='';
for(const [path,names] of [
 ['packages/protocol/src/commands.ts',['COMMAND_ID_RE']],
 ['packages/protocol/src/display.ts',['DISPLAY_NAME_RE']],
 ['packages/protocol/src/agentStart.ts',['AGENT_START_EXECUTABLES','agentStartExecutable']],
 ['packages/protocol/src/desktopAssistant.ts',['AssistantLaunchSettings','AssistantAgentKind','AssistantDeviceId','assistantAgentName','AssistantWorkspaceBinding']],
 ['packages/protocol/src/extension.ts',['ViewPlacementSchema']],
 ['packages/protocol/src/messages.ts',['paneId','SidebarLayoutSchema','PluginTabSchema','NativeTabViewSchema','TabViewInstanceSchema']],
 ['packages/server/src/persist/SessionFile.ts',['LayoutNodeSchema','SessionFilePaneSchema','SessionFileTabSchema','SessionFileWorkspaceSchema','SessionFileGroupSchema','SessionFileDataSchema']],
]) {
 const raw=await readFile(join(ref,path),'utf8'),tree=ts.createSourceFile(path,raw,ts.ScriptTarget.Latest,true);
 const picked=[];
 for(const node of tree.statements){const name=ts.isFunctionDeclaration(node)?node.name?.text:ts.isVariableStatement(node)?node.declarationList.declarations[0].name.getText(tree):null;if(names.includes(name)){code+=node.getText(tree).replace(/^export\s+/,'')+'\n';picked.push(name);}}
 assert.deepEqual(picked.toSorted(),names.toSorted(),path);
 sources.push({path,sha256:createHash('sha256').update(raw).digest('hex'),symbols:picked});
}
const js=ts.transpileModule(code,{compilerOptions:{target:ts.ScriptTarget.ES2024,module:ts.ModuleKind.ESNext}}).outputText;
const schema=new Function('z',js+'\nreturn SessionFileDataSchema;')(z);
const sample={schema:1,savedAt:'not-a-date',workspaces:[{id:'w1',label:'workspace',cwd:'/tmp/example',activeTabId:'t1',tabs:[{id:'t1',label:'tab',focusedPaneId:'p1',zoomedPaneId:null,layout:{type:'pane',paneId:'p1'},panes:[{id:'p1',label:null,cwd:'/tmp/example',shell:'/bin/sh'}]}]}],focus:{workspaceId:'w1',tabId:'t1',paneId:'p1'}};
const cases=[];
function add(name,edit=()=>{}){const input=structuredClone(sample);edit(input,input.workspaces[0],input.workspaces[0].tabs[0],input.workspaces[0].tabs[0].panes[0]);const result=schema.safeParse(input);cases.push({name,input,accepted:result.success,...result.success?{output:result.data}:{}});}
add('legacy-minimal');add('empty-session',s=>{s.workspaces=[];s.focus=null;});
for(const key of Object.keys(sample))add('missing-'+key,s=>delete s[key]);
for(const value of [null,0,'1',2])add('bad-schema-'+JSON.stringify(value),s=>s.schema=value);
add('unknown-keys',(s,w,t,p)=>{s.extra=1;w.extra=2;t.extra=3;p.extra=4;t.layout.extra=5;s.focus.extra=6;});
for(const field of ['groupId','repoKey'])for(const v of [null,'',2])add(field+JSON.stringify(v),(s,w)=>w[field]=v);
for(const field of ['autoLabel','isLinkedWorktree','representative'])for(const v of [true,false,0,null])add(field+JSON.stringify(v),(s,w)=>w[field]=v);
for(const n of [0,1,4096,4097])add('project-length-'+n,(s,w)=>w.projectDir='x'.repeat(n));
add('project-utf16-limit',(s,w)=>w.projectDir='😀'.repeat(2049));
for(const value of [{top:[],groups:{},ungrouped:[]},{top:[],groups:{}},null,42,{top:['unknown'],groups:{g:['w:w1']},ungrouped:[],extra:1}])add('sidebar-'+cases.length,s=>s.layout=value);
for(const value of [{},null,{a:1},{a:'g',__proto__:null}])add('repo-groups-'+cases.length,s=>s.repoGroups=value);
for(const status of ['running','failed','idle',null])add('status-'+status,(s,w,t,p)=>p.status=status);
for(const n of [0,2,8,9])add('session-history-'+n,(s,w,t,p)=>p.agentSessionHistory=Array.from({length:n},()=>({kind:'custom',sessionId:'a',reportedAt:-1.25,extra:1})));
add('agent-session',(s,w,t,p)=>p.agentSession={kind:'',sessionId:'',reportedAt:1e20});
add('legacy-dangling-valid',(s,w,t)=>{t.focusedPaneId='missing';t.layout.paneId='missing';});
add('split',(s,w,t)=>t.layout={type:'split',id:'s1',dir:'down',ratio:-4,a:t.layout,b:{type:'pane',paneId:'unknown'}});
for(const dir of ['right','down','left'])add('split-dir-'+dir,(s,w,t)=>t.layout={type:'split',id:'s1',dir,ratio:1.4,a:t.layout,b:t.layout});
const uuid='00000000-0000-4000-8000-000000000001';
const view={id:uuid,extensionKey:'user:demo',viewId:'main',display:'main',paneId:'p1',target:'pane',placement:'right'};
for(const placement of ['right','left','top','bottom','float','band-top','band-bottom','center'])add('view-'+placement,(s,w,t)=>t.views=[{...view,placement}]);
for(const name of ['','A','a-1','a b','a'.repeat(32),'a'.repeat(33),'a\n'])add('display-'+cases.length,(s,w,t)=>t.plugin={extensionKey:'x',display:name});
for(const name of ['','a','A','a'.repeat(64),'a'.repeat(65),'a\n'])add('view-id-'+cases.length,(s,w,t)=>t.views=[{...view,viewId:name}]);
for(const n of [0,16,17])add('view-count-'+n,(s,w,t)=>t.views=Array.from({length:n},(_,i)=>({...view,id:`00000000-0000-4000-8000-${String(i).padStart(12,'0')}`})));
add('duplicate-views',(s,w,t)=>t.views=[view,view]);
add('invalid-view-id',(s,w,t)=>t.views=[{...view,id:'old'}]);
add('virtual-no-anchor',(s,w,t,p)=>p.virtual=true);
add('display-anchor',(s,w,t)=>{t.displayPaneId='app';t.panes.push({id:'app',label:null,cwd:'',shell:'',virtual:true});t.views=[{...view,target:'tab',paneId:'app'}];});
for(const field of ['target','paneId','focusedPaneId','zoomedPaneId'])add('view-bad-'+field,(s,w,t)=>{t.views=[{...view}];if(field in view)t.views[0][field]='bad';else t[field]='bad';});
for(const nativeView of ['web-preview','desktop','vscode','other'])add('native-'+nativeView,(s,w,t)=>t.nativeView=nativeView);
for(const terminal of [{format:'text'},{format:'markdown'},{format:'html'},{format:'other'},{format:'text',extra:1}])add('terminal-'+cases.length,(s,w,t)=>t.views=[{...view,terminal}]);
const binding={deviceId:uuid,paneId:uuid,kind:'codex',name:'asst-'+BigInt('0x'+uuid.replaceAll('-','')).toString(36),launchRequested:false};
add('assistant',(s,w)=>w.assistant=binding);
add('assistant-uppercase',(s,w)=>w.assistant={...binding,deviceId:uuid.toUpperCase()});
for(const [field,v] of [['name','asst-bad'],['kind','unknown'],['extra',1],['paneId','p1'],['launchSettings',{}],['launchSettings',{effort:'high',model:'model:test'}],['launchSettings',{model:'bad model'}],['launchSettings',{extra:1}],['sessionId','bad space'],['lastInstanceId',uuid]])add('assistant-'+field+'-'+cases.length,(s,w)=>w.assistant={...binding,[field]:v});
// Every required/optional shape is probed independently, including nested rescue.
for(const [scope,fields] of [['root',['savedAt','groups','workspaces','focus']],['workspace',['assistant','id','label','autoLabel','groupId','repoKey','isLinkedWorktree','worktreeKey','representative','cwd','projectDir','activeTabId','tabs']],['tab',['id','label','focusedPaneId','zoomedPaneId','layout','nativeView','plugin','perspective','displayPaneId','views','panes']],['pane',['virtual','id','label','cwd','shell','status','agentSession','agentSessionHistory']]])for(const field of fields)for(const value of [null,42,false,[],{}])add(`${scope}-${field}-${JSON.stringify(value)}`,(s,w,t,p)=>({root:s,workspace:w,tab:t,pane:p}[scope][field]=value));
for(const id of ['00000000-0000-0000-0000-000000000000','ffffffff-ffff-ffff-ffff-ffffffffffff','FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF','00000000-0000-1000-8000-000000000001','00000000-0000-8000-b000-000000000001','00000000-0000-9000-8000-000000000001','00000000-0000-4000-7000-000000000001',uuid+'\n'])add('uuid-'+id,(s,w,t)=>t.views=[{...view,id}]);
for(const v of [null,{}, {kind:'x',sessionId:'id'}, {kind:'x',sessionId:'id',reportedAt:9007199254740993}])add('agent-ref-'+cases.length,(s,w,t,p)=>p.agentSession=v);
for(const v of [[],[{id:'g',label:'',collapsed:false,extra:1}],[{id:'g',label:'x'}]])add('groups-'+cases.length,s=>s.groups=v);
for(const field of ['id','extensionKey','display','paneId','target','placement','viewId'])add('view-missing-'+field,(s,w,t)=>{const v={...view};delete v[field];t.views=[v];});
for(const effort of ['','none','minimal','low','medium','high','xhigh','max','ultra','bad'])add('effort-'+effort,(s,w)=>w.assistant={...binding,launchSettings:{effort}});
for(const id of ['00000000-0000-0000-0000-000000000000','ffffffff-ffff-ffff-ffff-ffffffffffff','ABCDEFAB-CDEF-4ABC-8ABC-ABCDEFABCDEF'])add('assistant-device-'+id,(s,w)=>w.assistant={...binding,deviceId:id,name:'asst-'+BigInt('0x'+id.replaceAll('-','')).toString(36)});
for(const n of [4096,4097])add('project-codepoints-'+n,(s,w)=>w.projectDir='😀'.repeat(n));
for(const field of ['repoGroups','layout'])add('proto-record-'+field,s=>{const record=JSON.parse('{"__proto__":42,"constructor":"kept"}');s[field]=field==='layout'?{top:[],groups:JSON.parse('{"__proto__":42,"constructor":[]}'),ungrouped:[]}:record;});
const differences=[];
for(const [name,raw] of [
 ['unpaired-surrogate',String.raw`{"schema":1,"savedAt":"\ud800","workspaces":[],"focus":null}`],
 ['nonfinite-unknown',String.raw`{"schema":1,"savedAt":"","workspaces":[],"focus":null,"unknown":1e400}`],
]) {const result=schema.safeParse(JSON.parse(raw));assert(result.success);differences.push({name,raw,sourceAccepted:true,sourceOutputJson:JSON.stringify(result.data),rustError:'InvalidJson',reason:'Rust JSON value boundary rejects unpaired surrogate or nonfinite number without silently changing saved data'});}
const data={referenceHead:git('rev-parse','HEAD'),node:process.version,zod:createRequire(join(ref,'packages/server/package.json'))('zod/package.json').version,sources,cases,differences};
await writeFile(out,JSON.stringify(data,null,2)+'\n');
assert.equal(git('status','--porcelain','--untracked-files=no'),'');
console.log(JSON.stringify({cases:cases.length,accepted:cases.filter(x=>x.accepted).length,sources:sources.length}));
