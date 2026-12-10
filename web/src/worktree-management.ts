import { object, ProtocolError, text, uuid, type UUID } from './protocol';

export type WorktreeRequest = {op:'list';workspace_id:UUID}|{op:'preview';workspace_id:UUID;branch:string}|{op:'create';workspace_id:UUID;branch:string;expected_revision:string}|{op:'remove';workspace_id:UUID;path:string;force:boolean;expected_revision:string};
export type WorktreeReply =
  | {status:'listed';workspace_id:UUID;worktree_root:string;repo_name:string;suggested_branch:string;entries:{path:string;branch:string|null}[];revision:string}
  | {status:'previewed';workspace_id:UUID;branch:string;path:string;revision:string}
  | {status:'created';workspace_id:UUID;path:string}
  | {status:'removed';workspace_id:UUID;closed_workspace_id:UUID|null};
function value(v: unknown, max=4096): string { const s=text(v,max); if(!s || s.includes('\0'))throw new ProtocolError();return s; }
export function worktreeBody(request:WorktreeRequest):string {
  uuid(request.workspace_id);
  if ('branch' in request) { const branch=value(request.branch,128);if(new TextEncoder().encode(branch).length>128)throw new ProtocolError(); }
  if ('expected_revision' in request) value(request.expected_revision);
  if (request.op === 'remove') { value(request.path); if (!request.path.startsWith('/') || typeof request.force !== 'boolean') throw new ProtocolError(); }
  const body=JSON.stringify(request);if(new TextEncoder().encode(body).length>16384)throw new ProtocolError();return body;
}
export function worktreeReply(raw:unknown, request:WorktreeRequest):WorktreeReply {
  if(request.op==='list') {
    const r=object(raw,['status','workspace_id','worktree_root','repo_name','suggested_branch','entries','revision']);
    if(r.status!=='listed'||uuid(r.workspace_id)!==request.workspace_id||!Array.isArray(r.entries)||r.entries.length>8192)throw new ProtocolError();
    const entries=r.entries.map(item=>{const e=object(item,['path','branch']);return {path:value(e.path),branch:e.branch===null?null:value(e.branch)};});
    if(new Set(entries.map(e=>e.path)).size!==entries.length)throw new ProtocolError();
    return {status:'listed',workspace_id:request.workspace_id,worktree_root:value(r.worktree_root),repo_name:value(r.repo_name),suggested_branch:value(r.suggested_branch,128),entries,revision:value(r.revision)};
  }
  if(request.op==='preview') {
    const r=object(raw,['status','workspace_id','branch','path','revision']);
    if(r.status!=='previewed'||uuid(r.workspace_id)!==request.workspace_id||value(r.branch,128)!==request.branch)throw new ProtocolError();
    return {status:'previewed',workspace_id:request.workspace_id,branch:request.branch,path:value(r.path),revision:value(r.revision)};
  }
  if(request.op==='remove') {
    const r=object(raw,['status','workspace_id','closed_workspace_id']);
    if(r.status!=='removed'||uuid(r.workspace_id)!==request.workspace_id)throw new ProtocolError();
    return {status:'removed',workspace_id:request.workspace_id,closed_workspace_id:r.closed_workspace_id===null?null:uuid(r.closed_workspace_id)};
  }
  const r=object(raw,['status','workspace_id','path']);
  if(r.status!=='created'||uuid(r.workspace_id)!==request.workspace_id)throw new ProtocolError();
  return {status:'created',workspace_id:request.workspace_id,path:value(r.path)};
}
export function worktreeRejection(status:number, raw:unknown):string|null {
  try {const r=object(raw,['status','code']);const codes:Record<number,string[]>={400:['invalid_input'],401:['unauthorized'],409:['target_changed','not_repository','no_head','branch_invalid','branch_in_use','target_occupied','dirty','locked','not_worktree','main_worktree'],429:['busy'],503:['unavailable']};
    return r.status==='rejected'&&typeof r.code==='string'&&codes[status]?.includes(r.code)?r.code:null;
  }catch{return null;}
}

export function worktreeUnknown(status:number, raw:unknown, request:WorktreeRequest):string|null {
  if (status !== 503) return null;
  try {
    const row = object(raw, ['status', 'path']);
    const path = row.path === null ? null : value(row.path);
    if (request.op === 'remove' && row.status === 'removed_close_unknown' && path === request.path) return 'worktree_removed_close_unknown';
    if (row.status === 'outcome_unknown' && (path === null || request.op === 'remove' && path === request.path || request.op === 'create'))
      return request.op === 'remove' ? 'worktree_remove_outcome_unknown' : 'worktree_outcome_unknown';
  } catch { /* malformed error is unknown */ }
  return null;
}
