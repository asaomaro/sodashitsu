import type { ClosePreparation } from '@sodashitsu/client-core';
import { Client, OperationError } from '../src/client';
import { integer, object, ProtocolError, text, uuid, type Document } from '../src/protocol';
import { capture, equal, type Run, type Screen } from '../src/pane-transfer';

type Kind = ClosePreparation['kind'];
type Focus = { workspace_id: string; tab_id: string; pane_id: string; layout_digest: number[]; runs: Run[] };
type Origins = { tab: { kind: 'none' }; workspace: { kind: 'none' } };
type Plan = { impact: 'pane' | 'tab' | 'workspace' | 'last_workspace'; after: unknown };
type RecordValue = { public: ClosePreparation; connection: ReturnType<Client['transferConnection']>; current: () => boolean;
  focus: Focus; expectedIds: string[]; origins: Origins; digest?: number[]; close?: Plan; sent: boolean };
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

/** Current-view-only close preparation. Sent operations remain owned after the dialog closes. */
export class NativeManagement {
  private records = new WeakMap<object, RecordValue>();
  constructor(private readonly client: Client, private readonly selection: () => { workspaceId: string | null; tabId: string | null; paneId: string | null }) {}

  private projection(): { document: Document; expected: Parameters<typeof capture>[1] } {
    const document = this.client.state, selection = this.selection();
    const workspace = document?.snapshot.workspaces.find(w => w.id === selection.workspaceId);
    const tab = workspace?.tabs.find(t => t.id === selection.tabId);
    if (!document || !workspace || !tab || !selection.paneId || !tab.panes.some(p => p.id === selection.paneId && p.content.kind === 'terminal')) throw new OperationError('target_changed');
    const terminal_ids = tab.panes.filter(p => p.content.kind === 'terminal').map(p => p.id).sort();
    const visible = tab.zoomed_pane_id ? [tab.zoomed_pane_id] : terminal_ids;
    const runs: Run[] = [];
    for (const id of visible) {
      const status = this.client.statuses.get(id);
      if (!status) throw new OperationError('target_changed');
      if (status.status === 'running') {
        if (!status.run_id || !this.client.canResize(id, status.run_id)) throw new OperationError('target_changed');
        runs.push({ pane_id: id, run_id: status.run_id });
      }
    }
    runs.sort((a, b) => a.pane_id.localeCompare(b.pane_id));
    return { document, expected: { workspace_id: workspace.id, tab_id: tab.id, selected_pane_id: selection.paneId,
      layout: structuredClone(tab.layout), zoomed_pane_id: tab.zoomed_pane_id, terminal_ids, visible_runs: runs,
      input: runs.find(run => run.pane_id === selection.paneId) ?? null, saved_focus: document.snapshot.focus } };
  }

  async prepare(kind: Kind, id: string): Promise<ClosePreparation> {
    const connection = this.client.transferConnection(), initial = this.projection();
    const expected = initial.expected;
    if ((kind === 'pane' && id !== expected.selected_pane_id) || (kind === 'tab' && id !== expected.tab_id) ||
        (kind === 'workspace' && id !== expected.workspace_id)) throw new OperationError('target_changed');
    const current = () => {
      if (!connection.current()) return false;
      try { const now = this.projection(); return equal(now.expected, expected) && equal(now.document, initial.document); }
      catch { return false; }
    };
    const raw = await this.client.transferHttp('screen', { workspace_id: expected.workspace_id, tab_id: expected.tab_id,
      selected_pane_id: expected.selected_pane_id }, connection, current);
    const screen: Screen = capture(raw, expected);
    const focus: Focus = { workspace_id: screen.workspace_id, tab_id: screen.tab_id, pane_id: screen.selected_pane_id,
      layout_digest: screen.layout_digest, runs: screen.visible_runs };
    const workspace = initial.document.snapshot.workspaces.find(w => w.id === focus.workspace_id)!;
    const tab = workspace.tabs.find(t => t.id === focus.tab_id)!;
    const expectedIds = tab.panes.map(p => p.id).sort();
    // No observed return history: let the domain choose its ordinary fallback.
    const origins: Origins = { tab: { kind: 'none' }, workspace: { kind: 'none' } };
    let close: Plan | undefined, digestValue: number[] | undefined;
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
    }
    if (!current()) throw new OperationError('target_changed');
    const token = {}, prepared: ClosePreparation = { kind, id, impact, token };
    this.records.set(token, { public: prepared, connection, current, focus, expectedIds, origins, digest: digestValue, close, sent: false });
    return prepared;
  }

  async commit(prepared: ClosePreparation, closeLinkedWorktrees: boolean): Promise<void> {
    const record = this.records.get(prepared.token);
    if (!record || record.public !== prepared || record.sent || !record.current() || closeLinkedWorktrees) throw new OperationError('target_changed');
    record.sent = true;
    let action: unknown;
    if (prepared.kind === 'pane') action = { op: 'close', digest: record.digest, origins: record.origins };
    else if (prepared.kind === 'workspace') action = { op: 'close', digest: record.digest };
    else action = { op: 'close', expected_pane_ids: record.expectedIds };
    try {
      const result = await this.client.managementHttp(prepared.kind, { focus: record.focus, action }, record.connection, record.current, true);
      const reply = prepared.kind === 'pane' ? object(result, ['op', 'target', 'close']) : object(result, ['op', 'was_focused', 'focus']);
      if (reply.op !== 'closed' || prepared.kind === 'pane' && (!equal(focusValue(reply.target), { workspace_id: record.focus.workspace_id, tab_id: record.focus.tab_id, pane_id: record.focus.pane_id }) || !equal(reply.close, record.close))) throw new ProtocolError();
      if (prepared.kind !== 'pane') { if (typeof reply.was_focused !== 'boolean') throw new ProtocolError(); if (reply.focus !== null) focusValue(reply.focus); }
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
