import type { NativeApps } from './native-apps';
import type { ClosePreparation } from '@sodashitsu/client-core';
import { Client, OperationError } from '../src/client';
import { integer, object, ProtocolError, text, uuid } from '../src/protocol';
import { captureClose, equal, type Run, type Screen } from '../src/pane-transfer';
import { closeTarget } from './native-close-target';

type Kind = ClosePreparation['kind'];
type Focus = { workspace_id: string; tab_id: string; pane_id: string; layout_digest: number[]; runs: Run[] };
type Origins = { tab: { kind: 'none' }; workspace: { kind: 'none' } };
type Plan = { impact: 'pane' | 'tab' | 'workspace' | 'last_workspace'; after: unknown };
type RecordValue = { public: ClosePreparation; connection: ReturnType<Client['transferConnection']>; current: () => boolean;
  focus: Focus; expectedIds: string[]; origins: Origins; digest?: number[]; close?: Plan; sent: boolean;
  linked?: { ids: string[]; digest: number[]; wasFocused: boolean; focus: {workspace_id:string;tab_id:string;pane_id:string}|null } };
const digest = (value: unknown): number[] => {
  if (!Array.isArray(value) || value.length !== 32) throw new ProtocolError();
  return value.map(n => integer(n, 0, 255));
};
function focusValue(value: unknown): { workspace_id: string; tab_id: string; pane_id: string } {
  const o = object(value, ['workspace_id', 'tab_id', 'pane_id']);
  return { workspace_id: uuid(o.workspace_id), tab_id: uuid(o.tab_id), pane_id: uuid(o.pane_id) };
}
function witness(value: unknown, focus: Focus): Record<string, unknown> {
  const o = object(value, ['source', 'destination', 'global_focus', 'workspace_count', 'observed_scope_ids', 'observed_digest']);
  if (!equal(focusValue(o.source), { workspace_id: focus.workspace_id, tab_id: focus.tab_id, pane_id: focus.pane_id })) throw new ProtocolError();
  if (o.global_focus !== null) focusValue(o.global_focus);
  integer(o.workspace_count, 0, 8192); digest(o.observed_digest);
  if (!Array.isArray(o.observed_scope_ids) || !o.observed_scope_ids.length || o.observed_scope_ids.length > 2) throw new ProtocolError();
  const scope = o.observed_scope_ids.map(uuid);
  if (new Set(scope).size !== scope.length || !scope.includes(focus.workspace_id)) throw new ProtocolError();
  if (o.destination !== null) {
    const d = object(o.destination, ['workspace_id', 'tab_id', 'layout_digest', 'runs', 'selected_pane_id']);
    uuid(d.workspace_id); uuid(d.tab_id); uuid(d.selected_pane_id); digest(d.layout_digest);
    if (!scope.includes(d.workspace_id as string) || !Array.isArray(d.runs) || d.runs.length > 64) throw new ProtocolError();
    const seen = new Set<string>();
    for (const run of d.runs) { const r = object(run, ['pane_id', 'run_id']); const id = uuid(r.pane_id); uuid(r.run_id); if (seen.has(id)) throw new ProtocolError(); seen.add(id); }
    if (d.runs.length && !seen.has(d.selected_pane_id as string)) throw new ProtocolError();
  }
  return o;
}

/** Close preparation is anchored to the requested target and the unchanged view. */
export class NativeManagement {
  private records = new WeakMap<object, RecordValue>();
  private appRecords=new WeakMap<object,{public:ClosePreparation;current:()=>boolean;workspace:string;tab:string;pane:string|null;sourceRevision:number;sent:boolean}>();
  constructor(private readonly client: Client, private readonly selection: () => { workspaceId: string | null; tabId: string | null; paneId: string | null }, private readonly revision: () => number = () => 0, private readonly apps?:NativeApps) {}

  async prepare(kind: Kind, id: string): Promise<ClosePreparation> {
    const connection = this.client.transferConnection(), currentDocument = this.client.state, revision = this.revision();
    if (!currentDocument) throw new OperationError('target_changed');
    const document = structuredClone(currentDocument);
    const selection = { ...this.selection() };
    const candidateWorkspace=document.snapshot.workspaces.find(w=>w.tabs.some(t=>kind==='tab'?t.id===id:kind==='pane'&&t.panes.some(p=>p.id===id)));
    const candidateTab=candidateWorkspace?.tabs.find(t=>kind==='tab'?t.id===id:kind==='pane'&&t.panes.some(p=>p.id===id));
    const candidatePane=kind==='pane'?candidateTab?.panes.find(p=>p.id===id):undefined;
    const protectedTarget=candidateTab && (kind==='tab' ? candidateTab.views.length>0 || candidateTab.panes.some(p=>p.content.kind==='app') :
      candidatePane && (candidatePane.content.kind==='app'||candidateTab.views.some(v=>v.pane_id===candidatePane.id)||
        !!candidateTab.app_perspective && candidatePane.content.kind==='terminal' && candidateTab.panes.filter(p=>p.content.kind==='terminal').length===1));
    if(protectedTarget && !this.apps)throw new OperationError('unavailable');
    if(protectedTarget && candidateWorkspace && candidateTab && this.apps){
      const current=()=>connection.current() && this.revision()===revision && equal(this.selection(),selection) && equal(this.client.state,document);
      const catalog=await this.apps.requireCatalog(candidateWorkspace.id,current);
      if(!current())throw new OperationError('target_changed');
      const token={},prepared:ClosePreparation={kind,id,impact:kind==='tab'?'このタブとアプリ':'このペインと関連するアプリ',token};
      this.appRecords.set(token,{public:prepared,current,workspace:candidateWorkspace.id,tab:candidateTab.id,pane:candidatePane?.id??null,sourceRevision:catalog.source_revision,sent:false});
      return prepared;
    }
    const target = closeTarget(document, kind, id);
    const current = () => connection.current() && this.revision() === revision &&
      equal(this.selection(), selection) && equal(this.client.state, document);
    const observe = async (selected: string): Promise<Screen> => {
      const raw = await this.client.transferHttp('screen', { workspace_id: target.workspace.id, tab_id: target.tab.id,
        selected_pane_id: selected }, connection, current);
      return captureClose(raw, { workspace_id: target.workspace.id, tab_id: target.tab.id, selected_pane_id: selected,
        layout: target.tab.layout, zoomed_pane_id: target.tab.zoomed_pane_id, terminal_ids: target.terminalIds,
        saved_focus: document.snapshot.focus });
    };
    let screen = await observe(target.selected);
    if (kind === 'pane') {
      if (screen.visible_runs.length ? !screen.input : target.selected !== target.preferred) throw new OperationError('close_pane_unavailable');
    } else if (screen.visible_runs.length && !screen.input) {
      screen = await observe(screen.visible_runs[0]!.pane_id);
      if (!screen.input) throw new OperationError('target_changed');
    } else if (!screen.visible_runs.length && target.selected !== target.preferred) {
      throw new OperationError('target_changed');
    }
    const focus: Focus = { workspace_id: screen.workspace_id, tab_id: screen.tab_id, pane_id: screen.selected_pane_id,
      layout_digest: screen.layout_digest, runs: screen.visible_runs };
    const { workspace, tab } = target;
    const initial = { document };
    const expectedIds = tab.panes.map(p => p.id).sort();
    // No observed return history: let the domain choose its ordinary fallback.
    const origins: Origins = { tab: { kind: 'none' }, workspace: { kind: 'none' } };
    let close: Plan | undefined, digestValue: number[] | undefined;
    let linked: RecordValue['linked'];
    let linkedUnavailable = false;
    let impact = `タブ内 ${tab.panes.length} pane`;
    if (kind === 'pane') {
      const result = object(await this.client.managementHttp('pane', { focus, action: { op: 'inspect', intent: 'close', origins } }, connection, current),
        ['op', 'target', 'label', 'digest', 'before', 'close']);
      if (result.op !== 'context' || !equal(focusValue(result.target), { workspace_id: focus.workspace_id, tab_id: focus.tab_id, pane_id: focus.pane_id })) throw new ProtocolError();
      if (result.label !== null) text(result.label, 4096);
      const before = witness(result.before, focus), d = before.destination as Record<string, unknown> | null;
      if (!d || d.workspace_id !== focus.workspace_id || d.tab_id !== focus.tab_id || d.selected_pane_id !== focus.pane_id ||
          !equal(d.layout_digest, focus.layout_digest) || !equal(d.runs, focus.runs)) throw new ProtocolError();
      const c = object(result.close, ['impact', 'after']);
      const expectedImpact = tab.panes.length > 1 ? 'pane' : workspace.tabs.length > 1 ? 'tab' : initial.document.snapshot.workspaces.length > 1 ? 'workspace' : 'last_workspace';
      if (c.impact !== expectedImpact) throw new ProtocolError();
      const after = witness(c.after, focus);
      if (!equal(before.observed_scope_ids, after.observed_scope_ids)) throw new ProtocolError();
      const destination = after.destination as Record<string, unknown> | null;
      if (expectedImpact === 'last_workspace' ? after.workspace_count !== 0 || destination !== null :
          after.workspace_count === 0 || destination !== null && (
            expectedImpact === 'pane' ? destination.tab_id !== focus.tab_id :
            expectedImpact === 'tab' ? destination.workspace_id !== focus.workspace_id || destination.tab_id === focus.tab_id :
            destination.workspace_id === focus.workspace_id)) throw new ProtocolError();
      close = { impact: expectedImpact, after: c.after }; digestValue = digest(result.digest);
      impact = ({ pane: 'この pane', tab: 'この pane とタブ', workspace: 'この pane と workspace', last_workspace: '最後の workspace' })[expectedImpact];
    } else if (kind === 'workspace') {
      const result = object(await this.client.managementHttp('workspace', { focus, action: { op: 'inspect' } }, connection, current),
        ['op', 'label', 'cwd', 'shell', 'tab_count', 'pane_count', 'last_workspace', 'digest']);
      if (result.op !== 'context' || result.label !== workspace.label || result.tab_count !== workspace.tabs.length ||
          result.pane_count !== workspace.tabs.reduce((sum, t) => sum + t.panes.length, 0) ||
          result.last_workspace !== (initial.document.snapshot.workspaces.length === 1)) throw new ProtocolError();
      if (result.cwd !== null) text(result.cwd, 4096); if (result.shell !== null) text(result.shell, 4096);
      digestValue = digest(result.digest); impact = `${workspace.tabs.length} タブ・${result.pane_count} pane`;
      try {
        const result = object(await this.client.managementHttp('workspace', { focus, action: { op: 'inspect_linked' } }, connection, current),
          ['op', 'workspace_ids', 'digest']);
        if (result.op !== 'linked_context' || !Array.isArray(result.workspace_ids)) throw new ProtocolError();
        const ids = result.workspace_ids.map(uuid);
        if (ids.length === 0) { if (result.digest !== null) throw new ProtocolError(); }
        else {
          if (ids.length < 2 || ids[0] !== focus.workspace_id || new Set(ids).size !== ids.length ||
              ids.some(id => !initial.document.snapshot.workspaces.some(workspace => workspace.id === id))) throw new ProtocolError();
          const oldFocus = initial.document.snapshot.focus;
          const wasFocused = oldFocus !== null && ids.includes(oldFocus.workspace_id);
          let nextFocus: {workspace_id:string;tab_id:string;pane_id:string}|null = null;
          if (oldFocus && !wasFocused) {
            const survivor = initial.document.snapshot.workspaces.find(workspace => workspace.id === oldFocus.workspace_id);
            const active = survivor?.tabs.find(tab => tab.id === survivor.active_tab_id);
            if (!survivor || !active) throw new ProtocolError();
            nextFocus = {workspace_id:survivor.id, tab_id:active.id, pane_id:active.focused_pane_id};
          }
          linked = { ids, digest: digest(result.digest), wasFocused, focus: nextFocus };
        }
      } catch (error) {
        if (!current()) throw new OperationError('target_changed');
        if (error instanceof OperationError && (error.code === 'target_changed' || error.code === 'unavailable' || error.code === 'busy')) linkedUnavailable = true;
        else throw error;
      }
    }
    if (!current()) throw new OperationError('target_changed');
    const token = {}, prepared: ClosePreparation = { kind, id, impact, token, ...(linked ? { linkedWorkspaceIds: linked.ids.slice() } : {}), ...(linkedUnavailable ? { linkedUnavailable: true } : {}) };
    this.records.set(token, { public: prepared, connection, current, focus, expectedIds, origins, digest: digestValue, close, linked, sent: false });
    return prepared;
  }

  async commit(prepared: ClosePreparation, closeLinkedWorktrees: boolean): Promise<void> {
    const app=this.appRecords.get(prepared.token);
    if(app){
      if(app.public!==prepared||app.sent||closeLinkedWorktrees||!app.current()||!this.apps || this.apps.catalog.catalog?.source_revision!==app.sourceRevision)throw new OperationError('target_changed');
      app.sent=true;
      const connection=this.client.connectionId;
      const id=this.apps.submit(app.pane ? {kind:'close_pane',pane_id:app.pane} : {kind:'close_tab',tab_id:app.tab},app.current);
      const owner=()=>!!connection&&this.client.connectionId===connection;
      await this.apps.wait(id,owner);
      try {await this.client.refreshState(owner);}catch{throw new OperationError('committed_state_unavailable');}
      const tab=this.client.state?.snapshot.workspaces.find(w=>w.id===app.workspace)?.tabs.find(t=>t.id===app.tab);
      if(app.pane ? tab?.panes.some(p=>p.id===app.pane) : !!tab)throw new OperationError('committed_state_unavailable');
      return;
    }
    const record = this.records.get(prepared.token);
    if (!record || record.public !== prepared || record.sent || !record.current() || closeLinkedWorktrees && !record.linked) throw new OperationError('target_changed');
    record.sent = true;
    let action: unknown;
    if (prepared.kind === 'pane') action = { op: 'close', digest: record.digest, origins: record.origins };
    else if (prepared.kind === 'workspace') action = closeLinkedWorktrees ? { op: 'close_linked', digest: record.linked!.digest } : { op: 'close', digest: record.digest };
    else action = { op: 'close', expected_pane_ids: record.expectedIds };
    try {
      const result = await this.client.managementHttp(prepared.kind, { focus: record.focus, action }, record.connection, record.current, true);
      if (closeLinkedWorktrees) {
        const reply = object(result, ['op', 'workspace_ids', 'was_focused', 'focus']);
        if (reply.op !== 'linked_closed' || !equal(reply.workspace_ids, record.linked!.ids) ||
            reply.was_focused !== record.linked!.wasFocused || !equal(reply.focus, record.linked!.focus)) throw new ProtocolError();
      } else {
      const reply = prepared.kind === 'pane' ? object(result, ['op', 'target', 'close']) : object(result, ['op', 'was_focused', 'focus']);
      if (reply.op !== 'closed' || prepared.kind === 'pane' && (!equal(focusValue(reply.target), { workspace_id: record.focus.workspace_id, tab_id: record.focus.tab_id, pane_id: record.focus.pane_id }) || !equal(reply.close, record.close))) throw new ProtocolError();
      if (prepared.kind !== 'pane') { if (typeof reply.was_focused !== 'boolean') throw new ProtocolError(); if (reply.focus !== null) focusValue(reply.focus); }
      }
    } catch (error) {
      if (prepared.kind === 'pane' && record.close && record.connection.current() &&
          (error instanceof ProtocolError || error instanceof OperationError && error.code === 'outcome_unknown')) {
        try {
          const verified = object(await this.client.managementHttp('pane', { action: { op: 'verify', witness: record.close.after, label: { op: 'absent' } } }, record.connection, () => true), ['op']);
          if (verified.op !== 'verified') throw new ProtocolError();
        } catch { throw new OperationError('outcome_unknown'); }
      } else if (error instanceof ProtocolError) throw new OperationError('outcome_unknown');
      else throw error;
    }
    try { await this.client.refreshState(record.connection.current); } catch { throw new OperationError('committed_state_unavailable'); }
  }
}
