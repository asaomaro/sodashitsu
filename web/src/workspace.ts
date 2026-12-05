import { object, ProtocolError, uuid, type UUID } from './protocol';
/** Current Rust structure intents; no whole-session replacement or legacy aliases. */
export type WorkspaceEdit =
  | { op:'add_tab'; workspace_id:UUID; cwd:string; shell:string }
  | { op:'split_pane'; pane_id:UUID; direction:'right'|'down'; ratio:number; cwd:string; shell:string }
  | { op:'close_pane'; pane_id:UUID }
  | { op:'close_tab'; tab_id:UUID; expected_pane_ids:readonly UUID[]|null }
  | { op:'focus_pane'; pane_id:UUID }
  | { op:'rename_pane'; pane_id:UUID; label:string|null }
  | { op:'rename_tab'; tab_id:UUID; label:string }
  | { op:'move_tab'; tab_id:UUID; before_id:UUID|null }
  | { op:'resize_split'; split_id:UUID; ratio:number }
  | { op:'zoom_pane'; pane_id:UUID; enabled:boolean };
export type WorkspaceOutcome =
  | { tab_id:UUID; pane_id:UUID }
  | { pane_id:UUID; split_id:UUID }
  | { closed:true }
  | { updated:true };
export function workspaceOutcome(edit:WorkspaceEdit, value:unknown):WorkspaceOutcome {
  if(edit.op==='add_tab') {
    const v=object(value,['tab_id','pane_id']),tab_id=uuid(v.tab_id),pane_id=uuid(v.pane_id);
    if(tab_id===pane_id||tab_id===edit.workspace_id||pane_id===edit.workspace_id)throw new ProtocolError();
    return {tab_id,pane_id};
  }
  if(edit.op==='split_pane') {
    const v=object(value,['pane_id','split_id']),pane_id=uuid(v.pane_id),split_id=uuid(v.split_id);
    if(pane_id===split_id||pane_id===edit.pane_id||split_id===edit.pane_id)throw new ProtocolError();
    return {pane_id,split_id};
  }
  if(edit.op==='close_pane'||edit.op==='close_tab') {
    if(object(value,['closed']).closed!==true)throw new ProtocolError();
    return {closed:true};
  }
  if(object(value,['updated']).updated!==true)throw new ProtocolError();
  return {updated:true};
}
