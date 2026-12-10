import { agentKinds, agentName } from './agent-observation';
import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';
export interface DisplayTarget {workspace_id: UUID; pane_id: UUID; run_id: UUID}
export interface DisplayAgent {id: UUID; kind: string; state:'idle'|'working'|'blocked'|'unknown'; since_ms:number; completion_seq:number; seen_seq:number; name?:string}
export type DisplayRow = DisplayTarget & ({status:'unknown'|'absent';agent:null} | {status:'observed';agent:DisplayAgent;observed_at_ms:number;expires_at_ms:number});
export function displayTarget(value: unknown): DisplayTarget {
  const row=object(value,['workspace_id','pane_id','run_id']);
  const target={workspace_id:uuid(row.workspace_id),pane_id:uuid(row.pane_id),run_id:uuid(row.run_id)};
  if(new Set(Object.values(target)).size!==3)throw new ProtocolError();return target;
}
export function displayRows(value:unknown, targets:readonly DisplayTarget[]): DisplayRow[] {
  if(!Array.isArray(value)||value.length!==targets.length||value.length>64)throw new ProtocolError();
  const expected=new Map(targets.map(target=>[target.pane_id,target]));if(expected.size!==targets.length)throw new ProtocolError();
  return value.map((input):DisplayRow=>{
    const observed=!!input&&typeof input==='object'&&(input as {status?:unknown}).status==='observed';
    const row=object(input,observed?['workspace_id','pane_id','run_id','status','agent','observed_at_ms','expires_at_ms']:['workspace_id','pane_id','run_id','status','agent']);
    const target=displayTarget({workspace_id:row.workspace_id,pane_id:row.pane_id,run_id:row.run_id}), wanted=expected.get(target.pane_id);
    if(!wanted||target.workspace_id!==wanted.workspace_id||target.run_id!==wanted.run_id)throw new ProtocolError();expected.delete(target.pane_id);
    if(!observed){if((row.status!=='unknown'&&row.status!=='absent')||row.agent!==null)throw new ProtocolError();return {...target,status:row.status,agent:null};}
    const raw=row.agent as Record<string,unknown>|null, hasName=!!raw&&Object.hasOwn(raw,'name');
    const agent=object(row.agent,hasName?['id','kind','state','since_ms','completion_seq','seen_seq','name']:['id','kind','state','since_ms','completion_seq','seen_seq']);
    const id=uuid(agent.id),kind=text(agent.kind,32),state=agent.state;
    if(Object.values(target).includes(id)||!agentKinds.includes(kind as typeof agentKinds[number])||(state!=='idle'&&state!=='working'&&state!=='blocked'&&state!=='unknown'))throw new ProtocolError();
    const since_ms=integer(agent.since_ms,0,Number.MAX_SAFE_INTEGER),completion_seq=integer(agent.completion_seq,0,Number.MAX_SAFE_INTEGER),seen_seq=integer(agent.seen_seq,0,Number.MAX_SAFE_INTEGER);
    const observed_at_ms=integer(row.observed_at_ms,0,Number.MAX_SAFE_INTEGER),expires_at_ms=integer(row.expires_at_ms,0,Number.MAX_SAFE_INTEGER);
    if(seen_seq>completion_seq||expires_at_ms!==observed_at_ms+5000)throw new ProtocolError();
    return {...target,status:'observed',agent:{id,kind,state,since_ms,completion_seq,seen_seq,...(hasName?{name:agentName(agent.name)}:{})},observed_at_ms,expires_at_ms};
  });
}

/** Never extend an observation beyond five monotonic seconds after receipt. */
export function displayReceiptDeadline(expiresAt: number, wallNow: number, monoNow: number, previous?: number): number {
  const deadline=monoNow+Math.min(5000,Math.max(0,expiresAt-wallNow));
  return previous === undefined ? deadline : Math.min(previous,deadline);
}

/** Compare the facts displayed by Vue, excluding freshness timestamps. */
export function sameDisplayFacts(a: DisplayRow | undefined, b: DisplayRow | undefined): boolean {
  if (!a || !b) return a === b;
  if (a.workspace_id !== b.workspace_id || a.pane_id !== b.pane_id || a.run_id !== b.run_id || a.status !== b.status) return false;
  if (a.status !== 'observed' || b.status !== 'observed') return true;
  const x=a.agent, y=b.agent;
  return x.id===y.id && x.kind===y.kind && x.state===y.state && x.since_ms===y.since_ms &&
    x.completion_seq===y.completion_seq && x.seen_seq===y.seen_seq && x.name===y.name;
}
