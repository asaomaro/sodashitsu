import {agentName,agentTarget,agentKinds,type AgentKind,type AgentTarget} from './agent-observation';
import {integer,object,ProtocolError,uuid,type UUID} from './protocol';
export interface StartReceipt {operation_id:UUID; target:AgentTarget; engine:AgentKind; interrupt:Stage; command:Stage}
type Write = {outcome:'written'|'partial';bytes:number}|{outcome:'unwritten'|'unknown'};
interface Stage {expected_bytes:number|null;write:Write}
function stage(value:unknown,interrupt:boolean):Stage {
  const v=object(value,['expected_bytes','write']);
  const expected=v.expected_bytes===null?null:integer(v.expected_bytes,interrupt?1:3,interrupt?1:4015);
  const raw=v.write as Record<string,unknown>, outcome=raw?.outcome;
  if(outcome==='unwritten'||outcome==='unknown'){object(raw,['outcome']);return {expected_bytes:expected,write:{outcome}};}
  if(outcome!=='written'&&outcome!=='partial')throw new ProtocolError();
  object(raw,['outcome','bytes']); const bytes=integer(raw.bytes,1,4015);
  if(expected===null || (outcome==='written'?bytes!==expected:bytes>=expected))throw new ProtocolError();
  return {expected_bytes:expected,write:{outcome,bytes}};
}
export function startParams(target:AgentTarget,engine:string,name:string,args:readonly string[]=[]) {
  if(!agentKinds.includes(engine as AgentKind))throw new ProtocolError();
  return {...agentTarget(target),engine:engine as AgentKind,argv:[...args],name:agentName(name),name_wait_ms:30000};
}
export function startReceipt(value:unknown,target:AgentTarget,engine:AgentKind):StartReceipt {
  const v=object(value,['target','engine','interrupt','command','operation_id']), found=agentTarget(v.target), expected=agentTarget(target);
  if(JSON.stringify(found)!==JSON.stringify(expected)||v.engine!==engine)throw new ProtocolError();
  const operation_id=uuid(v.operation_id),interrupt=stage(v.interrupt,true),command=stage(v.command,false);
  if(Object.values(expected).includes(operation_id) || (interrupt.write.outcome!=='written' && command.write.outcome!=='unwritten'))throw new ProtocolError();
  return {target:found,engine,interrupt,command,operation_id};
}
export type NameStatus={status:'pending'}|{status:'bound';agent_id:UUID}|{status:'failed';error:string};
export function startNameStatus(value:unknown,target:AgentTarget,operation:UUID):NameStatus {
  const v=value as Record<string,unknown>,status=v?.status;
  if(status==='pending')object(value,['target','operation_id','status']);
  else if(status==='bound')object(value,['target','operation_id','status','agent_id']);
  else if(status==='failed')object(value,['target','operation_id','status','error']);
  else throw new ProtocolError();
  if(JSON.stringify(agentTarget(v.target))!==JSON.stringify(agentTarget(target))||uuid(v.operation_id)!==operation)throw new ProtocolError();
  if(status==='pending')return {status};
  if(status==='bound'){const agent_id=uuid(v.agent_id);if([...Object.values(target),operation].includes(agent_id))throw new ProtocolError();return {status,agent_id};}
  if(typeof v.error!=='string'||!['wrong_engine','run_changed','cancelled','expired'].includes(v.error))throw new ProtocolError();
  return {status:'failed',error:v.error};
}
