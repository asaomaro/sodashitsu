import { integer, object, ProtocolError, text } from './protocol';
import type { AccountUsage, UsageWindow } from '@sodashitsu/protocol';
export interface AccountSnapshot { accounts:AccountUsage[]; partial:boolean; scanning:boolean; observed_at_ms:number }
const safe=(v:unknown)=>integer(v,0,Number.MAX_SAFE_INTEGER);
function number(v:unknown,max=Number.MAX_SAFE_INTEGER):number {if(typeof v!=='number'||!Number.isFinite(v)||v<0||v>max)throw new ProtocolError();return v;}
function optional(v:unknown):number|undefined{return v===null?undefined:number(v);}
function window(value:unknown):UsageWindow {
  const r=object(value,['label','used_percent','resets_at_ms','window_minutes','used_usd','limit_usd']);
  const resetsAt=optional(r.resets_at_ms),windowMinutes=optional(r.window_minutes),usedUsd=optional(r.used_usd),limitUsd=optional(r.limit_usd);
  return {label:text(r.label,256),usedPct:number(r.used_percent,100000),...(resetsAt===undefined?{}:{resetsAt}),...(windowMinutes===undefined?{}:{windowMinutes}),...(usedUsd===undefined?{}:{usedUsd}),...(limitUsd===undefined?{}:{limitUsd})};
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
