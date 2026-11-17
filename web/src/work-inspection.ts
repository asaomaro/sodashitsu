/** Current readonly inspection contract. Candidate metadata grants no execution. */
import {appJSON} from './apps';
import {filePath, fileText, fileHash} from './files';
import {integer, object, ProtocolError, text, uuid, type UUID} from './protocol';

export const WORK_SMALL_BYTES = 16 * 1024;
export const WORK_LARGE_BYTES = 3 * 1024 * 1024 + WORK_SMALL_BYTES;
export type WorkKind = 'claude' | 'codex';
export interface WorkSource { readonly role: 'project' | 'user' | 'engine' | 'admin'; readonly ancestor: number | null }
export interface WorkRule { readonly id: UUID; readonly source: WorkSource; readonly path: string; readonly version: string }
export interface WorkSkill extends WorkRule {
  readonly name: string; readonly description: string;
  readonly name_default: boolean; readonly description_default: boolean; readonly nonstandard_name: boolean;
}
export type WorkDiagnosticCode = 'limit' | 'unreadable' | 'unsupported' | 'invalid_metadata' | 'invalid_source';
export interface WorkCatalogue {
  readonly catalogue_id: UUID; readonly workspace_id: UUID; readonly kind: WorkKind;
  readonly expires_at: number; readonly partial: boolean; readonly duplicates: number;
  readonly diagnostics: readonly Readonly<{code: WorkDiagnosticCode; count: number}>[];
  readonly skills: readonly WorkSkill[]; readonly rules: readonly WorkRule[];
}
export interface WorkRead { readonly catalogue_id: UUID; readonly item_id: UUID; readonly path: string | null; readonly version: string; readonly text: string }
export type WorkRequest = {kind: 'inspect'; workspace_id: UUID; agent: WorkKind}
  | {kind: 'read'; catalogue_id: UUID; item_id: UUID; path: string | null};
const fail = (): never => { throw new ProtocolError(); };
const choice = <T extends string>(v: unknown, values: readonly T[]): T => typeof v === 'string' && values.includes(v as T) ? v as T : fail();
const bool = (v: unknown): boolean => typeof v === 'boolean' ? v : fail();
const count = (v: unknown, max: number, min = 0): number => Object.is(v, -0) ? fail() : integer(v, min, max);
function array<T>(v: unknown, max: number, read: (v: unknown) => T): readonly T[] {
  return Array.isArray(v) && v.length <= max ? Object.freeze(v.map(read)) : fail();
}
function version(v: unknown): string { const s = text(v, 64); return /^[0-9a-f]{64}$/.test(s) ? s : fail(); }
function metadata(v: unknown, maximum: number, description = false): string {
  const s = text(v, maximum * 4);
  if ([...s].length > maximum || /^\p{White_Space}*$/u.test(s)) fail();
  for (const c of s) {
    const cp = c.codePointAt(0)!;
    if ((cp <= 31 || cp >= 127 && cp <= 159) && (!description || !['\n', '\r', '\t'].includes(c))) fail();
  }
  return s;
}
export function workKind(v: unknown): WorkKind { return choice(v, ['claude', 'codex']); }
export function workSource(v: unknown): WorkSource {
  const o = object(v, ['role', 'ancestor']);
  const role = choice(o.role, ['project', 'user', 'engine', 'admin']);
  const ancestor = o.ancestor === null ? null : count(o.ancestor, 16);
  if ((role === 'project') !== (ancestor !== null)) fail();
  return Object.freeze({role, ancestor});
}
function rule(v: unknown): WorkRule {
  const o = object(v, ['id', 'source', 'path', 'version']);
  return Object.freeze({id: uuid(o.id), source: workSource(o.source), path: filePath(o.path), version: version(o.version)});
}
function skill(v: unknown): WorkSkill {
  const o = object(v, ['id', 'source', 'path', 'version', 'name', 'description', 'name_default', 'description_default', 'nonstandard_name']);
  const name = metadata(o.name, 64), description = metadata(o.description, 1024, true);
  const nonstandard_name = bool(o.nonstandard_name);
  if (nonstandard_name !== !/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(name)) fail();
  return Object.freeze({id: uuid(o.id), source: workSource(o.source), path: filePath(o.path), version: version(o.version), name, description,
    name_default: bool(o.name_default), description_default: bool(o.description_default), nonstandard_name});
}
export function workJSON(raw: string, maximum = WORK_LARGE_BYTES): unknown {
  return appJSON(raw, maximum, 6, maximum === WORK_SMALL_BYTES ? 64 : 20000);
}
function budget(v: unknown, maximum = WORK_LARGE_BYTES): void { workJSON(JSON.stringify(v), maximum); }
export function workCatalogue(v: unknown): WorkCatalogue {
  const o = object(v, ['catalogue_id', 'workspace_id', 'kind', 'expires_at', 'partial', 'diagnostics', 'duplicates', 'skills', 'rules']);
  const diagnostics = array(o.diagnostics, 5, v => {
    const d = object(v, ['code', 'count']);
    return Object.freeze({code: choice(d.code, ['limit', 'unreadable', 'unsupported', 'invalid_metadata', 'invalid_source']), count: count(d.count, 4096, 1)});
  });
  const result: WorkCatalogue = Object.freeze({catalogue_id: uuid(o.catalogue_id), workspace_id: uuid(o.workspace_id), kind: workKind(o.kind),
    expires_at: count(o.expires_at, Number.MAX_SAFE_INTEGER, 1), partial: bool(o.partial), diagnostics, duplicates: count(o.duplicates, 2000),
    skills: array(o.skills, 256, skill), rules: array(o.rules, 64, rule)});
  if (result.catalogue_id === result.workspace_id || result.partial === (diagnostics.length === 0)
    || new Set(diagnostics.map(d => d.code)).size !== diagnostics.length) fail();
  const ids = new Set([result.catalogue_id, result.workspace_id]);
  for (const item of [...result.skills, ...result.rules]) {
    if (ids.has(item.id)) fail(); ids.add(item.id);
    if (result.kind === 'claude' && ['engine', 'admin'].includes(item.source.role)) fail();
  }
  if (result.kind === 'codex' && result.skills.some(s => s.name_default || s.description_default)) fail();
  budget(result); return result;
}
export function workResource(v: unknown): string | null {
  if (v === null) return null;
  const path = filePath(v); return path === 'SKILL.md' ? fail() : path;
}
export function workRead(v: unknown): WorkRead {
  const o = object(v, ['catalogue_id', 'item_id', 'path', 'version', 'text']);
  const result = Object.freeze({catalogue_id: uuid(o.catalogue_id), item_id: uuid(o.item_id), path: workResource(o.path), version: version(o.version), text: fileText(o.text)});
  if (result.catalogue_id === result.item_id) fail(); budget(result); return result;
}
export async function verifiedWorkRead(v: unknown): Promise<WorkRead> {
  const result = workRead(v); if (await fileHash(result.text) !== result.version) fail(); return result;
}
export function workBody(input: WorkRequest): string {
  const kind = choice(input?.kind, ['inspect', 'read']); let value: unknown;
  if (kind === 'inspect') {
    const o = object(input, ['kind', 'workspace_id', 'agent']); value = {workspace_id: uuid(o.workspace_id), kind: workKind(o.agent)};
  } else {
    const o = object(input, ['kind', 'catalogue_id', 'item_id', 'path']);
    value = {catalogue_id: uuid(o.catalogue_id), item_id: uuid(o.item_id), path: workResource(o.path)};
  }
  budget(value, WORK_SMALL_BYTES); return JSON.stringify(value);
}
export function workErrorCode(status: number, raw: string): string {
  const envelope = object(workJSON(raw, WORK_SMALL_BYTES), ['error']);
  const code = text(object(envelope.error, ['code']).code, 64);
  const allowed: Record<number, readonly string[]> = {
    400: ['work_invalid'], 401: ['authentication_required'], 403: ['origin_or_host_rejected'], 404: ['work_not_found'],
    405: ['method_not_allowed'], 409: ['work_stale', 'work_changed', 'work_unsupported'], 413: ['input_limit'],
    429: ['work_busy'], 503: ['work_cancelled', 'work_io', 'work_internal', 'unavailable'], 504: ['work_timeout', 'deadline'],
  };
  if (!allowed[status]?.includes(code)) fail();
  return code === 'authentication_required' ? 'unauthorized' : code === 'origin_or_host_rejected' ? 'forbidden' : code === 'input_limit' ? 'observation_limit' : code;
}
