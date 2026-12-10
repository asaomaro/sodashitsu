import type { MovementIntent, MovementPreparation } from '@sodashitsu/client-core';
import { Client, OperationError } from '../src/client';
import { ProtocolError, type Layout } from '../src/protocol';
import { capture, equal, begun as transferBegun, prepared as transferPrepared, applied as transferApplied,
  verified as transferVerified, type Plan as TransferPlan } from '../src/pane-transfer';
import { begun as arrangementBegun, prepared as arrangementPrepared, applied as arrangementApplied,
  verified as arrangementVerified, type Plan as ArrangementPlan, type Intent as ArrangementIntent } from '../src/pane-arrangement';
import { PaneTransferOperation } from '../src/pane-transfer-operation';
import { nativeScreenProjection, type Selection } from './native-screen';

type Connection = ReturnType<Client['transferConnection']>;
type RecordValue = { stage: string; token: object; intent: MovementIntent; connection: Connection;
  selection: Selection; revision: number; expected: ReturnType<typeof nativeScreenProjection>['expected'];
  sourceStatus: { run: string | null; kind: 'not_running' | 'running' | 'exited' | 'failed' };
  plan?: TransferPlan | ArrangementPlan; prepared?: MovementPreparation };
export class NativePaneMovement {
  private operation = new PaneTransferOperation<RecordValue>(() => {});
  constructor(private readonly client: Client, private readonly selection: () => Selection, private readonly revision: () => number) {}

  private stillCurrent(record: RecordValue): boolean {
    if (!record.connection.current() || this.operation.current !== record) return false;
    const selected = this.selection(), changedToSource = record.selection.paneId !== record.intent.source && selected.paneId === record.intent.source;
    if (selected.workspaceId !== record.selection.workspaceId || selected.tabId !== record.selection.tabId ||
        !(selected.paneId === record.selection.paneId && this.revision() === record.revision ||
          changedToSource && this.revision() === record.revision + 1)) return false;
    try { return equal(nativeScreenProjection(this.client, selected, record.intent.source).expected, record.expected); }
    catch { return false; }
  }

  async prepare(intent: MovementIntent): Promise<MovementPreparation> {
    const old = this.operation.current;
    if (old?.stage === 'unknown') {
      await this.verify(old);
      throw new OperationError('previous_verified');
    }
    const selection = this.selection(), initial = nativeScreenProjection(this.client, selection, intent.source);
    const status = this.client.statuses.get(intent.source), connection = this.client.transferConnection();
    if (!status) throw new OperationError('target_changed');
    if (intent.kind !== 'transfer' && !initial.expected.terminal_ids.includes(intent.peer)) throw new OperationError('target_changed');
    const record: RecordValue = { stage: 'loading', token: {}, intent, connection, selection, revision: this.revision(),
      expected: initial.expected, sourceStatus: { run: status.run_id, kind: status.status } };
    if (!this.operation.start(record)) throw new OperationError('busy');
    const current = () => this.stillCurrent(record);
    try {
      const expected = initial.expected;
      const raw = await this.client.transferHttp('screen', { workspace_id: expected.workspace_id, tab_id: expected.tab_id,
        selected_pane_id: intent.source }, connection, current);
      const screen = capture(raw, expected);
      let plan: TransferPlan | ArrangementPlan;
      if (intent.kind === 'transfer') {
        const begin = transferBegun(await this.client.transferHttp('move', { op: 'begin', screen }, connection, current), screen, connection.id, initial.document);
        const target = begin.targets.find(w => w.workspace_id === intent.workspaceId);
        const choice = target?.choices.find(c => intent.tabId === null ? c.destination.kind === 'new_tab' :
          c.destination.kind === 'existing' && c.destination.tab_id === intent.tabId);
        if (!choice) throw new OperationError('target_changed');
        if (choice.disabled) throw new OperationError(choice.disabled);
        plan = transferPrepared(await this.client.transferHttp('move', { op: 'prepare', source: begin.source,
          destination: choice.destination, choice_digest: choice.digest }, connection, current), begin.source, choice, initial.document);
      } else {
        const order: string[] = [];
        const walk = (layout: Layout): void => {
          if (layout.kind === 'pane') order.push(layout.pane_id); else { walk(layout.first); walk(layout.second); }
        };
        walk(expected.layout as Layout);
        const begun = arrangementBegun(await this.client.transferHttp('arrange', { op: 'begin', screen }, connection, current),
          screen, connection.id, order.filter(id => expected.terminal_ids.includes(id)), expected.zoomed_pane_id);
        const wanted: ArrangementIntent = intent.kind === 'edge' ? { kind: 'move_edge', peer_id: intent.peer,
          edge: intent.edge === 'top' ? 'up' : intent.edge === 'bottom' ? 'down' : intent.edge } : { kind: intent.kind, peer_id: intent.peer };
        plan = arrangementPrepared(await this.client.transferHttp('arrange', { op: 'prepare', before: begun.before, intent: wanted }, connection, current),
          begun.before, wanted, begun.peers);
      }
      if (!current()) throw new OperationError('target_changed');
      const prepared: MovementPreparation = { intent, token: record.token };
      this.operation.change(record, { stage: 'confirm', plan, prepared });
      return prepared;
    } catch (error) { if (this.operation.current === record) this.operation.clear(); throw error; }
  }

  cancel(prepared: MovementPreparation): void {
    const record = this.operation.current;
    if (record?.prepared === prepared && record.stage === 'confirm') this.operation.close();
  }
  async commit(prepared: MovementPreparation): Promise<{ workspaceId: string; tabId: string }> {
    const record = this.operation.current;
    if (!record || record.prepared !== prepared || !record.plan || !this.stillCurrent(record)) throw new OperationError('target_changed');
    const sent = this.operation.reserve(record, 'confirm', { stage: 'sending' });
    if (!sent || !sent.plan) throw new OperationError('target_changed');
    const isTransfer = sent.intent.kind === 'transfer', plan = sent.plan;
    try {
      const result = await this.client.transferHttp(isTransfer ? 'move' : 'arrange', { op: 'apply', plan }, sent.connection,
        () => this.operation.current === sent, true);
      if (isTransfer) transferApplied(result, plan as TransferPlan); else arrangementApplied(result, plan as ArrangementPlan);
      this.operation.change(sent, { stage: 'done' });
    } catch (error) {
      if (error instanceof ProtocolError || error instanceof OperationError && ['outcome_unknown', 'unavailable', 'stale_connection'].includes(error.code)) {
        this.operation.change(sent, { stage: 'unknown' });
        throw new OperationError('movement_outcome_unknown');
      }
      this.operation.clear(); throw error;
    }
    const valid = () => sent.connection.current();
    try {
      await this.client.refreshState(valid);
      if (!await this.client.currentPaneStatus(sent.intent.source, sent.sourceStatus.run, sent.sourceStatus.kind, valid, undefined, valid)) throw new Error();
      const after = isTransfer ? (plan as TransferPlan).after.screen : (plan as ArrangementPlan).after.screen;
      const tab = this.client.state?.snapshot.workspaces.find(w => w.id === after.workspace_id)?.tabs.find(t => t.id === after.tab_id);
      if (!tab?.panes.some(p => p.id === sent.intent.source)) throw new Error();
      return { workspaceId: after.workspace_id, tabId: after.tab_id };
    } catch { throw new OperationError('committed_state_unavailable'); }
  }

  private async verify(record: RecordValue): Promise<void> {
    if (!record.plan || record.stage !== 'unknown') throw new OperationError('movement_outcome_unknown');
    const connection = this.client.transferConnection();
    const checking = this.operation.reserve(record, 'unknown', { stage: 'checking', connection });
    if (!checking) throw new OperationError('busy');
    try {
      const transfer = checking.intent.kind === 'transfer';
      const expected = transfer ? (checking.plan as TransferPlan).after : (checking.plan as ArrangementPlan).after;
      const value = await this.client.transferHttp(transfer ? 'move' : 'arrange', { op: 'verify', expected }, connection,
        () => this.operation.current === checking);
      if (transfer) transferVerified(value); else arrangementVerified(value);
    } catch { this.operation.change(checking, { stage: 'unknown' }); throw new OperationError('movement_outcome_unknown'); }
    this.operation.change(checking, { stage: 'done' });
    try { await this.client.refreshState(connection.current); }
    catch { throw new OperationError('committed_state_unavailable'); }
  }
}
