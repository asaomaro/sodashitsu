import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';

const MAX_LIVE = 64;
const MAX_DECISIONS = 512;
const MAX_BYTES = 196608;
const MAX_REVISION = 18446744073709551615n;
const noticeFields = ['workspace_id', 'pane_id', 'run_id', 'notice_id', 'kind'] as const;

export interface Notice {
  readonly workspace_id: UUID;
  readonly pane_id: UUID;
  readonly run_id: UUID;
  readonly notice_id: UUID;
  readonly kind: 'waiting' | 'completed';
  readonly occurred_at?: number;
}

export type DecisionStatus = 'deferred' | 'resolved';
export type Decision = Pick<Notice, 'workspace_id' | 'pane_id' | 'run_id' | 'notice_id'> & {
  readonly status: DecisionStatus;
};
export type NoticeDecision = Notice & { readonly status: DecisionStatus; readonly at: number };

export interface LiveNotices {
  readonly workspace_id: UUID;
  readonly watch_id: UUID;
  readonly revision: bigint;
  readonly notices: readonly Notice[];
}
export interface InboxNotices {
  readonly watch_id: UUID;
  readonly revision: bigint;
  readonly notices: readonly Notice[];
}
export interface SharedDecisions {
  readonly revision: bigint;
  readonly notices: readonly NoticeDecision[];
}
export interface DecisionReceipt {
  readonly revision: bigint;
  readonly record: NoticeDecision;
}
export type NotificationPacket =
  | { readonly type: 'live'; readonly snapshot: LiveNotices }
  | { readonly type: 'inbox'; readonly snapshot: InboxNotices }
  | { readonly type: 'shared'; readonly snapshot: SharedDecisions };

function revision(value: unknown, allowZero = false): bigint {
  const encoded = text(value, 20);
  if (!/^(0|[1-9][0-9]{0,19})$/.test(encoded)) throw new ProtocolError();
  const parsed = BigInt(encoded);
  if ((!allowZero && parsed === 0n) || parsed > MAX_REVISION) throw new ProtocolError();
  return parsed;
}

function notice(value: unknown, fields: readonly string[]): Notice {
  const source = value as Record<string, unknown>;
  const completed = source?.kind === 'completed';
  const hasTime = !!source && Object.hasOwn(source, 'occurred_at');
  if (completed && !hasTime) throw new ProtocolError();
  const entry = object(value, hasTime ? [...fields, 'occurred_at'] : fields);
  if (entry.kind !== 'waiting' && entry.kind !== 'completed') throw new ProtocolError();
  return {
    workspace_id: uuid(entry.workspace_id), pane_id: uuid(entry.pane_id), run_id: uuid(entry.run_id),
    notice_id: uuid(entry.notice_id), kind: entry.kind,
    ...(hasTime ? { occurred_at: integer(entry.occurred_at, 0, Number.MAX_SAFE_INTEGER) } : {}),
  };
}

function record(value: unknown): NoticeDecision {
  const entry = value as Record<string, unknown>;
  if (entry?.status !== 'deferred' && entry?.status !== 'resolved') throw new ProtocolError();
  return { ...notice(value, [...noticeFields, 'status', 'at']), status: entry.status, at: integer(entry.at, 0, Number.MAX_SAFE_INTEGER) };
}

function rows<T extends Notice>(value: unknown, max: number, read: (row: unknown) => T): T[] {
  if (!Array.isArray(value) || value.length > max) throw new ProtocolError();
  const seen = new Set<UUID>();
  return value.map(row => {
    const entry = read(row);
    if (seen.has(entry.notice_id)) throw new ProtocolError();
    seen.add(entry.notice_id);
    return entry;
  });
}

export function liveNotices(value: unknown, isEvent = false): LiveNotices {
  const keys = ['workspace_id', 'watch_id', 'revision', 'notices'];
  const entry = object(value, isEvent ? ['event', ...keys] : keys);
  const workspace = uuid(entry.workspace_id);
  const notices = rows(entry.notices, MAX_LIVE, value => notice(value, noticeFields));
  const panes = new Set<UUID>();
  for (const row of notices) {
    if (row.workspace_id !== workspace || panes.has(row.pane_id)) throw new ProtocolError();
    panes.add(row.pane_id);
  }
  return { workspace_id: workspace, watch_id: uuid(entry.watch_id), revision: revision(entry.revision), notices };
}

export function inboxNotices(value: unknown, isEvent = false): InboxNotices {
  const keys = ['watch_id', 'revision', 'notices'];
  const entry = object(value, isEvent ? ['event', ...keys] : keys);
  if (isEvent && entry.event !== 'notification_inbox_changed') throw new ProtocolError();
  const notices = rows(entry.notices, MAX_LIVE, value => notice(value, noticeFields));
  const panes = new Set<UUID>();
  for (const row of notices) {
    if (panes.has(row.pane_id)) throw new ProtocolError();
    panes.add(row.pane_id);
  }
  return { watch_id: uuid(entry.watch_id), revision: revision(entry.revision), notices };
}

export function sharedDecisions(value: unknown, isEvent = false): SharedDecisions {
  const keys = ['revision', 'notices'];
  const entry = object(value, isEvent ? ['event', ...keys] : keys);
  return { revision: revision(entry.revision, true), notices: rows(entry.notices, MAX_DECISIONS, record) };
}

export function currentNoticeMatches(value: unknown, expected: Notice): boolean {
  const raw = object(value, ['notice']).notice;
  if (raw === null) return false;
  const source = raw as Record<string, unknown>;
  const hasTime = !!source && Object.hasOwn(source, 'occurred_at');
  if (source?.kind === 'completed' && !hasTime) throw new ProtocolError();
  const actual = object(raw, hasTime ? ['notice_id', 'kind', 'occurred_at'] : ['notice_id', 'kind']);
  if (actual.kind !== 'waiting' && actual.kind !== 'completed') throw new ProtocolError();
  if (hasTime) integer(actual.occurred_at, 0, Number.MAX_SAFE_INTEGER);
  return uuid(actual.notice_id) === expected.notice_id && actual.kind === expected.kind &&
    actual.occurred_at === expected.occurred_at;
}

export function notificationReceipt(value: unknown, request: Decision): DecisionReceipt {
  const entry = object(value, ['revision', 'record']);
  const saved = record(entry.record);
  if (!sameNotice(saved, request) || (request.status === 'resolved' && saved.status !== 'resolved')) {
    throw new ProtocolError();
  }
  return { revision: revision(entry.revision), record: saved };
}

export function notificationPacket(value: unknown, bytes: number): NotificationPacket | null {
  if (!value || typeof value !== 'object' || !('event' in value)) return null;
  if (value.event === 'notification_live_changed') {
    integer(bytes, 1, MAX_BYTES);
    return { type: 'live', snapshot: liveNotices(value, true) };
  }
  if (value.event === 'notification_inbox_changed') {
    integer(bytes, 1, MAX_BYTES);
    return { type: 'inbox', snapshot: inboxNotices(value, true) };
  }
  if (value.event === 'notification_changed') {
    integer(bytes, 1, MAX_BYTES);
    return { type: 'shared', snapshot: sharedDecisions(value, true) };
  }
  return null;
}

export function sameNotice(
  left: Pick<Notice, 'workspace_id' | 'pane_id' | 'run_id' | 'notice_id'>,
  right: Pick<Notice, 'workspace_id' | 'pane_id' | 'run_id' | 'notice_id'>,
): boolean {
  return left.workspace_id === right.workspace_id && left.pane_id === right.pane_id
    && left.run_id === right.run_id && left.notice_id === right.notice_id;
}

export interface NotificationPort {
  subscribeLive(workspace: UUID, watch: UUID, current: () => boolean): Promise<LiveNotices>;
  subscribeInbox?(watch: UUID, current: () => boolean): Promise<InboxNotices>;
  unsubscribeInbox?(watch: UUID, current: () => boolean): Promise<void>;
  subscribeDecisions(current: () => boolean): Promise<SharedDecisions>;
  updateDecision(decision: Decision, current: () => boolean): Promise<DecisionReceipt>;
}

export interface NotificationView {
  readonly phase: 'idle' | 'loading' | 'ready' | 'disconnected' | 'unavailable';
  readonly live: readonly Notice[];
  readonly waiting: readonly Notice[];
  readonly deferred: readonly Notice[];
  readonly pending: UUID | null;
  readonly feedback: 'changed' | 'disconnected' | 'failed' | null;
}

interface Selection {
  readonly scope: { readonly type: 'workspace'; readonly workspace: UUID } | { readonly type: 'inbox' };
  readonly epoch: number;
  readonly watch: UUID;
  live: LiveNotices | InboxNotices | null;
  shared: SharedDecisions | null;
  liveInitial: boolean;
  sharedInitial: boolean;
  receipts: Map<UUID, DecisionReceipt>;
  pending: UUID | null;
  feedback: NotificationView['feedback'];
  unavailable: boolean;
}

export const emptyNotificationView: NotificationView = {
  phase: 'idle', live: [], waiting: [], deferred: [], pending: null, feedback: null,
};

export class NotificationScreen {
  private selection: Selection | null = null;
  private suspended = false;
  private connectedEpoch: number | null = null;

  constructor(
    private readonly port: NotificationPort,
    private readonly observe: (view: NotificationView) => void,
    private readonly newWatch: () => UUID = () => crypto.randomUUID(),
  ) {}

  select(workspace: UUID | null, epoch: number, connected: boolean): void {
    this.choose(workspace ? { type: 'workspace', workspace } : null, epoch, connected);
  }

  selectInbox(epoch: number, connected: boolean): void {
    this.choose({ type: 'inbox' }, epoch, connected);
  }

  private choose(scope: Selection['scope'] | null, epoch: number, connected: boolean): void {
    const previous = this.selection;
    this.connectedEpoch = connected ? epoch : null;
    const same = previous && scope && previous.epoch === epoch && previous.scope.type === scope.type &&
      (scope.type === 'inbox' || (previous.scope.type === 'workspace' && previous.scope.workspace === scope.workspace));
    if (same && connected) return;
    if (previous?.scope.type === 'inbox' && connected && previous.epoch === epoch) {
      void this.port.unsubscribeInbox?.(previous.watch, () => this.connectedEpoch === epoch).catch(() => {});
    }
    if (!scope || !connected) {
      const suspended = !connected;
      if (!this.selection && this.suspended === suspended) return;
      this.selection = null;
      this.suspended = suspended;
      this.publish();
      return;
    }
    this.suspended = false;
    const next: Selection = {
      scope, epoch, watch: this.newWatch(), live: null, shared: null,
      liveInitial: false, sharedInitial: false, receipts: new Map(),
      pending: null, feedback: null, unavailable: false,
    };
    this.selection = next;
    this.publish();
    const current = () => this.selection === next;
    const request = scope.type === 'workspace'
      ? this.port.subscribeLive(scope.workspace, next.watch, current)
      : this.port.subscribeInbox?.(next.watch, current);
    if (!request) { this.unavailable(next); return; }
    void request.then(value => {
      if (!current()) return;
      if (value.watch_id !== next.watch || (scope.type === 'workspace' && (value as LiveNotices).workspace_id !== scope.workspace)) throw new ProtocolError();
      if (scope.type === 'workspace') this.receive({ type: 'live', snapshot: value as LiveNotices });
      else this.receive({ type: 'inbox', snapshot: value as InboxNotices });
      next.liveInitial = true;
      this.publish();
    }).catch(() => this.unavailable(next));
    void this.port.subscribeDecisions(current).then(value => {
      if (!current()) return;
      this.receive({ type: 'shared', snapshot: value });
      next.sharedInitial = true;
      this.publish();
    }).catch(() => this.unavailable(next));
  }

  receive(packet: NotificationPacket): void {
    const current = this.selection;
    if (!current || current.unavailable) return;
    if (packet.type === 'live' || packet.type === 'inbox') {
      const value = packet.snapshot;
      if (packet.type === 'inbox' ? current.scope.type !== 'inbox' : current.scope.type !== 'workspace') return;
      if (value.watch_id !== current.watch || (packet.type === 'live' && current.scope.type === 'workspace' && packet.snapshot.workspace_id !== current.scope.workspace)
          || (current.live && value.revision <= current.live.revision)) return;
      current.live = value;
      const liveIds = new Set(value.notices.map(row => row.notice_id));
      for (const id of current.receipts.keys()) {
        if (!liveIds.has(id)) current.receipts.delete(id);
      }
    } else {
      const value = packet.snapshot;
      if (current.shared && value.revision <= current.shared.revision) return;
      current.shared = value;
      for (const [id, receipt] of current.receipts) {
        if (receipt.revision <= value.revision) current.receipts.delete(id);
      }
    }
    this.publish();
  }

  async decide(row: Notice, status: DecisionStatus): Promise<DecisionReceipt | undefined> {
    const selection = this.selection;
    if (!this.accepts(selection, row)) return;
    selection.pending = row.notice_id;
    selection.feedback = null;
    this.publish();
    const request: Decision = {
      workspace_id: row.workspace_id, pane_id: row.pane_id, run_id: row.run_id,
      notice_id: row.notice_id, status,
    };
    try {
      const receipt = await this.port.updateDecision(request,
        () => this.selection === selection && !selection.unavailable && this.currentNotice(selection, row)
          && this.decision(selection, row)?.status !== 'resolved');
      if (this.selection !== selection) return;
      if (this.currentNotice(selection, row)
          && receipt.revision > (selection.shared?.revision ?? 0n)) {
        selection.receipts.set(row.notice_id, receipt);
      }
      // A known receipt remains accepted if its own live row disappeared first.
      return receipt;
    } catch (error) {
      if (this.selection !== selection) return;
      if (this.decision(selection, row)?.status === 'resolved') return;
      const code = error instanceof Error && 'code' in error ? error.code : null;
      selection.feedback = code === 'notification_changed' || code === 'notification_not_found' || !this.currentNotice(selection, row)
        ? 'changed' : code === 'authentication_required' || code === 'unauthorized' || code === 'stale_connection'
          ? 'disconnected' : 'failed';
    } finally {
      if (this.selection === selection) {
        selection.pending = null;
        this.publish();
      }
    }
  }

  canOpen(row: Notice): boolean {
    const current = this.selection;
    return current !== null && current.liveInitial && current.sharedInitial && !current.unavailable &&
      this.currentNotice(current, row) && this.decision(current, row)?.status !== 'resolved';
  }

  private accepts(current: Selection | null, row: Notice): current is Selection {
    if (!current || !current.liveInitial || !current.sharedInitial || current.unavailable
        || current.pending !== null || !this.currentNotice(current, row)) return false;
    const decision = this.decision(current, row);
    return decision?.status !== 'resolved';
  }

  private currentNotice(selection: Selection, target: Notice): boolean {
    return selection.live?.notices.some(row => sameNotice(row, target)) ?? false;
  }

  private decision(selection: Selection, row: Notice): NoticeDecision | undefined {
    const receipt = selection.receipts.get(row.notice_id)?.record;
    const decision = receipt ?? selection.shared?.notices.find(value => value.notice_id === row.notice_id);
    return decision && sameNotice(row, decision) ? decision : undefined;
  }

  private unavailable(selection: Selection): void {
    if (this.selection !== selection) return;
    selection.unavailable = true;
    this.publish();
  }

  private publish(): void {
    const current = this.selection;
    if (!current) {
      this.observe(this.suspended
        ? { ...emptyNotificationView, phase: 'disconnected' } : emptyNotificationView);
      return;
    }
    const phase = current.unavailable ? 'unavailable'
      : current.liveInitial && current.sharedInitial ? 'ready' : 'loading';
    const live = phase === 'ready' ? current.live?.notices ?? [] : [];
    const waiting: Notice[] = [], deferred: Notice[] = [];
    for (const row of live) {
      const status = this.decision(current, row)?.status;
      if (status === 'deferred') deferred.push(row);
      else if (status === undefined) waiting.push(row);
    }
    this.observe({ phase, live, waiting, deferred, pending: current.pending, feedback: current.feedback });
  }
}
