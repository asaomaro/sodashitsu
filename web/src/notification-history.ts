import { sameNotice, type Notice, type NotificationView } from './notifications';
import { integer, object, uuid, type UUID } from './protocol';

const KEY = 'sodashitsu:notification-history:v1';
const LIMIT = 50, RETENTION = 7 * 24 * 60 * 60 * 1000;
export interface HistoryRow { readonly notice: Notice; readonly at: number; readonly label: string }

/** This device's follow-up list; shared decisions remain owned by NotificationScreen. */
export class NotificationHistory {
  private rows: HistoryRow[] = [];
  private scope: string | null = null;
  constructor(private readonly changed: (rows: readonly HistoryRow[]) => void,
    private readonly storage: Pick<Storage, 'getItem' | 'setItem'> | null = null,
    private readonly now: () => number = Date.now) {}
  select(machine: UUID | 'local', workspace: UUID | null): void {
    const scope = workspace ? `${machine}/${workspace}` : null;
    if (scope === this.scope) return;
    this.scope = scope; this.rows = scope ? this.load(scope, workspace!) : []; this.publish();
  }
  add(notice: Notice, label: string): void {
    if (!this.scope || !this.scope.endsWith(`/${notice.workspace_id}`)) return;
    const at = notice.occurred_at ?? this.now();
    if (this.rows.some(row => row.notice.pane_id === notice.pane_id && row.at > at)) return;
    this.rows = this.rows.filter(row => row.notice.pane_id !== notice.pane_id && row.notice.notice_id !== notice.notice_id);
    this.rows.push({ notice, at, label }); this.normalize(); this.save(); this.publish();
  }
  remove(notice: Notice): void {
    const previous = this.rows.length;
    this.rows = this.rows.filter(row => !sameNotice(row.notice, notice));
    if (previous !== this.rows.length) { this.save(); this.publish(); }
  }
  reconcile(view: NotificationView): void {
    this.normalize();
    if (view.phase === 'ready') {
      const actionable = [...view.waiting, ...view.deferred];
      this.rows = this.rows.filter(row => actionable.some(notice => sameNotice(notice, row.notice)));
    }
    this.save(); this.publish();
  }
  private normalize(): void {
    const now = this.now();
    this.rows = this.rows.filter(row => now - row.at <= RETENTION)
      .sort((a, b) => b.at - a.at).slice(0, LIMIT);
  }
  private load(scope: string, workspace: UUID): HistoryRow[] {
    try {
      const root = JSON.parse(this.storage?.getItem(KEY) ?? '{}') as Record<string, unknown>;
      const values = root[scope]; if (!Array.isArray(values)) return [];
      const result: HistoryRow[] = [];
      for (const value of values.slice(0, 512)) {
        try {
          const item = object(value, ['notice', 'at', 'label']);
          const raw = item.notice as Record<string, unknown>;
          const hasTime = Object.hasOwn(raw, 'occurred_at');
          const notice = object(raw, hasTime
            ? ['workspace_id', 'pane_id', 'run_id', 'notice_id', 'kind', 'occurred_at']
            : ['workspace_id', 'pane_id', 'run_id', 'notice_id', 'kind']);
          if (raw.kind === 'completed' && !hasTime) continue;
          if (notice.kind !== 'waiting' && notice.kind !== 'completed' || notice.workspace_id !== workspace || typeof item.label !== 'string' || item.label.length > 16384) continue;
          const row: HistoryRow = { notice: { workspace_id: uuid(notice.workspace_id), pane_id: uuid(notice.pane_id),
            run_id: uuid(notice.run_id), notice_id: uuid(notice.notice_id), kind: notice.kind,
            ...(hasTime ? { occurred_at: integer(notice.occurred_at, 0, Number.MAX_SAFE_INTEGER) } : {}) },
            at: integer(item.at, 0, Number.MAX_SAFE_INTEGER), label: item.label };
          if (!result.some(existing => existing.notice.pane_id === row.notice.pane_id)) result.push(row);
        } catch { /* Corrupt local entries are ignored. */ }
      }
      this.rows = result; this.normalize(); return this.rows;
    } catch { return []; }
  }
  private save(): void {
    if (!this.scope || !this.storage) return;
    try { const map = JSON.parse(this.storage.getItem(KEY) ?? '{}');
      if (!map || typeof map !== 'object' || Array.isArray(map)) return;
      map[this.scope] = this.rows; this.storage.setItem(KEY, JSON.stringify(map));
    } catch { /* The in-memory list is still usable. */ }
  }
  private publish(): void { this.changed([...this.rows]); }
}
