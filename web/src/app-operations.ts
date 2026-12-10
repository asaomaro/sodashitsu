import {OperationError} from './client';
import {ProtocolError,uuid,type UUID} from './protocol';
import {appIntent,appOperation,appOperationSettled,appConfigResult,type AppDomain,type AppIntent,type AppOperation} from './apps';
export interface AppOperationTransport {
 readonly appGeneration:number;
 appMutate(id:UUID,intent:AppIntent):Promise<AppOperation>;
 appOperation(id:UUID,domain:AppDomain,cancelled?:Promise<void>):Promise<AppOperation>;
}
export interface AppOperationView {
 readonly id:UUID;readonly domain:AppDomain;readonly kind:AppIntent['kind'];readonly action:string;
 readonly sending:boolean;readonly attempted:boolean;readonly reading:boolean;readonly polls:number;
 readonly automatic:boolean;readonly record:AppOperation|null;readonly error:string|null;readonly uncertain:boolean;readonly forgetAllowed:boolean;
}
interface Entry {
 id:UUID;intent:AppIntent;beforeSend:()=>boolean;sending:boolean;attempted:boolean;polls:number;record:AppOperation|null;error:string|null;automatic:boolean;
 timer:ReturnType<typeof setTimeout>|null;read:Promise<void>|null;cancel:(()=>void)|null;
}
const LIMIT=32,AUTO_READS=30,INTERVAL=2000;
const domainOf=(intent:AppIntent):AppDomain=>intent.kind==='config'?'config':'call';
function freeze(value:unknown){if(value&&typeof value==='object'){for(const child of Object.values(value))freeze(child);Object.freeze(value);}}
/** Application-lifetime accepted intent owner. A dialog has no disposal authority. */
export class AppOperations {
 readonly #entries=new Map<UUID,Entry>();readonly #jobs=new Set<Promise<void>>();
 #connected=false;#disposed=false;#generation=0;#epoch=-1;#disposal:Promise<void>|null=null;
 constructor(readonly transport:AppOperationTransport,readonly changed:()=>void=()=>{}){}
 #connectedNow(){return !this.#disposed&&this.#connected&&this.#epoch===this.transport.appGeneration;}
 #current(entry:Entry){return !this.#disposed&&this.#entries.get(entry.id)===entry;}
 #settled(entry:Entry){return entry.record!==null&&appOperationSettled(entry.record);}
 #forgettable(entry:Entry){
  if(entry.sending||entry.read||!entry.attempted)return false;
  const settled=this.#settled(entry),uncertain=entry.record?.status==='uncertain';
  if(settled)return uncertain;
  return !entry.automatic||entry.polls>=AUTO_READS;
 }
 #view(entry:Entry):AppOperationView {
  return {id:entry.id,domain:domainOf(entry.intent),kind:entry.intent.kind,action:entry.intent.kind==='config'?entry.intent.change.kind:entry.intent.operation,
   sending:entry.sending,attempted:entry.attempted,reading:entry.read!==null,polls:entry.polls,automatic:entry.automatic&&entry.polls<AUTO_READS,
   record:entry.record?{...entry.record}:null,error:entry.error,
   forgetAllowed:this.#forgettable(entry),
   uncertain:entry.record?.status==='uncertain'||!this.#settled(entry)&&(entry.attempted&&entry.record===null||entry.error!==null&&entry.attempted||!this.#connectedNow()&&entry.attempted)};
 }
 get views():readonly AppOperationView[]{return [...this.#entries.values()].map(entry=>this.#view(entry));}
 get(input:UUID):AppOperationView|null{const entry=this.#entries.get(uuid(input));return entry?this.#view(entry):null;}
 forget(input:UUID):void {
  const id=uuid(input),entry=this.#entries.get(id);
  if(!entry||!this.#current(entry)||!this.#forgettable(entry))throw new OperationError('busy');
  if(entry.timer!==null)clearTimeout(entry.timer);
  this.#entries.delete(id);this.changed();
 }
 #error(error:unknown):string {
  if(error instanceof ProtocolError)return 'protocol_error';
  return error instanceof OperationError&&['invalid_input','unauthorized','forbidden','not_found','conflict','busy','observation_limit','stale_connection','outcome_unknown'].includes(error.code)?error.code:'unavailable';
 }
 #record(entry:Entry,value:unknown):AppOperation {
  const record=appOperation(value,domainOf(entry.intent));if(record.operation_id!==entry.id)throw new ProtocolError();
  if(record.status==='succeeded'&&entry.intent.kind==='config'){
   const result=appConfigResult(record.result_json!);if(!result.published||!result.outcome)throw new ProtocolError();
   const outcome=result.outcome,kind=entry.intent.change.kind;
   if(kind==='create'||kind==='create_builtin'?!('tab_id' in outcome):kind==='add_view'||kind==='add_builtin_view'?(!('instance_id' in outcome)||'tab_id' in outcome):kind==='move_view'||kind==='move_builtin_view'||kind==='set_project'||kind==='set_perspective'?!('updated' in outcome):!('closed' in outcome))throw new ProtocolError();
  }
  return record;
 }
 submit(inputId:UUID,input:AppIntent,beforeSend:()=>boolean=()=>true):AppOperationView {
  const id=uuid(inputId),intent=appIntent(input);
  if(!this.#connectedNow())throw new OperationError('unavailable');
  if(this.#entries.has(id))throw new OperationError('conflict');
  if(this.#jobs.size>=LIMIT)throw new OperationError('busy');
  if(this.#entries.size>=LIMIT){
   const old=[...this.#entries.values()].find(entry=>!entry.sending&&!entry.read&&
    (this.#settled(entry)&&entry.record?.status!=='uncertain'||!entry.attempted));
   if(!old)throw new OperationError('busy');if(old.timer!==null)clearTimeout(old.timer);this.#entries.delete(old.id);
  }
  freeze(intent);
  const entry:Entry={id,intent,beforeSend,sending:true,attempted:false,polls:0,record:null,error:null,automatic:true,timer:null,read:null,cancel:null};
  this.#entries.set(id,entry);this.#send(entry);this.changed();return this.#view(entry);
 }
 #send(entry:Entry){
  const generation=this.#generation,epoch=this.#epoch;
  const job=Promise.resolve().then(async()=>{
   try{
    if(!this.#current(entry))return;
    if(!this.#connectedNow()||generation!==this.#generation||epoch!==this.#epoch){entry.error='unavailable';entry.automatic=false;return;}
    if(!entry.beforeSend()){entry.error='stale_connection';entry.automatic=false;return;}
    entry.beforeSend=()=>true;entry.attempted=true;
    const value=await this.transport.appMutate(entry.id,entry.intent);
    if(!this.#current(entry))return;
    if(!this.#connectedNow()||generation!==this.#generation||epoch!==this.#epoch){entry.error='outcome_unknown';return;}
    const record=this.#record(entry,value);
    entry.record=record;entry.error=null;
   }catch(error){if(this.#current(entry))entry.error=this.#error(error);}
   finally{
    this.#jobs.delete(job);
    if(this.#current(entry)){entry.sending=false;this.#schedule(entry);this.changed();}
   }
  });this.#jobs.add(job);
 }
 setConnected(connected:boolean){
  if(this.#disposed||this.#connected===connected&&this.#epoch===this.transport.appGeneration)return;
  this.#connected=connected;this.#epoch=this.transport.appGeneration;this.#generation++;
  for(const entry of this.#entries.values()){
   if(entry.timer!==null)clearTimeout(entry.timer);entry.timer=null;entry.cancel?.();
   if(!this.#settled(entry)&&entry.attempted)entry.error='stale_connection';
   if(connected)this.#schedule(entry);
  }
  this.changed();
 }
 #schedule(entry:Entry){
  if(!this.#current(entry)||!this.#connectedNow()||entry.sending||entry.read||entry.timer!==null||this.#settled(entry)||!entry.attempted||!entry.automatic||entry.polls>=AUTO_READS)return;
  entry.timer=setTimeout(()=>{entry.timer=null;void this.#observe(entry,true);},INTERVAL);
 }
 #observe(entry:Entry,automatic:boolean):Promise<void>{
  if(entry.read)return entry.read;
  if(!this.#current(entry)||!this.#connectedNow()||entry.sending||automatic&&(!entry.automatic||entry.polls>=AUTO_READS))return Promise.resolve();
  if(entry.timer!==null)clearTimeout(entry.timer);entry.timer=null;
  if(this.#jobs.size>=LIMIT){if(automatic)this.#schedule(entry);return Promise.resolve();}
  const generation=this.#generation,epoch=this.#epoch;
  const cancelled=new Promise<void>(resolve=>{entry.cancel=resolve;});
  const job=Promise.resolve().then(async()=>{
   try{
    if(!this.#current(entry)||!this.#connectedNow()||generation!==this.#generation||epoch!==this.#epoch)return;
    if(automatic)entry.polls++;
    const value=await this.transport.appOperation(entry.id,domainOf(entry.intent),cancelled);
    if(!this.#current(entry)||!this.#connectedNow()||generation!==this.#generation||epoch!==this.#epoch)return;
    const record=this.#record(entry,value);
    entry.record=record;entry.error=null;
   }catch(error){
    if(this.#current(entry)&&generation===this.#generation&&epoch===this.transport.appGeneration){
     entry.error=this.#error(error);
     if(['not_found','protocol_error','unauthorized','forbidden'].includes(entry.error))entry.automatic=false;
    }
   }finally{
    this.#jobs.delete(job);entry.cancel?.();entry.cancel=null;entry.read=null;
    if(this.#current(entry)){this.#schedule(entry);this.changed();}
   }
  });entry.read=job;this.#jobs.add(job);this.changed();return job;
 }
 async read(inputId:UUID):Promise<AppOperationView>{
  const entry=this.#entries.get(uuid(inputId));if(!entry)throw new OperationError('not_found');
  if(!this.#connectedNow())throw new OperationError('unavailable');
  if(!entry.read&&this.#jobs.size>=LIMIT)throw new OperationError('busy');
  await this.#observe(entry,false);if(!this.#current(entry))throw new OperationError('stale_connection');return this.#view(entry);
 }
 /** Logout clears private UI history; actual server ownership is unchanged. */
 reset(){
  if(this.#disposed)return;this.#connected=false;this.#generation++;this.#epoch=this.transport.appGeneration;
  for(const entry of this.#entries.values()){if(entry.timer!==null)clearTimeout(entry.timer);entry.timer=null;entry.cancel?.();}
  this.#entries.clear();this.changed();
 }
 dispose():Promise<void>{
  if(this.#disposal)return this.#disposal;
  this.#disposed=true;this.#connected=false;this.#generation++;
  for(const entry of this.#entries.values()){if(entry.timer!==null)clearTimeout(entry.timer);entry.timer=null;entry.cancel?.();}
  this.#entries.clear();this.#disposal=Promise.allSettled([...this.#jobs]).then(()=>{});return this.#disposal;
 }
}
