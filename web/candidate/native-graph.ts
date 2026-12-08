import type {GraphRemoteCatalog,GraphRemoteObservation} from '../src/graph-remote-catalog';
import type { Graph, GraphLink as ViewLink, GraphOp, LinkRun, NodeKey, ServerEvent } from '@sodashitsu/protocol';
import { Client, OperationError } from '../src/client';
import { defaultGraphRule, graphWireEndpoint, type GraphLink, type GraphLinkOperation, type GraphLinks, type GraphRule } from '../src/graph-links';
import type { GraphRun } from '../src/graph-history';
import { uuid } from '../src/protocol';
import { LINK_LIMIT_DEFAULT } from '@sodashitsu/client-core';

const key = (id:string):NodeKey => id.includes(':') ? id as NodeKey : `local:${uuid(id)}`;
const pane = (value:string):string => {
  const parts=value.split(':');if(parts.length!==2)throw new OperationError('invalid_input');
  if(parts[0]==='local')return uuid(parts[1]);return `${uuid(parts[0])}:${uuid(parts[1])}`;
};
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
  private catalogRevision=0;
  private catalogRead:Promise<unknown>|null=null;
  private catalogDirty=false;
  private catalogActive=false;
  private catalogSignature:string|null=null;
  private catalogValue:GraphRemoteCatalog|null=null;
  private observations:GraphRemoteObservation[]=[];
  private observationRevision=0;
  private observationRead:Promise<unknown>|null=null;
  private observationDirty=false;
  private observationTimer:ReturnType<typeof setTimeout>|undefined;
  constructor(private readonly client:Client,private readonly emit:(event:ServerEvent)=>void,private readonly gap:()=>void,private readonly catalog:(value:GraphRemoteCatalog|null)=>void=()=>{}) {}
  start():void {
    this.stop(); this.active=true; const generation=this.generation, connection=this.client.localManagementConnection();
    const current=()=>this.active && this.generation===generation && connection();
    const reread=()=>{ if(!current())return; this.requestReadback(current); };
    this.cancelRevision=this.client.watchGraphRevision(current,update=>{
      if(!current())return;
      if(update.kind==='unavailable'||update.kind==='authentication_required'){this.catalogActive=false;this.catalogRevision++;this.observationRevision++;this.catalogValue=null;this.observations=[];clearTimeout(this.observationTimer);this.emitCatalog(null);return;}
      const wasActive=this.catalogActive;this.catalogActive=true;
      if(update.kind==='catalog_changed' && update.scope==='observations'){this.readObservations(current);return;}
      if(update.kind==='catalog_changed' && update.scope==='catalog_refresh'){this.readCatalog(current,false);return;}
      if(!wasActive||update.kind==='catalog_changed'||update.kind==='unread'||update.kind==='readback_required'){
        this.observationRevision++;this.observations=[];clearTimeout(this.observationTimer);
        this.readCatalog(current,true);this.readObservations(current);
      }
      reread();
    });
    this.cancelRuns=this.client.watchGraphRuns(current,update=>{
      if (!current()) return;
      if (update.kind==='fired') this.emit({event:'graph.fired',data:{run:runView(update.link,update.run)}});
      if (update.kind==='gap'){this.observationRevision++;this.observations=[];this.publishCatalog(current);this.readObservations(current);}
      if (update.kind==='gap' || update.kind==='ready') this.gap();
      if (update.kind==='fired' || update.kind==='gap' || update.kind==='ready') reread();
    });
  }
  private emitCatalog(value:GraphRemoteCatalog|null):void {
    const signature=value===null?null:JSON.stringify(value.machines.map(machine=>({...machine,panes:machine.panes.map(pane=>{
      if(!pane.agent)return pane;const {deadline,remaining_ms,completed,...facts}=pane.agent;return {...pane,agent:facts};
    })})));
    if(signature===this.catalogSignature)return;this.catalogSignature=signature;this.catalog(value);
  }
  private publishCatalog(current:()=>boolean):void {
    clearTimeout(this.observationTimer);this.observationTimer=undefined;
    if(!current()||!this.catalogActive||!this.catalogValue){this.emitCatalog(null);return;}
    const now=performance.now();this.observations=this.observations.filter(row=>(row.agent.deadline??0)>now);
    const registered=new Set((this.config?.remote_nodes??[]).map(row=>row.key));
    const rows=new Map(this.observations.filter(row=>registered.has(`${row.machine_id}:${row.pane_id}`)).map(row=>[`${row.machine_id}:${row.pane_id}`,row]));
    const machines=this.catalogValue.machines.map(machine=>({...machine,panes:machine.panes.map(pane=>{
      const row=rows.get(`${machine.machine_id}:${pane.pane_id}`);
      const agent=machine.available&&row&&row.workspace_id===pane.workspace_id&&row.tab_id===pane.tab_id?row.agent:null;
      return {...pane,agent};
    })}));
    this.emitCatalog({machines});
    const deadlines=this.observations.map(row=>row.agent.deadline!).filter(deadline=>deadline>now);
    if(deadlines.length)this.observationTimer=setTimeout(()=>this.publishCatalog(current),Math.max(0,Math.ceil(Math.min(...deadlines)-now)));
  }
  private readCatalog(current:()=>boolean,hard:boolean):void {
    if(hard){++this.catalogRevision;this.catalogValue=null;this.emitCatalog(null);}
    if(this.catalogRead){this.catalogDirty=true;return;}this.pumpCatalog(current);
  }
  private pumpCatalog(current:()=>boolean):void {
    if(!current()||!this.catalogActive||this.catalogRead)return;
    this.catalogDirty=false;const revision=this.catalogRevision, task=this.client.graphRemoteCatalog(current);this.catalogRead=task;
    void task.then(value=>{if(current()&&this.catalogActive&&revision===this.catalogRevision){this.catalogValue=value;this.publishCatalog(current);}}).catch(()=>{if(current()&&this.catalogActive&&revision===this.catalogRevision){this.catalogValue=null;this.emitCatalog(null);}}).finally(()=>{
      if(this.catalogRead!==task)return;this.catalogRead=null;
      if(current()&&this.catalogActive&&(this.catalogDirty||revision!==this.catalogRevision))this.pumpCatalog(current);
    });
  }
  private readObservations(current:()=>boolean):void {if(!(this.config?.remote_nodes?.length))return;if(this.observationRead){this.observationDirty=true;return;}this.pumpObservations(current);}
  private pumpObservations(current:()=>boolean):void {
    if(!current()||!this.catalogActive||!this.config?.remote_nodes?.length||this.observationRead)return;
    this.observationDirty=false;const revision=this.observationRevision,started=performance.now(),task=this.client.graphRemoteObservations(current);this.observationRead=task;
    void task.then(rows=>{if(!current()||!this.catalogActive||revision!==this.observationRevision)return;const now=performance.now();
      this.observations=rows.map(row=>({...row,agent:{...row.agent,deadline:started+row.agent.remaining_ms}})).filter(row=>row.agent.deadline>now);this.publishCatalog(current);
    }).catch(()=>{if(current()&&this.catalogActive&&revision===this.observationRevision){this.observations=[];this.publishCatalog(current);}}).finally(()=>{
      if(this.observationRead!==task)return;this.observationRead=null;
      if(current()&&this.catalogActive&&(this.observationDirty||revision!==this.observationRevision))this.pumpObservations(current);
    });
  }
  private requestReadback(current:()=>boolean):void {
    if (!current()) return;
    if (this.reading) {this.dirty=true;return;}
    void this.read().then(graph=>{if(current())this.emit({event:'graph.changed',data:{graph,byClientId:null}});}).catch(()=>{});
  }
  stop():void { this.catalogActive=false;this.catalogRevision++;this.observationRevision++;this.catalogRead=null;this.observationRead=null;this.catalogDirty=false;this.observationDirty=false;this.catalogValue=null;this.observations=[];clearTimeout(this.observationTimer);this.observationTimer=undefined;this.emitCatalog(null);this.active=false; this.generation++; this.cancelRevision?.();this.cancelRuns?.();this.cancelRevision=null;this.cancelRuns=null;this.config=null;this.graph=null;this.reading=null;this.dirty=false; }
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
          nodes.push(...(config.remote_nodes??[]).map(position=>({key:key(position.key),x:position.x,y:position.y})));
          result={rev:config.revision,paused:config.paused,nodes,links:config.links.map(linkView)};
          const previous=(this.config?.remote_nodes??[]).map(n=>n.key).sort().join('/');
          const next=(config.remote_nodes??[]).map(n=>n.key).sort().join('/');
          this.config=config;this.graph=result;
          if(this.active && previous!==next){this.observationRevision++;this.observations=[];this.publishCatalog(current);this.readObservations(current);}
          matched=true;break;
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
        case 'move_node': {const target=pane(op.key);return target.includes(':')?{op:'move_remote_node',key:graphWireEndpoint(target),x:op.x,y:op.y}:{op:'move_node',pane_id:target,x:op.x,y:op.y};}
        case 'add_node': {const target=pane(op.key);if(!target.includes(':'))throw new OperationError('unavailable');return {op:'add_node',key:graphWireEndpoint(target),x:op.x,y:op.y};}
        case 'remove_node': {const target=pane(op.key);if(!target.includes(':'))throw new OperationError('unavailable');return {op:'remove_node',key:graphWireEndpoint(target)};}
        case 'rekey_node': {const target=pane(op.key),next=pane(op.newKey);if(!target.includes(':')||!next.includes(':')||target.split(':')[0]!==next.split(':')[0])throw new OperationError('unavailable');return {op:'rekey_node',key:graphWireEndpoint(target),new_key:graphWireEndpoint(next)};}
        case 'add_link': {const from=pane(op.from),to=pane(op.to),rule=ruleFor(op.kind,op);if(rule.kind==='approval'&&rule.mode==='delegate'&&(from.includes(':')||to.includes(':')))throw new OperationError('unavailable');return {op:'add',from:graphWireEndpoint(from),to:graphWireEndpoint(to),rule,limit:op.limit??LINK_LIMIT_DEFAULT};}
        case 'update_link': {const existing=this.config!.links.find(link=>link.id===op.id);if(!existing)throw new OperationError('not_found');
          const rule=ruleFor(existing.rule.kind,op,existing.rule);
          if(rule.kind==='approval'&&rule.mode==='delegate'&&(existing.from.includes(':')||existing.to.includes(':')))throw new OperationError('unavailable');
          return {op:'edit',id:existing.id,rule,limit:op.limit??existing.limit};}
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
