import { integer, object, ProtocolError, uuid, type UUID } from './protocol';

const maximumOrigins = 512;

export interface GraphForkOrigin {
  source_pane_id: UUID;
  child_pane_id: UUID;
}

export interface GraphForkOrigins {
  revision: number;
  origins: readonly GraphForkOrigin[];
}

export function graphForkOrigins(value: unknown): GraphForkOrigins {
  const { revision, origins } = object(value, ['revision', 'origins']);
  if (!Array.isArray(origins) || origins.length > maximumOrigins) throw new ProtocolError();
  const children = new Set<UUID>();
  const pairs = origins.map(entry => {
    const fields = object(entry, ['source_pane_id', 'child_pane_id']);
    const source = uuid(fields.source_pane_id), child = uuid(fields.child_pane_id);
    if (source === child || children.has(child)) throw new ProtocolError();
    children.add(child);
    return { source_pane_id: source, child_pane_id: child };
  });
  return { revision: integer(revision, 0, Number.MAX_SAFE_INTEGER), origins: pairs };
}
