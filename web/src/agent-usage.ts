import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';
export interface UsageTarget {workspace_id: UUID; pane_id: UUID; run_id: UUID}
export interface Tokens {input:number;output:number;cache_read:number;cache_write:number;reasoning:number|null;total:number}
export interface RecordedUsage {engine:'claude'|'codex'|'copilot'|'agy'|'muse';basis:'transcript'|'cumulative';model:string|null;tokens:Tokens;breakdown:{main:Tokens;subagents:Tokens & {files:number|null}}|null;context:{tokens:number;window:number|null}|null;updated_at:number|null;credits?:{unit:'aic';amount:number};premium_requests?:number}
export interface UsageReading extends UsageTarget {version:1;status:'recorded'|'unreported'|'unavailable'|'not_recorded';usage:RecordedUsage|null;partial:boolean;scanning?:boolean;updates_stopped?:boolean}
const max=Number.MAX_SAFE_INTEGER;
const num=(v:unknown)=>integer(v,0,max);
function tokens(v:unknown, files=false):Tokens & {files?:number|null} {const r=object(v,files?['input','output','cache_read','cache_write','reasoning','total','files']:['input','output','cache_read','cache_write','reasoning','total']);return {input:num(r.input),output:num(r.output),cache_read:num(r.cache_read),cache_write:num(r.cache_write),reasoning:r.reasoning===null?null:num(r.reasoning),total:num(r.total),...(files?{files:r.files===null?null:num(r.files)}:{})};}
export function usageTarget(v:unknown):UsageTarget {const x=object(v,['workspace_id','pane_id','run_id']);const out={workspace_id:uuid(x.workspace_id),pane_id:uuid(x.pane_id),run_id:uuid(x.run_id)};if(new Set(Object.values(out)).size!==3)throw new ProtocolError();return out;}
export function agentUsage(v:unknown,target:UsageTarget):UsageReading {
  const expected=usageTarget(target), raw=v as Record<string,unknown>|null, progress=!!raw&&Object.hasOwn(raw,'scanning');
  const r=object(v,progress?['version','workspace_id','pane_id','run_id','status','usage','partial','scanning','updates_stopped']:['version','workspace_id','pane_id','run_id','status','usage','partial']);
  const actual=usageTarget({workspace_id:r.workspace_id,pane_id:r.pane_id,run_id:r.run_id});
  if(r.version!==1||Object.keys(expected).some(k=>actual[k as keyof UsageTarget]!==expected[k as keyof UsageTarget])||typeof r.partial!=='boolean'||!['recorded','unreported','unavailable','not_recorded'].includes(r.status as string)||progress&&(typeof r.scanning!=='boolean'||typeof r.updates_stopped!=='boolean'))throw new ProtocolError();
  if(r.status!=='recorded'){if(r.usage!==null||progress&&r.status!=='not_recorded')throw new ProtocolError();return {...actual,version:1,status:r.status as UsageReading['status'],usage:null,partial:r.partial,...(progress?{scanning:r.scanning as boolean,updates_stopped:r.updates_stopped as boolean}:{})};}
  const rawUsage=r.usage as Record<string,unknown>|null, hasCredits=!!rawUsage&&Object.hasOwn(rawUsage,'credits'),hasPremium=!!rawUsage&&Object.hasOwn(rawUsage,'premium_requests');
  const keys=['engine','basis','model','tokens','breakdown','context','updated_at',...(hasCredits?['credits']:[]),...(hasPremium?['premium_requests']:[])];const u=object(r.usage,keys);
  if((u.engine!=='claude'&&u.engine!=='codex'&&u.engine!=='copilot'&&u.engine!=='agy'&&u.engine!=='muse')||u.basis!==(u.engine==='codex'?'cumulative':'transcript')||progress!==(u.engine==='copilot'||u.engine==='agy'||u.engine==='muse')||u.engine!=='copilot'&&(hasCredits||hasPremium))throw new ProtocolError();
  const model=u.model===null?null:text(u.model,128);if(model!==null&&!/^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$/.test(model))throw new ProtocolError();
  let breakdown:RecordedUsage['breakdown']=null;
  if(u.engine==='claude'){const b=object(u.breakdown,['main','subagents']);breakdown={main:tokens(b.main),subagents:tokens(b.subagents,true) as Tokens & {files:number|null}};}else if(u.breakdown!==null)throw new ProtocolError();
  let context:RecordedUsage['context']=null;if(u.context!==null){const c=object(u.context,['tokens','window']);context={tokens:num(c.tokens),window:c.window===null?null:integer(c.window,1,max)};}
  if((u.engine==='claude'||u.engine==='agy'||u.engine==='muse')&&context!==null||u.engine==='copilot'&&context===null)throw new ProtocolError();
  let credits:RecordedUsage['credits'];if(hasCredits){const c=object(u.credits,['unit','amount']);if(c.unit!=='aic'||typeof c.amount!=='number'||!Number.isFinite(c.amount)||c.amount<=0||c.amount>max/1e9)throw new ProtocolError();credits={unit:'aic',amount:c.amount};}
  const usage:RecordedUsage={engine:u.engine,basis:u.basis as RecordedUsage['basis'],model,tokens:tokens(u.tokens),breakdown,context,updated_at:u.updated_at===null?null:integer(u.updated_at,-max,max),...(credits?{credits}:{}),...(hasPremium?{premium_requests:num(u.premium_requests)}:{})};
  return {...actual,version:1,status:'recorded',usage,partial:r.partial,...(progress?{scanning:r.scanning as boolean,updates_stopped:r.updates_stopped as boolean}:{})};
}
