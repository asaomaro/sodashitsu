/** Current Git response contracts. All strings are rendered as text. */
import {appJSON} from './apps';
import {filePath, FILE_SMALL_BYTES} from './files';
import {object, ProtocolError, text, uuid, type UUID} from './protocol';
export const GIT_REPLY_BYTES=3*1024*1024;
export type GitMode='staged'|'unstaged';
export interface GitCommit {id:string;parents:string[];subject:string;decorations:string}
export interface GitHistory {status:'history'|'not_repository';commits:GitCommit[];truncated:boolean}
export interface GitGraph {status:'graph'|'not_repository';text:string;truncated:boolean}
export interface GitChange {path:string;status:string}
export interface GitChanges {status:'changes'|'not_repository';files:GitChange[]}
export interface GitDiff {status:'diff'|'not_repository'|'commit_not_found'|'not_commit'|'untracked';patch:string}
const fail=():never=>{throw new ProtocolError();};
const controls=/[\u0000-\u001f\u007f-\u009f]/;
const oid=(v:unknown):string=>typeof v==='string'&&/^(?:[0-9a-f]{40}|[0-9a-f]{64})$/.test(v)?v:fail();
const plain=(v:unknown):string=>{const s=text(v,GIT_REPLY_BYTES);return controls.test(s)?fail():s;};
export function gitJSON(raw:string,maximum=GIT_REPLY_BYTES):unknown {return appJSON(raw,maximum,maximum===FILE_SMALL_BYTES?3:6,maximum===FILE_SMALL_BYTES?64:65536);}
function envelope(v:unknown,keys:string[],workspace:UUID):Record<string,unknown> {const o=object(v,['version','workspace_id',...keys]);if(o.version!==1||uuid(o.workspace_id)!==workspace)fail();return o;}
export function gitGraph(v:unknown,workspace:UUID):GitGraph {
 const o=envelope(v,['status','text','truncated'],workspace);
 if(!['graph','not_repository'].includes(o.status as string)||typeof o.truncated!=='boolean')fail();
 const body=text(o.text,GIT_REPLY_BYTES);
 if(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/.test(body)||(o.status==='not_repository'&&(body!==''||o.truncated)))fail();
 return {status:o.status as GitGraph['status'],text:body,truncated:o.truncated as boolean};
}
export function gitHistory(v:unknown,workspace:UUID):GitHistory {
 const o=envelope(v,['status','commits','truncated'],workspace);if(!Array.isArray(o.commits)||o.commits.length>150||typeof o.truncated!=='boolean'||!['history','not_repository'].includes(o.status as string))fail();
 const ids=new Set<string>();let width=0;
 const commits=(o.commits as unknown[]).map(v=>{const c=object(v,['id','parents','subject','decorations']),id=oid(c.id);if(ids.has(id)||(width&&width!==id.length)||!Array.isArray(c.parents))fail();ids.add(id);width=id.length;const parents=(c.parents as unknown[]).map(oid);if(new Set(parents).size!==parents.length||parents.some(p=>p===id||p.length!==id.length))fail();return {id,parents,subject:plain(c.subject),decorations:plain(c.decorations)};});
 if(o.status==='not_repository'&&(commits.length||o.truncated)||o.truncated&&commits.length!==150)fail();return {status:o.status as GitHistory['status'],commits,truncated:o.truncated as boolean};
}
export function gitChanges(v:unknown,workspace:UUID):GitChanges {
 const o=envelope(v,['status','files'],workspace);if(!Array.isArray(o.files)||o.files.length>2000||!['changes','not_repository'].includes(o.status as string))fail();const seen=new Set<string>();
 const files=(o.files as unknown[]).map(v=>{const r=object(v,['path','status']),status=typeof r.status==='string'?r.status:fail();if(!/^(?:\?\?|DD|AU|UD|UA|DU|AA|UU|[ MTAD][ MTAD])$/.test(status)||status==='  ')fail();const raw=typeof r.path==='string'?r.path:fail(),directory=status==='??'&&raw.endsWith('/');const path=filePath(directory?raw.slice(0,-1):raw)+(directory?'/':'');const key=JSON.stringify([path,status==='??']);if(seen.has(key))fail();seen.add(key);return {path,status};});
 if(o.status==='not_repository'&&files.length)fail();return {status:o.status as GitChanges['status'],files};
}
export function gitDiff(v:unknown,workspace:UUID,kind:'commit'|'worktree',expected:string,path:string|null):GitDiff {
 const key=kind==='commit'?'commit_id':'mode',o=envelope(v,['status','patch',key],workspace);if(o[key]!==expected)fail();if(kind==='commit')oid(expected);else if(!['staged','unstaged'].includes(expected))fail();
 const allowed=kind==='commit'?['diff','not_repository','commit_not_found','not_commit']:['diff','not_repository','untracked'];if(!allowed.includes(o.status as string))fail();const patch=text(o.patch,GIT_REPLY_BYTES);if(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/.test(patch)||(!['diff','untracked'].includes(o.status as string)&&patch!==''))fail();if(o.status==='untracked'&&(expected!=='unstaged'||path===null))fail();return {status:o.status as GitDiff['status'],patch};
}
export function gitErrorCode(status:number,raw:string):string {const e=object(object(gitJSON(raw,FILE_SMALL_BYTES),['error']).error,['code']),code=text(e.code,64);const allowed:Record<number,string[]>={400:['file_invalid'],401:['authentication_required'],403:['origin_or_host_rejected'],404:['file_not_found','not_found'],405:['method_not_allowed'],409:['file_stale','file_changed','file_unsupported','git_path_not_file','git_unsupported','git_changed'],413:['input_limit','git_limit'],429:['file_busy'],503:['file_cancelled','file_io','file_internal','unavailable','git_cancelled','git_failed','git_unavailable'],504:['file_timeout','deadline']};if(!allowed[status]?.includes(code))fail();return code==='authentication_required'?'unauthorized':code;}
export function gitRequest(workspace:UUID,path:string|null,commit?:string,mode?:GitMode):string {const id=uuid(workspace);if(path!==null)filePath(path);if(commit!==undefined)oid(commit);if(mode!==undefined&&!['staged','unstaged'].includes(mode))fail();return JSON.stringify(commit!==undefined?{workspace_id:id,commit_id:commit,path}:mode!==undefined?{workspace_id:id,mode,path}:{workspace_id:id});}
