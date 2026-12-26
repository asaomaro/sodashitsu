/** One current native contract. No old wire/state readers or coercion. */
export class ProtocolError extends Error { constructor() { super('invalid current protocol'); } }
const fail = (): never => { throw new ProtocolError(); };
const encoder = new TextEncoder();
const FRAME = 1024 * 1024;
const DOCUMENT = 4 * FRAME + 8192;
const TRANSACTION = 16 * FRAME;
export type UUID = string;
export const workspacePaneLimit = 64;
export type RGB = readonly [number, number, number];
export type Color = 'foreground' | 'background' | 'cursor' | 'bright_foreground' | 'dim_foreground'
  | { indexed: number } | { rgb: RGB } | { dim: number };
export interface Style {
  foreground: Color; background: Color; underline_color: Color | null;
  underline: 'none' | 'single' | 'double' | 'curly' | 'dotted' | 'dashed';
  bold: boolean; dim: boolean; italic: boolean; blink: boolean;
  overline: boolean; inverse: boolean; hidden: boolean; strikethrough: boolean;
}
export interface Row {
  readonly key: string; readonly text: string; readonly cells: readonly number[];
  readonly styles: readonly { column: number; style: Style; hyperlink: string | null }[];
  readonly wrapped: boolean;
  readonly wide_wrap_pad: boolean;
}
export interface Limits { min_columns: number; max_columns: number; max_rows: number; visible_cells: number; allocated_cells: number; scrollback: number }
export interface HostPalette { foreground: RGB; background: RGB; cursor: RGB; ansi: readonly RGB[] }
export interface InputModes {
  application_cursor: boolean; application_keypad: boolean; bracketed_paste: boolean;
  focus_reporting: boolean; mouse_click: boolean; mouse_motion: boolean; mouse_drag: boolean;
  mouse_sgr: boolean; mouse_utf8: boolean; alternate_scroll: boolean; line_feed_new_line: boolean;
  disambiguate_escape_codes: boolean; report_event_types: boolean; report_alternate_keys: boolean;
  report_all_keys_as_escape: boolean; report_associated_text: boolean;
}
export interface BufferOrder { history: number; cursor: readonly [number, number]; lines: readonly string[] }
export interface Begin {
  event: 'terminal_begin'; pane_id: UUID; run_id: UUID; sequence: string; base_sequence: string | null;
  cols: number; rows: number; normal: BufferOrder; alternate: BufferOrder; alternate_active: boolean;
  cursor: { visible: boolean; shape: 'block' | 'underline' | 'beam' | 'hollow_block' | 'hidden'; blinking: boolean };
  input: InputModes; palette: readonly (readonly [Color, RGB])[]; host_palette: HostPalette; limits: Limits;
  metadata: { title: string; cwd_uri: string | null; progress: readonly ['normal' | 'error' | 'indeterminate' | 'paused', number | null] | null };
}
export interface Exit { code: number | null; signal: number | null; leader_reaped: boolean; io_drained: boolean; timed_out: boolean; group_signal_error: boolean }
export interface InlineImage { readonly id: string; readonly cols: number; readonly rows: number; readonly data: string }
export interface InlineImageSpan {
  readonly image: string; readonly column: number; readonly length: number; readonly x: number; readonly y: number;
}
export interface InlineGraphics {
  readonly assets: ReadonlyMap<string, InlineImage>;
  readonly rows: ReadonlyMap<string, readonly InlineImageSpan[]>;
}
export interface Commit { event: 'terminal_commit'; pane_id: UUID; run_id: UUID; sequence: string; exit: Exit | null; error: string | null; graphics?: InlineGraphics }
export interface Snapshot { readonly header: Begin; readonly rows: ReadonlyMap<string, Row>; readonly exit: Exit | null; readonly error: string | null; readonly reset: boolean; readonly graphics?: InlineGraphics }
export type Packet = { event: 'welcome'; connection_id: UUID }
  | { event: 'state_changed'; state: Document }
  | Begin | { event: 'terminal_rows'; pane_id: UUID; run_id: UUID; sequence: string; rows: unknown[] }
  | Commit | { id: number; result: unknown } | { id: number; error: { code: string } };
export type PaneContent = {kind:'terminal';cwd:string;shell:string} | {kind:'app';binding:{id:UUID;extension_key:string}};
export interface Pane { id: UUID; label: string | null; content:PaneContent }
export interface ViewBinding { id:UUID;extension_key:string;view_id:string;target:'tab'|'pane';pane_id:UUID;placement:'left'|'right'|'top'|'bottom'|'float'|'band-top'|'band-bottom' }
export function paneCaption(pane:Pane):string { return pane.label || (pane.content.kind==='terminal'?pane.content.shell:'アプリ'); }
export interface Tab { app_perspective?:'app'|'terminal'; id: UUID; label: string; focused_pane_id: UUID; zoomed_pane_id: UUID | null; layout: Layout; panes: Pane[]; views:ViewBinding[] }
export type Layout = { kind: 'pane'; pane_id: UUID } | { kind: 'split'; id: UUID; direction: 'right' | 'down'; ratio: number; first: Layout; second: Layout };
export interface Workspace { id: UUID; label: string; cwd: string; project_dir:string|null; group_id: UUID | null; active_tab_id: UUID; tabs: Tab[] }
export interface Document { schema_version: 1; ungrouped_before_group_id?: UUID | null; snapshot: { saved_ms: number; workspaces: Workspace[]; groups: { id: UUID; label: string; collapsed: boolean }[]; focus: { workspace_id: UUID; tab_id: UUID; pane_id: UUID } | null } }
export interface PaneStatus { pane_id: UUID; run_id: UUID | null; status: 'not_running' | 'running' | 'exited' | 'failed'; pid: number | null; exit: Exit | null; terminal: null; error: string | null }
type ObjectValue = Record<string, unknown>;
export function object(value: unknown, keys: readonly string[]): ObjectValue {
  if (!value || typeof value !== 'object' || Array.isArray(value)) fail();
  const record = value as ObjectValue;
  if (Object.keys(record).length !== keys.length || keys.some(k => !Object.hasOwn(record, k))) fail();
  return record;
}
export function integer(value: unknown, low: number, high: number): number {
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < low || value > high) fail();
  return value as number;
}
function boolean(value: unknown): boolean { return typeof value === 'boolean' ? value : fail(); }
export function text(value: unknown, maximum = 4096): string {
  if (typeof value !== 'string' || value.length > maximum) fail();
  const string = value as string;
  for (const c of string) { const cp = c.codePointAt(0)!; if (cp >= 0xd800 && cp <= 0xdfff) fail(); }
  if (encoder.encode(string).length > maximum) fail();
  return string;
}
export function uuid(value: unknown): UUID {
  const s = text(value, 36);
  if (!/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(s) || /^0{8}-0{4}-0{4}-0{4}-0{12}$/.test(s)) fail();
  return s;
}
export function sequence(value: unknown): string {
  const s = text(value, 20);
  if (!/^[1-9][0-9]{0,19}$/.test(s) || BigInt(s) > 18446744073709551615n) fail();
  return s;
}
function array(value: unknown, maximum: number): unknown[] { if (!Array.isArray(value) || value.length > maximum) fail(); return value as unknown[]; }
function tuple(value: unknown, length: number): unknown[] { const a = array(value, length); if (a.length !== length) fail(); return a; }
function oneOf<T extends string>(value: unknown, choices: readonly T[]): T { return typeof value === 'string' && choices.includes(value as T) ? value as T : fail(); }
function nullable<T>(value: unknown, read: (value: unknown) => T): T | null { return value === null ? null : read(value); }
function rgb(value: unknown): RGB { return tuple(value, 3).map(n => integer(n, 0, 255)) as unknown as RGB; }
function color(value: unknown): Color {
  if (typeof value === 'string') return oneOf(value, ['foreground', 'background', 'cursor', 'bright_foreground', 'dim_foreground'] as const);
  const name = Object.keys(value && typeof value === 'object' ? value : {})[0];
  const o = object(value, [name ?? 'invalid']);
  if (name === 'rgb') return { rgb: rgb(o.rgb) };
  if (name === 'indexed') return { indexed: integer(o.indexed, 0, 255) };
  if (name === 'dim') return { dim: integer(o.dim, 0, 7) };
  return fail();
}
const FLAGS = ['bold', 'dim', 'italic', 'blink', 'overline', 'inverse', 'hidden', 'strikethrough'] as const;
function style(value: unknown): Style {
  const o = object(value, ['foreground', 'background', 'underline_color', 'underline', ...FLAGS]);
  for (const name of FLAGS) boolean(o[name]);
  color(o.foreground); color(o.background); nullable(o.underline_color, color);
  oneOf(o.underline, ['none', 'single', 'double', 'curly', 'dotted', 'dashed']);
  return o as unknown as Style;
}
const MODE_KEYS = ['application_cursor','application_keypad','bracketed_paste','focus_reporting','mouse_click','mouse_motion','mouse_drag','mouse_sgr','mouse_utf8','alternate_scroll','line_feed_new_line','disambiguate_escape_codes','report_event_types','report_alternate_keys','report_all_keys_as_escape','report_associated_text'] as const;
function inputModes(value: unknown): InputModes { const o = object(value, MODE_KEYS); for (const key of MODE_KEYS) boolean(o[key]); return o as unknown as InputModes; }
function limits(value: unknown): Limits {
  const o = object(value, ['min_columns','max_columns','max_rows','visible_cells','allocated_cells','scrollback']);
  if (integer(o.min_columns, 2, 2) > integer(o.max_columns, 2, 4096)) fail();
  integer(o.max_rows, 1, 4096); integer(o.visible_cells, 2, 1_000_000);
  integer(o.allocated_cells, 2, 48_000_000); integer(o.scrollback, 0, 100_000);
  return o as unknown as Limits;
}
function hostPalette(value: unknown): HostPalette {
  const o = object(value, ['foreground','background','cursor','ansi']);
  rgb(o.foreground); rgb(o.background); rgb(o.cursor); tuple(o.ansi,256).forEach(rgb);
  return o as unknown as HostPalette;
}
function buffer(value: unknown, cols: number, rows: number, historyLimit: number): BufferOrder {
  const o = object(value, ['history','cursor','lines']);
  const history = integer(o.history,0,historyLimit), cursor = tuple(o.cursor,2);
  integer(cursor[0],0,cols); integer(cursor[1],0,rows-1);
  const lines = array(o.lines,history+rows).map(key => text(key,64));
  if (lines.length !== history+rows || lines.some(key => !key || /[\x00-\x1f\x7f-\x9f]/u.test(key))) fail();
  return { history, cursor: cursor as unknown as [number,number], lines };
}
function begin(value: unknown): Begin {
  const o = object(value, ['event','pane_id','run_id','sequence','base_sequence','cols','rows','normal','alternate','alternate_active','cursor','input','palette','host_palette','limits','metadata']);
  uuid(o.pane_id); uuid(o.run_id); sequence(o.sequence); nullable(o.base_sequence,sequence);
  const bounds=limits(o.limits), cols=integer(o.cols,2,bounds.max_columns), rows=integer(o.rows,1,bounds.max_rows);
  if (cols*rows > bounds.visible_cells || cols*(2*rows+bounds.scrollback)>bounds.allocated_cells) fail();
  const normal=buffer(o.normal,cols,rows,bounds.scrollback), alternate=buffer(o.alternate,cols,rows,0);
  if (new Set([...normal.lines,...alternate.lines]).size!==normal.lines.length+alternate.lines.length) fail();
  const cursor=object(o.cursor,['visible','shape','blinking']); boolean(cursor.visible); boolean(cursor.blinking);
  oneOf(cursor.shape,['block','underline','beam','hollow_block','hidden']); boolean(o.alternate_active); inputModes(o.input); hostPalette(o.host_palette);
  array(o.palette,269).forEach(item => {const pair=tuple(item,2); color(pair[0]);rgb(pair[1]);});
  const meta=object(o.metadata,['title','cwd_uri','progress']); text(meta.title,4096);
  if (/[\x00-\x1f\x7f-\x9f]/u.test(meta.title as string)) fail(); nullable(meta.cwd_uri,v=>text(v,16384));
  if (meta.progress!==null) {const progress=tuple(meta.progress,2);oneOf(progress[0],['normal','error','indeterminate','paused']);nullable(progress[1],n=>integer(n,0,100));if(progress[0]==='normal'&&progress[1]===null || progress[0]==='indeterminate'&&progress[1]!==null)fail();}
  return { ...o, normal, alternate } as unknown as Begin;
}
export function exitReport(value: unknown): Exit {
  const o=object(value,['code','signal','leader_reaped','io_drained','timed_out','group_signal_error']);
  nullable(o.code,n=>integer(n,-2147483648,2147483647));nullable(o.signal,n=>integer(n,-2147483648,2147483647));
  for(const name of ['leader_reaped','io_drained','timed_out','group_signal_error'])boolean(o[name]);
  return o as unknown as Exit;
}
const imageCells = 1024;
const imageCount = 8;
const base64Alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
function inlineGraphics(value: unknown): InlineGraphics {
  const input = object(value, ['assets', 'rows']);
  const assets = new Map<string, InlineImage>();
  for (const value of array(input.assets, imageCount)) {
    const asset = object(value, ['id', 'cols', 'rows', 'data']);
    const id = sequence(asset.id);
    const cols = integer(asset.cols, 1, imageCells);
    const rows = integer(asset.rows, 1, imageCells);
    const data = text(asset.data, 64_000);
    const padding = data.endsWith('==') ? 2 : data.endsWith('=') ? 1 : 0;
    const lastBits = base64Alphabet.indexOf(data[data.length - padding - 1] ?? '');
    if (assets.has(id) || cols * rows > imageCells || data.length % 4 ||
        !data.startsWith('iVBORw0KGgo') || !/^[A-Za-z0-9+/]+={0,2}$/.test(data) ||
        padding > 0 && (lastBits & (padding === 2 ? 15 : 3)) !== 0) fail();
    assets.set(id, { id, cols, rows, data });
  }
  const rows = new Map<string, readonly InlineImageSpan[]>();
  const referenced = new Set<string>();
  let remaining = imageCount * imageCells;
  for (const value of array(input.rows, remaining)) {
    const row = object(value, ['key', 'spans']);
    const key = text(row.key, 64);
    if (!key || rows.has(key)) fail();
    let end = 0;
    const spans: InlineImageSpan[] = [];
    for (const value of array(row.spans, remaining)) {
      const span = object(value, ['image', 'column', 'length', 'x', 'y']);
      const image = sequence(span.image);
      const asset = assets.get(image) ?? fail();
      const column = integer(span.column, end, 8191);
      const length = integer(span.length, 1, remaining);
      const x = integer(span.x, 0, asset.cols - length);
      const y = integer(span.y, 0, asset.rows - 1);
      remaining -= length;
      end = column + length;
      referenced.add(image);
      spans.push({ image, column, length, x, y });
    }
    if (!spans.length) fail();
    rows.set(key, spans);
  }
  if (!rows.size || referenced.size !== assets.size) fail();
  return { assets, rows };
}
function errorCode(value: unknown): string {const code=text(value,64);if(!/^[a-z_]+$/.test(code))fail();return code;}
/** Validate bytes/depth before JSON.parse so nested unknown input cannot grow arbitrarily. */
export function parseJSON(raw: string, maximum=DOCUMENT): unknown {
  text(raw,maximum);let depth=0,quoted=false,escaped=false;
  for(const c of raw) {
    if(quoted) {if(escaped)escaped=false;else if(c==='\\')escaped=true;else if(c==='"')quoted=false;}
    else if(c==='"')quoted=true;
    else if(c==='{'||c==='[') {if(++depth>64)fail();}
    else if(c==='}'||c===']') {if(--depth<0)fail();}
  }
  if(depth!==0||quoted)fail();
  try{return JSON.parse(raw);}catch{return fail();}
}
export function packet(raw: string): Packet {
  return packetValue(parseJSON(raw),encoder.encode(raw).length);
}
/** Reuse one bounded JSON parse when a connection consumes multiple packet families. */
export function packetValue(value: unknown, wireBytes: number): Packet {
  integer(wireBytes,1,DOCUMENT);
  if(!value||typeof value!=='object'||Array.isArray(value))fail();
  const candidate=value as ObjectValue;
  if(Object.hasOwn(candidate,'id')) {
    integer(candidate.id,0,0xffffffff);
    if(Object.hasOwn(candidate,'result')) {object(candidate,['id','result']);return candidate as unknown as Packet;}
    const o=object(candidate,['id','error']); const e=object(o.error,['code']);errorCode(e.code);return candidate as unknown as Packet;
  }
  if(typeof candidate.event!=='string')fail();
  if(candidate.event==='welcome'){const o=object(candidate,['event','connection_id']);uuid(o.connection_id);return o as unknown as Packet;}
  if(candidate.event==='state_changed'){const o=object(candidate,['event','state']);return {event:'state_changed',state:document(o.state)};}
  if(wireBytes>FRAME)fail();
  if(candidate.event==='terminal_begin')return begin(candidate);
  const o=object(candidate,candidate.event==='terminal_rows'?['event','pane_id','run_id','sequence','rows']:['event','pane_id','run_id','sequence','exit','error',...(candidate.graphics===undefined?[]:['graphics'])]);
  uuid(o.pane_id);uuid(o.run_id);sequence(o.sequence);
  if(o.event==='terminal_rows'){array(o.rows,18192);return o as unknown as Packet;}
  if(o.event==='terminal_commit'){
    nullable(o.exit,exitReport);nullable(o.error,errorCode);
    return (o.graphics===undefined?o:{...o,graphics:inlineGraphics(o.graphics)}) as unknown as Packet;
  }
  return fail();
}
/** Decodes native column slices without storing another array of cell strings. */
export function* cells(row: Row): Generator<{text:string;width:number;column:number}> {
  let offset=0;
  for(let column=0;column<row.cells.length;column++) {
    const packed=row.cells[column]!, length=packed>>>2;let bytes=0,end=offset;
    while(bytes<length&&end<row.text.length){const cp=row.text.codePointAt(end)!;bytes+=cp<=0x7f?1:cp<=0x7ff?2:cp<=0xffff?3:4;end+=cp>0xffff?2:1;}
    if(bytes!==length)fail();
    yield {text:row.text.slice(offset,end),width:packed&3,column};offset=end;
  }
  if(offset!==row.text.length)fail();
}
function row(value:unknown,cols:number):Row {
  const o=object(value,['key','text','cells','styles','wrapped','wide_wrap_pad']);const key=text(o.key,64);if(!key)fail();
  text(o.text,FRAME);boolean(o.wrapped);boolean(o.wide_wrap_pad);
  const widths=tuple(o.cells,cols);for(const packed of widths){integer(packed,0,65535);if(((packed as number)&3)===3)fail();}
  const spans=array(o.styles,cols);if(!spans.length)fail();let previous=-1;
  for(const item of spans){const span=object(item,['column','style','hyperlink']);const col=integer(span.column,0,cols-1);if(col<=previous||previous===-1&&col!==0)fail();previous=col;style(span.style);nullable(span.hyperlink,v=>text(v,65536));}
  const result=o as unknown as Row;
  for(const cell of cells(result)) {
    if(cell.width===0&&cell.text!==''||cell.width!==0&&cell.text===''||cell.column+cell.width>cols)fail();
    if(cell.width===2&&((result.cells[cell.column+1]??3)&3)!==0)fail();
    if(cell.width===0&&(cell.column===0||(result.cells[cell.column-1]!&3)!==2))fail();
    if(/[\x00-\x08\x0a-\x1f\x7f-\x9f]/u.test(cell.text))fail();
  }
  if(result.wide_wrap_pad && (!result.wrapped || [...cells(result)].at(-1)?.text !== ' ' || (result.cells.at(-1)! & 3) !== 1))fail();
  return result;
}
interface Pending {header:Begin;fresh:Map<string,Row>;needed:Set<string>;bytes:number;started:number;retained:number}
/** Conservative logical payload units. Engine object overhead is not a heap measurement. */
const rowSizes=new WeakMap<Row,number>();
function retainedRow(row:Row):number {
  let size=rowSizes.get(row);
  if(size===undefined){size=256+row.key.length*2+row.text.length*2+row.cells.length*8+JSON.stringify(row.styles).length*2;rowSizes.set(row,size);}
  return size;
}
export class TerminalModel {
  current:Snapshot|null=null;
  private expected:{pane:UUID;run:UUID}|null=null;
  private pending:Pending|null=null;
  private initial=true;
  private retained=0;
  get retainedBytes():number {return this.retained+(this.pending?.retained??0);}
  expect(pane:UUID,run:UUID):void {this.expected={pane:uuid(pane),run:uuid(run)};this.current=null;this.pending=null;this.initial=true;this.retained=0;}
  clear():void {this.current=null;this.pending=null;this.expected=null;this.initial=true;this.retained=0;}
  apply(event:Begin|Extract<Packet,{event:'terminal_rows'}>|Commit,bytes:number,now=performance.now()):Snapshot|null {
    const expected=this.expected;if(!expected||event.pane_id!==expected.pane||event.run_id!==expected.run)fail();
    if(this.pending&&now-this.pending.started>5000)fail();
    if(event.event==='terminal_begin') {
      if(this.pending)fail();
      if(this.initial ? event.base_sequence!==null : event.base_sequence!==this.current?.header.sequence)fail();
      if(this.current&&BigInt(event.sequence)<=BigInt(this.current.header.sequence))fail();
      this.pending={header:event,fresh:new Map(),needed:new Set([...event.normal.lines,...event.alternate.lines]),bytes,started:now,retained:JSON.stringify(event).length*2};return null;
    }
    const pending=this.pending;if(!pending) return fail();if(pending.header.sequence!==event.sequence)fail();
    pending.bytes+=bytes;if(pending.bytes>TRANSACTION)fail();
    if(event.event==='terminal_rows') {
      for(const value of event.rows){const item=row(value,pending.header.cols);if(!pending.needed.has(item.key)||pending.fresh.has(item.key)||!this.initial&&this.current?.rows.has(item.key))fail();pending.fresh.set(item.key,item);pending.retained+=retainedRow(item);}
      return null;
    }
    const next=new Map<string,Row>();
    for(const key of pending.needed){const item=pending.fresh.get(key)??(!this.initial?this.current?.rows.get(key):undefined);if(!item) return fail();if(item.cells.length!==pending.header.cols)fail();next.set(key,item);}
    if (event.graphics) {
      for (const [key, spans] of event.graphics.rows) {
        if (!next.has(key) || spans.some(span => span.column + span.length > pending.header.cols)) fail();
      }
    }
    const snapshot:Snapshot={header:pending.header,rows:next,exit:event.exit,error:event.error,reset:this.initial,
      ...(event.graphics ? { graphics: event.graphics } : {})};
    this.retained=JSON.stringify(pending.header).length*2;for(const item of next.values())this.retained+=retainedRow(item);
    this.current=snapshot;this.pending=null;this.initial=false;return snapshot;
  }
}
function layout(value:unknown,panes:Set<UUID>,ids:Set<UUID>,depth=0):Layout {
  if(depth>16)fail();const candidate=value as ObjectValue;
  if(candidate?.kind==='pane'){const o=object(value,['kind','pane_id']);const pane=uuid(o.pane_id);if(!panes.delete(pane))fail();return o as unknown as Layout;}
  const o=object(value,['kind','id','direction','ratio','first','second']);if(o.kind!=='split')fail();const id=uuid(o.id);if(ids.has(id))fail();ids.add(id);
  oneOf(o.direction,['right','down']);if(typeof o.ratio!=='number'||!Number.isFinite(o.ratio)||o.ratio<=0||o.ratio>=1)fail();
  return {...o,first:layout(o.first,panes,ids,depth+1),second:layout(o.second,panes,ids,depth+1)} as unknown as Layout;
}
function domainText(value:unknown,required:boolean):string {const result=text(value,16384);if(result.includes('\0')||required&&!result.length)fail();return result;}
export function document(value:unknown):Document {
  const keys = ['schema_version', 'snapshot'];
  if (value && typeof value === 'object' && Object.hasOwn(value, 'ungrouped_before_group_id')) keys.push('ungrouped_before_group_id');
  const o=object(value,keys);if(o.schema_version!==1)fail();
  const s=object(o.snapshot,['saved_ms','workspaces','groups','focus']);integer(s.saved_ms,0,Number.MAX_SAFE_INTEGER);
  const ids=new Set<UUID>();const add=(value:unknown)=>{const id=uuid(value);if(ids.has(id))fail();ids.add(id);if(ids.size>8192)fail();return id;};
  const groups=array(s.groups,8192).map(value=>{const g=object(value,['id','label','collapsed']);add(g.id);domainText(g.label,false);boolean(g.collapsed);return g as unknown as Document['snapshot']['groups'][number];});
  const ungroupedBefore = o.ungrouped_before_group_id == null ? null : uuid(o.ungrouped_before_group_id);
  if (ungroupedBefore !== null && !groups.some(group => group.id === ungroupedBefore)) fail();
  let paneCount=0,viewCount=0;
  const key=(value:unknown)=>{const s=text(value,2048);if(!s.length||/[\u0000-\u001f\u007f-\u009f]/u.test(s))fail();return s;};
  const workspaces=array(s.workspaces,64).map(value=>{
    const w=object(value,['id','label','cwd','project_dir','group_id','active_tab_id','tabs']);add(w.id);domainText(w.label,false);domainText(w.cwd,true);nullable(w.project_dir,value=>{const p=text(value,4096);if(!p.length||/[\u0000-\u001f\u007f-\u009f]/u.test(p)||!(/^(?:\/|[A-Za-z]:[\\/]|\\\\)/u.test(p)))fail();return p;});nullable(w.group_id,uuid);uuid(w.active_tab_id);
    const tabs=array(w.tabs,64).map(value=>{
      const hasPerspective=!!value&&typeof value==='object'&&Object.hasOwn(value,'app_perspective');const t=object(value,['id','label','focused_pane_id','zoomed_pane_id','layout','panes','views',...(hasPerspective?['app_perspective']:[])]);if(hasPerspective)oneOf(t.app_perspective,['app','terminal']);add(t.id);domainText(t.label,false);uuid(t.focused_pane_id);nullable(t.zoomed_pane_id,uuid);
      const panes=array(t.panes,workspacePaneLimit).map(value=>{const p=object(value,['id','label','content']);add(p.id);nullable(p.label,v=>domainText(v,false));
        const c=p.content as ObjectValue;
        if(c?.kind==='terminal'){const v=object(c,['kind','cwd','shell']);domainText(v.cwd,true);domainText(v.shell,true);}
        else {const v=object(c,['kind','binding']);if(v.kind!=='app')fail();const b=object(v.binding,['id','extension_key']);add(b.id);key(b.extension_key);}
        if(++paneCount>workspacePaneLimit)fail();return p as unknown as Pane;});
      if(hasPerspective&&panes.filter(p=>p.content.kind==='app').length!==1)fail();
      const views=array(t.views,8).map(value=>{const v=object(value,['id','extension_key','view_id','target','pane_id','placement']);add(v.id);key(v.extension_key);
        if(!/^[a-z0-9][a-z0-9_-]{0,63}$/u.test(text(v.view_id,64)))fail();oneOf(v.target,['tab','pane']);const anchor=uuid(v.pane_id);
        if(!panes.some(p=>p.id===anchor)||++viewCount>64)fail();oneOf(v.placement,['left','right','top','bottom','float','band-top','band-bottom']);return v as unknown as ViewBinding;});
      if(!panes.length||!panes.some(p=>p.id===t.focused_pane_id)||t.zoomed_pane_id!==null&&!panes.some(p=>p.id===t.zoomed_pane_id))fail();
      const pending=new Set(panes.map(p=>p.id));const parsed=layout(t.layout,pending,ids,1);if(pending.size)fail();
      return {...t,panes,views,layout:parsed} as unknown as Tab;
    });
    if(!tabs.length||!tabs.some(t=>t.id===w.active_tab_id)||w.group_id!==null&&!groups.some(g=>g.id===w.group_id))fail();
    return {...w,tabs} as unknown as Workspace;
  });
  const focus=nullable(s.focus,value=>{const f=object(value,['workspace_id','tab_id','pane_id']);uuid(f.workspace_id);uuid(f.tab_id);uuid(f.pane_id);
    const w=workspaces.find(w=>w.id===f.workspace_id),t=w?.tabs.find(t=>t.id===f.tab_id);if(!t?.panes.some(p=>p.id===f.pane_id)||w?.active_tab_id!==f.tab_id||t.focused_pane_id!==f.pane_id)fail();return f as unknown as NonNullable<Document['snapshot']['focus']>;});
  return {schema_version:1,...(ungroupedBefore === null ? {} : {ungrouped_before_group_id:ungroupedBefore}),snapshot:{saved_ms:s.saved_ms as number,groups,workspaces,focus}};
}
export function paneStatus(value:unknown):PaneStatus {
  const o=object(value,['pane_id','run_id','status','pid','exit','terminal','error']);uuid(o.pane_id);nullable(o.run_id,uuid);
  oneOf(o.status,['not_running','running','exited','failed']);nullable(o.pid,n=>integer(n,1,0xffffffff));nullable(o.exit,exitReport);nullable(o.error,errorCode);if(o.terminal!==null)fail();
  if(o.status==='running'&&(o.pid===null||o.run_id===null)||o.status==='not_running'&&(o.pid!==null||o.run_id!==null))fail();
  return o as unknown as PaneStatus;
}
