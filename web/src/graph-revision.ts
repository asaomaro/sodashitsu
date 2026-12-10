import { integer, object, ProtocolError, uuid, type UUID } from './protocol';

export type GraphRevisionState =
  | { kind: 'current'; revision: number }
  | { kind: 'unread' | 'readback_required' };

export type GraphRevisionUpdate =
  | GraphRevisionState
  | { kind: 'unavailable' | 'authentication_required' }
  | { kind: 'catalog_changed'; scope:'catalog'|'catalog_refresh'|'observations' };

interface GraphRevisionPacket {
  subscription: UUID;
  state: GraphRevisionState;
}

function revisionState(value: unknown): GraphRevisionState {
  const kind = (value as { kind?: unknown } | null)?.kind;
  switch (kind) {
    case 'current':
      return { kind, revision: integer(object(value, ['kind', 'revision']).revision, 0, Number.MAX_SAFE_INTEGER) };
    case 'unread':
    case 'readback_required':
      object(value, ['kind']);
      return { kind };
    default:
      throw new ProtocolError();
  }
}

export function graphRevisionSubscription(value: unknown): GraphRevisionPacket {
  const packet = object(value, ['subscription_id', 'state']);
  return { subscription: uuid(packet.subscription_id), state: revisionState(packet.state) };
}

export function graphRevisionPacket(value: unknown, wireBytes: number): GraphRevisionPacket | null {
  if ((value as { event?: unknown } | null)?.event !== 'graph_settings_changed') return null;
  if (wireBytes > 4096) throw new ProtocolError();
  const packet = object(value, ['event', 'subscription_id', 'state']);
  return { subscription: uuid(packet.subscription_id), state: revisionState(packet.state) };
}
