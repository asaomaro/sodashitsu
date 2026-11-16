import {appCatalog,type AppCatalog} from './apps';
import {OperationError,type Phase} from './client';
import {ProtocolError,uuid,type UUID} from './protocol';
export interface AppCatalogTransport {
 readonly phase:Phase;readonly appGeneration:number;
 appCatalog(workspace:UUID,cancelled?:Promise<void>):Promise<AppCatalog>;
}
interface Reading {workspace:UUID;revision:number;epoch:number;cancel:()=>void;cancelled:Promise<void>}
const INTERVAL=2000;
/** One current catalog and one owned read. This owner never mutates configuration. */
export class AppClient {
 #workspace:UUID|null=null;#active=false;#disposed=false;#revision=0;#epoch=-1;
 #catalog:AppCatalog|null=null;#problem:string|null=null;
 #observed:{epoch:UUID;revision:number}|null=null;
 #reading:Reading|null=null;#lastStarted=-Infinity;
 #timer:ReturnType<typeof setTimeout>|null=null;
 readonly #jobs=new Set<Promise<void>>();#disposal:Promise<void>|null=null;
 constructor(readonly transport:AppCatalogTransport,readonly changed:()=>void=()=>{},readonly now:()=>number=()=>performance.now()){}
 get catalog():AppCatalog|null{return this.#enabled()&&this.#catalog?appCatalog(this.#catalog):null;}
 get problem():string|null{return this.#enabled()?this.#problem:null;}
 get reading():boolean{return !!this.#reading&&this.#current(this.#reading);}
 get waiting():boolean{return this.#enabled()&&this.#catalog===null&&this.#problem===null;}
 get revision():number{return this.#revision;}
 #enabled():boolean{return !this.#disposed&&this.#active&&this.#workspace!==null&&this.transport.phase==='ready'&&this.transport.appGeneration===this.#epoch;}
 #current(read:Reading):boolean{return this.#enabled()&&this.#reading===read&&read.workspace===this.#workspace&&read.revision===this.#revision&&read.epoch===this.#epoch;}
 #clearTimer(){if(this.#timer!==null)clearTimeout(this.#timer);this.#timer=null;}
 view(input:UUID|null,visible:boolean){
  if(this.#disposed)return;
  const workspace=input===null?null:uuid(input),epoch=this.transport.appGeneration,active=visible&&workspace!==null&&this.transport.phase==='ready';
  if(workspace===this.#workspace&&epoch===this.#epoch&&active===this.#active){this.#schedule();return;}
  this.#revision++;this.#clearTimer();this.#reading?.cancel();
  if(epoch!==this.#epoch)this.#observed=null;
  this.#workspace=workspace;this.#epoch=epoch;this.#active=active;this.#catalog=null;this.#problem=null;
  this.changed();this.#schedule();
 }
 /** A source change clears confirmation data but never bypasses the read rate. */
 refresh(){
  if(this.#disposed)return;
  this.#revision++;this.#catalog=null;this.#problem=null;this.#clearTimer();this.#reading?.cancel();
  this.changed();this.#schedule();
 }
 reset(){
  if(this.#disposed)return;
  this.#revision++;this.#active=false;this.#workspace=null;this.#catalog=null;this.#problem=null;this.#observed=null;
  this.#clearTimer();this.#reading?.cancel();this.changed();
 }
 #schedule(){
  if(!this.#enabled()||this.#reading||this.#timer!==null)return;
  const delay=Math.max(0,this.#lastStarted+INTERVAL-this.now());
  if(delay===0){this.#start();return;}
  this.#timer=setTimeout(()=>{this.#timer=null;this.#schedule();},delay);
 }
 #start(){
  if(!this.#enabled()||this.#reading)return;
  let cancel!:()=>void;const cancelled=new Promise<void>(resolve=>{cancel=resolve;});
  const read:Reading={workspace:this.#workspace!,revision:this.#revision,epoch:this.#epoch,cancel,cancelled};
  this.#reading=read;
  const job=Promise.resolve().then(async()=>{
   try{
    if(!this.#current(read))return;
    this.#lastStarted=this.now();
    const value=await this.transport.appCatalog(read.workspace,read.cancelled);
    if(!this.#current(read))return;
    const catalog=appCatalog(value);
    if(catalog.workspace_id!==read.workspace||this.#observed?.epoch===catalog.epoch&&catalog.source_revision<this.#observed.revision)throw new ProtocolError();
    this.#observed={epoch:catalog.epoch,revision:catalog.source_revision};this.#catalog=catalog;this.#problem=null;
   }catch(error){
    if(this.#current(read)){
     this.#catalog=null;
     this.#problem=error instanceof ProtocolError?'protocol_error':error instanceof OperationError&&['unauthorized','forbidden','not_found','conflict','busy','observation_limit','stale_connection'].includes(error.code)?error.code:'unavailable';
    }
   }finally{
    if(this.#reading===read)this.#reading=null;
    this.#jobs.delete(job);
    if(!this.#disposed){this.#schedule();this.changed();}
   }
  });
  this.#jobs.add(job);this.changed();
 }
 dispose():Promise<void>{
  if(this.#disposal)return this.#disposal;
  this.#disposed=true;this.#revision++;this.#active=false;this.#catalog=null;this.#problem=null;this.#observed=null;this.#workspace=null;
  this.#clearTimer();this.#reading?.cancel();
  this.#disposal=Promise.allSettled([...this.#jobs]).then(()=>{});return this.#disposal;
 }
}
