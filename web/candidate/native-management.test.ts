import { describe, expect, it, vi } from 'vitest';
import { OperationError, type Client } from '../src/client';
import { domain, P, R, T, W } from '../tests/fixtures';
import { NativeManagement } from './native-management';
import { createPinia } from 'pinia';
import { useViewStore } from '../adopted/packages/web/src/store/view';
import { preserveClosePreparation } from '../adopted/packages/web/src/actions/closePreparation';

describe('native close preparation', () => {
  it('keeps the displayed workspace witness and sends it only once', async () => {
    const document = domain(), connection = { id: W, current: () => true }, proof = Array(32).fill(3);
    const focus = { workspace_id: W, tab_id: T, selected_pane_id: P, layout_digest: proof,
      visible_runs: [{ pane_id: P, run_id: R }], input: { pane_id: P, run_id: R }, saved_focus: document.snapshot.focus };
    const transferHttp = vi.fn(async () => ({ screen: focus, layout: document.snapshot.workspaces[0]!.tabs[0]!.layout,
      zoomed_pane_id: null, terminal_ids: [P] }));
    const managementHttp = vi.fn().mockResolvedValueOnce({ op: 'context', label: '', cwd: '/tmp', shell: '/bin/sh',
      tab_count: 1, pane_count: 1, last_workspace: true, digest: proof })
      .mockResolvedValueOnce({ op: 'closed', was_focused: true, focus: null });
    const client = { state: document, connectionId: W, statuses: new Map([[P, { status: 'running', run_id: R }]]),
      canResize: () => true, transferConnection: () => connection, transferHttp, managementHttp,
      refreshState: vi.fn(async () => {}) } as unknown as Client;
    const manager = new NativeManagement(client, () => ({ workspaceId: W, tabId: T, paneId: P }));
    const prepared = await manager.prepare('workspace', W);
    expect(prepared.impact).toContain('1 タブ');
    const view = useViewStore(createPinia());
    view.openDialogWithContext({ kind: 'confirmClose', targets: [{ type: 'workspace', id: W }], preparation: preserveClosePreparation(prepared) });
    const context = view.dialogContext;
    expect(context?.kind).toBe('confirmClose');
    if (context?.kind !== 'confirmClose' || !context.preparation) throw new Error('confirmation missing');
    await manager.commit(context.preparation, false);
    expect(managementHttp).toHaveBeenLastCalledWith('workspace', expect.objectContaining({ action: { op: 'close', digest: proof } }), connection, expect.any(Function), true);
    await expect(manager.commit(prepared, false)).rejects.toMatchObject({ code: 'target_changed' });
  });

  it('rejects a changed selection and unsupported linked worktree closure', async () => {
    const document = domain(), connection = { id: W, current: () => true }, proof = Array(32).fill(3);
    const screen = { workspace_id: W, tab_id: T, selected_pane_id: P, layout_digest: proof,
      visible_runs: [{ pane_id: P, run_id: R }], input: { pane_id: P, run_id: R }, saved_focus: document.snapshot.focus };
    const client = { state: document, connectionId: W, statuses: new Map([[P, { status: 'running', run_id: R }]]), canResize: () => true,
      transferConnection: () => connection, transferHttp: vi.fn(async () => ({ screen, layout: document.snapshot.workspaces[0]!.tabs[0]!.layout,
        zoomed_pane_id: null, terminal_ids: [P] })), managementHttp: vi.fn() } as unknown as Client;
    let selected: string | null = P;
    const manager = new NativeManagement(client, () => ({ workspaceId: W, tabId: T, paneId: selected }));
    const prepared = await manager.prepare('tab', T);
    await expect(manager.commit(prepared, true)).rejects.toMatchObject({ code: 'target_changed' });
    selected = null;
    await expect(manager.commit(prepared, false)).rejects.toMatchObject({ code: 'target_changed' });
    expect(client.managementHttp).not.toHaveBeenCalled();
  });

  it('verifies a pane close with the original after witness after an unknown reply', async () => {
    const document = domain(), connection = { id: W, current: () => true }, hash = Array(32).fill(3);
    const base = { workspace_id: W, tab_id: T, pane_id: P }, runs = [{ pane_id: P, run_id: R }];
    const screen = { workspace_id: W, tab_id: T, selected_pane_id: P, layout_digest: hash,
      visible_runs: runs, input: runs[0], saved_focus: document.snapshot.focus };
    const witness = { source: base, destination: { workspace_id: W, tab_id: T, selected_pane_id: P, layout_digest: hash, runs },
      global_focus: base, workspace_count: 1, observed_scope_ids: [W], observed_digest: hash };
    const after = { source: base, destination: null, global_focus: null, workspace_count: 0, observed_scope_ids: [W], observed_digest: hash };
    const managementHttp = vi.fn().mockResolvedValueOnce({ op: 'context', target: base, label: null, digest: hash,
      before: witness, close: { impact: 'last_workspace', after } })
      .mockRejectedValueOnce(new OperationError('outcome_unknown')).mockResolvedValueOnce({ op: 'verified' });
    const client = { state: document, connectionId: W, statuses: new Map([[P, { status: 'running', run_id: R }]]), canResize: () => true,
      transferConnection: () => connection, transferHttp: vi.fn(async () => ({ screen, layout: document.snapshot.workspaces[0]!.tabs[0]!.layout,
        zoomed_pane_id: null, terminal_ids: [P] })), managementHttp, refreshState: vi.fn(async () => {}) } as unknown as Client;
    const manager = new NativeManagement(client, () => ({ workspaceId: W, tabId: T, paneId: P }));
    const prepared = await manager.prepare('pane', P);
    await manager.commit(prepared, false);
    expect(managementHttp).toHaveBeenLastCalledWith('pane', { action: { op: 'verify', witness: after, label: { op: 'absent' } } }, connection, expect.any(Function));
    expect(managementHttp).toHaveBeenCalledTimes(3);
  });
});
