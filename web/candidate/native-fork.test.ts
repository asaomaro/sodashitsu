import { describe, expect, it, vi } from 'vitest';
import { NativeFork, type ForkOwner, type ForkStore } from './native-fork';
import type { Client } from '../src/client';
import type { ForkRun } from '../adopted/packages/web/src/store/agentFork';

const source = { workspace_id: 'workspace', pane_id: 'pane', run_id: 'run' };
const same = { status: 'available', engine: 'claude', session_head: '12345678', preview_id: 'preview' } as const;
const checkout = { branch: 'new', branch_exists: false, target_occupied: false, target_path: '/new', checkout_revision: 'rev' };
const worktree = { status: 'available', session_head: '12345678', preview_id: 'worktree', suggested_branch: 'new', repo_root: '/repo', first_notice_available: true, dirty_count: null, checkout } as const;
function setup() {
  let open = true;
  const owner: ForkOwner = { source, current: () => open, connection: () => true };
  const runs: Record<string, ForkRun> = {};
  const store: ForkStore = { runs, nativeBegin(id) { runs[id] = { sourcePaneId: id, mine: true, stage: 'starting', finished: false, ok: false }; },
    nativeUpdate(id, update) { Object.assign(runs[id], update); }, forget(id) { delete runs[id]; } };
  const client = { previewFork: vi.fn(async () => same), previewForkWorktree: vi.fn(async () => worktree),
    startFork: vi.fn(async (..._args: any[]): Promise<any> => undefined), startForkWorktree: vi.fn(),
    forkStatus: vi.fn(async (..._args: any[]): Promise<any> => undefined), forkNoticeStatus: vi.fn() };
  return { owner, store, client, fork: new NativeFork(client as unknown as Client, store), close: () => { open = false; } };
}
describe('native fork owner', () => {
  it('invalidates an unsent preview and never starts after the dialog closes', async () => {
    const t = setup(); const pair = await t.fork.preview(t.owner); expect(pair).not.toBeNull();
    t.close(); t.fork.invalidate(); await t.fork.start(t.owner, pair!, null, false);
    expect(t.client.startFork).not.toHaveBeenCalled();
  });
  it('keeps a sent attempt after dialog close and reports the real child status', async () => {
    const t = setup(); const child = { workspace_id: 'workspace', pane_id: 'child', run_id: 'child-run' };
    t.client.startFork.mockImplementation(async (_source, _preview, beforeSend, _current, sent) => {
      expect(beforeSend()).toBe(true); sent(); t.close(); t.fork.invalidate();
      return { status: 'launched', operation_id: 'operation', child };
    });
    t.client.forkStatus.mockResolvedValue({ status: 'ready' });
    const pair = await t.fork.preview(t.owner); await t.fork.start(t.owner, pair!, null, false);
    expect(t.client.startFork).toHaveBeenCalledTimes(1);
    expect(t.store.runs.pane).toMatchObject({ paneId: 'child', stage: 'ready', finished: true, ok: true });
  });
  it('never starts a worktree whose target is occupied', async () => {
    const t = setup(); const pair = await t.fork.preview(t.owner, 'new');
    if (pair?.worktree.status !== 'available' || !pair.worktree.checkout) throw new Error('preview');
    pair.worktree.checkout.target_occupied = true;
    await t.fork.start(t.owner, pair, 'new', true);
    expect(t.client.startForkWorktree).not.toHaveBeenCalled();
  });
  it('retains the actual child when launch does not complete', async () => {
    const t = setup(); const child = { workspace_id: 'workspace', pane_id: 'child', run_id: 'child-run' };
    t.client.startFork.mockImplementation(async (_source, _preview, _beforeSend, _current, sent) => {
      sent(); return { status: 'shell_not_ready', operation_id: 'operation', child };
    });
    const pair = await t.fork.preview(t.owner); await t.fork.start(t.owner, pair!, null, false);
    expect(t.store.runs.pane).toMatchObject({ stage: 'failed', finished: true, child,
      created: { workspaceId: 'workspace', paneId: 'child' } });
    expect(t.client.forkStatus).not.toHaveBeenCalled();
  });
  it('keeps an unknown outcome and never retries a lost start receipt', async () => {
    const t = setup();
    t.client.startFork.mockImplementation(async (_source, _preview, _beforeSend, _current, sent) => {
      sent(); throw new Error('receipt lost');
    });
    const pair = await t.fork.preview(t.owner); await t.fork.start(t.owner, pair!, null, false);
    expect(t.client.startFork).toHaveBeenCalledTimes(1);
    expect(t.store.runs.pane).toMatchObject({ stage: 'failed', finished: true, ok: false,
      message: '分岐の結果を確認できませんでした。端末の一覧を確認してください。' });
    expect(t.client.forkStatus).not.toHaveBeenCalled();
  });
});
