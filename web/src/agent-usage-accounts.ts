import { integer, object, ProtocolError, text } from './protocol';
import type { AccountUsage, UsageWindow } from '@sodashitsu/protocol';
export interface AccountSnapshot { accounts:AccountUsage[]; partial:boolean; scanning:boolean; observed_at_ms:number }
const safe=(v:unknown)=>integer(v,0,Number.MAX_SAFE_INTEGER);
function number(v:unknown,max=Number.MAX_SAFE_INTEGER):number {if(typeof v!=='number'||!Number.isFinite(v)||v<0||v>max)throw new ProtocolError();return v;}
function optional(v:unknown):number|undefined{return v===null?undefined:number(v);}
function window(value:unknown):UsageWindow {
  const hasStale = value !== null && typeof value === 'object' && !Array.isArray(value) && Object.hasOwn(value, 'stale');
  const r=object(value, hasStale ? ['label','used_percent','resets_at_ms','window_minutes','used_usd','limit_usd','stale'] : ['label','used_percent','resets_at_ms','window_minutes','used_usd','limit_usd']);
  if (hasStale && typeof r.stale !== 'boolean') throw new ProtocolError();
  const resetsAt=optional(r.resets_at_ms),windowMinutes=optional(r.window_minutes),usedUsd=optional(r.used_usd),limitUsd=optional(r.limit_usd);
  return {label:text(r.label,256),usedPct:number(r.used_percent,100000),...(resetsAt===undefined?{}:{resetsAt}),...(windowMinutes===undefined?{}:{windowMinutes}),...(usedUsd===undefined?{}:{usedUsd}),...(limitUsd===undefined?{}:{limitUsd}),...(r.stale === true ? { stale: true } : {})};
}
export function accountSnapshot(value:unknown):AccountSnapshot {
  const r=object(value,['version','accounts','partial','scanning','observed_at_ms']);
  if(r.version!==1||!Array.isArray(r.accounts)||r.accounts.length>64||typeof r.partial!=='boolean'||typeof r.scanning!=='boolean'||new TextEncoder().encode(JSON.stringify(value)).length>256*1024)throw new ProtocolError();
  const keys=new Set<string>();
  const accounts:AccountUsage[]=r.accounts.map((value:unknown)=>{
    const a=object(value,['key','kind','label','plan','source','recorded_at_ms','observed_at_ms','windows']);
    if(typeof a.key!=='string'||!/^[0-9a-f]{16}$/.test(a.key)||keys.has(a.key)||!Array.isArray(a.windows)||a.windows.length>16||!((a.kind==='codex'&&a.source==='rollout')||(a.kind==='claude'&&a.source==='statusline')))throw new ProtocolError();
    keys.add(a.key);const recorded=a.recorded_at_ms===null?null:safe(a.recorded_at_ms),observed=safe(a.observed_at_ms);
    return {accountKey:a.key,kind:a.kind as 'codex'|'claude',label:text(a.label,256),...(a.plan===null?{}:{plan:text(a.plan,32)}),source:a.source as 'rollout'|'statusline',asOf:recorded && recorded>0?recorded:observed,windows:a.windows.map(window)};
  });
  return {accounts,partial:r.partial,scanning:r.scanning,observed_at_ms:safe(r.observed_at_ms)};
}

export interface AccountCost {
  accountKey:string; totalUsd?:number; sessions:number; unpricedSessions:number;
  byModel:{label:string;usd:number;sessions:number}[]; byEffort:{label:string;usd:number;sessions:number}[];
  partial:boolean; scanning:boolean; asOf:number;
}
export function accountCostKey(value:unknown):string {
  if(typeof value !== 'string' || !/^[0-9a-f]{16}$/.test(value)) throw new ProtocolError();
  return value;
}
function safeLabel(value:string):boolean {
  if(!value.length || value.length>128 || /[\x00-\x1f\x7f]/.test(value)) return false;
  for(let i=0;i<value.length;i++) {
    const c=value.charCodeAt(i);
    if(c>=0xd800 && c<=0xdbff) { const next=value.charCodeAt(++i); if(!(next>=0xdc00 && next<=0xdfff)) return false; }
    else if(c>=0xdc00 && c<=0xdfff) return false;
  }
  return true;
}
export function accountCost(value:unknown, expected:string):AccountCost {
  accountCostKey(expected);
  if(new TextEncoder().encode(JSON.stringify(value)).length > 65536) throw new ProtocolError();
  const r=object(value,['version','account_key','total_usd','sessions','unpriced_sessions','by_model','by_effort','partial','scanning','as_of_ms']);
  if(r.version!==1 || accountCostKey(r.account_key)!==expected || typeof r.partial!=='boolean' || typeof r.scanning!=='boolean') throw new ProtocolError();
  const sessions=integer(r.sessions,0,4864), unpricedSessions=integer(r.unpriced_sessions,0,sessions), priced=sessions-unpricedSessions;
  const amount=(v:unknown):number => number(v,4_864_000_000_000);
  const totalUsd=r.total_usd===null?undefined:amount(r.total_usd);
  const groups=(v:unknown)=>{
    if(!Array.isArray(v)||v.length>65)throw new ProtocolError();
    const labels=new Set<string>();
    return v.map((v:unknown)=>{const g=object(v,['label','usd','sessions']);
      if(typeof g.label!=='string'||!safeLabel(g.label)||labels.has(g.label))throw new ProtocolError();
      labels.add(g.label);return {label:g.label,usd:amount(g.usd),sessions:integer(g.sessions,0,priced)};});
  };
  const byModel=groups(r.by_model),byEffort=groups(r.by_effort),asOf=safe(r.as_of_ms);
  if(r.scanning && (!r.partial || totalUsd!==undefined || sessions!==0 || unpricedSessions!==0 || byModel.length!==0 || byEffort.length!==0)) throw new ProtocolError();
  if((priced===0)!==(totalUsd===undefined) || totalUsd===undefined && (byModel.length!==0 || byEffort.length!==0)) throw new ProtocolError();
  return {accountKey:expected,...(totalUsd===undefined?{}:{totalUsd}),sessions,unpricedSessions,byModel,byEffort,partial:r.partial,scanning:r.scanning,asOf};
}
