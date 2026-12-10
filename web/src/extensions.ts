import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';

export type Scope = 'user' | 'project';
export type Decision = 'eligible' | 'disabled' | 'pending' | 'denied';
export type Change = { kind:'enabled'; enabled:boolean } | { kind:'approve'|'deny'|'revoke'|'revoke_record' };
export interface Extension {
  key:string; id:string; scope:Scope; source:number; description:string|null; allow:string[]; on_unresponsive:'pass'|'block'; approval:'approved'|'denied'|'none'|null; configured_enabled:boolean; disabled_by_user:boolean;
  managed:boolean; saved_decision:'approved'|'denied'|null; group_writable:boolean; decision:Decision;
  state:'running'|'backoff'|'failed'|'exited'|'over_limit'|'waiting'; failures:number;
  run_id:UUID|null; digest:string; display_count:number|null;
  last_exit:{run_id:UUID;code:number|null;signal:number|null;at:number;reason:'exited'|'crashed'|'spawn_failed'|'bad_lines'|'not_reading'|'stopped'}|null;
}
export interface Catalog {
  ready:boolean; problem:string|null; sources:ExtensionSource[]; extensions:Extension[]; problems_omitted:number;
  problems:{scope:Scope|null;path:string;message:string}[];
}
export interface ExtensionSource { scope:Scope; root:string|null; config_path:string }
export interface ApprovalRecord { key:string; root:string; id:string; state:'approved'|'denied'; at_ms:string; digest:string; record_fingerprint:string; active:boolean }
export interface ApprovalHistory { records:ApprovalRecord[]; problems:{scope:Scope|null;path:string;message:string}[] }
export interface Candidate {
  key:string; digest:string; scope:Scope; root:string|null; entry:Record<string,unknown>;
  decision:Decision; disabled_by_user:boolean; group_writable:boolean; config_path:string;
  saved_approval:{state:'approved'|'denied';digest:string;at_ms:string;comparison_entry:Record<string,unknown>|null}|null;
}
export interface OperationRecord {
  operation_id:UUID; write_id:UUID|null; key:string; digest:string; change:Change;
  status:'queued'|'running'|'uncertain'|'succeeded'|'failed'|'rejected'|'cancelled'|'timed_out';
  changed:boolean|null; error:string|null; effect:'none'|'unknown'|'replaced'; cleanup_incomplete:boolean;
}
export interface ExtensionLog { key:string; lines:string[]; dropped:number }
function fail():never { throw new ProtocolError(); }
function bool(v:unknown):boolean { return typeof v==='boolean'?v:fail(); }
function choice<T extends string>(v:unknown, values:readonly T[]):T { return typeof v==='string'&&values.includes(v as T)?v as T:fail(); }
function nullable<T>(v:unknown, read:(v:unknown)=>T):T|null { return v===null?null:read(v); }
function list<T>(v:unknown, max:number, read:(v:unknown)=>T):T[] { return Array.isArray(v)&&v.length<=max?v.map(read):fail(); }
const scope=(v:unknown)=>choice(v,['user','project'] as const);
const decision=(v:unknown)=>choice(v,['eligible','disabled','pending','denied'] as const);
export function extensionKey(v:unknown):string { const s=text(v,640);return s.length>0&&/^[\x20-\x7e]+$/.test(s)?s:fail(); }
export function digest(v:unknown):string { const s=text(v,64);return /^[0-9a-f]{64}$/.test(s)?s:fail(); }
export function change(v:unknown):Change {
  if(!v||typeof v!=='object'||Array.isArray(v))fail();
  const kind=choice((v as Record<string,unknown>).kind,['enabled','approve','deny','revoke','revoke_record'] as const);
  const o=object(v,kind==='enabled'?['kind','enabled']:['kind']);
  return kind==='enabled'?{kind,enabled:bool(o.enabled)}:{kind};
}
function extension(v:unknown):Extension {
  const o=object(v,['key','id','scope','source','description','allow','on_unresponsive','approval','configured_enabled','disabled_by_user','managed','saved_decision','group_writable','decision','state','failures','run_id','digest','display_count','last_exit']);
  const last=nullable(o.last_exit,v=>{
    const e=object(v,['run_id','code','signal','at','reason']);
    return {run_id:uuid(e.run_id),code:nullable(e.code,v=>integer(v,-2147483648,2147483647)),signal:nullable(e.signal,v=>integer(v,-2147483648,2147483647)),at:integer(e.at,0,Number.MAX_SAFE_INTEGER),reason:choice(e.reason,['exited','crashed','spawn_failed','bad_lines','not_reading','stopped'])};
  });
  const id=text(o.id,64);if(!/^[a-z0-9][a-z0-9_-]*$/.test(id))fail();
  return {key:extensionKey(o.key),id,scope:scope(o.scope),source:integer(o.source,0,32),description:nullable(o.description,v=>label(v,0,200)),allow:distinctList(list(o.allow,3,v=>choice(v,['script-html','agent-start','desktop-agent']))),on_unresponsive:choice(o.on_unresponsive,['pass','block']),approval:nullable(o.approval,v=>choice(v,['approved','denied','none'])),configured_enabled:bool(o.configured_enabled),disabled_by_user:bool(o.disabled_by_user),managed:bool(o.managed),saved_decision:nullable(o.saved_decision,v=>choice(v,['approved','denied'])),group_writable:bool(o.group_writable),decision:decision(o.decision),state:choice(o.state,['running','backoff','failed','exited','over_limit','waiting']),failures:integer(o.failures,0,4294967295),run_id:nullable(o.run_id,uuid),digest:digest(o.digest),display_count:nullable(o.display_count,v=>integer(v,0,16)),last_exit:last};
}
export function catalog(v:unknown):Catalog {
  const o=object(v,['ready','problem','sources','extensions','problems','problems_omitted']);
  const sources=list(o.sources,33,v=>{const row=object(v,['scope','root','config_path']);const kind=scope(row.scope),root=nullable(row.root,v=>text(v,4096));if((kind==='user')!==(root===null))fail();return {scope:kind,root,config_path:text(row.config_path,4096)};});
  if(!sources.length||sources[0]!.scope!=='user'||sources.slice(1).some(x=>x.scope!=='project'))fail();
  const extensions=list(o.extensions,528,extension);if(extensions.some(e=>!sources[e.source]||sources[e.source]!.scope!==e.scope))fail();if(new Set(extensions.map(e=>e.key)).size!==extensions.length)fail();
  const problems=list(o.problems,1024,v=>{const p=object(v,['scope','path','message']);return {scope:nullable(p.scope,scope),path:text(p.path,16384),message:text(p.message,4096)};});
  return {ready:bool(o.ready),problem:nullable(o.problem,v=>text(v,4096)),sources,extensions,problems,problems_omitted:integer(o.problems_omitted,0,Number.MAX_SAFE_INTEGER)};
}
export function registrationEntry(v:unknown):Record<string,unknown> {
  const hasPackage=!!v&&typeof v==='object'&&Object.hasOwn(v,'package');
  const e=object(v,['id','execution','description','enabled','allow','main_view','views','on_unresponsive','cwd',...(hasPackage?['package']:[])]);
  text(JSON.stringify(e),65536);
  if(hasPackage){const p=object(e.package,['storage_version','install_id','digest','registration_digest']);integer(p.storage_version,1,1);uuid(p.install_id);digest(p.digest);digest(p.registration_digest);}
  if(!/^[a-z0-9][a-z0-9_-]*$/.test(text(e.id,64)))fail();
  bool(e.enabled);nullable(e.description,v=>label(v,0,200));nullable(e.cwd,v=>text(v,4096));
  distinct(list(e.allow,3,v=>choice(v,['script-html','agent-start','desktop-agent'])),false);choice(e.on_unresponsive,['pass','block']);
  if(!e.execution||typeof e.execution!=='object'||Array.isArray(e.execution))fail();
  const kind=choice((e.execution as Record<string,unknown>).kind,['native','javascript']);
  const x=object(e.execution,kind==='native'?['kind','program','args']:['kind','script','args','node']);
  text(kind==='native'?x.program:x.script,4096);
  const args=list(x.args,64,v=>text(v,8192));
  if(args.some(arg=>arg.includes('\0'))||args.reduce((n,arg)=>n+new TextEncoder().encode(arg).length,0)>32768)fail();
  if(kind==='javascript')nullable(x.node,v=>text(v,4096));
  nullable(e.main_view,v=>{
    const m=object(v,['title','display','mobile_display','terminal_display','requires_project']);
    label(m.title,1,80);text(m.display,32);nullable(m.mobile_display,v=>text(v,32));nullable(m.terminal_display,v=>text(v,32));bool(m.requires_project);
  });
  const ids=list(e.views,16,v=>{
    const w=object(v,['id','title','placements','targets','assistant','requires_project','terminal']);
    const id=text(w.id,64);if(!/^[a-z0-9][a-z0-9_-]*$/.test(id))fail();label(w.title,1,80);bool(w.assistant);bool(w.requires_project);
    distinct(list(w.placements,7,v=>choice(v,['right','left','top','bottom','float','band-top','band-bottom'])));
    distinct(list(w.targets,2,v=>choice(v,['tab','pane'])));nullable(w.terminal,v=>choice(v,['text','markdown','html']));return id;
  });
  distinct(ids,false);
  return e;
}
function distinctList(values:string[]):string[] { distinct(values,false);return values; }
function distinct(values:readonly string[],nonempty=true):void { if(nonempty&&values.length===0||new Set(values).size!==values.length)fail(); }
function label(v:unknown,min:number,max:number):string {
  const s=text(v,max*4),count=[...s].length;
  if(count<min||count>max||/[\u0000-\u001f\u007f-\u009f]/.test(s))fail();return s;
}
export function candidate(v:unknown):Candidate {
  const o=object(v,['key','digest','scope','root','entry','decision','disabled_by_user','group_writable','config_path','saved_approval']);
  const s=scope(o.scope),root=nullable(o.root,v=>text(v,4096));if((s==='user')!==(root===null))fail();
  // Preserve the complete bounded current registration for explicit human confirmation.
  const entry=registrationEntry(o.entry);if(s==='project'&&entry.cwd!==null)fail();
  const saved_approval=nullable(o.saved_approval,v=>{const a=object(v,['state','digest','at_ms','comparison_entry']);return {state:choice(a.state,['approved','denied']),digest:digest(a.digest),at_ms:timestamp(a.at_ms),comparison_entry:nullable(a.comparison_entry,registrationEntry)};});
  if(s==='user'&&saved_approval!==null)fail();
  return {key:extensionKey(o.key),digest:digest(o.digest),scope:s,root,entry,config_path:text(o.config_path,4096),saved_approval,decision:decision(o.decision),disabled_by_user:bool(o.disabled_by_user),group_writable:bool(o.group_writable)};
}
export function operationRecord(v:unknown):OperationRecord {
  const o=object(v,['operation_id','write_id','key','digest','change','status','changed','error','effect','cleanup_incomplete']);
  const status=choice(o.status,['queued','running','uncertain','succeeded','failed','rejected','cancelled','timed_out'] as const);
  const effect=choice(o.effect,['none','unknown','replaced'] as const),changed=nullable(o.changed,bool);
  const error=nullable(o.error,v=>choice(v,['busy','closed','unauthorized','conflict','not_found','invalid_input','internal','persistence_failed','approval_unreadable','approval_invalid','approval_changed','state_unreadable','state_invalid','input_limit','state_limit','cancelled','timed_out']));
  const write_id=nullable(o.write_id,uuid),cleanup_incomplete=bool(o.cleanup_incomplete);
  if(status==='succeeded'?(changed===null||error!==null||effect!==(changed?'replaced':'none')||cleanup_incomplete):changed!==null)fail();
  if(['queued','running','uncertain'].includes(status)&&error!==null)fail();
  if(['running','uncertain'].includes(status)&&(effect!=='unknown'||cleanup_incomplete))fail();
  if(['failed','rejected','cancelled','timed_out'].includes(status)&&error===null)fail();
  if(['queued','rejected'].includes(status)&&(write_id!==null||effect!=='none'||cleanup_incomplete))fail();
  if(['succeeded','failed','cancelled','timed_out'].includes(status)&&write_id===null)fail();
  if((status==='cancelled'||status==='timed_out')&&error!==status)fail();
  return {operation_id:uuid(o.operation_id),write_id,key:extensionKey(o.key),digest:digest(o.digest),change:change(o.change),status,changed,error,effect,cleanup_incomplete};
}
export function extensionLog(v:unknown):ExtensionLog {
  const o=object(v,['key','lines','dropped']);
  return {key:extensionKey(o.key),lines:list(o.lines,201,v=>text(v,4096)),dropped:integer(o.dropped,0,Number.MAX_SAFE_INTEGER)};
}
export function isTerminal(record:OperationRecord):boolean { return !['queued','running','uncertain'].includes(record.status); }

function timestamp(value:unknown):string { const s=text(value,20); if(!/^(0|[1-9][0-9]*)$/.test(s)||BigInt(s)>18446744073709551615n)fail();return s; }
export function approvalHistory(v:unknown):ApprovalHistory {
  const o=object(v,['records','problems']);
  const records=list(o.records,256,v=>{const r=object(v,['key','root','id','state','at_ms','digest','record_fingerprint','active']);const id=text(r.id,64);if(!/^[a-z0-9][a-z0-9_-]*$/.test(id))fail();return {key:extensionKey(r.key),root:text(r.root,4096),id,state:choice(r.state,['approved','denied']),at_ms:timestamp(r.at_ms),digest:digest(r.digest),record_fingerprint:digest(r.record_fingerprint),active:bool(r.active)};});
  if(new Set(records.map(r=>r.key)).size!==records.length)fail();
  const problems=list(o.problems,1024,v=>{const p=object(v,['scope','path','message']);return {scope:nullable(p.scope,scope),path:text(p.path,16384),message:text(p.message,4096)};});
  return {records,problems};
}
