import type { WorktreeRemovePreparation } from '@sodashitsu/client-core';
import { Client, OperationError } from '../src/client';
import { equal } from '../src/pane-transfer';

type Selection = { workspaceId: string | null; tabId: string | null; paneId: string | null };
type RecordValue = {
  public: WorktreeRemovePreparation;
  connection: ReturnType<Client['transferConnection']>;
  current: () => boolean;
  revision: string;
  workspaceId: string;
  path: string;
  openWorkspaceId: string | null;
  phase: 'ready' | 'sent' | 'force' | 'done';
};

/** A confirmation holds the original inventory revision through both allowed attempts. */
export class NativeWorktreeRemoval {
  private readonly records = new WeakMap<object, RecordValue>();
  constructor(private readonly client: Client, private readonly selection: () => Selection, private readonly revision: () => number = () => 0) {}

  async prepare(workspaceId: string, path: string): Promise<WorktreeRemovePreparation> {
    const connection = this.client.transferConnection(), document = this.client.state, selection = { ...this.selection() }, revision = this.revision();
    if (!document?.snapshot.workspaces.some(workspace => workspace.id === workspaceId)) throw new OperationError('target_changed');
    const current = () => connection.current() && this.client.state === document && equal(this.selection(), selection) && this.revision() === revision;
    const result = await this.client.worktree({ op: 'list', workspace_id: workspaceId }, connection, current);
    if (result.status !== 'listed' || !result.entries.some(entry => entry.path === path) || !current()) throw new OperationError('target_changed');
    const openWorkspaceId = document.snapshot.workspaces.find(workspace => workspace.cwd === path)?.id ?? null;
    const token = {}, preparation: WorktreeRemovePreparation = { workspaceId, path, openWorkspaceId, token };
    this.records.set(token, { public: preparation, connection, current, revision: result.revision, workspaceId, path, openWorkspaceId, phase: 'ready' });
    return preparation;
  }

  async commit(preparation: WorktreeRemovePreparation, force: boolean): Promise<void> {
    const record = this.records.get(preparation.token);
    if (!record || record.public !== preparation || !record.current() || record.phase !== (force ? 'force' : 'ready') || preparation.workspaceId !== record.workspaceId || preparation.path !== record.path || preparation.openWorkspaceId !== record.openWorkspaceId) throw new OperationError('target_changed');
    record.phase = 'sent';
    try {
      const result = await this.client.worktree({ op: 'remove', workspace_id: record.workspaceId, path: record.path,
        force, expected_revision: record.revision }, record.connection, record.current);
      record.phase = 'done';
      if (result.status !== 'removed' || result.closed_workspace_id !== record.openWorkspaceId) throw new OperationError('worktree_remove_outcome_unknown');
      try { await this.client.refreshState(record.connection.current); }
      catch { throw new OperationError('worktree_removed_state_unavailable'); }
    } catch (error) {
      if (!force && error instanceof OperationError && (error.code === 'worktree_dirty' || error.code === 'worktree_locked') && record.connection.current()) record.phase = 'force';
      else record.phase = 'done';
      throw error;
    }
  }
}
