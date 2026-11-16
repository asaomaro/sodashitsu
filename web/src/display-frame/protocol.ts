import { object, text, uuid, ProtocolError } from '../protocol';

export type Mode = 'static' | 'script';
export type Format = 'text' | 'markdown' | 'html' | 'script-html';
export type Fields = Record<string, string>;
export const CONTENT_BYTES = 2 * 1024 * 1024;
const nativeParse = JSON.parse.bind(JSON) as (raw: string, reviver?: (key: string, value: unknown, context?: { source?: string }) => unknown) => unknown;
const nativeBigInt = BigInt;
const nativeStringify = JSON.stringify.bind(JSON);
const finite = Number.isFinite.bind(Number), safeInteger = Number.isSafeInteger.bind(Number);
const integerLexeme = RegExp.prototype.test.bind(/^-?(?:0|[1-9][0-9]*)$/);
const invalid = (): never => { throw new ProtocolError(); };

export function mode(value: unknown): Mode { return value === 'static' || value === 'script' ? value : invalid(); }
export function actionName(value: unknown): string {
  const name = text(value, 64);
  return /^[A-Za-z0-9_.:-]{1,64}$/.test(name) ? name : invalid();
}
export function fields(value: unknown): Fields {
  if (!value || typeof value !== 'object' || Array.isArray(value)) invalid();
  const entries = Object.entries(value as Record<string, unknown>);
  if (entries.length > 64) invalid();
  const result: Fields = Object.create(null) as Fields;
  for (const [key, value] of entries) {
    text(key, 256);
    if ([...key].length < 1 || [...key].length > 64) invalid();
    result[key] = text(value, 8192);
  }
  text(nativeStringify(result), 8192);
  return result;
}
export interface Action { type: 'action'; action: string; data?: Fields }
export function action(value: unknown): Action {
  if (!value || typeof value !== 'object') invalid();
  const hasData = Object.hasOwn(value as object, 'data');
  const o = object(value, hasData ? ['type', 'action', 'data'] : ['type', 'action']);
  if (o.type !== 'action') invalid();
  return { type: 'action', action: actionName(o.action), ...(hasData ? { data: fields(o.data) } : {}) };
}

/** No Number fallback: standard reviver context is required even for small messages. */
export function exactJSONSupported(): boolean {
  let supported = false;
  nativeParse('9007199254740993', (_key, _value, context) => { supported = context?.source === '9007199254740993'; });
  return supported;
}

/** Validate the finite native JSON grammar/budgets before parsing, including duplicate keys. */
function checkJSON(raw: string): void {
  let at = 0, nodes = 0;
  const space = () => { while (/[\x20\t\r\n]/.test(raw[at] ?? '') && at < raw.length) at++; };
  const string = (): string => {
    const start = at++;
    while (at < raw.length) {
      const c = raw[at++]!;
      if (c === '"') return text(nativeParse(raw.slice(start, at)), 65536);
      if (c === '\\') at++;
    }
    return invalid();
  };
  const value = (depth: number): void => {
    space();
    if (++nodes > 4096 || depth > 8) invalid();
    const c = raw[at];
    if (c === '{' || c === '[') {
      at++; space();
      const end = c === '{' ? '}' : ']';
      const keys = new Set<string>();
      if (raw[at] === end) { at++; return; }
      for (;;) {
        if (c === '{') {
          if (raw[at] !== '"') invalid();
          const key = string();
          if (keys.has(key)) invalid();
          keys.add(key); space();
          if (raw[at++] !== ':') invalid();
        }
        value(depth + 1); space();
        if (raw[at] === end) { at++; return; }
        if (raw[at++] !== ',') invalid();
        space();
      }
    }
    if (c === '"') { string(); return; }
    const token = /^(?:true|false|null|-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?)/.exec(raw.slice(at));
    if (!token) return invalid();
    at += token[0].length;
  };
  value(1); space();
  if (at !== raw.length) invalid();
}
export function exactJSON(value: unknown): unknown {
  const raw = text(value, 65536);
  if (!exactJSONSupported()) invalid();
  try {
    checkJSON(raw);
    return nativeParse(raw, (_key, value, context) => {
      if (typeof value !== 'number') return value;
      const source = context?.source;
      if (!source || !finite(value)) return invalid();
      return integerLexeme(source) && !safeInteger(value) ? nativeBigInt(source) : value;
    });
  } catch { return invalid(); }
}

export interface Bootstrap { type: 'soda.display.hello' | 'soda.display.bind'; protocol: 1; mode: Mode; nonce: string }
export function bootstrap(value: unknown, type: Bootstrap['type'], expectedMode: Mode, nonce: string): Bootstrap {
  const o = object(value, ['type', 'protocol', 'mode', 'nonce']);
  if (o.type !== type || o.protocol !== 1 || mode(o.mode) !== expectedMode || uuid(o.nonce) !== nonce) invalid();
  return o as unknown as Bootstrap;
}
export type ParentMessage = { type: 'render'; format: Format; content: string }
  | { type: 'data'; data_json: string } | { type: 'ping'; id: string } | { type: 'close' };
export function parentMessage(value: unknown, expectedMode: Mode): ParentMessage {
  const type = (value as { type?: unknown } | null)?.type;
  if (type === 'close') { object(value, ['type']); return { type }; }
  if (type === 'ping') { const o = object(value, ['type', 'id']); return { type, id: uuid(o.id) }; }
  if (type === 'data' && expectedMode === 'script') {
    const o = object(value, ['type', 'data_json']);
    return { type, data_json: text(o.data_json, 65536) };
  }
  if (type === 'render') {
    const o = object(value, ['type', 'format', 'content']);
    if (expectedMode === 'script' ? o.format !== 'script-html' : !['text', 'markdown', 'html'].includes(o.format as string)) invalid();
    return { type, format: o.format as Format, content: text(o.content, CONTENT_BYTES) };
  }
  return invalid();
}
export type ChildMessage = { type: 'ready' } | { type: 'escape' } | { type: 'pong'; id: string }
  | { type: 'failed'; reason: 'render_failed' | 'unsupported' } | Action;
export function childMessage(value: unknown): ChildMessage {
  const type = (value as { type?: unknown } | null)?.type;
  if (type === 'action') return action(value);
  if (type === 'ready' || type === 'escape') { object(value, ['type']); return { type }; }
  if (type === 'pong') { const o = object(value, ['type', 'id']); return { type, id: uuid(o.id) }; }
  if (type === 'failed') {
    const o = object(value, ['type', 'reason']);
    if (o.reason !== 'render_failed' && o.reason !== 'unsupported') return invalid();
    return { type, reason: o.reason };
  }
  return invalid();
}
