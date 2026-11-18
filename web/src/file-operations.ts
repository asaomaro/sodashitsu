/** One draft and one bounded known save record; no mutation replay. */
import {OperationError,type Phase} from './client';
import {fileRead,fileScope,fileText,filePath,fileHash,fileWriteStatus,fileTerminal,type FileRead,type FileScope,type FileWriteStatus} from './files';
import {ProtocolError,type UUID} from './protocol';
export interface FileWriteTransport {
 readonly phase:Phase;readonly filesGeneration:number;
 fileSave(document:UUID,text:string):Promise<FileWriteStatus>;
 fileStatus(document:UUID,cancelled?:Promise<void>):Promise<FileWriteStatus>;
 fileRead(scope:UUID,path:string,cancelled?:Promise<void>):Promise<FileRead>;
}
export interface FileLease {readonly scope:Readonly<FileScope>;readonly generation:number;readonly epoch:number}
export interface FileReadStamp {readonly path:string;readonly lease:FileLease;readonly revision:number}
interface Document {read:Readonly<FileRead>;draft:string;lease:FileLease;attempted:boolean;external:boolean;savedText:string|null}
export interface FileDocumentView {readonly read:Readonly<FileRead>;readonly draft:string;readonly scope:Readonly<FileScope>;readonly dirty:boolean;readonly stale:boolean;readonly attempted:boolean;readonly external:boolean}
export type FileSavePhase='preparing'|'sent'|'known'|'rejected'|'not_sent'|'unknown';
export interface FileSaveView {readonly document_id:UUID;readonly path:string;readonly project:string;readonly phase:FileSavePhase;readonly receipt:Readonly<FileWriteStatus>|null;readonly problem:string|null}
interface Save extends FileSaveView {phase:FileSavePhase;receipt:Readonly<FileWriteStatus>|null;problem:string|null;lease:FileLease;version:string|null;sent:boolean;readback:boolean;revision:number}
const same=(a:FileLease|null,b:FileLease|null):boolean=>a===b||!!a&&!!b&&a.generation===b.generation&&a.epoch===b.epoch&&a.scope.scope_id===b.scope.scope_id&&a.scope.workspace_id===b.scope.workspace_id&&a.scope.project_dir===b.scope.project_dir;
const definite=new Set(['file_invalid','file_not_found','file_unsupported','file_changed','file_stale','file_busy','unauthorized','forbidden','observation_limit','method_not_allowed']);
const safe=(error:unknown):string=>error instanceof ProtocolError?'protocol_error':error instanceof OperationError&&[...definite,'file_io','file_internal','file_cancelled','file_timeout','unavailable','outcome_unknown','stale_connection','deadline'].includes(error.code)?error.code:'unavailable';
const dirty=(document:Document):boolean=>document.draft!==(document.savedText??document.read.text);
function pending(save:Save|null):boolean {return !!save&&(save.phase==='preparing'||save.phase==='sent'||save.phase==='unknown'||save.phase==='known'&&!!save.receipt&&!fileTerminal(save.receipt.state));}
function rank(value:FileWriteStatus):number {return ({idle:0,queued:1,writing:2,committed:3,saved:4,failed:4,cancelled:4,unknown:4})[value.state];}
export class FileOperations {
 #lease:FileLease|null=null;#document:Document|null=null;#save:Save|null=null;#revision=0;#reading:FileReadStamp|null=null;
 #cancelRead:(()=>void)|null=null;#job:Promise<void>|null=null;#kind:'save'|'status'|'readback'|null=null;#disposed=false;#disposal:Promise<void>|null=null;
 constructor(readonly transport:FileWriteTransport,readonly changed:()=>void=()=>{},readonly readOnly=false){}
 get document():FileDocumentView|null {const d=this.#document;return d?Object.freeze({read:d.read,draft:d.draft,scope:d.lease.scope,dirty:dirty(d),stale:!this.#current(d),attempted:d.attempted,external:d.external}):null;}
 get result():FileSaveView|null {const s=this.#save;return s?Object.freeze({document_id:s.document_id,path:s.path,project:s.project,phase:s.phase,receipt:s.receipt,problem:s.problem}):null;}
 get busy():boolean{return this.#job!==null;}
 get kind():'save'|'status'|'readback'|null{return this.#kind;}
 get locked():boolean{return this.busy||pending(this.#save);}
 get opening():boolean{return this.#reading!==null;}
 get canRead():boolean{return !this.#disposed&&!this.locked&&this.#lease!==null&&this.#ready();}
 get canSave():boolean {const d=this.#document;return !this.readOnly&&!!d&&!this.#disposed&&!this.locked&&!this.opening&&this.#current(d)&&d.read.writable&&!d.attempted&&!d.external&&dirty(d);}
 get canCheck():boolean{return !this.readOnly&&!this.#disposed&&!this.busy&&!!this.#save?.sent&&this.#ready();}
 #ready():boolean{return this.transport.phase==='ready';}
 #current(document:Document):boolean{return this.#ready()&&document.lease.epoch===this.transport.filesGeneration&&same(document.lease,this.#lease);}
 sync(scope:Readonly<FileScope>|null,generation:number):void {
  if(this.#disposed)return;
  const lease=scope?Object.freeze({scope:Object.freeze(fileScope(scope)),generation,epoch:this.transport.filesGeneration}):null;
  if(same(lease,this.#lease))return;if(this.#kind==='readback')this.#cancelRead?.();this.#lease=lease;this.#reading=null;this.changed();
 }
 beginRead(path:string):FileReadStamp {
  if(!this.canRead)throw new OperationError('busy');
  const stamp=Object.freeze({path:filePath(path),lease:this.#lease!,revision:this.#revision});this.#reading=stamp;this.changed();return stamp;
 }
 completeRead(stamp:FileReadStamp,input:FileRead):boolean {
  if(this.#disposed||this.#reading!==stamp||stamp.revision!==this.#revision||!same(stamp.lease,this.#lease)||stamp.lease.epoch!==this.transport.filesGeneration||!this.#ready())return false;
  const read=fileRead(input);if(read.path!==stamp.path||read.document_id===this.#save?.document_id&&this.#save.phase!=='not_sent')throw new ProtocolError();
  if (this.readOnly) read.writable = false;
  this.#document={read:Object.freeze(read),draft:read.text,lease:stamp.lease,attempted:false,external:false,savedText:null};this.#reading=null;this.#revision++;this.changed();return true;
 }
 cancelRead():void {this.#reading=null;if(!this.#disposed)this.changed();}
 edit(input:string):void {
  if(this.readOnly)throw new OperationError('unsupported');
  if(!this.#document||this.locked||this.#disposed)throw new OperationError('busy');
  this.#document.draft=fileText(input);this.#revision++;this.#reading=null;this.changed();
 }
 discardDraft():void {
  if(!this.#document||this.locked||this.#disposed)throw new OperationError('busy');
  this.#document.draft=this.#document.savedText??this.#document.read.text;this.#document.external=false;this.#revision++;this.#reading=null;this.changed();
 }
 keepDraft():void {if(!this.#document||this.locked||this.#disposed)throw new OperationError('busy');this.#document.external=false;this.changed();}
 /** Explicit UI confirmation precedes this. A sent result is retained separately. */
 clearDocument():void {this.#document=null;this.#reading=null;this.#revision++;if(!this.#disposed)this.changed();}
 /** Ends local observation, never cancels or resubmits the server operation. */
 forgetResult():void {
  if(this.busy||pending(this.#save)&&this.#save?.phase!=='unknown')throw new OperationError('busy');
  this.#save=null;if(!this.#disposed)this.changed();
 }
 #run(kind:'save'|'status',operation:()=>Promise<void>):Promise<void> {
  const job=Promise.resolve().then(operation).finally(()=>{if(this.#job===job){this.#job=null;this.#kind=null;this.#cancelRead=null;}if(!this.#disposed)this.changed();});
  this.#job=job;this.#kind=kind;this.changed();return job;
 }
 save():Promise<void> {
  if(this.readOnly)throw new OperationError('unsupported');
  if(!this.canSave)throw new OperationError('busy');
  const document=this.#document!,text=fileText(document.draft);document.attempted=true;this.#reading=null;
  const save:Save={document_id:document.read.document_id,path:document.read.path,project:document.lease.scope.project_dir,lease:document.lease,phase:'preparing',receipt:null,problem:null,version:null,sent:false,readback:false,revision:this.#revision};this.#save=save;
  return this.#run('save',async()=>{
   try{
    save.version=await fileHash(text);
    if(this.#disposed||this.#document!==document||!this.#current(document)){save.phase='not_sent';save.problem='target_changed';document.attempted=false;return;}
    save.sent=true;save.phase='sent';if(!this.#disposed)this.changed();
    this.#receipt(save,await this.transport.fileSave(save.document_id,text),false);await this.#readback(save);
   }catch(error){
    save.problem=safe(error);
    if(!save.sent){save.phase='not_sent';document.attempted=false;}
    else save.phase=error instanceof OperationError&&definite.has(error.code)?'rejected':'unknown';
   }
  });
 }
 #receipt(save:Save,input:FileWriteStatus,lookup:boolean):void {
  const value=fileWriteStatus(input);
  if(value.document_id!==save.document_id||value.path!==save.path||value.state==='saved'&&value.version!==save.version||!lookup&&value.state==='idle')throw new ProtocolError();
  const previous=save.receipt;
  if(previous&&(rank(value)<rank(previous)||fileTerminal(previous.state)&&JSON.stringify(value)!==JSON.stringify(previous)))throw new ProtocolError();
  save.receipt=Object.freeze(value);save.problem=null;
  if(value.state==='saved'&&this.#document?.read.document_id===save.document_id&&this.#revision===save.revision)this.#document.savedText=this.#document.draft;
  if(value.state==='idle'&&save.phase!=='rejected'){save.phase='unknown';save.problem='outcome_unknown';}else if(value.state!=='idle'){save.phase='known';}
 }
 check():Promise<void> {
  if(this.readOnly)throw new OperationError('unsupported');
  if(!this.canCheck)throw new OperationError('busy');const save=this.#save!;
  return this.#run('status',async()=>{
   if(this.#disposed)return;
   const cancelled=new Promise<void>(resolve=>{this.#cancelRead=resolve;});
   try{this.#receipt(save,await this.transport.fileStatus(save.document_id,cancelled),true);await this.#readback(save);}
   catch(error){save.problem=safe(error);if(!save.receipt||!fileTerminal(save.receipt.state)&&!(error instanceof OperationError&&['unavailable','file_busy','file_timeout'].includes(error.code)))save.phase='unknown';}
  });
 }
 async #readback(save:Save):Promise<void> {
  const document=this.#document;
  if(this.#disposed||save.readback||save.phase!=='known'||save.receipt?.state!=='saved'||!document||document.read.document_id!==save.document_id||!this.#current(document))return;
  save.readback=true;this.#kind='readback';this.changed();const revision=this.#revision,lease=document.lease;
  try{
   const cancelled=new Promise<void>(resolve=>{this.#cancelRead=resolve;});
   const input=await this.transport.fileRead(lease.scope.scope_id,save.path,cancelled);
   if(this.#disposed||this.#document!==document||this.#revision!==revision||!this.#current(document))return;
   const read=fileRead(input);if(read.path!==save.path||read.document_id===save.document_id)throw new ProtocolError();
   this.#document={read:Object.freeze(read),draft:document.draft,lease,attempted:false,external:read.version!==save.version,savedText:null};this.#revision++;
  }catch{save.problem='read_after_save_unavailable';}
 }
 dispose():Promise<void> {
  if(this.#disposal)return this.#disposal;this.#disposed=true;this.#cancelRead?.();this.#lease=null;this.#reading=null;this.#revision++;
  this.#disposal=Promise.allSettled(this.#job?[this.#job]:[]).then(()=>{this.#document=null;this.#save=null;});return this.#disposal;
 }
}
