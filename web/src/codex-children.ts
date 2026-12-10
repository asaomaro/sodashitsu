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
  if(source&&(source.kind!==expected.kind||source.session_id!==expected.session_id))throw new ProtocolError();
  return source;
}
export type ChildProvider = 'codex'|'agy'|'muse'|'copilot'|'grok';
export interface CodexChildren {provider:ChildProvider;source:ReportRef|null;history_available?:boolean;status:'ok'|'pending'|'unavailable';count:number|null;count_basis:'alive'|null;agents:{agent_id:string;started_at_ms:number|null;agent_type:string|null;description:string|null;state:'unknown'|'working'|'idle';model:string|null;model_basis:'turn'|'creation'|'session'|null;reasoning_effort:string|null;reasoning_effort_basis:'turn'|'session'|null;transcript_available?:boolean;usage_available?:boolean;birth_witness?:string}[];list_truncated:boolean;count_incomplete:boolean}
export function codexChildren(value:unknown,target:DisplayTarget,expected:Pick<ReportRef,'kind'|'session_id'>):CodexChildren {
  if(!['codex','agy','muse','copilot','grok'].includes(expected.kind))throw new ProtocolError();
  const provider=expected.kind as ChildProvider;size(value,128*1024);const raw=value as Record<string,unknown>|null, historyField=!!raw&&Object.hasOwn(raw,'history_available');const row=object(value,['version','workspace_id','pane_id','run_id','source','status','count','count_basis','agents','list_truncated','count_incomplete',...(historyField?['history_available']:[])]);
  const source=head(row,target,expected);if(provider==='codex'&&historyField||provider!=='codex'&&(source!==null ? !historyField||typeof row.history_available!=='boolean' : historyField))throw new ProtocolError();if(!['ok','pending','unavailable'].includes(row.status as string)||typeof row.list_truncated!=='boolean'||typeof row.count_incomplete!=='boolean'||!Array.isArray(row.agents)||row.agents.length>64)throw new ProtocolError();
  const count=row.count===null?null:integer(row.count,0,256);
  if(row.status==='ok' ? !source||count===null||row.count_basis!=='alive'||(provider==='codex' ? row.agents.length!==Math.min(count,64)||row.list_truncated!==(count>64) : row.agents.length>count) : count!==null||row.count_basis!==null||row.agents.length!==0||row.list_truncated)throw new ProtocolError();
  const seen=new Set<string>();const agents=row.agents.map(v=>{
    const x=object(v,['agent_id','started_at_ms','agent_type','description','state','model','model_basis','reasoning_effort','reasoning_effort_basis',...(provider==='codex'?[]:['transcript_available','usage_available']),...(provider==='grok'&&v!==null&&typeof v==='object'&&Object.hasOwn(v,'birth_witness')?['birth_witness']:[])]);
    if(provider!=='codex'&&(typeof x.transcript_available!=='boolean'||typeof x.usage_available!=='boolean'||provider==='copilot'&&(x.transcript_available||x.usage_available)))throw new ProtocolError();
    const agent_id=id(x.agent_id);if(seen.has(agent_id)||!['unknown','working','idle'].includes(x.state as string))throw new ProtocolError();seen.add(agent_id);
    const model=x.model===null?null:text(x.model,provider==='grok'?512:64),effort=x.reasoning_effort===null?null:text(x.reasoning_effort,128);
    if(provider!=='codex'&&provider!=='muse'&&provider!=='grok'&&(model!==null||effort!==null))throw new ProtocolError();
    if(provider==='grok' && model!==null && (model.length<1||model.length>128||/[\x00-\x1f\x7f-\x9f]/u.test(model)))throw new ProtocolError();
    if(provider!=='grok'&&model!==null&&!/^[A-Za-z0-9][A-Za-z0-9._:-]*(\[[A-Za-z0-9]{1,8}\])?$/.test(model))throw new ProtocolError();
    if(effort!==null&&!(provider==='grok'?['none','minimal','low','medium','high','xhigh','max']:['none','minimal','low','medium','high','xhigh','max','ultra']).includes(effort))throw new ProtocolError();
    if(provider==='grok' ? (model===null ? x.model_basis!==null : x.model_basis!=='creation'&&x.model_basis!=='session') || x.reasoning_effort_basis!==(effort===null?null:'session') : x.model_basis!==(model===null?null:'turn')||x.reasoning_effort_basis!==(effort===null?null:provider==='muse'?'session':'turn'))throw new ProtocolError();
    if(provider==='grok'&&(x.transcript_available||(x.usage_available&&!Object.hasOwn(x,'birth_witness'))||(Object.hasOwn(x,'birth_witness')&&(typeof x.birth_witness!=='string'||!/^[a-f0-9]{64}$/.test(x.birth_witness)))))throw new ProtocolError();
    return {agent_id,started_at_ms:time(x.started_at_ms),agent_type:label(x.agent_type,64),description:label(x.description,200),state:x.state as 'unknown'|'working'|'idle',model,model_basis:x.model_basis as 'turn'|'creation'|'session'|null,reasoning_effort:effort,reasoning_effort_basis:x.reasoning_effort_basis as 'turn'|'session'|null,...(provider==='codex'?{}:{transcript_available:x.transcript_available as boolean,usage_available:x.usage_available as boolean,...(provider==='grok'&&Object.hasOwn(x,'birth_witness')?{birth_witness:x.birth_witness as string}:{})})};
  });
  return {provider,source,...(provider!=='codex'&&source?{history_available:row.history_available as boolean}:{}),status:row.status as CodexChildren['status'],count,count_basis:row.count_basis as 'alive'|null,agents,list_truncated:row.list_truncated,count_incomplete:row.count_incomplete};
}
export function codexHistory(value:unknown,target:DisplayTarget,expected:ReportRef):AgentSubagentHistoryResult {
  if(!['codex','agy','muse','copilot','grok'].includes(expected.kind))throw new ProtocolError();
  const provider=expected.kind;size(value,1024*1024);const row=object(value,['version','workspace_id','pane_id','run_id','source','status','items','offset','revision','reset','more','omitted_before','incomplete']);
  const source=head(row,target,expected);if(source&&!sameSource(source,expected))throw new ProtocolError();
  if(!['ok','pending','unavailable'].includes(row.status as string)||!Array.isArray(row.items)||row.items.length>64||typeof row.reset!=='boolean'||typeof row.more!=='boolean'||typeof row.omitted_before!=='boolean'||typeof row.incomplete!=='boolean')throw new ProtocolError();
  const offset=integer(row.offset,0,256),revision=row.revision===null?undefined:uuid(row.revision);
  if(row.status==='ok' ? !source||!revision : row.items.length!==0||offset!==0||row.reset||row.more||row.omitted_before||!row.incomplete)throw new ProtocolError();
  const seen=new Set<string>();const items=row.items.map(v=>{const x=object(v,['entry_id','agent_id','terminal_status','started_at_ms','ended_at_ms','description','agent_type',...(provider==='codex'?[]:['transcript_available','usage_available']),...(provider==='grok'?['model','model_basis','reasoning_effort','reasoning_effort_basis']:[])]);if(provider!=='codex'&&(typeof x.transcript_available!=='boolean'||typeof x.usage_available!=='boolean'||provider==='copilot'&&x.usage_available))throw new ProtocolError();const entryId=uuid(x.entry_id);if(seen.has(entryId)||(x.terminal_status!=='completed'&&x.terminal_status!=='aborted'&&(provider==='codex'||x.terminal_status!=='error')))throw new ProtocolError();seen.add(entryId);const started=time(x.started_at_ms),ended=time(x.ended_at_ms),description=label(x.description,200),type=label(x.agent_type,64);let settings={};if(provider==='grok'){const model=x.model===null?null:text(x.model,512),effort=x.reasoning_effort===null?null:text(x.reasoning_effort,128);if(model!==null&&(model.length<1||model.length>128||/[\x00-\x1f\x7f-\x9f]/u.test(model))||model===null&&x.model_basis!==null||model!==null&&x.model_basis!=='creation'&&x.model_basis!=='session'||effort!==null&&!['none','minimal','low','medium','high','xhigh','max'].includes(effort)||x.reasoning_effort_basis!==(effort===null?null:'session'))throw new ProtocolError();settings={...(model===null?{}:{model,modelBasis:x.model_basis as 'creation'|'session'}),...(effort===null?{}:{reasoningEffort:effort,reasoningEffortBasis:'session' as const})};}if(started!==null&&ended!==null&&ended<started)throw new ProtocolError();return {id:id(x.agent_id),entryId,...settings,...(provider==='codex'?{}:{canRequestTranscript:x.transcript_available as boolean,canRequestUsage:x.usage_available as boolean}),terminalStatus:x.terminal_status as 'completed'|'aborted'|'error',...(started===null?{}:{startedAt:started}),...(ended===null?{}:{endedAt:ended}),...(description===null?{}:{description}),...(type===null?{}:{type})};});
  return {status:row.status as AgentSubagentHistoryResult['status'],items,offset,...(revision?{revision}:{}),reset:row.reset,more:row.more,omittedBefore:row.omitted_before,incomplete:row.incomplete};
}
export const codexTarget=displayTarget;
