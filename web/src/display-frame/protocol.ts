import { integer, uuid, ProtocolError } from '../protocol';

// Capture primitives before author code executes in the opaque child realm.
const nativeKeys=Object.keys,nativeHasOwn=Object.hasOwn,nativeIsArray=Array.isArray,nativeCreate=Object.create;
const nativeApply=Reflect.apply.bind(Reflect),nativeEncode=TextEncoder.prototype.encode,encoder=new TextEncoder();
const nativeCharCode=String.prototype.charCodeAt,nativeVarTest=RegExp.prototype.test.bind(/^--soda-[a-z0-9-]{1,64}$/);
function object(value:unknown,keys:readonly string[]):Record<string,unknown>{
  if(!value||typeof value!=='object'||nativeIsArray(value))throw new ProtocolError();
  const record=value as Record<string,unknown>,names=nativeKeys(record);
  if(names.length!==keys.length)throw new ProtocolError();
  for(let i=0;i<keys.length;i++)if(!nativeHasOwn(record,keys[i]!))throw new ProtocolError();
  return record;
}
function text(value:unknown,maximum=4096):string {
  if(typeof value!=='string'||value.length>maximum)throw new ProtocolError();
  for(let i=0;i<value.length;i++){
    const c=nativeApply(nativeCharCode,value,[i]) as number;
    if(c>=0xd800&&c<=0xdbff){const n=nativeApply(nativeCharCode,value,[++i]) as number;if(!(n>=0xdc00&&n<=0xdfff))throw new ProtocolError();}
    else if(c>=0xdc00&&c<=0xdfff)throw new ProtocolError();
  }
  if((nativeApply(nativeEncode,encoder,[value]) as Uint8Array).length>maximum)throw new ProtocolError();
  return value;
}
export type Mode = 'static' | 'script';
export type Format = 'text' | 'markdown' | 'html' | 'script-html';
export type Fields = Record<string, string>;
export const CONTENT_BYTES = 2 * 1024 * 1024;
export const SEND_BYTES = 1024 * 1024;
const nativeParse = JSON.parse.bind(JSON) as (raw: string, reviver?: (key: string, value: unknown, context?: { source?: string }) => unknown) => unknown;
const nativeBigInt = BigInt;
const nativeStringify = JSON.stringify.bind(JSON);
const abs = Math.abs.bind(Math);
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
      if (c === '"') return text(nativeParse(raw.slice(start, at)), SEND_BYTES);
      if (c === '\\') at++;
    }
    return invalid();
  };
  const value = (depth: number): void => {
    space();
    if (++nodes > 65536 || depth > 8) invalid();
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
  const raw = text(value, SEND_BYTES);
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
export interface Appearance { dark:boolean; vars:Record<string,string>; buttonTheme:'none'|'actions'|'features'; buttonCss:string; scrollbarCss:string }
export function appearance(value:unknown):Appearance {
  const o=object(value,['dark','vars','buttonTheme','buttonCss','scrollbarCss']);
  if(typeof o.dark!=='boolean'||(o.buttonTheme!=='none'&&o.buttonTheme!=='actions'&&o.buttonTheme!=='features')||!o.vars||typeof o.vars!=='object'||nativeIsArray(o.vars))invalid();
  const source=o.vars as Record<string,unknown>,names=nativeKeys(source);if(names.length>32)invalid();
  const vars:Record<string,string>=nativeCreate(null);
  for(let i=0;i<names.length;i++){const key=names[i]!;if(!nativeVarTest(key))invalid();vars[key]=text(source[key],1024);}
  return {dark:o.dark as boolean,vars,buttonTheme:o.buttonTheme as Appearance['buttonTheme'],buttonCss:text(o.buttonCss,32768),scrollbarCss:text(o.scrollbarCss,4096)};
}
export interface ComponentRect {x:number;y:number;width:number;height:number}
export function componentRect(value:unknown):ComponentRect {
 const o=object(value,['x','y','width','height']);
 const number=(v:unknown):number=>typeof v==='number'&&finite(v)&&abs(v)<=32768?v:invalid();
 const x=number(o.x),y=number(o.y),width=number(o.width),height=number(o.height);
 if(width<0||height<0)invalid();return {x,y,width,height};
}
function componentSlot(value:unknown):number {return typeof value==='number'&&safeInteger(value)&&value>=1&&value<=4294967295?value:invalid();}
export interface TerminalCapability {input:boolean}
function terminalCapability(value:unknown):TerminalCapability {const o=object(value,['input']);return {input:flag(o.input)};}
export type ParentMessage = { type: 'render'; format: Format; content: string; appearance:Appearance; viewportMaximize?:boolean; terminal?:TerminalCapability; direct?:true; prefix?:PrefixChord }
  | {type:'component-error';slot:number;error:'pane_not_available'} | {type:'viewport-state';maximized:boolean;reason?:'user-action-required'} | {type:'theme';appearance:Appearance} | {type:'prefix-update';prefix:PrefixChord} | { type: 'data'; data_json: string } | { type: 'ping'; id: string } | { type: 'prefix-state'; request_id:number; pending:boolean } | { type: 'agent-pick-result'; request_id:number; selection:AgentPickerSelection|null } | { type: 'agent-models-result'; request_id:number; catalog:AgentModelsCatalog } | { type: 'close' };
export function parentMessage(value: unknown, expectedMode: Mode): ParentMessage {
  const type = (value as { type?: unknown } | null)?.type;
  if (type === 'close') { object(value, ['type']); return { type }; }
  if (type === 'ping') { const o = object(value, ['type', 'id']); return { type, id: uuid(o.id) }; }
  if (type === 'agent-pick-result' && expectedMode === 'script') { const o = object(value, ['type', 'request_id', 'selection']); return { type, request_id: integer(o.request_id, 1, 4294967295), selection: agentPickerSelection(o.selection) }; }
  if (type === 'agent-models-result' && expectedMode === 'script') { const o = object(value, ['type', 'request_id', 'catalog']); return { type, request_id: integer(o.request_id, 1, 4294967295), catalog: agentModelsCatalog(o.catalog) }; }
  if(type==='component-error'&&expectedMode==='script'){const o=object(value,['type','slot','error']);if(o.error!=='pane_not_available')invalid();return {type,slot:componentSlot(o.slot),error:'pane_not_available'};}
  if(type==='viewport-state'&&expectedMode==='script'){const has=!!value&&typeof value==='object'&&nativeHasOwn(value,'reason');const o=object(value,has?['type','maximized','reason']:['type','maximized']);if(has&&o.reason!=='user-action-required')invalid();return {type,maximized:flag(o.maximized),...(has?{reason:'user-action-required' as const}:{})};}
  if(type==='theme'){const o=object(value,['type','appearance']);return {type,appearance:appearance(o.appearance)};}
  if(type==='prefix-update' && expectedMode==='script'){const o=object(value,['type','prefix']);return {type,prefix:prefixChord(o.prefix)};}
  if (type === 'prefix-state' && expectedMode === 'script') { const o=object(value,['type','request_id','pending']);return {type,request_id:integer(o.request_id,1,4294967295),pending:flag(o.pending)}; }
  if (type === 'data' && expectedMode === 'script') {
    const o = object(value, ['type', 'data_json']);
    return { type, data_json: text(o.data_json, SEND_BYTES) };
  }
  if (type === 'render') {
    const direct=!!value && typeof value==='object' && nativeHasOwn(value,'direct');
    const terminal=!!value && typeof value==='object' && nativeHasOwn(value,'terminal');
    const base=['type','format','content','appearance',...(expectedMode==='script'?['viewportMaximize']:[]),...(terminal?['terminal']:[]),...(direct?['direct','prefix']:[])];
    const o = object(value,base);
    if(direct && (expectedMode!=='script'||o.direct!==true)) invalid();
    if(terminal && expectedMode!=='script')invalid();
    if (expectedMode === 'script' ? o.format !== 'script-html' : !['text', 'markdown', 'html'].includes(o.format as string)) invalid();
    return { type, format: o.format as Format, content: text(o.content, CONTENT_BYTES), appearance:appearance(o.appearance), ...(expectedMode==='script'?{viewportMaximize:flag(o.viewportMaximize)}:{}), ...(terminal?{terminal:terminalCapability(o.terminal)}:{}), ...(direct ? {direct:true as const,prefix:prefixChord(o.prefix)} : {}) };
  }
  return invalid();
}
export type TerminalOpenMode = 'split' | 'terminal' | 'app';
export type NavigateTarget = 'files' | 'git' | 'board' | 'tasks';
export interface NavigateRequest { target: NavigateTarget; path?: string; sub_view?: 'diff' | 'graph' }
export interface TerminalBarItem { paneId: string; label: string; role?: string }
export interface AgentPickerSelection { kind: string; model: string; effort: string }
export interface AgentModelOption { id: string; label: string; efforts: string[] }
export interface AgentModelsCatalog { kind: string; models: AgentModelOption[]; source?: string; message?: string; cached?: boolean; fetchedAt?: number }
function agentPickerSelection(value: unknown): AgentPickerSelection | null {
  if (value === null) return null;
  const o = object(value, ['kind', 'model', 'effort']);
  return { kind: text(o.kind, 32), model: text(o.model, 128), effort: text(o.effort, 32) };
}
function agentModelsCatalog(value: unknown): AgentModelsCatalog {
  if (!value || typeof value !== 'object' || nativeIsArray(value)) return invalid();
  const r = value as Record<string, unknown>;
  const kind = text(r.kind, 32);
  if (!nativeIsArray(r.models) || r.models.length > 256) return invalid();
  const models: AgentModelOption[] = [];
  for (let i = 0; i < r.models.length; i++) {
    const m = object(r.models[i], ['id', 'label', 'efforts']);
    if (!nativeIsArray(m.efforts) || m.efforts.length > 16) return invalid();
    const efforts: string[] = [];
    for (let j = 0; j < m.efforts.length; j++) efforts.push(text(m.efforts[j], 32));
    models.push({ id: text(m.id, 128), label: text(m.label, 160), efforts });
  }
  const out: AgentModelsCatalog = { kind, models };
  if (r.source !== undefined) out.source = text(r.source, 32);
  if (r.message !== undefined) out.message = text(r.message, 512);
  if (r.cached !== undefined) out.cached = flag(r.cached);
  if (r.fetchedAt !== undefined) out.fetchedAt = integer(r.fetchedAt, 0, Number.MAX_SAFE_INTEGER);
  return out;
}
function terminalOpenMode(value: unknown): TerminalOpenMode {
  return value === 'split' || value === 'terminal' || value === 'app' ? value : invalid();
}
function terminalBarItems(value: unknown): TerminalBarItem[] | null {
  if (value === null) return null;
  if (!nativeIsArray(value) || value.length > 32) return invalid();
  const out: TerminalBarItem[] = [];
  for (let i = 0; i < value.length; i++) {
    const raw = value[i];
    if (!raw || typeof raw !== 'object' || nativeIsArray(raw)) return invalid();
    const hasRole = nativeHasOwn(raw, 'role') && (raw as Record<string, unknown>).role !== undefined;
    const o = object(raw, hasRole ? ['paneId', 'label', 'role'] : ['paneId', 'label']);
    const paneId = uuid(o.paneId);
    const label = text(o.label, 80);
    if (!label.trim()) return invalid();
    const role = hasRole ? text(o.role, 32) : undefined;
    out.push(role !== undefined ? { paneId, label, role } : { paneId, label });
  }
  return out;
}
export type ChildMessage = {type:'open-link';url:string}| {type:'open-terminal';pane_id:string|null;mode:TerminalOpenMode}| {type:'terminal-bar';items:TerminalBarItem[]|null}| {type:'navigate';target:NavigateTarget;path?:string;sub_view?:'diff'|'graph'}| {type:'agent-pick';request_id:number;title?:string;kind?:string;model?:string;effort?:string;allow_unset?:boolean}| {type:'agent-models';request_id:number;kind:string;refresh?:boolean}| {type:'terminal-mount';slot:number;pane_id:string;interactive:boolean}|{type:'terminal-geometry';slot:number;rect:ComponentRect;clip:ComponentRect}|{type:'terminal-unmount';slot:number}| {type:'viewport-maximize';maximized:boolean}| {type:'prefix-start';request_id:number}|{type:'prefix-key';request_id:number;input:RelayKey}|{type:'direct-activity'}|{ type: 'ready' } | { type: 'escape' } | { type: 'pong'; id: string }
  | { type: 'failed'; reason: 'render_failed' | 'unsupported' } | Action;
export function childMessage(value: unknown): ChildMessage {
  const type = (value as { type?: unknown } | null)?.type;
  if(type==='open-link'){const o=object(value,['type','url']);if(typeof o.url!=='string'||o.url.length>2048)invalid();return {type,url:o.url as string};}
  if(type==='open-terminal'){const o=object(value,['type','pane_id','mode']);return {type,pane_id:o.pane_id===null?null:uuid(o.pane_id),mode:terminalOpenMode(o.mode)};}
  if(type==='terminal-bar'){const o=object(value,['type','items']);return {type,items:terminalBarItems(o.items)};}
  if(type==='navigate'){
    if(!value||typeof value!=='object'||nativeIsArray(value))return invalid();
    const r=value as Record<string,unknown>;
    for(const k of nativeKeys(r))if(!['type','target','path','sub_view'].includes(k))return invalid();
    const target=r.target;
    if(target!=='files'&&target!=='git'&&target!=='board'&&target!=='tasks')return invalid();
    const out:Extract<ChildMessage,{type:'navigate'}>={type,target};
    if(r.path!==undefined)out.path=text(r.path,1024);
    if(r.sub_view!==undefined){if(r.sub_view!=='diff'&&r.sub_view!=='graph')return invalid();out.sub_view=r.sub_view;}
    return out;
  }
  if(type==='agent-pick'){
    if(!value||typeof value!=='object'||nativeIsArray(value))return invalid();
    const r=value as Record<string,unknown>;
    const allowed=['type','request_id','title','kind','model','effort','allow_unset'];
    for(const k of nativeKeys(r))if(!allowed.includes(k))return invalid();
    const out:Extract<ChildMessage,{type:'agent-pick'}>={type,request_id:integer(r.request_id,1,4294967295)};
    if(r.title!==undefined)out.title=text(r.title,120);
    if(r.kind!==undefined)out.kind=text(r.kind,32);
    if(r.model!==undefined)out.model=text(r.model,128);
    if(r.effort!==undefined)out.effort=text(r.effort,32);
    if(r.allow_unset!==undefined)out.allow_unset=flag(r.allow_unset);
    return out;
  }
  if(type==='agent-models'){
    if(!value||typeof value!=='object'||nativeIsArray(value))return invalid();
    const r=value as Record<string,unknown>;
    const hasRefresh=nativeHasOwn(r,'refresh')&&r.refresh!==undefined;
    const o=object(r,hasRefresh?['type','request_id','kind','refresh']:['type','request_id','kind']);
    return {type,request_id:integer(o.request_id,1,4294967295),kind:text(o.kind,32),...(hasRefresh?{refresh:flag(o.refresh)}:{})};
  }
  if(type==='terminal-mount'){const o=object(value,['type','slot','pane_id','interactive']);return {type,slot:componentSlot(o.slot),pane_id:uuid(o.pane_id),interactive:flag(o.interactive)};}
  if(type==='terminal-geometry'){const o=object(value,['type','slot','rect','clip']);return {type,slot:componentSlot(o.slot),rect:componentRect(o.rect),clip:componentRect(o.clip)};}
  if(type==='terminal-unmount'){const o=object(value,['type','slot']);return {type,slot:componentSlot(o.slot)};}
  if(type==='viewport-maximize'){const o=object(value,['type','maximized']);return {type,maximized:flag(o.maximized)};}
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
