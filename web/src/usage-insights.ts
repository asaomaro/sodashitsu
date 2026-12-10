import { integer, object, ProtocolError } from './protocol';
import type { UsageInsights, UsageInsightsParams, InsightGroup, InsightSession, InsightTool, InsightCoverage } from '@sodashitsu/protocol';
const safe=(v:unknown)=>integer(v,0,Number.MAX_SAFE_INTEGER);
function label(v:unknown,max=128):string {
  if(typeof v!=='string'||!v.length||v.length>max||/[\x00-\x1f\x7f-\x9f]/.test(v))throw new ProtocolError();
  for(let i=0;i<v.length;i++){const c=v.charCodeAt(i);if(c>=0xd800&&c<=0xdbff){const next=v.charCodeAt(++i);if(!(next>=0xdc00&&next<=0xdfff))throw new ProtocolError();}else if(c>=0xdc00&&c<=0xdfff)throw new ProtocolError();}
  return v;
}
const date=(v:unknown)=>{const s=label(v,10);if(!/^\d{4}-\d{2}-\d{2}$/.test(s))throw new ProtocolError();const d=new Date(s+'T00:00:00Z');if(!Number.isFinite(d.getTime())||d.toISOString().slice(0,10)!==s)throw new ProtocolError();return s;};
const choice=<T extends string>(v:unknown, allowed:readonly T[]):T=>{if(typeof v!=='string'||!allowed.includes(v as T))throw new ProtocolError();return v as T;};
const array=<T>(v:unknown,max:number,read:(value:unknown)=>T):T[]=>{if(!Array.isArray(v)||v.length>max)throw new ProtocolError();return v.map(read);};
const bool=(v:unknown)=>{if(typeof v!=='boolean')throw new ProtocolError();return v;};
const GROUP=['key','label','input','output','cache_read','cache_write','total','calls','tools','errors','known_results'] as const;
function groupFields(r:Record<string,unknown>):InsightGroup { return {key:label(r.key),label:label(r.label),input:safe(r.input),output:safe(r.output),cacheRead:safe(r.cache_read),cacheWrite:safe(r.cache_write),total:safe(r.total),calls:safe(r.calls),tools:safe(r.tools),errors:safe(r.errors),knownResults:safe(r.known_results)}; }
const group=(v:unknown)=>groupFields(object(v,GROUP));
function session(v:unknown):InsightSession {const r=object(v,[...GROUP,'kind','parent','role','project','account','first_at','last_at']);return {...groupFields(r),kind:choice(r.kind,['claude','codex','copilot','muse','agy'] as const),parent:r.parent===null?null:label(r.parent),role:choice(r.role,['main','sub','unknown'] as const),project:label(r.project),account:label(r.account),firstAt:safe(r.first_at),lastAt:safe(r.last_at)};}
function tool(v:unknown):InsightTool {const r=object(v,['name','category','basis','nested','calls','success','failed','unknown']);return {name:label(r.name),category:choice(r.category,['shell','file','search','mcp','skill','agent','other'] as const),basis:choice(r.basis,['direct','inferred'] as const),nested:bool(r.nested),calls:safe(r.calls),success:safe(r.success),failed:safe(r.failed),unknown:safe(r.unknown)};}
function coverage(v:unknown):InsightCoverage {const r=object(v,['kind','files','pending','missing','invalid','oversized','first_at','last_at','limited']);return {kind:choice(r.kind,['claude','codex','copilot','muse','agy'] as const),files:safe(r.files),pending:safe(r.pending),missing:safe(r.missing),invalid:safe(r.invalid),oversized:safe(r.oversized),firstAt:r.first_at===null?null:safe(r.first_at),lastAt:r.last_at===null?null:safe(r.last_at),limited:bool(r.limited)};}
const entry=(v:unknown)=>{const r=object(v,['key','label']);return {key:label(r.key),label:label(r.label)};};
export function insightParams(p:UsageInsightsParams) {
 const from=date(p.from),to=date(p.to);const ms=Date.parse(to+'T00:00:00Z')-Date.parse(from+'T00:00:00Z');if(ms<0||ms>365*86400000)throw new ProtocolError();
 const timezone=label(p.timezone,80);if(new TextEncoder().encode(timezone).length>80)throw new ProtocolError();const opt=(x:string|undefined)=>x===undefined?null:label(x);
 return {from,to,timezone,kind:p.kind===undefined?null:choice(p.kind,['claude','codex','copilot','muse','agy'] as const),model:opt(p.model),project:opt(p.project),account:opt(p.account),role:p.role===undefined?null:choice(p.role,['main','sub','unknown'] as const),session:opt(p.session)};
}
export function usageInsights(v:unknown,params:ReturnType<typeof insightParams>):UsageInsights {
 if(new TextEncoder().encode(JSON.stringify(v)).length>1024*1024)throw new ProtocolError();
 const r=object(v,['version','from','to','timezone','as_of_ms','partial','collecting','retained_from','unsupported_kinds','activity','totals','previous','by_day','by_day_role','previous_by_day','by_kind','by_model','by_project','by_account','by_role','by_hour','tools','sessions','coverage','options']);
 if(r.version!==1||date(r.from)!==params.from||date(r.to)!==params.to||label(r.timezone,80)!==params.timezone)throw new ProtocolError();
 const partial=bool(r.partial),collecting=bool(r.collecting);if(collecting&&!partial)throw new ProtocolError();
 const a=object(r.activity,['started','completed','aborted','failed']), o=object(r.options,['kinds','models','projects','accounts']);
 return {from:params.from,to:params.to,timezone:params.timezone,asOf:safe(r.as_of_ms),retainedFrom:date(r.retained_from),partial,collecting,
  unsupportedKinds:array(r.unsupported_kinds,5,v=>choice(v,['muse','agy'] as const)),
  activity:{started:safe(a.started),completed:safe(a.completed),aborted:safe(a.aborted),failed:safe(a.failed)},totals:group(r.totals),previous:group(r.previous),
  byDay:array(r.by_day,367,group),byDayRole:array(r.by_day_role,1101,group),previousByDay:array(r.previous_by_day,367,group),
  byKind:array(r.by_kind,257,group),byModel:array(r.by_model,257,group),byProject:array(r.by_project,257,group),byAccount:array(r.by_account,257,group),byRole:array(r.by_role,257,group),byHour:array(r.by_hour,257,group),
  tools:array(r.tools,200,tool),sessions:array(r.sessions,500,session),coverage:array(r.coverage,5,coverage),
  options:{kinds:array(o.kinds,5,v=>choice(v,['claude','codex','copilot','muse','agy'] as const)),models:array(o.models,256,v=>label(v)),projects:array(o.projects,512,entry),accounts:array(o.accounts,128,entry)}};
}
