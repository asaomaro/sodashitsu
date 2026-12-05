import type { AgentUsage, UsageTokenCounts } from '@sodashitsu/protocol';
import type { Client } from '../src/client';
import type { Tokens, UsageReading, UsageTarget } from '../src/agent-usage';
import type { ConversationSource } from '../src/agent-conversation';

function counts(t:Tokens):UsageTokenCounts {return {input:t.input,output:t.output,cacheRead:t.cache_read,cacheWrite:t.cache_write,total:t.total,...(t.reasoning===null?{}:{reasoning:t.reasoning})};}
export function nativeUsage(r:UsageReading):AgentUsage|null {
  const u=r.usage;if(r.status!=='recorded'||!u)return null;
  const context=u.context;
  return {paneId:r.pane_id,kind:u.engine,model:u.model,tokens:{basis:u.basis,...counts(u.tokens)},
    source:u.engine==='claude'?'transcript':u.engine==='codex'?'rollout':'copilot-events',
    ...(u.updated_at===null?{}:{updatedAt:u.updated_at}),partial:r.partial,
    ...(r.scanning===undefined?{}:{scanning:r.scanning,updatesStopped:r.updates_stopped}),
    ...(u.breakdown?{breakdown:{main:counts(u.breakdown.main),subagents:{...counts(u.breakdown.subagents),...(u.breakdown.subagents.files===null?{}:{files:u.breakdown.subagents.files})}}}:{}),
    ...(context?{contextTokens:context.tokens,...(context.window===null?{}:{contextWindowTokens:context.window,contextUsedPct:Math.min(100,100*context.tokens/context.window)})}:{}),
    ...(u.credits?{credits:u.credits}:{}),...(u.premium_requests===undefined?{}:{premiumRequests:u.premium_requests})};
}
export interface UsageOwnerTarget {pane:UsageTarget;source:ConversationSource;current:()=>boolean}
export interface UsageOwnerDeps {client:Pick<Client,'connectionId'|'readAgentUsage'>;resolve:(pane:string)=>UsageOwnerTarget|null;demand:(key:string,pane:string|null)=>void;replace:(pane:string,usage:AgentUsage|null,reading?:UsageReading)=>void;fail:(pane:string)=>void}
/** One physical read remains owned until settled; retired generations never publish. */
export class NativeUsage {
  private wanted:string[]=[];private generation=0;private index=0;private active=false;private inFlight=false;private timer:ReturnType<typeof setTimeout>|undefined;private sourceKeys=new Map<string,string>();
  constructor(private readonly deps:UsageOwnerDeps){}
  setDemand(ids:readonly string[],active:boolean):void {
    const next=active?[...new Set(ids)].slice(0,64):[];
    const changed=active!==this.active||next.length!==this.wanted.length||next.some((id,i)=>id!==this.wanted[i]);
    if(!changed)return;
    const prior=this.wanted;this.active=active;this.wanted=next;this.generation++;clearTimeout(this.timer);
    for(const id of prior)if(!next.includes(id)){this.deps.demand(`usage:${id}`,null);this.deps.replace(id,null);this.sourceKeys.delete(id);}
    for(const id of next)if(!prior.includes(id))this.deps.demand(`usage:${id}`,id);
    this.index=0;this.pump();
  }
  invalidate(pane:string):void {if(!this.wanted.includes(pane))return;this.generation++;this.sourceKeys.delete(pane);this.deps.replace(pane,null);clearTimeout(this.timer);this.pump();}
  close():void {this.setDemand([],false);}
  private pump():void {
    if(this.inFlight||!this.active||!this.wanted.length||!this.deps.client.connectionId)return;
    const generation=this.generation,connection=this.deps.client.connectionId,id=this.wanted[this.index++%this.wanted.length]!,owner=this.deps.resolve(id);
    if(!owner){this.deps.replace(id,null);this.schedule();return;}
    const key=JSON.stringify([connection,owner.pane,owner.source]);if(this.sourceKeys.get(id)!==key){this.sourceKeys.set(id,key);this.deps.replace(id,null);}
    const current=()=>this.generation===generation&&this.deps.client.connectionId===connection&&owner.current()&&this.wanted.includes(id);
    this.inFlight=true;
    void this.deps.client.readAgentUsage(owner.pane,current).then(reading=>{if(current()) { if(reading.usage && reading.usage.engine!==owner.source.kind) this.deps.fail(id); else this.deps.replace(id,nativeUsage(reading),reading); }}).catch(()=>{if(current())this.deps.fail(id);}).finally(()=>{this.inFlight=false;if(this.active){if(this.generation!==generation)this.pump();else this.schedule();}});
  }
  private schedule():void {clearTimeout(this.timer);if(this.active&&this.wanted.length)this.timer=setTimeout(()=>this.pump(),1000);}
}
