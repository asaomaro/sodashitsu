/** Current project files: strict values and wire shapes, never authority. */
import {appJSON,projectDirectory} from './apps';
import {integer,object,ProtocolError,text,uuid,type UUID} from './protocol';
export const FILE_SMALL_BYTES=16*1024,FILE_LARGE_BYTES=3*1024*1024+FILE_SMALL_BYTES,FILE_TEXT_BYTES=512*1024;
export interface FileScope {scope_id:UUID;workspace_id:UUID;project_dir:string;expires_at:number}
export interface FileEntry {name:string;kind:'directory'|'file'}
export interface FileList {path:string;entries:FileEntry[];limited:boolean;skipped:number}
export interface FileRead {document_id:UUID;path:string;text:string;version:string;writable:boolean;expires_at:number}
export type FileSearchMode='name'|'text';
export interface FileMatch {path:string;line:number|null;snippet:string|null}
export interface FileSearch {matches:FileMatch[];limited:boolean;skipped:number}
export const fileStates=['idle','queued','writing','committed','saved','failed','cancelled','unknown'] as const;
export type FileState=typeof fileStates[number];
export type FileEffect='none'|'replaced'|'unknown';
export const fileCodes=['file_invalid','file_not_found','file_unsupported','file_changed','file_stale','file_busy','file_cancelled','file_io','file_internal','file_timeout','file_result_unknown'] as const;
export type FileCode=typeof fileCodes[number];
export interface FileWriteStatus {document_id:UUID;path:string;state:FileState;effect:FileEffect;cleanup_incomplete:boolean;error:FileCode|null;version:string|null}
export type FileRequest={kind:'scope';workspace_id:UUID}|{kind:'list'|'read';scope_id:UUID;path:string}
 |{kind:'search';scope_id:UUID;path:string;query:string;mode:FileSearchMode;case_sensitive:boolean}
 |{kind:'save';document_id:UUID;text:string}|{kind:'status';document_id:UUID};
const fail=():never=>{throw new ProtocolError();};
const encoder=new TextEncoder(),controls=/[\u0000-\u001f\u007f-\u009f]/;
const bool=(v:unknown):boolean=>typeof v==='boolean'?v:fail();
const choice=<T extends string>(v:unknown,choices:readonly T[]):T=>typeof v==='string'&&choices.includes(v as T)?v as T:fail();
const nullable=<T>(v:unknown,read:(v:unknown)=>T):T|null=>v===null?null:read(v);
const number=(v:unknown,max:number):number=>Object.is(v,-0)?fail():integer(v,0,max);
function list<T>(v:unknown,max:number,read:(v:unknown)=>T):T[] {return Array.isArray(v)&&v.length<=max?v.map(read):fail();}
function bounded(v:unknown,max:number):string {const value=text(v,max);return value.includes('\0')?fail():value;}
export function filePath(v:unknown,root=false):string {
 const value=bounded(v,4096);if(value==='')return root?value:fail();
 const parts=value.split('/');if(parts.length>64||controls.test(value)||/[\\:]/.test(value)||parts.some(p=>!p||p==='.'||p==='..'||p.toLowerCase()==='.git'||p.startsWith('.soda-tmp-')))fail();return value;
}
function name(v:unknown):string {const value=bounded(v,255);filePath(value);return value.includes('/')?fail():value;}
export function fileText(v:unknown):string {return bounded(v,FILE_TEXT_BYTES);}
export function fileQuery(v:unknown):string {const value=bounded(v,256);return value?value:fail();}
function version(v:unknown):string {const value=text(v,64);return /^[0-9a-f]{64}$/.test(value)?value:fail();}
function expiry(v:unknown):number {return integer(v,1,Number.MAX_SAFE_INTEGER);}
function compare(a:string,b:string):number {
 const x=encoder.encode(a),y=encoder.encode(b);
 for(let i=0;i<Math.min(x.length,y.length);i++){if(x[i]!==y[i])return x[i]!-y[i]!;}return x.length-y.length;
}
export function fileJSON(raw:string,maximum=FILE_LARGE_BYTES):unknown {return appJSON(raw,maximum,maximum===FILE_SMALL_BYTES?3:6,maximum===FILE_SMALL_BYTES?64:20000);}
function budget(v:unknown,maximum=FILE_LARGE_BYTES):void {fileJSON(JSON.stringify(v),maximum);}
export function fileScope(v:unknown):FileScope {
 const o=object(v,['scope_id','workspace_id','project_dir','expires_at']),project=projectDirectory(o.project_dir);if(project===null)fail();
 const result={scope_id:uuid(o.scope_id),workspace_id:uuid(o.workspace_id),project_dir:project!,expires_at:expiry(o.expires_at)};budget(result,FILE_SMALL_BYTES);return result;
}
export function fileList(v:unknown):FileList {
 const o=object(v,['path','entries','limited','skipped']);const entries=list(o.entries,2000,v=>{const e=object(v,['name','kind']);return {name:name(e.name),kind:choice(e.kind,['directory','file'] as const)};});
 if(new Set(entries.map(e=>e.name)).size!==entries.length||entries.reduce((sum,e)=>sum+encoder.encode(e.name).length,0)>128*1024)fail();
 for(let i=1;i<entries.length;i++){const a=entries[i-1]!,b=entries[i]!;if(a.kind===b.kind?compare(a.name,b.name)>0:a.kind==='file')fail();}
 const result={path:filePath(o.path,true),entries,limited:bool(o.limited),skipped:number(o.skipped,2000)};budget(result);return result;
}
export function fileRead(v:unknown):FileRead {
 const o=object(v,['document_id','path','text','version','writable','expires_at']);
 const result={document_id:uuid(o.document_id),path:filePath(o.path),text:fileText(o.text),version:version(o.version),writable:bool(o.writable),expires_at:expiry(o.expires_at)};budget(result);return result;
}
export async function fileHash(input:string):Promise<string> {
 const bytes=encoder.encode(fileText(input));const hash=await crypto.subtle.digest('SHA-256',bytes);
 return [...new Uint8Array(hash)].map(n=>n.toString(16).padStart(2,'0')).join('');
}
export async function verifiedFileRead(v:unknown):Promise<FileRead> {const result=fileRead(v);if(await fileHash(result.text)!==result.version)fail();return result;}
export function fileSearch(v:unknown):FileSearch {
 const o=object(v,['matches','limited','skipped']);const matches=list(o.matches,100,v=>{
  const m=object(v,['path','line','snippet']),line=nullable(m.line,v=>integer(v,1,FILE_TEXT_BYTES+1)),snippet=nullable(m.snippet,v=>bounded(v,500));if((line===null)!==(snippet===null))fail();return {path:filePath(m.path),line,snippet};
 });
 const result={matches,limited:bool(o.limited),skipped:number(o.skipped,5000)};budget(result);return result;
}
export function fileWriteStatus(v:unknown):FileWriteStatus {
 const o=object(v,['document_id','path','state','effect','cleanup_incomplete','error','version']);
 const result={document_id:uuid(o.document_id),path:filePath(o.path),state:choice(o.state,fileStates),effect:choice(o.effect,['none','replaced','unknown'] as const),cleanup_incomplete:bool(o.cleanup_incomplete),error:nullable(o.error,v=>choice(v,fileCodes)),version:nullable(o.version,version)};
 switch(result.state){
  case 'idle':case 'queued':case 'writing':case 'committed':if(result.effect!=='none'||result.cleanup_incomplete||result.error!==null||result.version!==null)fail();break;
  case 'saved':if(result.effect!=='replaced'||result.cleanup_incomplete||result.error!==null||result.version===null)fail();break;
  case 'failed':if(result.effect==='unknown'||result.error===null||result.error==='file_result_unknown'||result.version!==null)fail();break;
  case 'cancelled':if(result.effect!=='none'||result.error!=='file_cancelled'||result.version!==null)fail();break;
  case 'unknown':if(result.error!=='file_result_unknown'||result.version!==null)fail();break;
 }
 budget(result,FILE_SMALL_BYTES);return result;
}
export function fileTerminal(state:FileState):boolean {return ['saved','failed','cancelled','unknown'].includes(state);}
export function fileBody(input:FileRequest):string {
 const kind=choice(input?.kind,['scope','list','read','search','save','status'] as const);let body:unknown;
 switch(kind){
  case 'scope':{const o=object(input,['kind','workspace_id']);body={workspace_id:uuid(o.workspace_id)};break;}
  case 'list':case 'read':{const o=object(input,['kind','scope_id','path']);body={scope_id:uuid(o.scope_id),path:filePath(o.path,kind==='list')};break;}
  case 'search':{const o=object(input,['kind','scope_id','path','query','mode','case_sensitive']);body={scope_id:uuid(o.scope_id),path:filePath(o.path,true),query:fileQuery(o.query),mode:choice(o.mode,['name','text'] as const),case_sensitive:bool(o.case_sensitive)};break;}
  case 'save':{const o=object(input,['kind','document_id','text']);body={document_id:uuid(o.document_id),text:fileText(o.text)};break;}
  case 'status':{const o=object(input,['kind','document_id']);body={document_id:uuid(o.document_id)};break;}
 }
 const raw=JSON.stringify(body);fileJSON(raw,kind==='save'?FILE_LARGE_BYTES:FILE_SMALL_BYTES);return raw;
}
/** Fixed error envelope. Unknown/mismatched bodies are protocol failures. */
export function fileErrorCode(status:number,raw:string):string {
 const envelope=object(fileJSON(raw,FILE_SMALL_BYTES),['error']),error=object(envelope.error,['code']);const code=text(error.code,64);
 const allowed:Record<number,readonly string[]>={400:['file_invalid'],401:['authentication_required'],403:['origin_or_host_rejected'],404:['file_not_found'],405:['method_not_allowed'],409:['file_stale','file_changed','file_unsupported'],413:['input_limit'],429:['file_busy'],503:['file_cancelled','file_io','file_internal','unavailable'],504:['file_timeout','deadline']};
 if(!allowed[status]?.includes(code))fail();return code==='authentication_required'?'unauthorized':code==='origin_or_host_rejected'?'forbidden':code==='input_limit'?'observation_limit':code;
}
