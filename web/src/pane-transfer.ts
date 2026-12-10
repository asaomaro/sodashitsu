import { integer, object, ProtocolError, text, uuid, type UUID, type Document } from './protocol';

const fail = (): never => { throw new ProtocolError(); };
const list = (v: unknown, max: number): unknown[] => Array.isArray(v) && v.length <= max ? v : fail();
const nullable = <T>(v: unknown, f: (v: unknown) => T): T | null => v === null ? null : f(v);
const bool = (v: unknown): boolean => typeof v === 'boolean' ? v : fail();
const digest = (v: unknown): number[] => { const a = list(v, 32); if (a.length !== 32) fail(); return a.map(x => integer(x, 0, 255)); };
export function equal(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((v, i) => equal(v, b[i]));
  if (!a || !b || typeof a !== 'object' || typeof b !== 'object' || Array.isArray(a) || Array.isArray(b)) return false;
  const x = a as Record<string, unknown>, y = b as Record<string, unknown>;
  return Object.keys(x).length === Object.keys(y).length && Object.keys(x).every(k => Object.hasOwn(y, k) && equal(x[k], y[k]));
}
export interface Run { pane_id: UUID; run_id: UUID }
export interface Screen { workspace_id: UUID; tab_id: UUID; selected_pane_id: UUID; layout_digest: number[]; visible_runs: Run[]; input: Run | null; saved_focus: { workspace_id: UUID; tab_id: UUID; pane_id: UUID } | null }
export interface Source { screen: Screen; edit_connection_id: UUID; digest: number[] }
export type Destination = {kind:'existing';workspace_id:UUID;tab_id:UUID} | {kind:'new_tab';workspace_id:UUID};
export interface Choice { destination: Destination; tab_label: string | null; anchor_id: UUID | null; disabled: string | null; digest: number[] }
export interface Target { workspace_id: UUID; label: string; choices: Choice[] }
export interface After { kind:'after'; screen: Screen; edit_connection_id: UUID; previous_workspace_id: UUID; previous_tab_id: UUID; digest:number[] }
export interface Plan { source:Source; destination:Destination; choice_digest:number[]; scope_digest:number[]; reserved_id:UUID; closes_tab:boolean; closes_workspace:boolean; after:After; digest:number[] }
const reasons = ['invalid_input','unauthorized','target_changed','busy','protected','different_worktree','worktree_unavailable','limit'];
function reason(v: unknown): string { return typeof v === 'string' && reasons.includes(v) ? v : fail(); }
function run(v: unknown): Run { const o = object(v, ['pane_id','run_id']); return {pane_id:uuid(o.pane_id),run_id:uuid(o.run_id)}; }
export function screen(v: unknown): Screen {
  const o = object(v,['workspace_id','tab_id','selected_pane_id','layout_digest','visible_runs','input','saved_focus']);
  const runs = list(o.visible_runs,64).map(run), selected = uuid(o.selected_pane_id);
  if (new Set(runs.map(x=>x.run_id)).size !== runs.length || runs.some((x,i)=>i>0 && runs[i-1]!.pane_id >= x.pane_id)) fail();
  const input = nullable(o.input,run);
  if (!equal(input,runs.find(x=>x.pane_id===selected) ?? null)) fail();
  const focus = nullable(o.saved_focus, v => {const f=object(v,['workspace_id','tab_id','pane_id']);return {workspace_id:uuid(f.workspace_id),tab_id:uuid(f.tab_id),pane_id:uuid(f.pane_id)};});
  return {workspace_id:uuid(o.workspace_id),tab_id:uuid(o.tab_id),selected_pane_id:selected,layout_digest:digest(o.layout_digest),visible_runs:runs,input,saved_focus:focus};
}
function source(v:unknown):Source {const o=object(v,['screen','edit_connection_id','digest']);return {screen:screen(o.screen),edit_connection_id:uuid(o.edit_connection_id),digest:digest(o.digest)};}
function destination(v:unknown):Destination {
  const kind=(v as Record<string,unknown> | null)?.kind;
  if(kind==='existing'){const o=object(v,['kind','workspace_id','tab_id']);return {kind,workspace_id:uuid(o.workspace_id),tab_id:uuid(o.tab_id)};}
  if(kind==='new_tab'){const o=object(v,['kind','workspace_id']);return {kind,workspace_id:uuid(o.workspace_id)};} return fail();
}
function after(v:unknown):After {const o=object(v,['kind','screen','edit_connection_id','previous_workspace_id','previous_tab_id','digest']);if(o.kind!=='after')fail();return {kind:'after',screen:screen(o.screen),edit_connection_id:uuid(o.edit_connection_id),previous_workspace_id:uuid(o.previous_workspace_id),previous_tab_id:uuid(o.previous_tab_id),digest:digest(o.digest)};}
function plan(v:unknown):Plan {const o=object(v,['source','destination','choice_digest','scope_digest','reserved_id','closes_tab','closes_workspace','after','digest']);return {source:source(o.source),destination:destination(o.destination),choice_digest:digest(o.choice_digest),scope_digest:digest(o.scope_digest),reserved_id:uuid(o.reserved_id),closes_tab:bool(o.closes_tab),closes_workspace:bool(o.closes_workspace),after:after(o.after),digest:digest(o.digest)};}
type CaptureStructure = {workspace_id:UUID;tab_id:UUID;selected_pane_id:UUID;layout:unknown;zoomed_pane_id:UUID|null;terminal_ids:UUID[];saved_focus:Screen['saved_focus']};
/** Validate a close observation without granting the terminal resize authority used by movement. */
export function captureClose(v:unknown, expected:CaptureStructure): Screen {
  const o=object(v,['screen','layout','zoomed_pane_id','terminal_ids']); const s=screen(o.screen);
  const ids=list(o.terminal_ids,64).map(uuid); if(ids.some((x,i)=>i>0 && ids[i-1]!>=x)) fail();
  if(!equal(o.layout,expected.layout)||!equal(o.zoomed_pane_id,expected.zoomed_pane_id)||!equal(ids,expected.terminal_ids)||
      s.workspace_id!==expected.workspace_id||s.tab_id!==expected.tab_id||s.selected_pane_id!==expected.selected_pane_id||
      !equal(s.saved_focus,expected.saved_focus)) fail();
  const visible = expected.zoomed_pane_id === null ? ids : ids.filter(id => id === expected.zoomed_pane_id);
  if (!visible.includes(s.selected_pane_id) || s.visible_runs.some(run => !visible.includes(run.pane_id))) fail();
  return s;
}
export function capture(v:unknown, expected:CaptureStructure & {visible_runs:Run[];input:Run|null}): Screen {
  const s = captureClose(v, expected);
  if (!equal(s.visible_runs,expected.visible_runs)||!equal(s.input,expected.input)) fail();
  return s;
}

export function begun(v:unknown, expected:Screen, connection:UUID, document:Document):{source:Source;source_label:string;targets:Target[]} {
  const o=object(v,['op','source','source_label','targets']);if(o.op!=='begun')fail();const s=source(o.source);if(!equal(s.screen,expected)||s.edit_connection_id!==connection)fail();
  const targets=list(o.targets,64).map(row=>{const w=object(row,['workspace_id','label','choices']);const wid=uuid(w.workspace_id); const choices=list(w.choices,65).map(row=>{const c=object(row,['destination','tab_label','anchor_id','disabled','digest']);const d=destination(c.destination);const label=nullable(c.tab_label,v=>text(v,256)),anchor=nullable(c.anchor_id,uuid); if(d.workspace_id!==wid || d.kind==='existing' && (d.tab_id===expected.tab_id || label===null || anchor===null) || d.kind==='new_tab' && (label!==null||anchor!==null))fail();return {destination:d,tab_label:label,anchor_id:anchor,disabled:nullable(c.disabled,reason),digest:digest(c.digest)};});
    if(new Set(choices.map(c=>JSON.stringify(c.destination))).size!==choices.length || choices.filter(c=>c.destination.kind==='new_tab').length!==1)fail(); return {workspace_id:wid,label:text(w.label,256),choices};});
  if(!equal(targets.map(w=>w.workspace_id),document.snapshot.workspaces.map(w=>w.id)))fail();
  for(const target of targets){const workspace=document.snapshot.workspaces.find(w=>w.id===target.workspace_id) ?? fail();const tabs=workspace.tabs.filter(t=>t.id!==expected.tab_id);const choices=target.choices;if(choices.length!==tabs.length+1 || choices.at(-1)?.destination.kind!=='new_tab')fail();for(let i=0;i<tabs.length;i++){const c=choices[i]!,t=tabs[i]!;if(c.destination.kind!=='existing'||c.destination.tab_id!==t.id||c.anchor_id!==t.focused_pane_id)fail();}}
  return {source:s,source_label:text(o.source_label,256),targets};
}
export function prepared(v:unknown, s:Source, c:Choice, document:Document):Plan {
 const o=object(v,['op','plan']);if(o.op!=='prepared')fail();const p=plan(o.plan), a=p.after, old=s.screen, target=c.destination;
 const workspace=document.snapshot.workspaces.find(w=>w.id===old.workspace_id) ?? fail(), tab=workspace.tabs.find(t=>t.id===old.tab_id) ?? fail();
 if(p.closes_tab!==(tab.panes.length===1)||p.closes_workspace!==(tab.panes.length===1&&workspace.tabs.length===1&&old.workspace_id!==target.workspace_id))fail();
 if(!equal(p.source,s)||!equal(p.destination,target)||!equal(p.choice_digest,c.digest)||a.edit_connection_id!==s.edit_connection_id||a.previous_workspace_id!==old.workspace_id||a.previous_tab_id!==old.tab_id||a.screen.workspace_id!==target.workspace_id||a.screen.tab_id!==(target.kind==='existing'?target.tab_id:p.reserved_id)||a.screen.selected_pane_id!==old.selected_pane_id||!equal(a.screen.input,old.input)||p.reserved_id===old.tab_id||document.snapshot.workspaces.some(w=>w.id===p.reserved_id||w.tabs.some(t=>t.id===p.reserved_id||t.panes.some(pane=>pane.id===p.reserved_id))))fail();return p;
}
export function applied(v:unknown,p:Plan):void {const o=object(v,['op','after']);if(o.op!=='applied'||!equal(after(o.after),p.after))fail();}
export function verified(v:unknown):void {const o=object(v,['op']);if(o.op!=='verified')fail();}
export function result(v:unknown):unknown {const o=object(v,['status','result']);if(o.status!=='ok')fail();return o.result;}
export function rejected(status:number, raw:unknown):string | null {try {const o=object(raw,['status','code']);if(o.status!=='rejected')return null;const code=reason(o.code);return ({invalid_input:400,unauthorized:401,busy:429,target_changed:409,protected:409,different_worktree:409,worktree_unavailable:409,limit:409} as Record<string,number>)[code]===status?code:null;} catch{return null;}}
