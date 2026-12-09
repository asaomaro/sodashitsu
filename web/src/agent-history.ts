import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';
import { forkPane, type ForkPane } from './agent-fork';

export type HistoryEngine = 'claude' | 'codex' | 'copilot' | 'agy' | 'muse' | 'grok' | 'cursor';
export interface HistorySession {
  kind: HistoryEngine;
  session_id: string;
  title: string;
  cwd: string | null;
  updated_at: number;
}
export interface HistoryCatalogue { sessions: HistorySession[]; partial: boolean }
export interface HistoryChild extends ForkPane { tab_id: UUID }
export interface HistoryQuery { kind?: HistoryEngine; query?: string; limit?: number }

function engine(value: unknown): HistoryEngine {
  if (value !== 'claude' && value !== 'codex' && value !== 'copilot' && value !== 'agy' && value !== 'muse' && value !== 'grok' && value !== 'cursor') throw new ProtocolError();
  return value;
}
function sessionId(value: unknown, kind: HistoryEngine): string {
  const id = text(value, 128);
  if (!/^[a-zA-Z0-9_][a-zA-Z0-9_-]{0,127}$/.test(id)) throw new ProtocolError();
  if ((kind === 'copilot' || kind === 'agy' || kind === 'grok' || kind === 'cursor') && (!/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(id) || /^0{8}-0{4}-0{4}-0{4}-0{12}$/.test(id))) throw new ProtocolError();
  if (kind === 'muse' && !/^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i.test(id)) throw new ProtocolError();
  return id;
}
export function historySession(value: unknown): HistorySession {
  const row = object(value, ['kind', 'session_id', 'title', 'cwd', 'updated_at']);
  const kind = engine(row.kind);
  return { kind, session_id: sessionId(row.session_id, kind), title: text(row.title, 1048576),
    cwd: row.cwd === null ? null : text(row.cwd, 1048576),
    updated_at: integer(row.updated_at, Number.MIN_SAFE_INTEGER, Number.MAX_SAFE_INTEGER) };
}
export function historyCatalogue(value: unknown): HistoryCatalogue {
  const row = object(value, ['sessions', 'partial']);
  if (!Array.isArray(row.sessions) || row.sessions.length > 200 || typeof row.partial !== 'boolean') throw new ProtocolError();
  return { sessions: row.sessions.map(historySession), partial: row.partial };
}
export function historyQuery(value: HistoryQuery): HistoryQuery {
  const query = value.query ?? '';
  if (typeof query !== 'string' || query.length > 200 || /[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/u.test(query)) throw new ProtocolError();
  const limit = value.limit ?? 100;
  integer(limit, 1, 200);
  return { ...(value.kind === undefined ? {} : { kind: engine(value.kind) }), query, limit };
}
export function historyChild(value: unknown, source: ForkPane): HistoryChild {
  const row = object(value, ['workspace_id', 'tab_id', 'pane_id', 'run_id']);
  const child = { workspace_id: uuid(row.workspace_id), tab_id: uuid(row.tab_id), pane_id: uuid(row.pane_id), run_id: uuid(row.run_id) };
  if (new Set(Object.values(child)).size !== 4 || child.workspace_id !== source.workspace_id ||
      [source.pane_id, source.run_id].includes(child.pane_id) || [source.pane_id, source.run_id].includes(child.run_id)) throw new ProtocolError();
  return child;
}
export function historyResumeParams(source: ForkPane, session: HistorySession) {
  const target = forkPane(source);
  const kind = engine(session.kind);
  return { ...target, kind, session_id: sessionId(session.session_id, kind) };
}
