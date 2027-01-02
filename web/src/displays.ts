import { integer, object, ProtocolError, text, uuid, type UUID } from './protocol';
import { action as frameAction, type Action, type Format } from './display-frame/protocol';

export interface DisplayTarget { pane_id: UUID; id: UUID; version: UUID }
export type DisplayOwner = { run_id: UUID; scope: 'pane' }
  | { run_id: UUID; extension_id: string; scope: 'user' | 'project' };
export interface DisplayMetadata extends DisplayTarget {
  name: string; owner: DisplayOwner;
  dock?: 'right' | 'left' | 'top' | 'bottom' | 'float'; edge?: 'top' | 'bottom';
  kind: 'panel' | 'band'; format: Format; title: string | null; size: number; collapsed: boolean; expires_at_ms: number | null;
}
export interface DisplayCapabilities { panel: boolean; band: boolean; actions: boolean; script_html: boolean; collapse: boolean }
export interface DisplayPreferences { schema_version: 1; version: UUID; script_html_enabled: boolean }
export type DisplayAction = Omit<Action, 'type'>;
export type DisplayReport = 'navigated' | 'unresponsive' | 'focus_steal' | 'render_failed';
export type DisplayIntent = { kind: 'action'; target: DisplayTarget; action: string; data?: Record<string, string> }
  | { kind: 'dismiss'; target: DisplayTarget } | { kind: 'report'; target: DisplayTarget; reason: DisplayReport }
  | { kind: 'settings'; version: UUID; script_html_enabled: boolean };
export type DisplayOperationKind = DisplayIntent['kind'];
export interface DisplayOperation {
  operation_id: UUID; status: 'queued' | 'running' | 'uncertain' | 'succeeded' | 'rejected';
  effect: 'none' | 'applied' | 'enqueued' | 'unknown'; cleanup_incomplete: boolean;
  error: 'unauthorized' | 'not_found' | 'conflict' | 'busy' | 'closed' | 'invalid_input' | 'rate_limit' | 'persistence_failed' | 'unavailable' | 'internal' | null;
  result: { enqueued: true } | { closed: true } | { preferences: DisplayPreferences; changed: boolean } | null;
}
export type DisplayPacket = { event: 'displays_changed'; subscription: UUID; message_id: UUID; epoch: UUID; displays: DisplayMetadata[] }
  | { event: 'display_message'; subscription: UUID; message_id: UUID; pane_id: UUID; id: UUID; version: UUID; data_json: string };
const fail = (): never => { throw new ProtocolError(); };
const bool = (v: unknown): boolean => typeof v === 'boolean' ? v : fail();
const choice = <T extends string>(v: unknown, values: readonly T[]): T => typeof v === 'string' && values.includes(v as T) ? v as T : fail();
const nullable = <T>(v: unknown, read: (v: unknown) => T): T | null => v === null ? null : read(v);
const TARGET = ['pane_id', 'id', 'version'] as const;
export function displayTarget(value: unknown): DisplayTarget {
  const o = object(value, TARGET); return { pane_id: uuid(o.pane_id), id: uuid(o.id), version: uuid(o.version) };
}
export function sameDisplay(a: DisplayTarget, b: DisplayTarget): boolean { return a.pane_id === b.pane_id && a.id === b.id && a.version === b.version; }
export function displayKey(value: DisplayTarget): string { return `${value.pane_id}/${value.id}/${value.version}`; }
function displayOwner(value: unknown): DisplayOwner {
  const scope = choice((value as { scope?: unknown } | null)?.scope, ['pane', 'user', 'project']);
  if (scope === 'pane') {
    const owner = object(value, ['run_id', 'scope']);
    return { run_id: uuid(owner.run_id), scope };
  }
  const owner = object(value, ['run_id', 'extension_id', 'scope']);
  const extension_id = text(owner.extension_id, 64);
  if (!extension_id || /[\u0000-\u001f\u007f-\u009f]/.test(extension_id)) fail();
  return { run_id: uuid(owner.run_id), extension_id, scope };
}
export function displayMetadata(value: unknown): DisplayMetadata {
  const optional = value && typeof value === 'object' && !Array.isArray(value) ? ['dock', 'edge'].filter(k => Object.hasOwn(value, k)) : [];
  const o = object(value, [...TARGET, 'name', 'owner', 'kind', 'format', 'title', 'size', 'collapsed', 'expires_at_ms', ...optional]);
  const name = text(o.name, 32); if (!/^[A-Za-z0-9_-]{1,32}$/.test(name)) fail();
  const kind = choice(o.kind, ['panel', 'band']);
  if ((kind !== 'panel' && Object.hasOwn(o, 'dock')) || (kind !== 'band' && Object.hasOwn(o, 'edge'))) fail();
  const placement = { ...(Object.hasOwn(o, 'dock') ? { dock: choice(o.dock, ['right', 'left', 'top', 'bottom', 'float']) } : {}), ...(Object.hasOwn(o, 'edge') ? { edge: choice(o.edge, ['top', 'bottom']) } : {}) };
  const title = nullable(o.title, v => {
    const s = text(v, 320);
    if ([...s].length > 80 || /[\u0000-\u001f\u007f-\u009f\u061c\u200e\u200f\u2028-\u202e\u2066-\u2069]/.test(s)) fail();
    return s;
  });
  return { pane_id: uuid(o.pane_id), id: uuid(o.id), version: uuid(o.version), name,
    owner: displayOwner(o.owner), ...placement,
    kind, format: choice(o.format, ['text', 'markdown', 'html', 'script-html']), title,
    size: kind === 'panel' ? integer(o.size, 160, 800) : integer(o.size, 24, 96), collapsed: bool(o.collapsed),
    expires_at_ms: nullable(o.expires_at_ms, v => integer(v, 0, Number.MAX_SAFE_INTEGER)) };
}
export function displayCapabilities(value: unknown): DisplayCapabilities {
  const o = object(value, ['panel', 'band', 'actions', 'script_html', 'collapse']);
  return { panel: bool(o.panel), band: bool(o.band), actions: bool(o.actions), script_html: bool(o.script_html), collapse: bool(o.collapse) };
}
export function displayPanes(value: unknown): UUID[] {
  if (!Array.isArray(value) || value.length > 64) return fail();
  const panes = value.map(uuid); if (new Set(panes).size !== panes.length) fail(); return panes;
}
/** Null means a different packet family; the existing PTY parser keeps its own budgets. */
export function displayPacket(value: unknown, wireBytes: number): DisplayPacket | null {
  const event = (value as { event?: unknown } | null)?.event;
  if (event !== 'displays_changed' && event !== 'display_message') return null;
  integer(wireBytes, 1, event === 'displays_changed' ? 128 * 1024 : 4 * 1024 * 1024);
  if (event === 'displays_changed') {
    const o = object(value, ['event', 'subscription', 'message_id', 'epoch', 'displays']);
    if (!Array.isArray(o.displays) || o.displays.length > 64) return fail();
    const displays = o.displays.map(displayMetadata);
    if (new Set(displays.map(m => m.id)).size !== displays.length) fail();
    return { event, subscription: uuid(o.subscription), message_id: uuid(o.message_id), epoch: uuid(o.epoch), displays };
  }
  const o = object(value, ['event', 'subscription', 'message_id', ...TARGET, 'data_json']);
  // This is an encoded native JSON string. Only the frame codec interprets its numbers.
  return { event, subscription: uuid(o.subscription), message_id: uuid(o.message_id), pane_id: uuid(o.pane_id), id: uuid(o.id), version: uuid(o.version), data_json: text(o.data_json, 1024 * 1024) };
}
export function displaySubscribe(value: unknown): UUID { return uuid(object(value, ['subscription']).subscription); }
export function displayFrameReply(value: unknown): boolean { return bool(object(value, ['registered']).registered); }
export function displayFrame(subscription: UUID, target: DisplayTarget, state: 'ready' | 'closed') {
  return { subscription: uuid(subscription), ...displayTarget(target), state: choice(state, ['ready', 'closed']) };
}
export function displayAck(subscription: UUID, message_id: UUID) { return { subscription: uuid(subscription), message_id: uuid(message_id) }; }
export function displayPreferences(value: unknown): DisplayPreferences {
  const o = object(value, ['schema_version', 'version', 'script_html_enabled']);
  integer(o.schema_version, 1, 1); return { schema_version: 1, version: uuid(o.version), script_html_enabled: bool(o.script_html_enabled) };
}
export function displayAction(value: unknown): DisplayAction {
  const hasData = !!value && typeof value === 'object' && Object.hasOwn(value, 'data');
  const o = object(value, hasData ? ['action', 'data'] : ['action']);
  const a = frameAction({ type: 'action', ...o });
  return { action: a.action, ...(a.data === undefined ? {} : { data: a.data }) };
}
export function displayIntent(value: unknown): DisplayIntent {
  const kind = choice((value as { kind?: unknown } | null)?.kind, ['action', 'dismiss', 'report', 'settings']);
  if (kind === 'settings') {
    const o = object(value, ['kind', 'version', 'script_html_enabled']);
    return { kind, version: uuid(o.version), script_html_enabled: bool(o.script_html_enabled) };
  }
  if (kind === 'action') {
    const data = !!value && Object.hasOwn(value, 'data');
    const o = object(value, ['kind', 'target', 'action', ...(data ? ['data'] : [])]);
    return { kind, target: displayTarget(o.target), ...displayAction({ action: o.action, ...(data ? { data: o.data } : {}) }) };
  }
  const o = object(value, ['kind', 'target', ...(kind === 'report' ? ['reason'] : [])]);
  return kind === 'dismiss' ? { kind, target: displayTarget(o.target) }
    : { kind, target: displayTarget(o.target), reason: choice(o.reason, ['navigated', 'unresponsive', 'focus_steal', 'render_failed']) };
}
export function displayMutationBody(operation_id: UUID, input: DisplayIntent): string {
  const id = uuid(operation_id), intent = displayIntent(input);
  let body: unknown;
  switch (intent.kind) {
    case 'settings': body = { operation_id: id, version: intent.version, script_html_enabled: intent.script_html_enabled }; break;
    case 'action': body = { operation_id: id, ...intent.target, action: intent.action, ...(intent.data === undefined ? {} : { data: intent.data }) }; break;
    case 'dismiss': body = { operation_id: id, ...intent.target }; break;
    case 'report': body = { operation_id: id, ...intent.target, reason: intent.reason }; break;
  }
  return text(JSON.stringify(body), intent.kind === 'action' ? 16384 : 8192);
}
export function displayOperation(value: unknown, kind: DisplayOperationKind): DisplayOperation {
  choice(kind, ['action', 'dismiss', 'report', 'settings']);
  const o = object(value, ['operation_id', 'status', 'effect', 'cleanup_incomplete', 'error', 'result']);
  const status = choice(o.status, ['queued', 'running', 'uncertain', 'succeeded', 'rejected']);
  const effect = choice(o.effect, ['none', 'applied', 'enqueued', 'unknown']);
  const cleanup_incomplete = bool(o.cleanup_incomplete);
  const error = nullable(o.error, v => choice(v, ['unauthorized', 'not_found', 'conflict', 'busy', 'closed', 'invalid_input', 'rate_limit', 'persistence_failed', 'unavailable', 'internal'] as const));
  let result: DisplayOperation['result'] = null;
  if (o.result !== null) {
    if (kind === 'settings') {
      const r = object(o.result, ['preferences', 'changed']); result = { preferences: displayPreferences(r.preferences), changed: bool(r.changed) };
      if (result.changed !== (effect === 'applied')) fail();
    } else {
      const field = kind === 'action' ? 'enqueued' : 'closed';
      if (object(o.result, [field])[field] !== true) fail();
      result = field === 'enqueued' ? { enqueued: true } : { closed: true };
    }
  }
  if (status === 'queued' && (effect !== 'none' || error !== null || cleanup_incomplete || result !== null)) fail();
  if (status === 'running' && (effect !== 'unknown' || error !== null || cleanup_incomplete || result !== null)) fail();
  if (status === 'uncertain') {
    if (kind === 'settings' && result !== null) { if (error === null || !['unknown', 'applied'].includes(effect)) fail(); }
    else if (effect !== 'unknown' || error !== null || cleanup_incomplete || result !== null) fail();
  }
  if (status === 'rejected' && (effect !== 'none' || error === null || kind !== 'settings' && result !== null)) fail();
  if (status === 'succeeded') {
    if (error !== null || cleanup_incomplete || result === null) fail();
    if (kind === 'settings' ? !['none', 'applied'].includes(effect) : effect !== (kind === 'action' ? 'enqueued' : 'applied')) fail();
  }
  return { operation_id: uuid(o.operation_id), status, effect, cleanup_incomplete, error, result };
}
export function displayOperationSettled(value: DisplayOperation): boolean {
  return value.status === 'succeeded' || value.status === 'rejected' || value.error !== null || value.result !== null;
}
