import { integer, object, text, uuid, ProtocolError } from '../protocol';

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
export interface PrefixChord { key:string; ctrl:boolean; alt:boolean; shift:boolean; meta:boolean }
export interface RelayKey extends PrefixChord { code:string }
function flag(value:unknown):boolean { return typeof value === 'boolean' ? value : invalid(); }
export function prefixChord(value:unknown):PrefixChord {
  const o=object(value,['key','ctrl','alt','shift','meta']);
  const key=text(o.key,32); if(!key.length) invalid();
  return {key,ctrl:flag(o.ctrl),alt:flag(o.alt),shift:flag(o.shift),meta:flag(o.meta)};
}
export function relayKey(value:unknown):RelayKey {
  const o=object(value,['key','code','ctrl','alt','shift','meta']);
  const key=text(o.key,32),code=text(o.code,32);if(!key.length) invalid();
  return {key,code,ctrl:flag(o.ctrl),alt:flag(o.alt),shift:flag(o.shift),meta:flag(o.meta)};
}
export type ParentMessage = { type: 'render'; format: Format; content: string; direct?:true; prefix?:PrefixChord }
  | {type:'prefix-update';prefix:PrefixChord} | { type: 'data'; data_json: string } | { type: 'ping'; id: string } | { type: 'prefix-state'; request_id:number; pending:boolean } | { type: 'close' };
export function parentMessage(value: unknown, expectedMode: Mode): ParentMessage {
  const type = (value as { type?: unknown } | null)?.type;
  if (type === 'close') { object(value, ['type']); return { type }; }
  if (type === 'ping') { const o = object(value, ['type', 'id']); return { type, id: uuid(o.id) }; }
  if(type==='prefix-update' && expectedMode==='script'){const o=object(value,['type','prefix']);return {type,prefix:prefixChord(o.prefix)};}
  if (type === 'prefix-state' && expectedMode === 'script') { const o=object(value,['type','request_id','pending']);return {type,request_id:integer(o.request_id,1,4294967295),pending:flag(o.pending)}; }
  if (type === 'data' && expectedMode === 'script') {
    const o = object(value, ['type', 'data_json']);
    return { type, data_json: text(o.data_json, 65536) };
  }
  if (type === 'render') {
    const direct=!!value && typeof value==='object' && Object.hasOwn(value,'direct');
    const o = object(value, direct ? ['type','format','content','direct','prefix'] : ['type', 'format', 'content']);
    if(direct && (expectedMode!=='script'||o.direct!==true)) invalid();
    if (expectedMode === 'script' ? o.format !== 'script-html' : !['text', 'markdown', 'html'].includes(o.format as string)) invalid();
    return { type, format: o.format as Format, content: text(o.content, CONTENT_BYTES), ...(direct ? {direct:true as const,prefix:prefixChord(o.prefix)} : {}) };
  }
  return invalid();
}
export type ChildMessage = {type:'prefix-start';request_id:number}|{type:'prefix-key';request_id:number;input:RelayKey}|{type:'direct-activity'}|{ type: 'ready' } | { type: 'escape' } | { type: 'pong'; id: string }
  | { type: 'failed'; reason: 'render_failed' | 'unsupported' } | Action;
export function childMessage(value: unknown): ChildMessage {
  const type = (value as { type?: unknown } | null)?.type;
  if (type === 'action') return action(value);
  if(type==='direct-activity'){object(value,['type']);return {type};}
  if(type==='prefix-start'){const o=object(value,['type','request_id']);return {type,request_id:integer(o.request_id,1,4294967295)};}
  if(type==='prefix-key'){const o=object(value,['type','request_id','input']);return {type,request_id:integer(o.request_id,1,4294967295),input:relayKey(o.input)};}
  if (type === 'ready' || type === 'escape') { object(value, ['type']); return { type }; }
  if (type === 'pong') { const o = object(value, ['type', 'id']); return { type, id: uuid(o.id) }; }
  if (type === 'failed') {
    const o = object(value, ['type', 'reason']);
    if (o.reason !== 'render_failed' && o.reason !== 'unsupported') return invalid();
    return { type, reason: o.reason };
  }
  return invalid();
}
