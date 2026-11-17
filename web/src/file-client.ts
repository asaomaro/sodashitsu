/** One owned readonly job and one replaceable intent for the current explicit PJ. */
import {projectDirectory} from './apps';
import {OperationError,type Phase} from './client';
import {filePath,fileQuery,fileScope,fileList,fileRead,fileSearch,fileCodes,type FileScope,type FileList,type FileRead,type FileSearch,type FileSearchMode,type FileEntry,type FileMatch} from './files';
import {ProtocolError,uuid,type UUID,type Workspace} from './protocol';
export interface FileTransport {
 readonly phase:Phase;readonly filesGeneration:number;
 fileScope(workspace:UUID,cancelled?:Promise<void>):Promise<FileScope>;
 fileList(scope:UUID,path:string,cancelled?:Promise<void>):Promise<FileList>;
 fileRead(scope:UUID,path:string,cancelled?:Promise<void>):Promise<FileRead>;
 fileSearch(scope:UUID,path:string,query:string,mode:FileSearchMode,caseSensitive:boolean,cancelled?:Promise<void>):Promise<FileSearch>;
}
export type FileContext=Readonly<{workspace:UUID;project:string|null}>;
export type FileListing=Readonly<Omit<FileList,'entries'>> & {readonly entries:readonly Readonly<FileEntry>[]};
export type FileResults=Readonly<Omit<FileSearch,'matches'>> & {readonly matches:readonly Readonly<FileMatch>[];readonly path:string;readonly query:string;readonly mode:FileSearchMode;readonly caseSensitive:boolean};
type Intent={kind:'list';path:string}|{kind:'read';path:string}|{kind:'search';path:string;query:string;mode:FileSearchMode;caseSensitive:boolean};
interface Reading {generation:number;revision:number;epoch:number;context:FileContext;intent:Intent;cancel:()=>void;cancelled:Promise<void>}
function problem(error:unknown):string {
 if(error instanceof ProtocolError)return 'protocol_error';
 if(error instanceof OperationError&&[...fileCodes,'unauthorized','forbidden','observation_limit','unavailable','stale_connection','method_not_allowed','deadline'].includes(error.code))return error.code;
 return 'unavailable';
}
export class FileClient {
 #context:FileContext|null=null;#visible=false;#ready=false;#epoch=-1;#generation=0;#revision=0;#disposed=false;
 #scope:Readonly<FileScope>|null=null;#listing:FileListing|null=null;#results:FileResults|null=null;#document:Readonly<FileRead>|null=null;#problem:string|null=null;
 #intent:Intent|null=null;#reading:Reading|null=null;readonly #jobs=new Set<Promise<void>>();#disposal:Promise<void>|null=null;
 constructor(readonly transport:FileTransport,readonly changed:()=>void=()=>{}){}
 get generation():number{return this.#generation;}
 get context():FileContext|null{return this.#context;}
 get scope():Readonly<FileScope>|null{return this.#scope;}
 get listing():FileListing|null{return this.#listing;}
 get results():FileResults|null{return this.#results;}
 get document():Readonly<FileRead>|null{return this.#document;}
 get problem():string|null{return this.#problem;}
 get reading():boolean{return this.#reading!==null&&this.#current(this.#reading);}
 get waiting():boolean{return this.#enabled()&&(this.reading||this.#intent!==null);}
 get pendingKind():Intent['kind']|null{return this.#enabled()?(this.#intent?.kind??(this.reading?this.#reading!.intent.kind:null)):null;}
 get available():boolean{return this.#enabled();}
 #enabled():boolean{return !this.#disposed&&this.#visible&&this.#ready&&this.transport.phase==='ready'&&this.transport.filesGeneration===this.#epoch&&this.#context!==null&&this.#context.project!==null;}
 #current(read:Reading):boolean{return this.#enabled()&&this.#reading===read&&read.generation===this.#generation&&read.revision===this.#revision&&read.epoch===this.transport.filesGeneration&&read.context===this.#context;}
 #clear(){this.#scope=null;this.#listing=null;this.#results=null;this.#document=null;this.#problem=null;}
 /** Called on current selection/visibility/phase; unchanged focus is a no-op. */
 view(input:Pick<Workspace,'id'|'project_dir'>|null,visible:boolean):void {
  if(this.#disposed)return;if(typeof visible!=='boolean')throw new ProtocolError();
  const context=input===null?null:{workspace:uuid(input.id),project:projectDirectory(input.project_dir)};
  this.#view(context,visible);
 }
 #view(context:FileContext|null,visible:boolean):void {
  const epoch=this.transport.filesGeneration,ready=this.transport.phase==='ready';
  if(context?.workspace===this.#context?.workspace&&context?.project===this.#context?.project&&visible===this.#visible&&epoch===this.#epoch&&ready===this.#ready)return;
  this.#generation++;this.#revision++;this.#reading?.cancel();this.#clear();
  this.#context=context===null?null:Object.freeze({...context});this.#visible=visible;this.#epoch=epoch;this.#ready=ready;
  this.#intent=this.#enabled()?{kind:'list',path:''}:null;this.changed();this.#pump();
 }
 /** Feed every native state publication, before a Vue watch can coalesce ABA. */
 observe(workspaces:readonly Pick<Workspace,'id'|'project_dir'>[]):void {
  if(this.#disposed||this.#context===null)return;
  const current=workspaces.find(w=>w.id===this.#context!.workspace);
  const context=current?{workspace:uuid(current.id),project:projectDirectory(current.project_dir)}:null;
  this.#view(context,this.#visible);
 }
 #request(intent:Intent):void {
  if(!this.#enabled())throw new OperationError('unavailable');
  this.#revision++;this.#intent=intent;this.#problem=null;this.#reading?.cancel();this.changed();this.#pump();
 }
 list(path:string):void {this.#request({kind:'list',path:filePath(path,true)});}
 read(path:string):void {this.#request({kind:'read',path:filePath(path)});}
 search(path:string,query:string,mode:FileSearchMode,caseSensitive:boolean):void {
  if((mode!=='name'&&mode!=='text')||typeof caseSensitive!=='boolean')throw new ProtocolError();
  this.#request({kind:'search',path:filePath(path,true),query:fileQuery(query),mode,caseSensitive});
 }
 /** Stop displaying this read; its actual promise remains owned until settled. */
 cancel():void {
  if(this.#disposed)return;this.#revision++;this.#intent=null;this.#reading?.cancel();this.#problem=null;this.changed();
 }
 /** Explicitly discard old scope references; never retries a failed read itself. */
 refresh():void {
  if(!this.#enabled())throw new OperationError('unavailable');
  this.#generation++;this.#clear();this.#request({kind:'list',path:''});
 }
 #pump():void {
  if(!this.#enabled()||this.#reading!==null||this.#intent===null)return;
  let cancel!:()=>void;const cancelled=new Promise<void>(resolve=>{cancel=resolve;});
  const read:Reading={generation:this.#generation,revision:this.#revision,epoch:this.#epoch,context:this.#context!,intent:this.#intent,cancel,cancelled};
  this.#intent=null;this.#reading=read;
  const job=Promise.resolve().then(async()=>{
   try {
    if(!this.#current(read))return;
    let scope=this.#scope;
    if(scope===null){
     const value=fileScope(await this.transport.fileScope(read.context.workspace,read.cancelled));if(!this.#current(read))return;
     if(value.workspace_id!==read.context.workspace||value.project_dir!==read.context.project)throw new ProtocolError();
     scope=Object.freeze(value);this.#scope=scope;this.changed();
    }
    if(!this.#current(read))return;
    const intent=read.intent;
    switch(intent.kind){
     case 'list':{
      const raw=await this.transport.fileList(scope.scope_id,intent.path,read.cancelled);if(!this.#current(read))return;const result=fileList(raw);
      if(result.path!==intent.path)throw new ProtocolError();
      this.#listing=Object.freeze({...result,entries:Object.freeze(result.entries.map(entry=>Object.freeze({...entry})))});break;
     }
     case 'read':{
      const raw=await this.transport.fileRead(scope.scope_id,intent.path,read.cancelled);if(!this.#current(read))return;const result=fileRead(raw);
      if(result.path!==intent.path)throw new ProtocolError();this.#document=Object.freeze({...result});break;
     }
     case 'search':{
      const raw=await this.transport.fileSearch(scope.scope_id,intent.path,intent.query,intent.mode,intent.caseSensitive,read.cancelled);if(!this.#current(read))return;const result=fileSearch(raw);
      if(result.matches.some(m=>(intent.path!==''&&!m.path.startsWith(intent.path+'/'))||(intent.mode==='name')!==(m.line===null)))throw new ProtocolError();
      this.#results=Object.freeze({...result,matches:Object.freeze(result.matches.map(match=>Object.freeze({...match}))),path:intent.path,query:intent.query,mode:intent.mode,caseSensitive:intent.caseSensitive});break;
     }
    }
    this.#problem=null;
   }catch(error){
    if(this.#current(read))this.#problem=problem(error);
   }finally{
    if(this.#reading===read)this.#reading=null;this.#jobs.delete(job);
    if(!this.#disposed){this.changed();this.#pump();}
   }
  });
  this.#jobs.add(job);this.changed();
 }
 dispose():Promise<void> {
  if(this.#disposal)return this.#disposal;
  this.#disposed=true;this.#generation++;this.#revision++;this.#intent=null;this.#visible=false;this.#clear();this.#context=null;this.#reading?.cancel();
  this.#disposal=Promise.allSettled([...this.#jobs]).then(()=>{});return this.#disposal;
 }
}
