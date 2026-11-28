import { appJSON } from './apps';
import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';

export type Locality = 'auto' | 'local' | 'remote';
export type Purpose = 'open' | 'download';
export interface Candidate { readonly kind: 'path' | 'file_uri'; readonly value: string }
export interface FileMetadata { readonly name: string; readonly size: number }
export type ResolveResult = { readonly kind: 'file'; readonly path: string; readonly revision: string; readonly size: number }
  | { readonly kind: 'directory'; readonly path: string; readonly revision: string }
  | { readonly kind: 'unavailable'; readonly code: string };
export interface Prepared { readonly action_id: UUID; readonly kind: 'file' | 'directory'; readonly expires_in_ms: number }
export interface OpenResult { readonly action_id: UUID; readonly state: string; readonly code: string | null }
export interface ActionResult extends OpenResult { readonly transport: { readonly state: string; readonly code: string | null } | null }
export interface TerminalFileInfo { readonly auto: 'local' | 'remote'; readonly opener: boolean; readonly download: boolean }
export interface TerminalFilePort {
  readonly remote: boolean;
  current(): boolean;
  info(): Promise<TerminalFileInfo>;
  resolve(candidates: readonly Candidate[], files?: readonly FileMetadata[] | null, signal?: AbortSignal): Promise<ResolveResult[]>;
  prepare(candidate: Candidate, resolved: Exclude<ResolveResult, { kind: 'unavailable' }>, purpose: Purpose, locality: Locality): Promise<Prepared>;
  open(id: UUID, locality: Locality): Promise<OpenResult>;
  status(id: UUID): Promise<ActionResult>;
  cancel(id: UUID): Promise<ActionResult>;
  downloadUrl(id: UUID): string;
}
export class TerminalFileError extends Error { constructor(readonly code: string) { super(code); } }
const codes = new Set(['not_found','changed','expired','size_limit','unsupported_kind','open_refused','drop_mismatch','busy','unavailable','open_unavailable','timeout','open_failed','io_failed']);
const states = new Set(['prepared','accepted','cancelled','expired','failed','handed_off','sent','interrupted','unknown']);
const encoder = new TextEncoder();
function choice<T extends string>(value: unknown, values: readonly T[]): T {
  if (typeof value !== 'string' || !values.includes(value as T)) throw new ProtocolError();
  return value as T;
}
function code(value: unknown): string { const result = text(value, 48); if (!codes.has(result)) throw new ProtocolError(); return result; }
function path(value: unknown): string { const result = text(value, 4096); if (!result.startsWith('/') || /[\p{Cc}]/u.test(result)) throw new ProtocolError(); return result; }
function revision(value: unknown): string { const result = text(value,64); if (!/^[0-9a-f]{64}$/.test(result)) throw new ProtocolError(); return result; }
function nullableCode(value: unknown): string | null { return value === null ? null : code(value); }
function parsed(raw: string, max = 32768): unknown { return appJSON(raw, max, 16, 1024); }
export function validateCandidates(candidates: readonly Candidate[]): void {
  if (!Array.isArray(candidates) || !candidates.length || candidates.length > 8) throw new ProtocolError();
  let total = 0;
  for (const candidate of candidates) {
    if (!candidate || !['path','file_uri'].includes(candidate.kind) || typeof candidate.value !== 'string') throw new ProtocolError();
    const size = encoder.encode(candidate.value).length;
    if (!size || size > (candidate.kind === 'path' ? 4096 : 16384)) throw new ProtocolError();
    total += size;
  }
  if (total > 12288) throw new ProtocolError();
}
export function parseInfo(raw: string): TerminalFileInfo {
  const value = object(parsed(raw), ['auto','opener','download']);
  const auto = choice(value.auto, ['local','remote','unknown'] as const);
  if (typeof value.opener !== 'boolean' || typeof value.download !== 'boolean') throw new ProtocolError();
  return { auto: auto === 'unknown' ? 'remote' : auto, opener: value.opener, download: value.download };
}
export function parseResolve(raw: string, count: number): ResolveResult[] {
  const value = object(parsed(raw), ['results']).results;
  if (!Array.isArray(value) || value.length !== count || value.length > 8) throw new ProtocolError();
  const results = value.map((item): ResolveResult => {
    const kind = (item as Record<string,unknown>)?.kind;
    if (kind === 'unavailable') { const o = object(item,['kind','code']); return { kind, code: code(o.code) }; }
    if (kind === 'directory') { const o = object(item,['kind','path','revision']); return { kind, path: path(o.path), revision: revision(o.revision) }; }
    if (kind === 'file') { const o = object(item,['kind','path','revision','size']); return { kind, path: path(o.path), revision: revision(o.revision), size: integer(o.size,0,Number.MAX_SAFE_INTEGER) }; }
    throw new ProtocolError();
  });
  if (results.reduce((n, item) => n + (item.kind === 'unavailable' ? 0 : encoder.encode(item.path).length), 0) > 12288) throw new ProtocolError();
  return results;
}
export function parsePrepared(raw: string, kind: 'file' | 'directory'): Prepared {
  const o = object(parsed(raw), ['action_id','kind','expires_in_ms']);
  const actual = choice(o.kind,['file','directory'] as const); if (actual !== kind) throw new ProtocolError();
  return { action_id: uuid(o.action_id), kind: actual, expires_in_ms: integer(o.expires_in_ms,0,30000) };
}
export function parseAction(raw: string, id: UUID, open: boolean, remote = false): ActionResult | OpenResult {
  const o = object(parsed(raw), open ? ['action_id','state','code'] : ['action_id','state','code','transport']);
  const action_id = uuid(o.action_id); if (action_id !== id) throw new ProtocolError();
  const state = text(o.state, 32); if (!states.has(state) || open && !['accepted','handed_off','failed','unknown'].includes(state)) throw new ProtocolError();
  const value = nullableCode(o.code);
  if (state === 'failed' ? value === null : state === 'interrupted' ? value !== null && value !== 'timeout' : value !== null) throw new ProtocolError();
  if (open) return { action_id, state, code: value };
  let transport: ActionResult['transport'] = null;
  if (o.transport !== null) {
    if (!remote) throw new ProtocolError();
    const t = object(o.transport,['state','code']);
    const state = choice(t.state,['streaming','sent','interrupted','failed','unknown'] as const);
    const c = nullableCode(t.code); if (state !== 'failed' && state !== 'interrupted' && c !== null) throw new ProtocolError();
    transport = { state, code: c };
  }
  return { action_id, state, code: value, transport };
}
export function parseTerminalError(status: number, raw: string): TerminalFileError | null {
  const allowed: Record<number,readonly string[]> = { 400:['invalid_request'],401:['authentication_required'],403:['origin_or_host_rejected'],404:['not_found'],409:['changed'],410:['expired'],413:['size_limit','input_limit'],422:['unsupported_kind','open_refused','drop_mismatch'],429:['busy','rate_limit'],503:['unavailable','open_unavailable'],504:['timeout','deadline'] };
  try { const outer = object(parsed(raw,1024),['error']); const c = text(object(outer.error,['code']).code,48); return allowed[status]?.includes(c) ? new TerminalFileError(c) : null; } catch { return null; }
}
