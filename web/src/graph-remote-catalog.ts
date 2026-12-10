import {object,ProtocolError,text,uuid,integer,type UUID} from './protocol';
import {agentKinds,agentName,type AgentKind,type AgentState} from './agent-observation';
export interface GraphRemoteAgent {run_id:UUID;id:UUID;kind:AgentKind;state:AgentState;completed:number;remaining_ms:number;display:null|{since_ms:number;completion_seq:number;seen_seq:number;name?:string};deadline?:number}
export interface GraphRemotePane {workspace_id:UUID;tab_id:UUID;pane_id:UUID;label:string;workspace_label:string;tab_label:string;agent:GraphRemoteAgent|null}
export interface GraphRemoteMachine {machine_id:UUID;label:string;available:boolean;truncated:boolean;panes:GraphRemotePane[]}
export interface GraphRemoteCatalog {machines:GraphRemoteMachine[]}
function agent(value:unknown):GraphRemoteAgent|null {
 if(value===null)return null;
 const a=object(value,['run_id','id','kind','state','completed','remaining_ms','display']);
 if(!agentKinds.includes(a.kind as AgentKind)||!['idle','working','blocked','unknown'].includes(a.state as string))throw new ProtocolError();
 let display:GraphRemoteAgent['display']=null;
 if(a.display!==null){
  const hasName=!!a.display&&typeof a.display==='object'&&Object.hasOwn(a.display,'name');
  const d=object(a.display,hasName?['since_ms','completion_seq','seen_seq','name']:['since_ms','completion_seq','seen_seq']);
  const completion_seq=integer(d.completion_seq,0,Number.MAX_SAFE_INTEGER),seen_seq=integer(d.seen_seq,0,Number.MAX_SAFE_INTEGER);
  if(seen_seq>completion_seq)throw new ProtocolError();
  display={since_ms:integer(d.since_ms,0,Number.MAX_SAFE_INTEGER),completion_seq,seen_seq,...(hasName?{name:agentName(d.name)}:{})};
 }
 return {run_id:uuid(a.run_id),id:uuid(a.id),kind:a.kind as AgentKind,state:a.state as AgentState,completed:integer(a.completed,0,Number.MAX_SAFE_INTEGER),remaining_ms:integer(a.remaining_ms,1,5000),display};
}
export function graphRemoteCatalog(value:unknown):GraphRemoteCatalog {
 const root=object(value,['machines']);if(!Array.isArray(root.machines)||root.machines.length>64)throw new ProtocolError();
 const ids=new Set<string>();let total=0;
 const machines=root.machines.map(raw=>{
  const m=object(raw,['machine_id','label','available','truncated','panes']);const machine_id=uuid(m.machine_id);
  if(ids.has(machine_id)||typeof m.available!=='boolean'||typeof m.truncated!=='boolean'||!Array.isArray(m.panes)||m.panes.length>4096||(!m.available&&(m.panes.length||m.truncated)))throw new ProtocolError();ids.add(machine_id);
  const panesSeen=new Set<string>();const panes=m.panes.map(raw=>{const p=object(raw,['workspace_id','tab_id','pane_id','label','workspace_label','tab_label','agent']);const pane_id=uuid(p.pane_id);if(panesSeen.has(pane_id)||++total>8192)throw new ProtocolError();panesSeen.add(pane_id);return {workspace_id:uuid(p.workspace_id),tab_id:uuid(p.tab_id),pane_id,label:text(p.label,1024),workspace_label:text(p.workspace_label,512),tab_label:text(p.tab_label,512),agent:agent(p.agent)};});
  return {machine_id,label:text(m.label,1024),available:m.available,truncated:m.truncated,panes};
 });return {machines};
}

export interface GraphRemoteObservation {machine_id:UUID;workspace_id:UUID;tab_id:UUID;pane_id:UUID;agent:GraphRemoteAgent}
export function graphRemoteObservations(value:unknown):GraphRemoteObservation[] {
 const root=object(value,['observations']);if(!Array.isArray(root.observations)||root.observations.length>64)throw new ProtocolError();
 const seen=new Set<string>();return root.observations.map(raw=>{
  const row=object(raw,['machine_id','workspace_id','tab_id','pane_id','agent']);const machine_id=uuid(row.machine_id),pane_id=uuid(row.pane_id),key=`${machine_id}:${pane_id}`;
  if(seen.has(key))throw new ProtocolError();seen.add(key);const observed=agent(row.agent);if(!observed)throw new ProtocolError();
  return {machine_id,workspace_id:uuid(row.workspace_id),tab_id:uuid(row.tab_id),pane_id,agent:observed};
 });
}
