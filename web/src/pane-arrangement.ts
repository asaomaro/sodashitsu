import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';
import { equal, screen, type Screen } from './pane-transfer';

const fail = (): never => { throw new ProtocolError(); };
const digest = (v: unknown): number[] => {
  if (!Array.isArray(v) || v.length !== 32) return fail();
  return v.map(x => integer(x, 0, 255));
};
const bool = (v: unknown): boolean => typeof v === 'boolean' ? v : fail();
export interface Witness { edit_connection_id: UUID; screen: Screen; observed_digest: number[] }
export interface Peer { pane_id: UUID; label: string | null; running: boolean; visible: boolean }
export type Intent = {kind:'swap'|'replace';peer_id:UUID} | {kind:'move_edge';peer_id:UUID;edge:'left'|'right'|'up'|'down'};
export interface Plan {before:Witness;intent:Intent;split_id:UUID|null;after:Witness;plan_digest:number[]}
function witness(v:unknown):Witness {const o=object(v,['edit_connection_id','screen','observed_digest']);return {edit_connection_id:uuid(o.edit_connection_id),screen:screen(o.screen),observed_digest:digest(o.observed_digest)};}
function peer(v:unknown):Peer {const o=object(v,['pane_id','label','running','visible']);return {pane_id:uuid(o.pane_id),label:o.label===null?null:text(o.label,256),running:bool(o.running),visible:bool(o.visible)};}
function intent(v:unknown):Intent {
 const k=(v as Record<string,unknown>|null)?.kind;
 if(k==='swap'||k==='replace'){const o=object(v,['kind','peer_id']);return {kind:k,peer_id:uuid(o.peer_id)};}
 if(k==='move_edge'){const o=object(v,['kind','peer_id','edge']);if(!['left','right','up','down'].includes(String(o.edge)))return fail();return {kind:k,peer_id:uuid(o.peer_id),edge:o.edge as 'left'|'right'|'up'|'down'};}
 return fail();
}
function plan(v:unknown):Plan {const o=object(v,['before','intent','split_id','after','plan_digest']);return {before:witness(o.before),intent:intent(o.intent),split_id:o.split_id===null?null:uuid(o.split_id),after:witness(o.after),plan_digest:digest(o.plan_digest)};}
export function result(v:unknown):unknown {const o=object(v,['status','result']);if(o.status!=='ok')fail();return o.result;}
export function rejected(status:number,v:unknown):string|null {try {const o=object(v,['status','code']);if(o.status!=='rejected'||typeof o.code!=='string')return null;const codes:Record<string,number>={invalid_input:400,unauthorized:401,target_changed:409,busy:429};return codes[o.code]===status?o.code:null;}catch{return null;}}
export function begun(v:unknown, expected:Screen, connection:UUID, order:UUID[], zoom:UUID|null):{before:Witness;source:Peer;peers:Peer[]} {
 const o=object(v,['op','before','source','peers','boundary']);if(o.op!=='begun'||!Array.isArray(o.peers)||o.peers.length>63)fail();
 const before=witness(o.before), source=peer(o.source), peers=(o.peers as unknown[]).map(peer);
 if(o.boundary!==null){const b=object(o.boundary,['split_id','axis','ratio']);uuid(b.split_id);if(!['right','down'].includes(String(b.axis))||typeof b.ratio!=='number'||!Number.isFinite(b.ratio)||b.ratio<=0||b.ratio>=1)fail();}
 if(!equal(before.screen,expected)||before.edit_connection_id!==connection||source.pane_id!==expected.selected_pane_id||!source.visible||source.running!==(expected.input!==null)||!equal(peers.map(p=>p.pane_id),order.filter(id=>id!==source.pane_id))||new Set([source.pane_id,...peers.map(p=>p.pane_id)]).size!==order.length)fail();
 for(const p of [source,...peers]) if(p.visible!==(zoom===null||zoom===p.pane_id)||expected.visible_runs.some(r=>r.pane_id===p.pane_id)!==(p.visible&&p.running))fail();
 if(expected.visible_runs.some(r=>![source,...peers].some(p=>p.pane_id===r.pane_id)))fail();
 return {before,source,peers};
}
export function prepared(v:unknown, before:Witness, wanted:Intent, peers:Peer[]):Plan {
 const o=object(v,['op','plan']);if(o.op!=='prepared')fail();const p=plan(o.plan), a=p.after.screen, b=before.screen;
 if(!equal(p.before,before)||!equal(p.intent,wanted)||p.after.edit_connection_id!==before.edit_connection_id||a.workspace_id!==b.workspace_id||a.tab_id!==b.tab_id||a.selected_pane_id!==b.selected_pane_id||equal(a.layout_digest,b.layout_digest)||!equal(a.input,b.input)||!equal(a.saved_focus,{workspace_id:b.workspace_id,tab_id:b.tab_id,pane_id:b.selected_pane_id})||(wanted.kind==='move_edge')!==(p.split_id!==null)||wanted.peer_id===b.selected_pane_id)fail();
 if(wanted.kind==='replace'){if(a.visible_runs.some(r=>r.pane_id===wanted.peer_id)||b.visible_runs.filter(r=>r.pane_id!==wanted.peer_id).some(r=>!a.visible_runs.some(x=>equal(x,r)))||a.visible_runs.some(r=>!b.visible_runs.some(x=>equal(x,r))&&!peers.some(p=>p.pane_id===r.pane_id&&p.pane_id!==wanted.peer_id&&p.running&&!p.visible)))fail();}
 else if(!equal(a.visible_runs,b.visible_runs))fail();
 return p;
}
export function applied(v:unknown,p:Plan):void {const o=object(v,['op','after']);if(o.op!=='applied'||!equal(witness(o.after),p.after))fail();}
export function verified(v:unknown):void {const o=object(v,['op']);if(o.op!=='verified')fail();}
