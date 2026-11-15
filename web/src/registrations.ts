/** Current registration API. Source versions are not approval digests. */
import { digest, registrationEntry, type OperationRecord } from './extensions';
import { integer, object, parseJSON, ProtocolError, text, uuid, type UUID } from './protocol';

export type RegistrationTarget = {scope:'user'} | {scope:'project';workspace_id:UUID};
export type RegistrationEdit = {kind:'add'|'replace';id:string;raw:string} | {kind:'remove';id:string};
export interface RegistrationDocument {schema_version:1;extensions:Record<string,unknown>[]}
interface SourceBase {target:RegistrationTarget;root:string|null;path:string}
export type RegistrationSource = SourceBase & (
  {status:'ready';exists:boolean;version:string;document:RegistrationDocument;problem:null}
  | {status:'invalid'|'unreadable'|'unsafe';exists:null;version:null;document:null;problem:string}
);
export interface RegistrationChange {
  kind:'registration_add'|'registration_replace'|'registration_remove';
  target:RegistrationTarget;id:string;may_stop_run:boolean;
}
export type RegistrationRecord = Omit<OperationRecord,'change'> & {change:RegistrationChange};
function fail():never{throw new ProtocolError();}
function bool(v:unknown):boolean{return typeof v==='boolean'?v:fail();}
function choice<T extends string>(v:unknown,values:readonly T[]):T{return typeof v==='string'&&values.includes(v as T)?v as T:fail();}
function nullable<T>(v:unknown,read:(v:unknown)=>T):T|null{return v===null?null:read(v);}
export function registrationId(v:unknown):string {
  const id=text(v,64);return /^[a-z0-9][a-z0-9_-]*$/.test(id)?id:fail();
}
export function registrationTarget(v:unknown):RegistrationTarget {
  if(!v||typeof v!=='object'||Array.isArray(v))fail();
  const scope=choice((v as Record<string,unknown>).scope,['user','project']);
  const o=object(v,scope==='user'?['scope']:['scope','workspace_id']);
  return scope==='user'?{scope}:{scope,workspace_id:uuid(o.workspace_id)};
}
export function sameRegistrationTarget(a:RegistrationTarget,b:RegistrationTarget):boolean {
  return a.scope===b.scope&&(a.scope==='user'||b.scope==='project'&&a.workspace_id===b.workspace_id);
}
export function registrationSource(v:unknown):RegistrationSource {
  const o=object(v,['target','root','path','status','exists','version','document','problem']);
  const target=registrationTarget(o.target),root=nullable(o.root,v=>text(v,4096)),path=text(o.path,16384);
  if((target.scope==='user')!==(root===null)||root===''||path==='')fail();
  const status=choice(o.status,['ready','invalid','unreadable','unsafe']);
  if(status!=='ready'){
    if(o.exists!==null||o.version!==null||o.document!==null||o.problem!==`configuration_${status}`)fail();
    return {target,root,path,status,exists:null,version:null,document:null,problem:o.problem as string};
  }
  if(o.problem!==null)fail();
  const doc=object(o.document,['schema_version','extensions']);integer(doc.schema_version,1,1);
  if(!Array.isArray(doc.extensions)||doc.extensions.length>16)fail();
  const entries=doc.extensions.map(registrationEntry);
  if(new Set(entries.map(e=>e.id)).size!==entries.length||target.scope==='project'&&entries.some(e=>e.cwd!==null))fail();
  const exists=bool(o.exists);if(!exists&&entries.length)fail();
  const document:RegistrationDocument={schema_version:1,extensions:entries};
  text(JSON.stringify(document),65536);
  return {target,root,path,status,exists,version:digest(o.version),document,problem:null};
}
export function registrationEdit(v:unknown):RegistrationEdit {
  if(!v||typeof v!=='object'||Array.isArray(v))fail();
  const kind=choice((v as Record<string,unknown>).kind,['add','replace','remove']);
  const o=object(v,kind==='remove'?['kind','id']:['kind','id','raw']),id=registrationId(o.id);
  if(kind==='remove')return {kind,id};
  const raw=text(o.raw,65536),entry=parseJSON(raw,65536);
  if(!entry||typeof entry!=='object'||Array.isArray(entry)||registrationId((entry as Record<string,unknown>).id)!==id)fail();
  // Validate syntax/ID only here. Preserve duplicate keys and overflow tokens so
  // the server's native parser can reject them instead of silently normalizing.
  return {kind,id,raw};
}
export function registrationChange(target:RegistrationTarget,edit:RegistrationEdit):RegistrationChange {
  return {kind:edit.kind==='add'?'registration_add':edit.kind==='replace'?'registration_replace':'registration_remove',target:registrationTarget(target),id:registrationId(edit.id),may_stop_run:edit.kind!=='add'};
}
export function registrationKey(target:RegistrationTarget,id:string):string {
  return target.scope==='user'?`registration:user:${id}`:`registration:project:${target.workspace_id}:${id}`;
}
export function registrationBody(id:UUID,target:RegistrationTarget,version:string,edit:RegistrationEdit):string {
  const e=registrationEdit(edit),prefix=JSON.stringify({operation_id:uuid(id),target:registrationTarget(target),version:digest(version)});
  const body=prefix.slice(0,-1)+',"edit":{"kind":'+JSON.stringify(e.kind)+',"id":'+JSON.stringify(e.id)+(e.kind==='remove'?'':',"entry":'+e.raw)+'}}';
  return text(body,128*1024);
}
function descriptor(v:unknown):RegistrationChange {
  const o=object(v,['kind','target','id','may_stop_run']);
  const kind=choice(o.kind,['registration_add','registration_replace','registration_remove']);
  const target=registrationTarget(o.target),id=registrationId(o.id),may_stop_run=bool(o.may_stop_run);
  if(may_stop_run!==(kind!=='registration_add'))fail();
  return {kind,target,id,may_stop_run};
}
export function registrationRecord(v:unknown):RegistrationRecord {
  const o=object(v,['operation_id','write_id','key','digest','change','status','changed','error','effect','cleanup_incomplete']);
  const change=descriptor(o.change),key=text(o.key,640);
  if(key!==registrationKey(change.target,change.id))fail();
  const status=choice(o.status,['queued','running','uncertain','succeeded','failed','rejected','cancelled','timed_out']);
  const effect=choice(o.effect,['none','unknown','replaced']),changed=nullable(o.changed,bool),write_id=nullable(o.write_id,uuid),cleanup_incomplete=bool(o.cleanup_incomplete);
  const error=nullable(o.error,v=>choice(v,['busy','closed','unauthorized','conflict','not_found','invalid_input','unavailable','internal','persistence_failed','approval_unreadable','approval_invalid','state_unreadable','state_invalid','input_limit','state_limit','cancelled','timed_out','configuration_invalid','configuration_unreadable','configuration_unsafe','configuration_changed','entry_exists','entry_missing']));
  if(status==='succeeded'?(changed===null||error!==null||effect!==(changed?'replaced':'none')||cleanup_incomplete):changed!==null)fail();
  if(['queued','running','uncertain'].includes(status)&&error!==null)fail();
  if(['running','uncertain'].includes(status)&&(effect!=='unknown'||cleanup_incomplete))fail();
  if(['failed','rejected','cancelled','timed_out'].includes(status)&&error===null)fail();
  if(['queued','rejected'].includes(status)&&(write_id!==null||effect!=='none'||cleanup_incomplete))fail();
  if(['succeeded','failed','cancelled','timed_out'].includes(status)&&write_id===null)fail();
  if((status==='cancelled'||status==='timed_out')&&error!==status)fail();
  return {operation_id:uuid(o.operation_id),write_id,key,digest:digest(o.digest),change,status,changed,error,effect,cleanup_incomplete};
}
export function registrationTerminal(record:RegistrationRecord):boolean{return !['queued','running','uncertain'].includes(record.status);}
export function matchesRegistration(record:RegistrationRecord,target:RegistrationTarget,version:string,edit:Pick<RegistrationEdit,'kind'|'id'>):boolean {
  return record.key===registrationKey(target,edit.id)&&record.digest===version&&sameRegistrationTarget(record.change.target,target)&&record.change.id===edit.id&&record.change.kind===`registration_${edit.kind}`;
}
