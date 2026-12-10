import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';
import { digest, extensionKey } from './extensions';

export type PackageTarget = { scope:'user' } | { scope:'project'; workspace_id:UUID };
export interface PackageCandidate { key:UUID; digest:string; path:string; target:PackageTarget; root:string|null; id:string; version:string; name:string; description:string; allow:string[]; files:number }
export interface PackageReceipt {
  operation_id:UUID; write_id:UUID|null; key:string; digest:string; change:{kind:'package_install'|'package_enable';target:PackageTarget};
  status:'queued'|'running'|'uncertain'|'rejected'|'succeeded'|'failed'|'cancelled'|'timed_out';
  changed:boolean|null; error:string|null; effect:'none'|'unknown'|'replaced'; cleanup_incomplete:boolean;
  artifact:{install_id:UUID;state:'not_created'|'unknown'|'retained'|'complete'}|null;
  result:Record<string,unknown>|null;
}
function fail():never { throw new ProtocolError(); }
function bool(v:unknown):boolean { return typeof v === 'boolean' ? v : fail(); }
function nullable<T>(v:unknown, f:(v:unknown)=>T):T|null { return v === null ? null : f(v); }
function choice<T extends string>(v:unknown, options:readonly T[]):T { return typeof v === 'string' && options.includes(v as T) ? v as T : fail(); }
function manifestText(v:unknown,min:number,max:number):string {
  const value=text(v,max*4), count=[...value].length;
  if(count<min || count>max || /[\u0000-\u001f\u007f-\u009f]/.test(value) || [...value].some(ch=>{const n=ch.codePointAt(0)!;return n>=0xd800&&n<=0xdfff;})) return fail();
  return value;
}
function manifestId(value: unknown): string {
  const id=text(value,64);
  return /^[a-z0-9][a-z0-9_-]*$/.test(id) ? id : fail();
}
function manifestVersion(value: unknown): string {
  const version=text(value,32), parts=version.split('.');
  if(parts.length!==3 || parts.some(part=>! /^(0|[1-9][0-9]{0,9})$/.test(part) || Number(part)>4294967295)) return fail();
  return version;
}
function target(v:unknown):PackageTarget {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return fail();
  const scope=choice((v as Record<string,unknown>).scope,['user','project'] as const);
  const o=object(v,scope === 'user' ? ['scope'] : ['scope','workspace_id']);
  return scope === 'user' ? {scope} : {scope,workspace_id:uuid(o.workspace_id)};
}
export function packageCandidates(v:unknown):{candidates:PackageCandidate[];limited:boolean} {
  const o=object(v,['candidates','limited']);
  if (!Array.isArray(o.candidates) || o.candidates.length > 64) return fail();
  const candidates=o.candidates.map(v=>{
    const c=object(v,['key','digest','path','target','root','id','version','name','description','allow','files']);
    const t=target(c.target), root=nullable(c.root,v=>text(v,4096));
    if ((t.scope === 'user') !== (root === null) || !Array.isArray(c.allow) || c.allow.length > 3) return fail();
    const allow=c.allow.map(v=>choice(v,['script-html','agent-start','desktop-agent']));
    if (new Set(allow).size !== allow.length) return fail();
    return {key:uuid(c.key),digest:digest(c.digest),path:text(c.path,4096),target:t,root,id:manifestId(c.id),version:manifestVersion(c.version),name:manifestText(c.name,1,80),description:manifestText(c.description,0,200),allow,files:integer(c.files,1,128)};
  });
  if (new Set(candidates.map(c=>c.key)).size !== candidates.length) return fail();
  return {candidates,limited:bool(o.limited)};
}
export function packageReceipt(v:unknown):PackageReceipt {
  const o=object(v,['operation_id','write_id','key','digest','change','status','changed','error','effect','cleanup_incomplete','artifact','result']);
  if (!o.change || typeof o.change !== 'object' || Array.isArray(o.change)) return fail();
  const c=object(o.change,['kind','target']);
  const kind=choice(c.kind,['package_install','package_enable'] as const), t=target(c.target);
  const artifact=nullable(o.artifact,v=>{const a=object(v,['install_id','state']);return {install_id:uuid(a.install_id),state:choice(a.state,['not_created','unknown','retained','complete'] as const)};});
  if (kind === 'package_enable' && artifact !== null) return fail();
  const result=nullable(o.result,v=>{
    const x=object(v,kind === 'package_install' ? ['id','version','digest','install_id','enabled','updated'] : ['id','install_id','action','enabled','changed']);
    manifestId(x.id);uuid(x.install_id);
    if (kind === 'package_install') { manifestVersion(x.version);digest(x.digest);bool(x.enabled);bool(x.updated); }
    else { if (x.action !== 'enable') fail(); nullable(x.enabled,bool);bool(x.changed); }
    return x;
  });
  const status=choice(o.status,['queued','running','uncertain','rejected','succeeded','failed','cancelled','timed_out'] as const);
  const changed=nullable(o.changed,bool),error=nullable(o.error,v=>choice(v,['busy','closed','unauthorized','conflict','not_found','invalid_input','unavailable','internal','persistence_failed','approval_unreadable','approval_invalid','approval_changed','state_unreadable','state_invalid','input_limit','state_limit','cancelled','timed_out','configuration_invalid','configuration_unreadable','configuration_unsafe','configuration_changed','entry_exists','entry_missing']));
  const write_id=nullable(o.write_id,uuid), effect=choice(o.effect,['none','unknown','replaced'] as const), cleanup_incomplete=bool(o.cleanup_incomplete), expectedDigest=digest(o.digest);
  if ((status === 'succeeded') !== (result !== null)) fail();
  if (status==='succeeded' ? (changed===null || error!==null || effect!==(changed?'replaced':'none') || cleanup_incomplete) : changed!==null) fail();
  if (['queued','running','uncertain'].includes(status) && error!==null) fail();
  if (['running','uncertain'].includes(status) && (effect!=='unknown' || cleanup_incomplete)) fail();
  if (['failed','rejected','cancelled','timed_out'].includes(status) && error===null) fail();
  if (['queued','rejected'].includes(status) && (write_id!==null || effect!=='none' || cleanup_incomplete)) fail();
  if (['succeeded','failed','cancelled','timed_out'].includes(status) && write_id===null) fail();
  if ((status==='cancelled'||status==='timed_out') && error!==status) fail();
  if (result && kind==='package_install' && (result.enabled!==false || changed!==true || result.digest!==expectedDigest || artifact?.state!=='complete' || artifact.install_id!==result.install_id)) fail();
  if (result && kind==='package_enable' && (result.enabled!==true || result.action!=='enable' || result.changed!==changed)) fail();
  return {operation_id:uuid(o.operation_id),write_id,key:kind === 'package_install' ? uuid(o.key) : extensionKey(o.key),digest:expectedDigest,change:{kind,target:t},status,changed,error,effect,cleanup_incomplete,artifact,result};
}
