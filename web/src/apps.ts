/** Current app values. A selection/target is a reference, never a grant. */
import {integer,object,ProtocolError,text,uuid,type UUID} from './protocol';
export const APP_CATALOG_BYTES=512*1024,APP_RESPONSE_BYTES=512*1024+4096,APP_PARAMS_BYTES=64*1024;
export const placements=['left','right','top','bottom','float','band-top','band-bottom'] as const;
export type Placement=typeof placements[number];
export type ViewTarget='tab'|'pane';
export type AppDomain='config'|'call';
export interface MainDeclaration {title:string;display:string;mobile_display:string|null;terminal_display:string|null;requires_project:boolean}
export interface ViewDeclaration {id:string;title:string;placements:Placement[];targets:ViewTarget[];assistant:boolean;requires_project:boolean;terminal:'text'|'markdown'|'html'|null}
export interface AppSelection {extension_key:string;run_id:UUID;digest:string}
export interface Available<T> {declaration:T;available:boolean;reason:string|null}
export interface AppCandidate {selection:AppSelection;extension_id:string;scope:'user'|'project';main:Available<MainDeclaration>|null;views:Available<ViewDeclaration>[]}
export interface AppInstance {instance_id:UUID;workspace_id:UUID;tab_id:UUID;pane_id:UUID;kind:'main'|'view';extension_key:string;run_id:UUID|null;active:boolean;reason:string|null;display_name:string|null;main:MainDeclaration|null;view:ViewDeclaration|null}
export interface AppCatalog {epoch:UUID;workspace_id:UUID;source_revision:number;candidates:AppCandidate[];instances:AppInstance[]}
export type AppChange={kind:'create';workspace_id:UUID;label:string;selection:AppSelection}
 |{kind:'set_perspective';tab_id:UUID;perspective:'app'|'terminal'}
 |{kind:'add_view';tab_id:UUID;pane_id:UUID;view_id:string;target:ViewTarget;placement:Placement;selection:AppSelection}
 |{kind:'remove_view';instance_id:UUID}|{kind:'move_view';instance_id:UUID;placement:Placement;selection:AppSelection}
 |{kind:'create_builtin';workspace_id:UUID;label:string}
 |{kind:'add_builtin_view';tab_id:UUID;pane_id:UUID;view_id:string;placement:Placement}
 |{kind:'move_builtin_view';instance_id:UUID;placement:Placement}
 |{kind:'set_project';workspace_id:UUID;project_dir:string|null}|{kind:'close_pane';pane_id:UUID}|{kind:'close_tab';tab_id:UUID};
export type AppIntent={kind:'config';expected_revision:number;change:AppChange}
 |{kind:'call';extension_key:string;instance_id:UUID;operation:string;params_json:string};
export interface AppOperation {operation_id:UUID;domain:AppDomain;status:'queued'|'running'|'succeeded'|'rejected'|'uncertain';effect:'none'|'enqueued'|'applied'|'unknown';delivery:'queued'|'enqueued'|'not_sent'|'unknown';cleanup_incomplete:boolean;error:string|null;result_json:string|null;author_error:string|null}
export interface CallTarget {workspace_id:UUID;tab_id:UUID;pane_id:UUID;instance_id:UUID;run_id:UUID;registration_version:UUID;extension_key:string}
export interface PublicOperation {name:string;description:string;input_schema_json:string}
export interface PublicOperations {target:CallTarget;operations:PublicOperation[]}
export type AppOutcome={tab_id:UUID;pane_id:UUID;instance_id:UUID}|{instance_id:UUID}|{closed:true}|{updated:boolean};
export interface AppConfigResult {outcome:AppOutcome|null;published:boolean;source_revision:number|null}
const fail=():never=>{throw new ProtocolError();};
const bool=(v:unknown):boolean=>typeof v==='boolean'?v:fail();
const nullable=<T>(v:unknown,read:(v:unknown)=>T):T|null=>v===null?null:read(v);
const choice=<T extends string>(v:unknown,values:readonly T[]):T=>typeof v==='string'&&values.includes(v as T)?v as T:fail();
const list=<T>(v:unknown,max:number,read:(v:unknown)=>T):T[]=>Array.isArray(v)&&v.length<=max?v.map(read):fail();
const unique=<T>(values:T[]):T[]=>new Set(values).size===values.length?values:fail();
const cc=/[\u0000-\u001f\u007f-\u009f]/;
export function appKey(v:unknown):string {const s=text(v,2048);return s.length&&!cc.test(s)?s:fail();}
function identifier(v:unknown):string{const s=text(v,64);return /^[a-z0-9][a-z0-9_-]{0,63}$/.test(s)?s:fail();}
function displayName(v:unknown):string{const s=text(v,32);return /^[A-Za-z0-9_-]{1,32}$/.test(s)?s:fail();}
function title(v:unknown):string{const s=text(v,320);return s.length&&[...s].length<=80&&!cc.test(s)?s:fail();}
function operationName(v:unknown):string{const s=text(v,64);return /^[A-Za-z0-9_.:-]{1,64}$/.test(s)?s:fail();}
function reason(v:unknown):string|null{return nullable(v,v=>choice(v,['project_required','declaration_missing','target_not_supported','placement_not_supported','not_running_or_out_of_scope']));}
/** Standard grammar, decoded duplicate keys and finite budgets before JSON.parse. */
export function appJSON(input:string,maximum=APP_RESPONSE_BYTES,depthLimit=16,nodeLimit=16384):unknown{
 const raw=text(input,maximum);let at=0,nodes=0;
 const space=()=>{while(at<raw.length&&' \t\r\n'.includes(raw[at]!))at++;};
 const string=():string=>{
  const start=at++;let escaped=false;
  while(at<raw.length){const c=raw[at++]!;if(escaped){escaped=false;continue;}if(c==='\\'){escaped=true;continue;}if(c==='"'){try{return text(JSON.parse(raw.slice(start,at)),maximum);}catch{return fail();}}}
  return fail();
 };
 const value=(depth:number):void=>{
  if(depth>depthLimit||++nodes>nodeLimit)fail();space();const c=raw[at];
  if(c==='{'||c==='['){at++;space();const end=c==='{'?'}':']',keys=new Set<string>();if(raw[at]===end){at++;return;}
   for(;;){if(c==='{'){if(raw[at]!=='"')fail();const key=string();if(keys.has(key))fail();keys.add(key);space();if(raw[at++]!==':')fail();}value(depth+1);space();if(raw[at]===end){at++;return;}if(raw[at++]!==',')fail();space();}
  }
  if(c==='"'){string();return;}
  const token=/^(?:true|false|null|-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?)/.exec(raw.slice(at))??fail();
  if(!['true','false','null'].includes(token[0])&&!Number.isFinite(Number(token[0])))fail();at+=token[0].length;
 };
 try{value(1);space();if(at!==raw.length)fail();return JSON.parse(raw);}catch{return fail();}
}
function budget(value:unknown,bytes:number,depth=16,nodes=16384):void{appJSON(JSON.stringify(value),bytes,depth,nodes);}
export function appSelection(v:unknown):AppSelection{
 const o=object(v,['extension_key','run_id','digest']);const digest=text(o.digest,64);if(!/^[0-9a-f]{64}$/.test(digest))fail();
 return {extension_key:appKey(o.extension_key),run_id:uuid(o.run_id),digest};
}
function mainDeclaration(v:unknown):MainDeclaration{
 const o=object(v,['title','display','mobile_display','terminal_display','requires_project']);
 return {title:title(o.title),display:displayName(o.display),mobile_display:nullable(o.mobile_display,displayName),terminal_display:nullable(o.terminal_display,displayName),requires_project:bool(o.requires_project)};
}
function viewDeclaration(v:unknown):ViewDeclaration{
 const o=object(v,['id','title','placements','targets','assistant','requires_project','terminal']);
 const positions=unique(list(o.placements,7,v=>choice(v,placements))),targets=unique(list(o.targets,2,v=>choice(v,['tab','pane'] as const)));if(!positions.length||!targets.length)fail();
 return {id:identifier(o.id),title:title(o.title),placements:positions,targets,assistant:bool(o.assistant),requires_project:bool(o.requires_project),terminal:nullable(o.terminal,v=>choice(v,['text','markdown','html']))};
}
function available<T>(v:unknown,read:(v:unknown)=>T):Available<T>{
 const o=object(v,['declaration','available','reason']);const result={declaration:read(o.declaration),available:bool(o.available),reason:reason(o.reason)};
 if(result.available!==(result.reason===null))fail();return result;
}
function candidate(v:unknown):AppCandidate{
 const o=object(v,['selection','extension_id','scope','main','views']);const views=list(o.views,16,v=>available(v,viewDeclaration));unique(views.map(v=>v.declaration.id));
 return {selection:appSelection(o.selection),extension_id:identifier(o.extension_id),scope:choice(o.scope,['user','project']),main:nullable(o.main,v=>available(v,mainDeclaration)),views};
}
function instance(v:unknown):AppInstance{
 const o=object(v,['instance_id','workspace_id','tab_id','pane_id','kind','extension_key','run_id','active','reason','display_name','main','view']);
 const result:AppInstance={instance_id:uuid(o.instance_id),workspace_id:uuid(o.workspace_id),tab_id:uuid(o.tab_id),pane_id:uuid(o.pane_id),kind:choice(o.kind,['main','view']),extension_key:appKey(o.extension_key),run_id:nullable(o.run_id,uuid),active:bool(o.active),reason:reason(o.reason),display_name:nullable(o.display_name,displayName),main:nullable(o.main,mainDeclaration),view:nullable(o.view,viewDeclaration)};
 if(result.active!==(result.reason===null)||result.active&&!result.run_id)fail();
 if(result.kind==='main'){
  if(result.view!==null||result.active&&!result.main||result.display_name!==(result.main?.display??null))fail();
 }else if(result.main!==null||result.active&&!result.view||result.display_name!==result.instance_id.replaceAll('-',''))fail();
 return result;
}
export function appCatalog(v:unknown):AppCatalog{
 const o=object(v,['epoch','workspace_id','source_revision','candidates','instances']);const candidates=list(o.candidates,32,candidate),instances=list(o.instances,128,instance);
 unique(candidates.map(v=>v.selection.extension_key));unique(candidates.map(v=>v.selection.run_id));unique(instances.map(v=>v.instance_id));
 const result={epoch:uuid(o.epoch),workspace_id:uuid(o.workspace_id),source_revision:integer(o.source_revision,1,Number.MAX_SAFE_INTEGER),candidates,instances};
 if(instances.some(v=>v.workspace_id!==result.workspace_id))fail();
 for(const current of instances){if(current.run_id){const c=candidates.find(v=>v.selection.run_id===current.run_id);if(!c||c.selection.extension_key!==current.extension_key)fail();}}
 budget(result,APP_CATALOG_BYTES);return result;
}
export function projectDirectory(v:unknown):string|null{
 return nullable(v,v=>{const s=text(v,4096);if(cc.test(s)||!(/^(?:\/|[A-Za-z]:[\\/]|\\\\[^\\/]+[\\/][^\\/]+)/.test(s)))fail();return s;});
}
export function appChange(v:unknown):AppChange{
 const kind=choice((v as {kind?:unknown}|null)?.kind,['create','create_builtin','add_builtin_view','move_builtin_view','set_perspective','add_view','remove_view','move_view','set_project','close_pane','close_tab']);
 switch(kind){
  case 'create_builtin':{const o=object(v,['kind','workspace_id','label']);const label=text(o.label,16384);if(label.includes('\0'))fail();return {kind,workspace_id:uuid(o.workspace_id),label};}
  case 'add_builtin_view':{const o=object(v,['kind','tab_id','pane_id','view_id','placement']);const view_id=choice(o.view_id,['files','file','git-graph','git-diff'] as const);return {kind,tab_id:uuid(o.tab_id),pane_id:uuid(o.pane_id),view_id,placement:choice(o.placement,placements)};}
  case 'move_builtin_view':{const o=object(v,['kind','instance_id','placement']);return {kind,instance_id:uuid(o.instance_id),placement:choice(o.placement,placements)};}
  case 'create':{const o=object(v,['kind','workspace_id','label','selection']);const label=text(o.label,16384);if(label.includes('\0'))fail();return {kind,workspace_id:uuid(o.workspace_id),label,selection:appSelection(o.selection)};}
  case 'set_perspective':{const o=object(v,['kind','tab_id','perspective']);return {kind,tab_id:uuid(o.tab_id),perspective:choice(o.perspective,['app','terminal'] as const)};}
  case 'add_view':{const o=object(v,['kind','tab_id','pane_id','view_id','target','placement','selection']);return {kind,tab_id:uuid(o.tab_id),pane_id:uuid(o.pane_id),view_id:identifier(o.view_id),target:choice(o.target,['tab','pane']),placement:choice(o.placement,placements),selection:appSelection(o.selection)};}
  case 'remove_view':{const o=object(v,['kind','instance_id']);return {kind,instance_id:uuid(o.instance_id)};}
  case 'move_view':{const o=object(v,['kind','instance_id','placement','selection']);return {kind,instance_id:uuid(o.instance_id),placement:choice(o.placement,placements),selection:appSelection(o.selection)};}
  case 'set_project':{const o=object(v,['kind','workspace_id','project_dir']);return {kind,workspace_id:uuid(o.workspace_id),project_dir:projectDirectory(o.project_dir)};}
  case 'close_pane':{const o=object(v,['kind','pane_id']);return {kind,pane_id:uuid(o.pane_id)};}
  case 'close_tab':{const o=object(v,['kind','tab_id']);return {kind,tab_id:uuid(o.tab_id)};}
 }
}
export function appParams(v:unknown):string{
 const raw=text(v,APP_PARAMS_BYTES),parsed=appJSON(raw,APP_PARAMS_BYTES,8,4096);if(!parsed||typeof parsed!=='object'||Array.isArray(parsed))fail();return raw;
}
export function appIntent(v:unknown):AppIntent{
 const kind=choice((v as {kind?:unknown}|null)?.kind,['config','call']);
 if(kind==='config'){const o=object(v,['kind','expected_revision','change']);return {kind,expected_revision:integer(o.expected_revision,1,Number.MAX_SAFE_INTEGER),change:appChange(o.change)};}
 const o=object(v,['kind','extension_key','instance_id','operation','params_json']);return {kind,extension_key:appKey(o.extension_key),instance_id:uuid(o.instance_id),operation:operationName(o.operation),params_json:appParams(o.params_json)};
}
export function appMutationBody(inputId:UUID,input:AppIntent):string{
 const id=uuid(inputId),intent=appIntent(input);
 if(intent.kind==='config'){
  const body=JSON.stringify({operation_id:id,expected_revision:intent.expected_revision,change:intent.change});appJSON(body,16*1024,8,512);return body;
 }
 const head=JSON.stringify({call_id:id,extension_key:intent.extension_key,target:{kind:'instance',id:intent.instance_id,instance_id:null},operation:intent.operation});
 const body=head.slice(0,-1)+',"params":'+intent.params_json+'}';appJSON(body,70*1024,9,4128);return body;
}
export function appConfigResult(raw:string):AppConfigResult{
 const o=object(appJSON(raw,256*1024),['outcome','published','source_revision']);let outcome:AppOutcome|null=null;
 if(o.outcome!==null){
  const value=o.outcome as Record<string,unknown>;
  if(Object.hasOwn(value,'tab_id')){const c=object(value,['tab_id','pane_id','instance_id']);outcome={tab_id:uuid(c.tab_id),pane_id:uuid(c.pane_id),instance_id:uuid(c.instance_id)};}
  else if(Object.hasOwn(value,'instance_id')){const c=object(value,['instance_id']);outcome={instance_id:uuid(c.instance_id)};}
  else if(Object.hasOwn(value,'closed')){const c=object(value,['closed']);if(c.closed!==true)fail();outcome={closed:true};}
  else {const c=object(value,['updated']);outcome={updated:bool(c.updated)};}
 }
 const result={outcome,published:bool(o.published),source_revision:nullable(o.source_revision,v=>integer(v,1,Number.MAX_SAFE_INTEGER))};
 if(result.published!==(result.source_revision!==null))fail();return result;
}
export function appOperation(v:unknown,domain:AppDomain):AppOperation{
 const o=object(v,['operation_id','domain','status','effect','delivery','cleanup_incomplete','error','result_json','author_error']);choice(o.domain,[domain]);
 const result:AppOperation={operation_id:uuid(o.operation_id),domain,status:choice(o.status,['queued','running','succeeded','rejected','uncertain']),effect:choice(o.effect,['none','enqueued','applied','unknown']),delivery:choice(o.delivery,['queued','enqueued','not_sent','unknown']),cleanup_incomplete:bool(o.cleanup_incomplete),error:nullable(o.error,v=>{const s=text(v,64);return /^[a-z_]+$/.test(s)?s:fail();}),result_json:nullable(o.result_json,v=>{const s=text(v,256*1024);appJSON(s,256*1024,16,16384);return s;}),author_error:nullable(o.author_error,v=>{const s=text(v,2000);return s.length&&[...s].length<=500?s:fail();})};
 const {status,effect,delivery,error,result_json,author_error,cleanup_incomplete}=result;
 if(status==='queued'&&(effect!=='none'||delivery!=='queued'||error!==null||result_json!==null||author_error!==null||cleanup_incomplete))fail();
 if(status==='running'&&(effect!==(domain==='call'?'enqueued':'unknown')||delivery!==(domain==='call'?'enqueued':'unknown')||error!==null||result_json!==null||author_error!==null||cleanup_incomplete))fail();
 if(domain==='call'){
  if(cleanup_incomplete||effect==='applied')fail();
  if(status==='succeeded'&&(effect!=='enqueued'||delivery!=='enqueued'||error!==null||result_json===null||author_error!==null))fail();
  if(status==='rejected'&&!(effect==='none'&&delivery==='not_sent'&&error!==null&&result_json===null&&author_error===null||effect==='enqueued'&&delivery==='enqueued'&&error==='author_error'&&result_json===null&&author_error!==null))fail();
  if(status==='uncertain'&&!(error!==null&&result_json===null&&author_error===null&&(effect==='enqueued'&&delivery==='enqueued'||effect==='unknown'&&delivery==='unknown')))fail();
 }else{
  if(author_error!==null||effect==='enqueued')fail();
  if(result_json!==null)appConfigResult(result_json);
  if(status==='succeeded'&&(effect!=='applied'||delivery!=='unknown'||error!==null||result_json===null||cleanup_incomplete))fail();
  if(status==='rejected'&&(effect!=='none'||delivery!=='not_sent'||error===null))fail();
  if(status==='uncertain'&&(!(effect==='applied'||effect==='unknown')||delivery!=='unknown'))fail();
 }
 return result;
}
export function appOperationSettled(record:AppOperation):boolean{return record.status==='succeeded'||record.status==='rejected'||record.status==='uncertain'&&(record.error!==null||record.result_json!==null||record.cleanup_incomplete);}
export function appCallTarget(v:unknown):CallTarget{
 const o=object(v,['workspace_id','tab_id','pane_id','instance_id','run_id','registration_version','extension_key']);return {workspace_id:uuid(o.workspace_id),tab_id:uuid(o.tab_id),pane_id:uuid(o.pane_id),instance_id:uuid(o.instance_id),run_id:uuid(o.run_id),registration_version:uuid(o.registration_version),extension_key:appKey(o.extension_key)};
}
export function publicOperations(v:unknown):PublicOperations{
 const o=object(v,['target','operations']);let bytes=0;const operations=list(o.operations,32,v=>{
  const p=object(v,['name','description','input_schema_json']),description=text(p.description,2000),input_schema_json=text(p.input_schema_json,16*1024);
  if(!description.length||[...description].length>500||/[\u0000-\u001f\u007f-\u009f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/.test(description))fail();
  const schema=appJSON(input_schema_json,16*1024,8,4096);if(!schema||typeof schema!=='object'||Array.isArray(schema))fail();
  bytes+=new TextEncoder().encode(input_schema_json).length;if(bytes>64*1024)fail();return {name:operationName(p.name),description,input_schema_json};
 });unique(operations.map(v=>v.name));return {target:appCallTarget(o.target),operations};
}
