import type { Graph, GraphLink as ViewLink, GraphOp, LinkRun, NodeKey, ServerEvent } from '@sodashitsu/protocol';
import { Client, OperationError } from '../src/client';
import { defaultGraphRule, type GraphLink, type GraphLinkOperation, type GraphLinks, type GraphRule } from '../src/graph-links';
import type { GraphRun } from '../src/graph-history';
import { uuid } from '../src/protocol';
import { LINK_LIMIT_DEFAULT } from '@sodashitsu/client-core';

const key = (id:string):NodeKey => `local:${id}`;
const pane = (value:string):string => { if (!value.startsWith('local:')) throw new OperationError('unavailable'); return uuid(value.slice(6)); };
function linkView(link:GraphLink):ViewLink {
  const rule=link.rule;
  return {id:link.id,kind:rule.kind,from:key(link.from),to:key(link.to),limit:link.limit,count:link.used,
    paused:link.user_paused?'user':link.limit_reached?'limit':null,
    ...(rule.kind==='trigger'?{trigger:{on:rule.on,prompt:rule.prompt,output:rule.output_lines===null?null:{lines:rule.output_lines},whenBusy:rule.when_busy}}:{}),
    ...(rule.kind==='approval'?{approval:{mode:rule.mode,lines:rule.output_lines}}:{})};
}
function runView(link:string,run:GraphRun):LinkRun {
  return {linkId:link,at:run.atMs,result:run.result,
    ...(run.result==='sent'?{text:run.preview}:{}),
    ...(run.result==='failed'||run.result==='skipped'?{reason:run.reason}:{})};
}
function ruleFor(kind:GraphRule['kind'], op:Extract<GraphOp,{op:'add_link'|'update_link'}>, old?:GraphRule):GraphRule {
  const base=old??defaultGraphRule(kind);
  if (base.kind==='trigger' && op.trigger) return {kind:'trigger',on:op.trigger.on,prompt:op.trigger.prompt,output_lines:op.trigger.output?.lines??null,when_busy:op.trigger.whenBusy};
  if (base.kind==='approval' && op.approval) return {kind:'approval',mode:op.approval.mode,output_lines:op.approval.lines};
  return base;
}

export class NativeGraph {
  private active=false;
  private cancelRevision:(()=>void)|null=null;
  private cancelRuns:(()=>void)|null=null;
  private config:GraphLinks|null=null;
  private graph:Graph|null=null;
  private reading:Promise<Graph>|null=null;
  private dirty=false;
  private generation=0;
  constructor(private readonly client:Client,private readonly emit:(event:ServerEvent)=>void,private readonly gap:()=>void) {}
  start():void {
    this.stop(); this.active=true; const generation=this.generation, connection=this.client.localManagementConnection();
    const current=()=>this.active && this.generation===generation && connection();
    const reread=()=>{ if(!current())return; this.requestReadback(current); };
    this.cancelRevision=this.client.watchGraphRevision(current,()=>reread());
    this.cancelRuns=this.client.watchGraphRuns(current,update=>{
      if (!current()) return;
      if (update.kind==='fired') this.emit({event:'graph.fired',data:{run:runView(update.link,update.run)}});
      if (update.kind==='gap' || update.kind==='ready') this.gap();
      if (update.kind==='fired' || update.kind==='gap' || update.kind==='ready') reread();
    });
  }
  private requestReadback(current:()=>boolean):void {
    if (!current()) return;
    if (this.reading) {this.dirty=true;return;}
    void this.read().then(graph=>{if(current())this.emit({event:'graph.changed',data:{graph,byClientId:null}});}).catch(()=>{});
  }
  stop():void { this.active=false; this.generation++; this.cancelRevision?.();this.cancelRuns?.();this.cancelRevision=null;this.cancelRuns=null;this.config=null;this.graph=null;this.reading=null;this.dirty=false; }
  async read():Promise<Graph> {
    if (this.reading) return this.reading;
    const generation=this.generation, connection=this.client.localManagementConnection(), current=()=>generation===this.generation&&connection();
    const read=async()=>{
      let result:Graph|undefined;
        let matched=false;
        for(let attempt=0;attempt<4;attempt++) {
          const arrangement=await this.client.localGraphArrangement(current);
          const config=await this.client.graphLinkSettings(current);
          const origins=await this.client.localGraphForkOrigins(current);
          if(!current())throw new OperationError('stale_connection');
          if(arrangement.revision!==config.revision || origins.revision!==config.revision)continue;
          const parents=new Map(origins.origins.map(origin=>[origin.child_pane_id,origin.source_pane_id]));
          const nodes=[...arrangement.positions.values()].map(position=>({key:key(position.pane_id),x:position.x,y:position.y,
            ...(parents.has(position.pane_id)&&arrangement.positions.has(parents.get(position.pane_id)!)?{forkedFrom:key(parents.get(position.pane_id)!)}:{})}));
          result={rev:config.revision,paused:config.paused,nodes,links:config.links.map(linkView)};
          this.config=config;this.graph=result;matched=true;break;
        }
        if(!matched)throw new OperationError('rev_conflict');
      if(!current()||!result)throw new OperationError('stale_connection');
      return result;
    };
    const task=read();this.reading=task;
    try{return await task;}finally{
      if(this.reading===task){this.reading=null;if(this.dirty && current() && this.active){this.dirty=false;this.requestReadback(current);}}
    }
  }
  async update(baseRev:number,ops:GraphOp[]):Promise<Graph> {
    const connection=this.client.localManagementConnection(), generation=this.generation, current=()=>generation===this.generation&&connection();
    if (!current() || !this.config || !this.graph || this.config.revision!==baseRev) throw new OperationError('rev_conflict');
    if(!ops.length||ops.length>64)throw new OperationError('invalid_input');
    const operations:GraphLinkOperation[]=ops.map(op=>{
      switch(op.op){
        case 'move_node': return {op:'move_node',pane_id:pane(op.key),x:op.x,y:op.y};
        case 'add_link': return {op:'add',from:pane(op.from),to:pane(op.to),rule:ruleFor(op.kind,op),limit:op.limit??LINK_LIMIT_DEFAULT};
        case 'update_link': {const existing=this.config!.links.find(link=>link.id===op.id);if(!existing)throw new OperationError('not_found');
          return {op:'edit',id:existing.id,rule:ruleFor(existing.rule.kind,op,existing.rule),limit:op.limit??existing.limit};}
        case 'remove_link': return {op:'remove',id:op.id};
        default: throw new OperationError('unavailable');
      }
    });
    return this.patch(baseRev,operations,current);
  }
  async pause(paused:boolean,id?:string):Promise<Graph> {
    const connection=this.client.localManagementConnection(),generation=this.generation,current=()=>generation===this.generation&&connection();
    if(!this.config || !current())throw new OperationError('stale_connection');
    return this.patch(this.config.revision,[id?{op:'pause_link',id,paused}:{op:'pause_all',paused}],current);
  }
  private async patch(base_revision:number,operations:GraphLinkOperation[],current:()=>boolean):Promise<Graph> {
    let sent=false;
    try {await this.client.graphLinkSettings(current,{base_revision,operations},()=>{sent=true;});}
    catch(error){
      if(error instanceof OperationError&&error.code==='conflict')throw new OperationError('rev_conflict');
      if(sent && (!(error instanceof OperationError)||['outcome_unknown','stale_connection','unavailable'].includes(error.code)))throw new OperationError('outcome_unknown');
      throw error;
    }
    try {
      const pending=this.reading;if(pending){await pending.catch(()=>{});while(this.reading===pending)await Promise.resolve();}
      if(!current())throw new Error();
      const graph=await this.read();if(graph.rev<=base_revision)throw new Error();return graph;
    }
    catch {throw new OperationError('outcome_unknown');}
  }
  async history(link?:string,limit?:number):Promise<{runs:LinkRun[]}> {
    const connection=this.client.localManagementConnection(),generation=this.generation,current=()=>generation===this.generation&&connection();
    const entries=link?(await this.client.graphLinkHistory(link,current)).map(run=>({link,run})):await this.client.graphAllHistory(current);
    return {runs:entries.slice(0,limit??6400).map(entry=>runView(entry.link,entry.run))};
  }
}
