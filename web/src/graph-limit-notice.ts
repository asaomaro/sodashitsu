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
