import {shallowRef} from 'vue';
import {AppClient} from '../src/app-client';
import {AppOperations} from '../src/app-operations';
import {appConfigResult,type AppChange,type AppSelection} from '../src/apps';
import {OperationError,type Client} from '../src/client';
import type {Document} from '../src/protocol';
type Completion=(document:Document,outcome:NonNullable<ReturnType<typeof appConfigResult>['outcome']>)=>void;
type Pending={current:()=>boolean;done?:Completion;settling:boolean;change:AppChange};
/** One connection-scoped catalogue owner and one application-lifetime receipt owner. */
export class NativeApps {
 readonly revision=shallowRef(0);
 readonly catalog:AppClient;
 readonly operations:AppOperations;
 private pending=new Map<string,Pending>();
 /** Every pending configuration change can advance the shared source revision. */
 get perspectiveChanging():boolean {void this.revision.value;return this.pending.size>0;}
 private scope=0;
 private listeners=new Set<()=>void>();
 private demand:{workspace:string|null;visible:boolean}={workspace:null,visible:false};
 private holds=new Map<string,string>();
 constructor(readonly client:Client,readonly local:()=>boolean,readonly changed:()=>void=()=>{}) {
  this.catalog=new AppClient(client,()=>this.update());
  this.operations=new AppOperations(client,()=>this.update());
 }
 private update():void {
  this.revision.value++;this.changed();for(const listener of [...this.listeners])listener();
  for(const [id,p] of this.pending){
   const op=this.operations.get(id);
   if(!op || p.settling || op.sending || op.reading)continue;
   if(op.record?.status==='succeeded' && op.record.result_json){
    p.settling=true;
    void this.settle(id,p,op.record.result_json);
   } else if(op.record?.status==='rejected' || op.record?.status==='uncertain' && (op.record.error!==null || op.record.result_json!==null || op.record.cleanup_incomplete) || (!op.uncertain && op.error) || (!op.sending && !op.reading && !op.automatic)) {this.pending.delete(id);if(p.change.kind==='set_perspective')this.catalog.refresh();if(this.holds.delete(id))queueMicrotask(()=>this.syncDemand());this.revision.value++;this.changed();}
  }
 }
 private async settle(id:string,p:Pending,json:string):Promise<void> {
  try {
   const result=appConfigResult(json);if(!result.published||!result.outcome)throw new OperationError('unavailable');
   const epoch=this.scope,connection=this.client.connectionId;
   const owner=()=>this.scope===epoch&&connection!==null&&this.client.connectionId===connection&&this.local();
   if(!owner())return;
   await this.client.refreshState(owner);
   const doc=this.client.state;
   if(owner() && p.current() && doc && (!('selection' in p.change)||this.candidate(p.change.selection,p.change)))p.done?.(doc,result.outcome);
  } catch { /* Receipt stays available for explicit inspection; never replay. */ }
  finally {if(this.pending.get(id)===p){this.pending.delete(id);this.catalog.refresh();if(this.holds.delete(id))this.syncDemand();this.revision.value++;this.changed();}}
 }
 private syncDemand():void {
  const workspace=this.holds.values().next().value ?? this.demand.workspace;
  this.catalog.view(workspace,(!!this.holds.size || this.demand.visible) && this.local());
 }
 view(workspace:string|null,visible:boolean):void {
  this.demand={workspace,visible};
  for(const [id,held] of this.holds)if(held!==workspace && this.operations.get(id)?.attempted)this.holds.delete(id);
  this.operations.setConnected(this.local()&&this.client.phase==='ready');this.syncDemand();
 }
 close():void {this.catalog.reset();this.operations.setConnected(false);}
 reset():void {this.scope++;this.pending.clear();this.holds.clear();this.catalog.reset();this.operations.reset();}
 async requireCatalog(workspace:string,current:()=>boolean):Promise<NonNullable<AppClient['catalog']>> {
  if(!this.local()||!current())throw new OperationError('stale_connection');
  this.view(workspace,true);
  return await new Promise((resolve,reject)=>{
   let timer:ReturnType<typeof setTimeout>;
   const done=()=>{this.listeners.delete(check);clearTimeout(timer);};
   const check=()=>{
    if(!current()||!this.local()){done();reject(new OperationError('stale_connection'));return;}
    const c=this.catalog.catalog;
    if(!this.pending.size && c?.workspace_id===workspace){done();resolve(c);return;}
    if(this.catalog.problem){done();reject(new OperationError('unavailable'));}
   };
   this.listeners.add(check);timer=setTimeout(()=>{done();reject(new OperationError('unavailable'));},6000);check();
  });
 }
 async wait(id:string,current:()=>boolean):Promise<void> {
  return await new Promise((resolve,reject)=>{
   let timer:ReturnType<typeof setTimeout>;
   const done=()=>{this.listeners.delete(check);clearTimeout(timer);};
   const check=()=>{
    if(!current()){done();reject(new OperationError('outcome_unknown'));return;}
    const op=this.operations.get(id);
    if(!op){done();reject(new OperationError('outcome_unknown'));return;}
    if(op.record?.status==='succeeded'){done();resolve();return;}
    if(op.record?.status==='rejected'){done();reject(new OperationError(op.record.error??'unavailable'));return;}
    if(op.record?.status==='uncertain' && (op.record.error!==null || op.record.result_json!==null || op.record.cleanup_incomplete)){done();reject(new OperationError('outcome_unknown'));return;}
    if(!op.sending && !op.attempted){done();reject(new OperationError(op.error??'stale_connection'));return;}
    if(!op.sending && op.uncertain && !op.automatic){done();reject(new OperationError('outcome_unknown'));}
   };
   this.listeners.add(check);timer=setTimeout(()=>{done();reject(new OperationError('outcome_unknown'));},30000);check();
  });
 }
 candidate(selection:AppSelection,change?:AppChange):boolean {
  const item=this.catalog.catalog?.candidates.find(c=>JSON.stringify(c.selection)===JSON.stringify(selection));
  if(!item)return false;
  if(change?.kind==='create')return item.main?.available===true;
  if(change?.kind==='add_view')return item.views.some(v=>v.available && v.declaration.id===change.view_id && v.declaration.targets.includes(change.target) && v.declaration.placements.includes(change.placement));
  if(change?.kind==='move_view'){const binding=this.client.state?.snapshot.workspaces.flatMap(w=>w.tabs).flatMap(t=>t.views).find(v=>v.id===change.instance_id);return !!binding && binding.extension_key===selection.extension_key && item.views.some(v=>v.available && v.declaration.id===binding.view_id && v.declaration.placements.includes(change.placement) && v.declaration.targets.includes(binding.target));}
  return true;
 }
 submit(change:AppChange,current:()=>boolean,done?:Completion,after:()=>boolean=current):string {
  const catalog=this.catalog.catalog, connection=this.client.connectionId;
  if(this.pending.size)throw new OperationError('busy');
  if(!catalog||!connection||!this.local()||!current())throw new OperationError('stale_connection');
  if([...this.holds.values()].some(w=>w!==catalog.workspace_id))throw new OperationError('busy');
  const epoch=this.scope,revision=catalog.source_revision,workspace=catalog.workspace_id;
  const before=()=>this.scope===epoch&&this.client.connectionId===connection&&this.local()&&current()&&
    this.catalog.catalog?.workspace_id===workspace&&this.catalog.catalog?.source_revision===revision&&
    (!('selection' in change)||this.candidate(change.selection,change));
  const id=crypto.randomUUID(),pending:Pending={current:after,done,settling:false,change};
  this.pending.set(id,pending);this.holds.set(id,workspace);
  try {this.operations.submit(id,{kind:'config',expected_revision:revision,change},before);}
  catch(error){this.pending.delete(id);this.holds.delete(id);throw error;}
  return id;
 }
}
