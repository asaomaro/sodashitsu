import { conversationCursor, type ConversationCursor } from './agent-conversation';
import { object, ProtocolError, text, uuid } from './protocol';
export interface ChildEntry {kind:'prompt'|'say'|'tool'|'result';text:string;name:string|null;at:string|null;error:boolean|null;truncated:boolean}
export interface ChildPage {status:'ok'|'pending'|'unreadable';entries:ChildEntry[];cursor:ConversationCursor|null;reset:boolean;omitted_before:boolean;clipped:boolean;running:boolean;state:'unknown'|'idle'|'working';reason:string|null}
export function childId(value: unknown): string { const id=text(value,128); if(!/^[A-Za-z0-9_:.-]{1,128}$/.test(id))throw new ProtocolError(); return id; }
export function childSelection(value: unknown): string { const row=object(value,['version','selection_id']); if(row.version!==1)throw new ProtocolError();return uuid(row.selection_id); }
export function childPage(value:unknown, selection:string, agent:string):ChildPage {
  const row=object(value,['version','selection_id','agent_id','status','entries','cursor','reset','omitted_before','clipped','running','state','reason']);
  if(row.version!==1||uuid(row.selection_id)!==selection||childId(row.agent_id)!==agent||!['ok','pending','unreadable'].includes(row.status as string)||!['unknown','idle','working'].includes(row.state as string)||!Array.isArray(row.entries)||row.entries.length>200||new TextEncoder().encode(JSON.stringify(value)).length>1048576 ||
    typeof row.reset!=='boolean'||typeof row.omitted_before!=='boolean'||typeof row.clipped!=='boolean'||typeof row.running!=='boolean'||(row.status==='ok' && row.cursor===null))throw new ProtocolError();
  const entries=row.entries.map((raw):ChildEntry=>{const e=object(raw,['kind','text','name','at','error','truncated']);
    if(!['prompt','say','tool','result'].includes(e.kind as string)||typeof e.truncated!=='boolean'||(e.error!==null&&typeof e.error!=='boolean'))throw new ProtocolError();
    const body=text(e.text,16000);if(body.length>4000)throw new ProtocolError();
    const name=e.name===null?null:text(e.name,256);if(name!==null&&name.length>64)throw new ProtocolError();
    return {kind:e.kind as ChildEntry['kind'],text:body,name,at:e.at===null?null:text(e.at,64),error:e.error,truncated:e.truncated}; });
  return {status:row.status as ChildPage['status'],entries,cursor:row.cursor===null?null:conversationCursor(row.cursor),reset:row.reset,omitted_before:row.omitted_before,clipped:row.clipped,running:row.running,state:row.state as ChildPage['state'],reason:row.reason===null?null:text(row.reason,1024)};
}
