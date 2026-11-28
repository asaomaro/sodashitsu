import { OperationError, type Client } from './client';
import { sameNotice, type Notice } from './notifications';
import type { PaneStatus, UUID } from './protocol';

const staleCodes = new Set(['notification_changed', 'notification_not_found', 'agent_changed', 'run_changed', 'stale_connection', 'authentication_required', 'unauthorized', 'forbidden', 'not_found']);

// The generated text is deliberately kept outside the persistent history.
interface Entry { notice: Notice; watch: UUID; socket: () => boolean; timer?: ReturnType<typeof setTimeout>; headline?: string; status?: string; started: number; busy: boolean; watched: boolean }
export class NotificationSummaries {
  private entries = new Map<UUID, Entry>();
  private queue: Entry[] = [];
  private running = false;
  private revision: UUID | null | undefined;
  private enabled = false;
  setRevision(revision: UUID | null | undefined, enabled = false): void { this.reset(); this.revision = revision; this.enabled = enabled; }
  constructor(private client: Client, private changed: () => void) {}
  get(notice: Notice): string | undefined { const e = this.entries.get(notice.notice_id); return e && sameNotice(e.notice, notice) ? e.headline : undefined; }
  status(notice: Notice): string | undefined { return this.entries.get(notice.notice_id)?.status; }
  update(rows: readonly Notice[], enabled: boolean): void {
    const desired = enabled && this.revision !== undefined ? rows.slice(0, 64) : [];
    for (const e of this.entries.values()) if (!desired.some(n => sameNotice(n, e.notice))) this.remove(e);
    for (const notice of desired) if (!this.entries.has(notice.notice_id)) {
      const e: Entry = { notice, watch: crypto.randomUUID(), socket: this.client.localManagementConnection(), started: Date.now(), busy: false, watched: false };
      this.entries.set(notice.notice_id, e);
      if (this.enabled) this.enqueue(e); else { e.status = 'disabled'; this.changed(); }
    }
  }
  observeStatus(pane: UUID, status: Pick<PaneStatus, 'run_id'> | null): void {
    // A null status also means the terminal view was unsubscribed; only a status
    // received from the server proves that the run changed or stopped.
    if (!status) return;
    for (const e of this.entries.values()) if (e.notice.pane_id === pane && e.notice.run_id !== status.run_id) this.invalidate(e);
  }
  sourceChanged(watch: UUID): void { const e = [...this.entries.values()].find(e => e.watch === watch); if (e) this.invalidate(e); }
  private invalidate(e: Entry): void { e.headline = undefined; e.status = 'stale'; clearTimeout(e.timer); this.changed(); }
  reset(): void { for (const e of this.entries.values()) this.remove(e); }
  private valid(e: Entry): boolean { return this.entries.get(e.notice.notice_id) === e && e.status !== 'stale' && e.socket(); }
  private remove(e: Entry): void {
    if (this.entries.get(e.notice.notice_id) !== e) return;
    this.entries.delete(e.notice.notice_id); this.queue = this.queue.filter(item => item !== e); clearTimeout(e.timer);
    if (e.socket()) void this.client.unwatchSummarySource(e.watch, e.socket).catch(() => {});
    if (e.headline) this.changed();
  }
  private async start(e: Entry): Promise<void> {
    try { const source = await this.client.watchSummarySource({ workspace_id: e.notice.workspace_id, pane_id: e.notice.pane_id, run_id: e.notice.run_id }, e.watch, () => this.valid(e));
      if (!this.valid(e)) return;
      void source;
      e.watched = true; await this.poll(e);
    } catch (error) { if (this.valid(e)) {
      if (error instanceof OperationError && staleCodes.has(error.code)) this.invalidate(e);
      else if (error instanceof OperationError && error.code === 'capacity' && Date.now() - e.started < 200000) {
        e.timer = setTimeout(() => this.enqueue(e), Math.min(5000, 200000 - (Date.now() - e.started)));
      } else { e.status = 'error'; this.changed(); }
    } }
  }
  private enqueue(e: Entry): void {
    if (!this.valid(e) || this.queue.includes(e)) return;
    this.queue.push(e); void this.drain();
  }
  private async drain(): Promise<void> {
    if (this.running) return;
    this.running = true;
    try { while (this.queue.length) { const e = this.queue.shift()!; if (this.valid(e)) { if (e.watched) await this.poll(e); else await this.start(e); } } }
    finally { this.running = false; }
  }
  private async poll(e: Entry): Promise<void> {
    if (!this.valid(e) || e.busy) return;
    e.busy = true;
    try {
      const result = await this.client.readNotificationSummary(e.notice, () => this.valid(e));
      if (!this.valid(e)) return;
      if (result.revision !== this.revision) { this.invalidate(e); return; }
      e.status = result.status;
      if (result.status === 'ready') {
        if (e.headline !== result.headline) { e.headline = result.headline; this.changed(); }
      } else if (e.headline) { e.headline = undefined; }
      this.changed();
      // Recheck even ready results: physical foreground is not an event stream.
      if ((result.status === 'waiting' || result.status === 'summarizing') && Date.now() - e.started > 200000) return;
      if (result.status === 'disabled' || result.status === 'error') return;
      e.timer = setTimeout(() => this.enqueue(e), 5000);
    } catch (error) { if (this.valid(e)) {
      if (error instanceof OperationError && staleCodes.has(error.code)) { this.invalidate(e); return; }
      e.status = undefined; if (e.headline) { e.headline = undefined; this.changed(); } e.timer = setTimeout(() => this.enqueue(e), 5000);
    } }
    finally { e.busy = false; }
  }
}
