import { integer, object, uuid, type UUID } from './protocol';

const LIMIT_PACKET_BYTES = 512;

export interface GraphLimitNotice {
  readonly link: UUID;
  readonly limit: number;
}

export type GraphLimitPacket =
  | { kind: 'reached'; subscription: UUID; notice: GraphLimitNotice }
  | { kind: 'gap'; subscription: UUID };

export function graphLimitPacket(value: unknown, bytes: number): GraphLimitPacket | 'ignored' | null {
  const event = (value as { event?: unknown } | null)?.event;
  if (event !== 'graph_limit_reached' && event !== 'graph_limit_gap') return null;
  if (bytes > LIMIT_PACKET_BYTES) return 'ignored';
  try {
    if (event === 'graph_limit_gap') {
      const packet = object(value, ['event', 'subscription_id']);
      return { kind: 'gap', subscription: uuid(packet.subscription_id) };
    }
    const packet = object(value, ['event', 'subscription_id', 'link_id', 'limit']);
    return {
      kind: 'reached',
      subscription: uuid(packet.subscription_id),
      notice: { link: uuid(packet.link_id), limit: integer(packet.limit, 1, 100) },
    };
  } catch {
    return 'ignored';
  }
}

export function graphLimitSubscription(value: unknown): UUID | null {
  try {
    return uuid(object(value, ['subscription_id']).subscription_id);
  } catch {
    return null;
  }
}

const NOTICE_LIFETIME_MS = 4000;
const VISIBLE_NOTICES = 3;

export interface GraphLimitNoticeRow extends GraphLimitNotice {
  readonly id: number;
}

export class GraphLimitDisplay {
  private owner: UUID | null = null;
  private next = 0;
  private readonly entries = new Map<number, { row: GraphLimitNoticeRow; timer: ReturnType<typeof setTimeout> }>();

  constructor(private readonly changed: (rows: readonly GraphLimitNoticeRow[]) => void) {}

  receive(connection: UUID, notice: GraphLimitNotice): void {
    if (this.owner !== connection) {
      this.clear();
      this.owner = connection;
    }
    if (this.entries.size === VISIBLE_NOTICES) {
      const oldest = this.entries.keys().next().value;
      if (oldest !== undefined) this.remove(oldest);
    }
    const id = ++this.next;
    const timer = setTimeout(() => {
      this.remove(id);
      this.publish();
    }, NOTICE_LIFETIME_MS);
    this.entries.set(id, { row: { ...notice, id }, timer });
    this.publish();
  }

  retire(connection: UUID): void {
    if (this.owner === connection) this.clear();
  }

  clear(): void {
    this.owner = null;
    if (!this.entries.size) return;
    for (const { timer } of this.entries.values()) clearTimeout(timer);
    this.entries.clear();
    this.publish();
  }

  private remove(id: number): void {
    const entry = this.entries.get(id);
    if (!entry) return;
    clearTimeout(entry.timer);
    this.entries.delete(id);
  }

  private publish(): void {
    this.changed(Array.from(this.entries.values(), entry => entry.row));
  }
}
