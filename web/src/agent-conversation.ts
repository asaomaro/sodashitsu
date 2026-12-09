import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';
import { reportIdentity } from './session-tools';

export type ConversationKind = 'claude' | 'codex' | 'copilot' | 'agy' | 'muse' | 'grok' | 'cursor';
export interface ConversationSource { kind: ConversationKind; session_id: string }
export interface ConversationTarget { workspace_id: UUID; pane_id: UUID; run_id: UUID }
export interface ConversationCursor { offset: number; revision: string }
export interface ConversationMessage { id: string; role: 'user' | 'assistant'; text: string; at?: string }
export interface ConversationPage { kind: ConversationKind; session_id: string; messages: ConversationMessage[]; end: ConversationCursor; next: ConversationCursor | null; partial: boolean }
export type ConversationRequest = ConversationTarget & ConversationSource & { cursor?: ConversationCursor };

const MAX_OFFSET = 2 * 1024 * 1024 * 1024;
const MAX_FRAME = 1024 * 1024;
const encoder = new TextEncoder();
export function conversationIdentity(value: unknown): ConversationSource {
  return reportIdentity(value);
}
export function conversationCursor(value: unknown): ConversationCursor {
  const row = object(value, ['offset', 'revision']);
  const revision = text(row.revision, 64);
  if (!/^[0-9a-f]{64}$/.test(revision)) throw new ProtocolError();
  return { offset: integer(row.offset, 0, MAX_OFFSET), revision };
}
export function conversationRequest(target: ConversationTarget, source: ConversationSource, cursor?: ConversationCursor): ConversationRequest {
  const pane = object(target, ['workspace_id', 'pane_id', 'run_id']);
  return { workspace_id: uuid(pane.workspace_id), pane_id: uuid(pane.pane_id), run_id: uuid(pane.run_id),
    ...conversationIdentity(source), ...(cursor === undefined ? {} : { cursor: conversationCursor(cursor) }) };
}
export function conversationPage(value: unknown, source: ConversationSource, requestedCursor?: ConversationCursor): ConversationPage {
  const expected = conversationIdentity(source);
  const previous = requestedCursor === undefined ? undefined : conversationCursor(requestedCursor);
  const row = object(value, ['kind', 'session_id', 'messages', 'end', 'next', 'partial']);
  const identity = conversationIdentity({ kind: row.kind, session_id: row.session_id });
  if (identity.kind !== expected.kind || identity.session_id !== expected.session_id || typeof row.partial !== 'boolean' || !Array.isArray(row.messages) || row.messages.length > 100 || encoder.encode(JSON.stringify(value)).length > MAX_FRAME) throw new ProtocolError();
  const end = conversationCursor(row.end);
  const next = row.next === null ? null : conversationCursor(row.next);
  const start = previous?.offset ?? 0;
  if (end.offset < start || (previous && end.offset === start && end.revision !== previous.revision) ||
      (next && (next.offset !== end.offset || next.revision !== end.revision || end.offset === start))) throw new ProtocolError();
  let last = -1;
  // agent-usage conversation::record assigns IDs from the source and byte position.
  const prefix = `${identity.kind}:${identity.session_id}:`;
  const messages = row.messages.map((value): ConversationMessage => {
    const hasAt = !!value && typeof value === 'object' && Object.hasOwn(value, 'at');
    const message = object(value, hasAt ? ['id', 'role', 'text', 'at'] : ['id', 'role', 'text']);
    const id = text(message.id, 256);
    const suffix = id.startsWith(prefix) ? id.slice(prefix.length) : '';
    if (!/^(0|[1-9][0-9]*)$/.test(suffix)) throw new ProtocolError();
    const position = Number(suffix);
    if (!Number.isSafeInteger(position) || position < start || position >= end.offset || position <= last) throw new ProtocolError();
    last = position;
    if (message.role !== 'user' && message.role !== 'assistant') throw new ProtocolError();
    // The reader truncates at 8192 UTF-16 code units, not UTF-8 bytes.
    const body = text(message.text, 8192 * 4);
    if (body.length > 8192) throw new ProtocolError();
    return { id, role: message.role, text: body, ...(hasAt ? { at: text(message.at, 64) } : {}) };
  });
  return { ...identity, messages, end, next, partial: row.partial };
}
