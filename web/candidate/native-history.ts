import type { HistoryCatalogue, HistoryChild, HistoryQuery, HistorySession } from '../src/agent-history';
import type { ForkPane } from '../src/agent-fork';

export interface HistoryOwner {
  source: ForkPane;
  tab: string;
  current(): boolean;
  childPresent(child: HistoryChild): boolean;
}
export interface HistoryPort {
  agentSessions(query: HistoryQuery, current: () => boolean): Promise<HistoryCatalogue>;
  agentResume(source: ForkPane, row: HistorySession, beforeSend: () => boolean, current: () => boolean, sent: () => void): Promise<HistoryChild>;
  refreshState(current?: () => boolean): Promise<void>;
  currentForkChild(pane: ForkPane, current: () => boolean): Promise<boolean>;
}

/** Owns list generations and a single accepted resume; does not retry a mutation. */
export class NativeHistory {
  rows: HistorySession[] = [];
  partial = false;
  loaded = false;
  searching = false;
  resuming = false;
  error = '';
  private generation = 0;
  private wanted: { query: HistoryQuery; owner: () => boolean; generation: number } | null = null;
  private flight = false;
  constructor(private readonly port: HistoryPort, private readonly changed: () => void) {}

  invalidate(): void {
    this.generation++;
    this.wanted = null;
    this.rows = [];
    this.loaded = false;
    this.searching = false;
    this.partial = false;
    this.error = '';
    this.changed();
  }

  search(query: HistoryQuery, owner: () => boolean): void {
    const generation = ++this.generation;
    this.wanted = { query, owner, generation };
    this.rows = [];
    this.loaded = false;
    this.error = '';
    this.searching = true;
    this.changed();
    if (!this.flight) void this.drain();
  }

  private async drain(): Promise<void> {
    this.flight = true;
    while (this.wanted) {
      const request = this.wanted;
      this.wanted = null;
      const current = () => this.generation === request.generation && request.owner();
      try {
        const result = await this.port.agentSessions(request.query, current);
        if (current()) {
          this.rows = result.sessions;
          this.partial = result.partial;
          this.loaded = true;
        }
      } catch {
        if (current()) this.error = '過去のセッションを取得できません';
      }
      if (current()) { this.searching = false; this.changed(); }
    }
    this.flight = false;
  }

  async resume(row: HistorySession, owner: HistoryOwner): Promise<HistoryChild | null> {
    if (this.resuming || !this.rows.includes(row) || !owner.current()) return null;
    const generation = this.generation;
    const current = () => this.generation === generation && this.rows.includes(row) && owner.current();
    this.resuming = true;
    this.error = '';
    this.changed();
    let sent = false;
    try {
      const child = await this.port.agentResume(owner.source, row, current, current, () => { sent = true; });
      const until = Date.now() + 5000;
      while (current() && !owner.childPresent(child) && Date.now() < until) {
        await this.port.refreshState(current);
        if (!owner.childPresent(child)) await new Promise(resolve => setTimeout(resolve, 100));
      }
      if (!current()) return null;
      if (!owner.childPresent(child)) {
        this.error = '再開先の端末を確認できませんでした。端末の構成を確認してください。';
        return null;
      }
      const destination = { workspace_id: child.workspace_id, pane_id: child.pane_id, run_id: child.run_id };
      if (!await this.port.currentForkChild(owner.source, current) || !current() ||
          !await this.port.currentForkChild(destination, current) || !current() || !owner.childPresent(child)) {
        if (current()) this.error = '再開先の端末を確認できませんでした。端末の構成を確認してください。';
        return null;
      }
      return child;
    } catch (cause) {
      if (current()) {
        const unknown = sent && (cause as { code?: string })?.code === 'outcome_unknown';
        this.error = unknown ? '再開の結果を確認できませんでした。端末の構成を確認してください。' :
          '再開できません。作業フォルダとエージェントの起動条件を確認してください。';
      }
      return null;
    } finally {
      this.resuming = false;
      this.changed();
    }
  }
}
