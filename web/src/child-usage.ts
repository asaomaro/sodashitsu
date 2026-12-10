import { integer, object, ProtocolError, text, uuid } from './protocol';
import { childId } from './child-transcript';
import type { AgentSubagentUsageResult } from '@sodashitsu/protocol';
const safe = (v:unknown) => integer(v,0,Number.MAX_SAFE_INTEGER);
const nullable = (v:unknown) => v===null ? null : safe(v);
export interface ChildUsageResult { result:AgentSubagentUsageResult; running:boolean }
export function childUsage(value:unknown, selection:string, agent:string):ChildUsageResult {
  const row=object(value,['version','selection_id','agent_id','status','usage','reason','running']);
  if(row.version!==1 || uuid(row.selection_id)!==selection || childId(row.agent_id)!==agent || typeof row.running!=='boolean' || (row.status!=='ok'&&row.status!=='unavailable') || new TextEncoder().encode(JSON.stringify(value)).length>65536)throw new ProtocolError();
  const reason=row.reason===null ? undefined : text(row.reason,1024);
  if(row.status==='unavailable') {if(row.usage!==null)throw new ProtocolError();return {result:{status:'unavailable',...(reason===undefined?{}:{reason})},running:row.running};}
  const raw=row.usage as Record<string,unknown>|null;
  const extra=['cost_usd','cost_partial','cost_as_of_ms'].filter(k=>!!raw&&Object.hasOwn(raw,k));
  const u=object(row.usage,['source','consumption_scope','basis','observed_at_ms','tokens','context_tokens','context_window_tokens','partial','scanning',...extra]);
  const source=u.source;
  if(source!=='grok-usage'&&source!=='cursor-db'&&source!=='transcript'&&source!=='rollout'&&source!=='muse-events'&&source!=='agy-transcript')throw new ProtocolError();
  const grok=source==='grok-usage',cursorDb=source==='cursor-db';
  if(u.consumption_scope!==(grok?'subtree':'self')||u.basis!==(grok?'cumulative':cursorDb?'context':'transcript')||typeof u.partial!=='boolean'||typeof u.scanning!=='boolean'||(!grok&&extra.length>0))throw new ProtocolError();
  if(grok&&((Object.hasOwn(u,'cost_usd')&&(typeof u.cost_usd!=='number'||!Number.isFinite(u.cost_usd)||u.cost_usd<=0))||(Object.hasOwn(u,'cost_partial')&&u.cost_partial!==true)||(Object.hasOwn(u,'cost_usd')!==Object.hasOwn(u,'cost_as_of_ms'))))throw new ProtocolError();
  const costAt=Object.hasOwn(u,'cost_as_of_ms')?safe(u.cost_as_of_ms):undefined;
  const observed=nullable(u.observed_at_ms),context=nullable(u.context_tokens),window=nullable(u.context_window_tokens);
  if(window===0)throw new ProtocolError();
  const t=u.tokens===null ? null : object(u.tokens,['input','output','cache_read','cache_write','total','reasoning']);
  if(grok) {
    if(!t || observed===null || context!==null || window!==null || u.scanning!==false || t.input===null || t.cache_read===null || t.cache_write===null || t.total===null || t.reasoning===null || (costAt!==undefined && costAt!==observed))throw new ProtocolError();
    const parts=[safe(t.input),safe(t.output),safe(t.cache_read),safe(t.cache_write)];
    const total=parts.reduce((sum,n)=>sum+n,0);
    if(!Number.isSafeInteger(total)||total!==safe(t.total))throw new ProtocolError();
  }
  if(cursorDb) {
    if(t!==null || observed!==null || context===null || window===null || u.partial!==true || u.scanning!==false)throw new ProtocolError();
  }
  const tokens=t ? {basis:(grok?'cumulative':'transcript') as 'cumulative'|'transcript',...(t.input===null?{}:{input:safe(t.input)}),output:safe(t.output),...(t.cache_read===null?{}:{cacheRead:safe(t.cache_read)}),...(t.cache_write===null?{}:{cacheWrite:safe(t.cache_write)}),...(t.total===null?{}:{total:safe(t.total)}),...(t.reasoning===null?{}:{reasoning:safe(t.reasoning)})} : undefined;
  return {running:row.running,result:{status:'ok',...(reason===undefined?{}:{reason}),usage:{source,consumptionScope:grok?'subtree':'self',...(grok&&Object.hasOwn(u,'cost_usd')?{costUsd:u.cost_usd as number,costBasis:'reported' as const,costAsOf:costAt}:{}),...(u.cost_partial===true?{costPartial:true}:{}),...(observed===null?{}:{observedAt:observed}),...(context===null?{}:{contextTokens:context}),...(window===null?{}:{contextWindowTokens:window}),...(context!==null&&window!==null?{contextUsedPct:Math.min(100,Math.round(context/window*1000)/10)}:{}),...(tokens?{tokens}:{}),partial:u.partial,scanning:u.scanning}}};
}
