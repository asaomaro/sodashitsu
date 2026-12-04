import { agentKinds, agentName, type AgentKind } from './agent-observation';
import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';

export type PaneKind = 'shell' | AgentKind;
export interface PaneOptions { boot_id: UUID; operation_id: UUID; anchor_pane_id: UUID; target_stamp: string; engines: AgentKind[] }
export interface PaneAdd extends Omit<PaneOptions, 'engines'> { workspace_id: UUID; tab_id: UUID; name: string; kind: PaneKind; agent_name: string | null; supervisor: UUID | null }
export type PanePhase = 'creating' | 'starting' | 'supervising' | 'ready' | 'start_failed' | 'supervision_failed' | 'rejected' | 'unknown';
export type NameResult = {status:'pending';name:string|null} | {status:'bound';name:string;agent_id:UUID} | {status:'failed';name:string|null;reason:string};
export interface PaneReceipt { boot_id:UUID; operation_id:UUID; attempt:number; phase:PanePhase; location:{workspace_id:UUID;tab_id:UUID;pane_id:UUID;run_id:UUID|null}|null; reason:string|null; name_result:NameResult|null }
const fail = (): never => { throw new ProtocolError(); };
const phases: readonly PanePhase[] = ['creating','starting','supervising','ready','start_failed','supervision_failed','rejected','unknown'];
const reasons = ['deadline','unauthorized','changed','capacity','start_failed','save_failed','outcome_unknown','name_conflict','internal'] as const;
const nameReasons = ['name_conflict','capacity','deadline','unauthorized','start_failed','start_unconfirmed','run_changed','wrong_engine','unobserved','internal'] as const;
function choice<T extends string>(v:unknown, choices:readonly T[]):T { return typeof v === 'string' && choices.includes(v as T) ? v as T : fail(); }
function stamp(v:unknown):string { const s=text(v,64); return /^[0-9a-f]{64}$/.test(s) ? s : fail(); }
export function paneOptions(value:unknown):PaneOptions {
  const o=object(value,['boot_id','operation_id','anchor_pane_id','target_stamp','engines']);
  if (!Array.isArray(o.engines) || o.engines.length > agentKinds.length) fail();
  const engines=(o.engines as unknown[]).map(v=>choice(v,agentKinds));
  if (new Set(engines).size !== engines.length) fail();
  return {boot_id:uuid(o.boot_id),operation_id:uuid(o.operation_id),anchor_pane_id:uuid(o.anchor_pane_id),target_stamp:stamp(o.target_stamp),engines};
}
export function paneAdd(value:PaneAdd):PaneAdd {
  const o=object(value,['boot_id','operation_id','workspace_id','tab_id','anchor_pane_id','target_stamp','name','kind','agent_name','supervisor']);
  const name=text(o.name,1024), kind=choice(o.kind,['shell',...agentKinds] as const);
  if (!name || /\p{Cc}/u.test(name)) fail();
  const agent_name=o.agent_name===null?null:agentName(o.agent_name);
  if (kind==='shell' && agent_name!==null) fail();
  return {boot_id:uuid(o.boot_id),operation_id:uuid(o.operation_id),workspace_id:uuid(o.workspace_id),tab_id:uuid(o.tab_id),anchor_pane_id:uuid(o.anchor_pane_id),target_stamp:stamp(o.target_stamp),name,kind,agent_name,supervisor:o.supervisor===null?null:uuid(o.supervisor)};
}
export function paneReceipt(value:unknown, request:PaneAdd):PaneReceipt {
  const o=object(value,['boot_id','operation_id','attempt','phase','location','reason','name_result']);
  const phase=choice(o.phase,phases), reason=o.reason===null?null:choice(o.reason,reasons);
  const location=o.location===null?null:(()=>{const l=object(o.location,['workspace_id','tab_id','pane_id','run_id']);return {workspace_id:uuid(l.workspace_id),tab_id:uuid(l.tab_id),pane_id:uuid(l.pane_id),run_id:l.run_id===null?null:uuid(l.run_id)};})();
  let name_result:NameResult|null=null;
  if (o.name_result!==null) {
    const status=(o.name_result as {status?:unknown})?.status;
    if (status==='pending') {const n=object(o.name_result,['status','name']);name_result={status,name:n.name===null?null:agentName(n.name)};}
    else if (status==='bound') {const n=object(o.name_result,['status','name','agent_id']);name_result={status,name:agentName(n.name),agent_id:uuid(n.agent_id)};}
    else if (status==='failed') {const n=object(o.name_result,['status','name','reason']);name_result={status,name:n.name===null?null:agentName(n.name),reason:choice(n.reason,nameReasons)};}
    else fail();
  }
  const run=!!location?.run_id;
  if ((phase==='creating' && (location!==null || reason!==null)) || (phase==='starting' && (!location || run || reason!==null)) ||
      ((phase==='supervising'||phase==='ready') && (!run||reason!==null)) || (phase==='start_failed' && (!location||run||reason===null)) ||
      (phase==='supervision_failed' && (!run||reason===null)) || (phase==='rejected' && (location!==null||reason===null)) ||
      (phase==='unknown' && reason!=='outcome_unknown')) fail();
  if (name_result && ((name_result.status==='bound'&&!run) || ((phase==='creating'||phase==='starting')&&name_result.status!=='pending') ||
      ((phase==='rejected'||phase==='start_failed'||phase==='unknown'&&!run)&&name_result.status!=='failed'))) fail();
  const conflict=name_result?.status==='failed'&&name_result.reason==='name_conflict';
  if ((reason==='name_conflict')!==conflict || (conflict && phase!=='rejected'&&phase!=='start_failed')) fail();
  const boot_id=uuid(o.boot_id), operation_id=uuid(o.operation_id), attempt=integer(o.attempt,1,65535);
  if (boot_id!==request.boot_id||operation_id!==request.operation_id || (location && (location.workspace_id!==request.workspace_id||location.tab_id!==request.tab_id)) || (request.kind==='shell')!==(name_result===null)) fail();
  if (name_result?.name) {
    const n=name_result.name;
    if (request.agent_name!==null ? n!==request.agent_name : !new RegExp(`^${request.kind}-[1-9][0-9]*$`).test(n)) fail();
  }
  return {boot_id,operation_id,attempt,phase,location,reason,name_result};
}
export function paneSettled(r:PaneReceipt):boolean { return ['ready','start_failed','supervision_failed','rejected','unknown'].includes(r.phase) && r.name_result?.status!=='pending'; }

const reasonLabels:Record<string,string>={
  deadline:'期限内に完了しませんでした',unauthorized:'権限を確認できませんでした',changed:'対象が変更されました',capacity:'上限に達しました',
  start_failed:'起動に失敗しました',save_failed:'保存に失敗しました',outcome_unknown:'結果を確認できません',name_conflict:'担当名が既に使われています',
  internal:'内部エラー',start_unconfirmed:'起動を確認できません',run_changed:'実行が変わりました',wrong_engine:'別の種類が観測されました',unobserved:'担当を観測できませんでした',
};
export function paneResultLabels(r:PaneReceipt, supervisor:UUID|null):{creation:string;start:string;supervision:string|null;name:string|null;reason:string|null} {
  const installed=!!r.location?.run_id;
  const creation=r.location?'保存済み':r.phase==='rejected'?'作成されませんでした':r.phase==='unknown'?'確認できません':'作成中';
  const start=installed?'OS 起動済み':r.phase==='start_failed'?'起動に失敗しました':r.phase==='rejected'?'起動していません':r.phase==='unknown'?'起動を確認できません':'起動待ち';
  let supervision:string|null=null;
  if(supervisor) supervision=r.phase==='ready'?'設定済み':r.phase==='supervision_failed'?'設定に失敗しました':r.phase==='unknown'?'設定を確認できません':r.phase==='rejected'||r.phase==='start_failed'?'設定していません':'設定待ち';
  let name:string|null=null;
  const result=r.name_result;
  if(result?.status==='pending') name=result.name?`確認中（${result.name}）`:'確認中';
  if(result?.status==='bound') name=`確定: ${result.name}`;
  if(result?.status==='failed') name=`確定できず${result.name?`（${result.name}）`:''}: ${reasonLabels[result.reason] ?? '確認できません'}`;
  return {creation,start,supervision,name,reason:r.reason ? reasonLabels[r.reason] ?? '確認できません' : null};
}
