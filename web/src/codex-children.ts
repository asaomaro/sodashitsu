import { integer, object, ProtocolError, text, uuid } from './protocol';
import { displayTarget, type DisplayTarget } from './agent-display';
import { reportRef, sameSource, type ReportRef } from './session-tools';
import type { AgentSubagentHistoryResult } from '@sodashitsu/protocol';
const size=(v:unknown,n:number)=>{if(new TextEncoder().encode(JSON.stringify(v)).length>n)throw new ProtocolError();};
const id=(v:unknown)=>{const s=text(v,128);if(!/^[A-Za-z0-9_:.-]{1,128}$/.test(s))throw new ProtocolError();return s;};
const label=(v:unknown,n:number)=>{if(v===null)return null;const s=text(v,n*4);if(s.length>n)throw new ProtocolError();return s;};
const time=(v:unknown)=>v===null?null:integer(v,0,Number.MAX_SAFE_INTEGER);
function head(row:Record<string,unknown>,target:DisplayTarget,expected:Pick<ReportRef,'kind'|'session_id'>):ReportRef|null {
  if(row.version!==1||row.workspace_id!==target.workspace_id||row.pane_id!==target.pane_id||row.run_id!==target.run_id)throw new ProtocolError();
  const source=row.source===null?null:reportRef(row.source);
  if(source&&(source.kind!=='codex'||source.kind!==expected.kind||source.session_id!==expected.session_id))throw new ProtocolError();
  return source;
}
export interface CodexChildren {provider:'codex';source:ReportRef|null;status:'ok'|'pending'|'unavailable';count:number|null;count_basis:'alive'|null;agents:{agent_id:string;started_at_ms:number|null;agent_type:string|null;description:string|null;state:'unknown'|'working'|'idle';model:string|null;model_basis:'turn'|null;reasoning_effort:string|null;reasoning_effort_basis:'turn'|null}[];list_truncated:boolean;count_incomplete:boolean}
export function codexChildren(value:unknown,target:DisplayTarget,expected:Pick<ReportRef,'kind'|'session_id'>):CodexChildren {
  size(value,128*1024);const row=object(value,['version','workspace_id','pane_id','run_id','source','status','count','count_basis','agents','list_truncated','count_incomplete']);
  const source=head(row,target,expected);if(!['ok','pending','unavailable'].includes(row.status as string)||typeof row.list_truncated!=='boolean'||typeof row.count_incomplete!=='boolean'||!Array.isArray(row.agents)||row.agents.length>64)throw new ProtocolError();
  const count=row.count===null?null:integer(row.count,0,256);
  if(row.status==='ok' ? !source||count===null||row.count_basis!=='alive'||row.agents.length!==Math.min(count,64)||row.list_truncated!==(count>64) : count!==null||row.count_basis!==null||row.agents.length!==0||row.list_truncated)throw new ProtocolError();
  const seen=new Set<string>();const agents=row.agents.map(v=>{
    const x=object(v,['agent_id','started_at_ms','agent_type','description','state','model','model_basis','reasoning_effort','reasoning_effort_basis']);
    const agent_id=id(x.agent_id);if(seen.has(agent_id)||!['unknown','working','idle'].includes(x.state as string))throw new ProtocolError();seen.add(agent_id);
    const model=x.model===null?null:text(x.model,64),effort=x.reasoning_effort===null?null:text(x.reasoning_effort,128);
    if(model!==null&&!/^[A-Za-z0-9][A-Za-z0-9._:-]*(\[[A-Za-z0-9]{1,8}\])?$/.test(model))throw new ProtocolError();
    if(effort!==null&&!['none','minimal','low','medium','high','xhigh','max','ultra'].includes(effort))throw new ProtocolError();
    if(x.model_basis!==(model===null?null:'turn')||x.reasoning_effort_basis!==(effort===null?null:'turn'))throw new ProtocolError();
    return {agent_id,started_at_ms:time(x.started_at_ms),agent_type:label(x.agent_type,64),description:label(x.description,200),state:x.state as 'unknown'|'working'|'idle',model,model_basis:x.model_basis as 'turn'|null,reasoning_effort:effort,reasoning_effort_basis:x.reasoning_effort_basis as 'turn'|null};
  });
  return {provider:'codex',source,status:row.status as CodexChildren['status'],count,count_basis:row.count_basis as 'alive'|null,agents,list_truncated:row.list_truncated,count_incomplete:row.count_incomplete};
}
export function codexHistory(value:unknown,target:DisplayTarget,expected:ReportRef):AgentSubagentHistoryResult {
  size(value,1024*1024);const row=object(value,['version','workspace_id','pane_id','run_id','source','status','items','offset','revision','reset','more','omitted_before','incomplete']);
  const source=head(row,target,expected);if(source&&!sameSource(source,expected))throw new ProtocolError();
  if(!['ok','pending','unavailable'].includes(row.status as string)||!Array.isArray(row.items)||row.items.length>64||typeof row.reset!=='boolean'||typeof row.more!=='boolean'||typeof row.omitted_before!=='boolean'||typeof row.incomplete!=='boolean')throw new ProtocolError();
  const offset=integer(row.offset,0,256),revision=row.revision===null?undefined:uuid(row.revision);
  if(row.status==='ok' ? !source||!revision : row.items.length!==0||offset!==0||row.reset||row.more||row.omitted_before||!row.incomplete)throw new ProtocolError();
  const seen=new Set<string>();const items=row.items.map(v=>{const x=object(v,['entry_id','agent_id','terminal_status','started_at_ms','ended_at_ms','description','agent_type']);const entryId=uuid(x.entry_id);if(seen.has(entryId)||(x.terminal_status!=='completed'&&x.terminal_status!=='aborted'))throw new ProtocolError();seen.add(entryId);const started=time(x.started_at_ms),ended=time(x.ended_at_ms),description=label(x.description,200),type=label(x.agent_type,64);if(started!==null&&ended!==null&&ended<started)throw new ProtocolError();return {id:id(x.agent_id),entryId,terminalStatus:x.terminal_status as 'completed'|'aborted',...(started===null?{}:{startedAt:started}),...(ended===null?{}:{endedAt:ended}),...(description===null?{}:{description}),...(type===null?{}:{type})};});
  return {status:row.status as AgentSubagentHistoryResult['status'],items,offset,...(revision?{revision}:{}),reset:row.reset,more:row.more,omittedBefore:row.omitted_before,incomplete:row.incomplete};
}
export const codexTarget=displayTarget;
