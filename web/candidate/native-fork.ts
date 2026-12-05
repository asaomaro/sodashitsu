import type { Client } from '../src/client';
import type { ForkPane, ForkPreview, ForkWorktreePreview, ForkOperation, ForkLaunch } from '../src/agent-fork';
import { forkNoticeMessage, forkProgressMessage, forkUnknown, forkUnavailable, forkWorktreeUnavailable } from '../src/fork-messages';
import type { ForkRun } from '../adopted/packages/web/src/store/agentFork';

export interface ForkOwner { source: ForkPane; current(): boolean; connection(): boolean }
export interface ForkStore {
  runs: Record<string, ForkRun>;
  nativeBegin(id: string): void;
  forget(id: string): void;
  nativeUpdate(id: string, update: Partial<ForkRun>): void;
}

/** Serializes preview requests and owns an accepted operation independently of its dialog. */
export class NativeFork {
  private generation = 0;
  private wanted: { owner: ForkOwner; branch?: string; generation: number; resolve: (v: ForkPreviewPair | null) => void } | null = null;
  private reading = false;
  private attempts = new Map<string, object>();
  constructor(private readonly client: Client, private readonly store: ForkStore) {}
  valid(pair: ForkPreviewPair): boolean { return pair.generation === this.generation; }
  invalidate(): void { this.generation++; if (this.wanted) this.wanted.resolve(null); this.wanted = null; }
  preview(owner: ForkOwner, branch?: string): Promise<ForkPreviewPair | null> {
    const generation = ++this.generation;
    if (this.wanted) this.wanted.resolve(null);
    return new Promise(resolve => { this.wanted = { owner, branch, generation, resolve }; if (!this.reading) void this.drain(); });
  }
  private async read<T>(load: () => Promise<T>, current: () => boolean): Promise<T> {
    for (let tries = 0; ; tries++) {
      try { return await load(); }
      catch (error) {
        const code = (error as { code?: string }).code;
        if (!current() || tries >= 4 || (code !== 'busy' && code !== 'capacity')) throw error;
        await new Promise(resolve => setTimeout(resolve, 300));
      }
    }
  }
  private async drain(): Promise<void> {
    this.reading = true;
    while (this.wanted) {
      const job = this.wanted; this.wanted = null;
      const current = () => this.generation === job.generation && job.owner.current();
      try {
        const same = await this.read(() => this.client.previewFork(job.owner.source, current), current);
        if (!current()) { job.resolve(null); continue; }
        const worktree = await this.read(() => this.client.previewForkWorktree(job.owner.source, job.branch, current), current);
        job.resolve(current() ? { same, worktree, generation: job.generation } : null);
      } catch { job.resolve(null); }
    }
    this.reading = false;
  }
  async start(owner: ForkOwner, pair: ForkPreviewPair, branch: string | null, note: boolean): Promise<void> {
    const id = owner.source.pane_id;
    if (this.attempts.has(id) || !owner.current() || pair.generation !== this.generation) return;
    const checkout = pair.worktree.status === 'available' ? pair.worktree.checkout : null;
    if (branch !== null && (!checkout || checkout.branch !== branch || checkout.branch_exists || checkout.target_occupied || pair.worktree.status !== 'available' || pair.worktree.first_notice_available === null)) return;
    if (branch === null && pair.same.status !== 'available') return;
    const effectiveNotice = branch !== null && note && pair.worktree.status === 'available' && pair.worktree.first_notice_available === true;
    const attempt = {}; this.attempts.set(id, attempt); this.store.nativeBegin(id);
    let dispatched = false;
    const current = () => this.attempts.get(id) === attempt && owner.connection();
    const beforeSend = () => owner.current() && pair.generation === this.generation;
    const sent = () => { dispatched = true; };
    const update = (value: Partial<ForkRun>) => { if (this.attempts.get(id) === attempt) this.store.nativeUpdate(id, value); };
    let path: string | undefined;
    try {
      let reply: ForkLaunch;
      if (branch !== null && checkout && pair.worktree.status === 'available') {
        const result = await this.client.startForkWorktree(owner.source, pair.worktree.preview_id, checkout, beforeSend, current, sent, effectiveNotice);
        if (result.status === 'checkout_created') { path = result.worktree_path; update({ worktreePath: path }); reply = result.fork; }
        else {
          const message = 'reason' in result ? forkWorktreeUnavailable[result.reason] : result.status === 'checkout_unconfirmed' ? `作成結果は不明です。予定パス: ${result.worktree_path}` : `作成は開始されていません。予定パス: ${result.worktree_path}`;
          update({ stage: 'failed', finished: true, ok: false, message }); return;
        }
      } else if (pair.same.status === 'available') reply = await this.client.startFork(owner.source, pair.same.preview_id, beforeSend, current, sent);
      else return;
      if (!current()) return;
      if (reply.status !== 'launched') {
        const message = reply.status === 'unavailable' ? forkUnavailable[reply.reason] : reply.status === 'outcome_unknown' ? forkUnknown : reply.status === 'shell_not_ready' ? '分岐先のシェルが準備できませんでした。' : '分岐は取り消されました。';
        const child = reply.status === 'unavailable' ? null : reply.child;
        update({ stage: 'failed', finished: true, ok: false, message,
          ...(child ? { paneId: child.pane_id, child } : {}),
          ...(child || path ? { created: { ...(path ? { worktreePath: path } : {}), ...(child ? { workspaceId: child.workspace_id, paneId: child.pane_id } : {}) } } : {}) }); return;
      }
      update({ stage: 'detecting', paneId: reply.child.pane_id, child: reply.child, ...(path ? { worktreePath: path } : {}), noteMessage: branch !== null ? forkNoticeMessage({ status: effectiveNotice ? 'waiting' : 'off' }) : undefined });
      await this.track(reply, current, update, effectiveNotice);
    } catch (error) {
      if (!dispatched && !owner.current() && this.attempts.get(id) === attempt) this.store.forget(id);
      else update({ stage: 'failed', finished: true, ok: false, message: dispatched ? forkUnknown : 'fork を開始できませんでした。' });
    } finally { if (this.attempts.get(id) === attempt) this.attempts.delete(id); }
  }
  private async track(operation: ForkOperation, current: () => boolean, update: (v: Partial<ForkRun>) => void, notice: boolean): Promise<void> {
    const deadline = Date.now() + (notice ? 660_000 : 160_000);
    let progressDone = false, noticeDone = !notice;
    while (current() && Date.now() < deadline && (!progressDone || !noticeDone)) {
      try {
        if (!progressDone) {
          const progress = await this.client.forkStatus(operation, current);
          if (!current()) break;
          progressDone = progress.status === 'ready' || progress.status === 'failed';
          update({ stage: progress.status, message: forkProgressMessage(progress), ok: progress.status === 'ready' });
        }
        if (!noticeDone) {
          const result = await this.client.forkNoticeStatus(operation, current);
          if (!current()) break;
          noticeDone = result.status !== 'waiting';
          update({ noteMessage: forkNoticeMessage(result) });
        }
      } catch (error) {
        const code = (error as { code?: string }).code;
        if (code !== 'busy' && code !== 'capacity') break;
      }
      if (!progressDone || !noticeDone) await new Promise(resolve => setTimeout(resolve, 1000));
    }
    update({ finished: true, ...(!progressDone ? { stage: 'failed', ok: false, message: '分岐先の準備状況を確認できませんでした。' } : {}), ...(!noticeDone ? { noteMessage: '最初の知らせの状態を確認できませんでした。' } : {}) });
  }
}
export interface ForkPreviewPair { same: ForkPreview; worktree: ForkWorktreePreview; generation: number }
