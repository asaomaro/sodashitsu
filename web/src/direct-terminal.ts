import { cells, type BufferOrder, type Color, type RGB, type Row, type Snapshot, type Style } from './protocol';

export interface IDisposable {
  dispose(): void;
}

export interface ITheme {
  foreground?: string;
  background?: string;
  cursor?: string;
  cursorAccent?: string;
  selectionBackground?: string;
  selectionForeground?: string;
  selectionInactiveBackground?: string;
  black?: string;
  red?: string;
  green?: string;
  yellow?: string;
  blue?: string;
  magenta?: string;
  cyan?: string;
  white?: string;
  brightBlack?: string;
  brightRed?: string;
  brightGreen?: string;
  brightYellow?: string;
  brightBlue?: string;
  brightMagenta?: string;
  brightCyan?: string;
  brightWhite?: string;
  [key: string]: string | undefined;
}

export interface ILinkDecorations {
  pointerCursor: boolean;
  underline: boolean;
}

export interface IBufferRange {
  start: { x: number; y: number };
  end: { x: number; y: number };
}

export interface ILink {
  range: IBufferRange;
  text: string;
  decorations?: ILinkDecorations;
  activate(event: MouseEvent, text: string): void;
  hover?(event: MouseEvent, text: string): void;
  leave?(event: MouseEvent, text: string): void;
  dispose?(): void;
}

export interface ILinkProvider {
  provideLinks(bufferLineNumber: number, callback: (links: ILink[] | undefined) => void): void;
}

export interface ILinkHandler {
  activate(event: MouseEvent, text: string, range?: IBufferRange): void;
  hover?(event: MouseEvent, text: string, range?: IBufferRange): void;
  leave?(event: MouseEvent, text: string, range?: IBufferRange): void;
  allowNonHttpProtocols?: boolean;
}

export interface ITerminalOptions {
  allowProposedApi?: boolean;
  cols?: number;
  rows?: number;
  scrollback?: number;
  fontFamily?: string;
  fontSize?: number;
  lineHeight?: number;
  theme?: ITheme;
  cursorStyle?: 'block' | 'underline' | 'bar';
  cursorBlink?: boolean;
  disableStdin?: boolean;
  screenReaderMode?: boolean;
  linkHandler?: ILinkHandler;
  [key: string]: unknown;
}

export interface ITerminalAddon {
  activate(terminal: DirectTerminal): void;
  dispose(): void;
}

export interface IBufferCell {
  getChars(): string;
  getWidth(): number;
  isFgRGB(): boolean;
  isBgRGB(): boolean;
  isFgPalette(): boolean;
  isBgPalette(): boolean;
  getFgColor(): number;
  getBgColor(): number;
  isBold(): number;
  isInverse(): number;
}

export interface IBufferLine {
  readonly length: number;
  readonly isWrapped: boolean;
  translateToString(trimRight?: boolean, startColumn?: number, endColumn?: number): string;
  getCell(x: number, cell?: IBufferCell): IBufferCell | undefined;
}

export interface IBuffer {
  readonly type: 'normal' | 'alternate';
  readonly viewportY: number;
  readonly baseY: number;
  readonly cursorY: number;
  readonly cursorX: number;
  readonly length: number;
  getLine(y: number): IBufferLine | undefined;
  getNullCell(): IBufferCell;
}

export interface ISelectionPosition {
  start: { x: number; y: number };
  end: { x: number; y: number };
}

class Emitter<T> {
  private listeners = new Set<(arg: T) => void>();
  event = (listener: (arg: T) => void): IDisposable => {
    this.listeners.add(listener);
    return { dispose: () => { this.listeners.delete(listener); } };
  };
  fire(arg: T): void {
    for (const listener of [...this.listeners]) {
      try { listener(arg); } catch { /* isolate listener errors */ }
    }
  }
  dispose(): void {
    this.listeners.clear();
  }
}

const colorKey = (color: Color) => JSON.stringify(color);
const dimRgb = (rgb: RGB): RGB => [Math.floor(rgb[0] * 0.66), Math.floor(rgb[1] * 0.66), Math.floor(rgb[2] * 0.66)];
const rgbHex = (rgb: RGB): string => '#' + rgb.map(n => Math.max(0, Math.min(255, n)).toString(16).padStart(2, '0')).join('');

function resolveSnapshotColor(color: Color, snapshot: Snapshot): RGB {
  const h = snapshot.header;
  const override = h.palette.find(([key]) => colorKey(key) === colorKey(color));
  if (override) return override[1];
  if (typeof color === 'string') {
    if (color === 'bright_foreground') return h.host_palette.foreground;
    if (color === 'dim_foreground') return dimRgb(h.host_palette.foreground);
    return h.host_palette[color];
  }
  if ('rgb' in color) return color.rgb;
  if ('dim' in color) return dimRgb(h.host_palette.ansi[color.dim] ?? h.host_palette.foreground);
  return h.host_palette.ansi[color.indexed] ?? h.host_palette.foreground;
}

function rowToString(row: Row | undefined, trimRight = true, startColumn = 0, endColumn?: number): string {
  if (!row) return '';
  let text = '';
  for (const cell of cells(row)) {
    if (cell.column < startColumn) continue;
    if (endColumn !== undefined && cell.column >= endColumn) break;
    if (cell.width > 0) text += cell.text === '\t' ? ' ' : cell.text;
  }
  return trimRight ? text.replace(/ +$/u, '') : text;
}

class SnapshotBufferLine implements IBufferLine {
  readonly isWrapped: boolean;
  readonly length: number;
  constructor(
    private readonly row: Row | undefined,
    cols: number,
    private readonly snapshot: Snapshot,
    isWrappedFromPrev: boolean,
  ) {
    this.isWrapped = isWrappedFromPrev;
    this.length = cols;
  }
  translateToString(trimRight = false, startColumn = 0, endColumn?: number): string {
    return rowToString(this.row, trimRight, startColumn, endColumn);
  }
  getCell(x: number, outCell?: IBufferCell): IBufferCell | undefined {
    if (!this.row || x < 0 || x >= this.length) return undefined;
    let spanIdx = 0;
    let curStyle: Style | null = null;
    for (const cell of cells(this.row)) {
      const next = this.row.styles[spanIdx];
      if (next?.column === cell.column) {
        curStyle = next.style;
        spanIdx++;
      }
      if (cell.column === x) {
        const fg = curStyle ? resolveSnapshotColor(curStyle.foreground, this.snapshot) : this.snapshot.header.host_palette.foreground;
        const bg = curStyle ? resolveSnapshotColor(curStyle.background, this.snapshot) : this.snapshot.header.host_palette.background;
        const fgPacked = (fg[0] << 16) | (fg[1] << 8) | fg[2];
        const bgPacked = (bg[0] << 16) | (bg[1] << 8) | bg[2];
        const bold = curStyle?.bold ? 1 : 0;
        const inv = curStyle?.inverse ? 1 : 0;
        const ch = cell.text === '\t' ? ' ' : cell.text;
        const w = cell.width;
        if (outCell) {
          Object.assign(outCell, {
            getChars: () => ch,
            getWidth: () => w,
            isFgRGB: () => true,
            isBgRGB: () => true,
            isFgPalette: () => false,
            isBgPalette: () => false,
            getFgColor: () => fgPacked,
            getBgColor: () => bgPacked,
            isBold: () => bold,
            isInverse: () => inv,
          });
          return outCell;
        }
        return {
          getChars: () => ch,
          getWidth: () => w,
          isFgRGB: () => true,
          isBgRGB: () => true,
          isFgPalette: () => false,
          isBgPalette: () => false,
          getFgColor: () => fgPacked,
          getBgColor: () => bgPacked,
          isBold: () => bold,
          isInverse: () => inv,
        };
      }
      if (cell.column > x) break;
    }
    const empty: IBufferCell = {
      getChars: () => '',
      getWidth: () => 1,
      isFgRGB: () => false,
      isBgRGB: () => false,
      isFgPalette: () => false,
      isBgPalette: () => false,
      getFgColor: () => 0,
      getBgColor: () => 0,
      isBold: () => 0,
      isInverse: () => 0,
    };
    if (outCell) {
      Object.assign(outCell, empty);
      return outCell;
    }
    return empty;
  }
}

class DirectBuffer implements IBuffer {
  constructor(private readonly term: DirectTerminal, readonly type: 'normal' | 'alternate') {}
  private order(): BufferOrder | null {
    const s = this.term.currentSnapshot();
    if (!s) return null;
    return this.type === 'alternate' ? s.header.alternate : s.header.normal;
  }
  get viewportY(): number {
    return this.type === 'alternate' ? 0 : this.term.getViewportY();
  }
  get baseY(): number {
    const o = this.order();
    return this.type === 'alternate' ? 0 : (o ? o.history : 0);
  }
  get cursorX(): number {
    const o = this.order();
    return o ? o.cursor[0] : 0;
  }
  get cursorY(): number {
    const o = this.order();
    return o ? o.cursor[1] : 0;
  }
  get length(): number {
    const o = this.order();
    return o ? o.lines.length : this.term.rows;
  }
  getLine(y: number): IBufferLine | undefined {
    const s = this.term.currentSnapshot();
    const o = this.order();
    if (!s || !o || y < 0 || y >= o.lines.length) return undefined;
    const isWrappedFromPrev = y > 0 && !!s.rows.get(o.lines[y - 1]!)?.wrapped;
    return new SnapshotBufferLine(s.rows.get(o.lines[y]!), s.header.cols, s, isWrappedFromPrev);
  }
  getNullCell(): IBufferCell {
    return {
      getChars: () => '',
      getWidth: () => 1,
      isFgRGB: () => false,
      isBgRGB: () => false,
      isFgPalette: () => false,
      isBgPalette: () => false,
      getFgColor: () => 0,
      getBgColor: () => 0,
      isBold: () => 0,
      isInverse: () => 0,
    };
  }
}

const URL_REGEX = /https?:\/\/[^\s"'<>()[\]{}`]+/g;

function normalizeSelection(a: { x: number; y: number }, b: { x: number; y: number }): ISelectionPosition {
  if (a.y < b.y || (a.y === b.y && a.x <= b.x)) return { start: { ...a }, end: { ...b } };
  return { start: { ...b }, end: { ...a } };
}

function modifierParam(ev: KeyboardEvent): number {
  let mod = 1;
  if (ev.shiftKey) mod += 1;
  if (ev.altKey) mod += 2;
  if (ev.ctrlKey) mod += 4;
  return mod;
}

function encodeKeyEvent(ev: KeyboardEvent, appCursor: boolean): string | null {
  if (ev.getModifierState?.('AltGraph')) return null;
  const key = ev.key;
  const mod = modifierParam(ev);
  const ctrl = ev.ctrlKey && !ev.metaKey;
  const alt = ev.altKey && !ev.metaKey;
  const shift = ev.shiftKey;

  // Allow Shift+Insert to trigger OS/browser paste instead of sending CSI 2;2~
  if (key === 'Insert' && shift && !ctrl && !alt && !ev.metaKey) return null;

  if (key === 'Enter') return alt ? '\x1b\r' : '\r';
  if (key === 'Backspace') return ctrl ? '\x08' : alt ? '\x1b\x7f' : '\x7f';
  if (key === 'Tab') return shift ? '\x1b[Z' : '\t';
  if (key === 'Escape') return alt ? '\x1b\x1b' : '\x1b';

  const arrowMap: Record<string, string> = { ArrowUp: 'A', ArrowDown: 'B', ArrowRight: 'C', ArrowLeft: 'D' };
  if (key in arrowMap) {
    const code = arrowMap[key]!;
    if (mod > 1) return `\x1b[1;${mod}${code}`;
    return appCursor ? `\x1bO${code}` : `\x1b[${code}`;
  }
  const homeEnd: Record<string, string> = { Home: 'H', End: 'F' };
  if (key in homeEnd) {
    const code = homeEnd[key]!;
    if (mod > 1) return `\x1b[1;${mod}${code}`;
    return appCursor ? `\x1bO${code}` : `\x1b[${code}`;
  }
  const tildeMap: Record<string, number> = { Insert: 2, Delete: 3, PageUp: 5, PageDown: 6 };
  if (key in tildeMap) {
    const n = tildeMap[key]!;
    return mod > 1 ? `\x1b[${n};${mod}~` : `\x1b[${n}~`;
  }
  const f14: Record<string, string> = { F1: 'P', F2: 'Q', F3: 'R', F4: 'S' };
  if (key in f14) {
    const code = f14[key]!;
    return mod > 1 ? `\x1b[1;${mod}${code}` : `\x1bO${code}`;
  }
  const f512: Record<string, number> = { F5: 15, F6: 17, F7: 18, F8: 19, F9: 20, F10: 21, F11: 23, F12: 24 };
  if (key in f512) {
    const n = f512[key]!;
    return mod > 1 ? `\x1b[${n};${mod}~` : `\x1b[${n}~`;
  }

  if (ctrl && key.length === 1) {
    const upper = key.toUpperCase();
    const code = upper.charCodeAt(0);
    let seq: string | null = null;
    if (code >= 65 && code <= 90) seq = String.fromCharCode(code - 64);
    else if (key === ' ' || key === '@') seq = '\x00';
    else if (key === '[') seq = '\x1b';
    else if (key === '\\') seq = '\x1c';
    else if (key === ']') seq = '\x1d';
    else if (key === '^' || key === '6') seq = '\x1e';
    else if (key === '_' || key === '-' || key === '/') seq = '\x1f';
    if (seq !== null) return alt ? `\x1b${seq}` : seq;
  }

  if (alt && !ctrl && key.length === 1) {
    return `\x1b${key}`;
  }

  return null;
}

/**
 * Zero-dependency direct Snapshot -> Canvas2D terminal renderer.
 * Renders server-computed `alacritty_terminal` cell grids directly in a single frame
 * without ANSI re-encoding, VT re-parsing, or WebGL context loss.
 */
export class DirectTerminal {
  cols: number;
  rows: number;
  element: HTMLElement | undefined;
  textarea: HTMLTextAreaElement | undefined;
  readonly options: ITerminalOptions;
  readonly buffer: { readonly active: IBuffer; readonly normal: IBuffer; readonly alternate: IBuffer };
  readonly modes = {
    applicationCursorKeysMode: false,
    applicationKeypadMode: false,
    bracketedPasteMode: false,
    insertMode: false,
    mouseTrackingMode: 'none' as 'none' | 'x10' | 'vt200' | 'drag' | 'any',
    originMode: false,
    reverseWraparoundMode: false,
    sendFocusMode: false,
    wraparoundMode: true,
  };
  readonly unicode = {
    activeVersion: '11',
    register(_provider: unknown): void { /* cell widths come directly from Snapshot */ },
  };
  readonly parser = {
    registerCsiHandler(_id: unknown, _cb: unknown): IDisposable { return { dispose() {} }; },
    registerOscHandler(_id: unknown, _cb: unknown): IDisposable { return { dispose() {} }; },
    registerDcsHandler(_id: unknown, _cb: unknown): IDisposable { return { dispose() {} }; },
    registerEscHandler(_id: unknown, _cb: unknown): IDisposable { return { dispose() {} }; },
  };
  readonly _core: {
    _renderService: {
      dimensions: {
        css: {
          cell: { width: number; height: number };
        };
      };
    };
    _linkProviderService: {
      linkProviders: ILinkProvider[];
    };
  };

  private readonly onDataEmitter = new Emitter<string>();
  private readonly onBinaryEmitter = new Emitter<string>();
  private readonly onScrollEmitter = new Emitter<number>();
  private readonly onSelectionChangeEmitter = new Emitter<void>();
  private readonly onRenderEmitter = new Emitter<{ start: number; end: number }>();
  private readonly onResizeEmitter = new Emitter<{ cols: number; rows: number }>();
  private readonly onKeyEmitter = new Emitter<{ key: string; domEvent: KeyboardEvent }>();

  readonly onData = this.onDataEmitter.event;
  readonly onBinary = this.onBinaryEmitter.event;
  readonly onScroll = this.onScrollEmitter.event;
  readonly onSelectionChange = this.onSelectionChangeEmitter.event;
  readonly onRender = this.onRenderEmitter.event;
  readonly onResize = this.onResizeEmitter.event;
  readonly onKey = this.onKeyEmitter.event;

  private readonly normalBuffer: DirectBuffer;
  private readonly alternateBuffer: DirectBuffer;
  private snapshot: Snapshot | null = null;
  private viewportY = 0;
  private screenEl: HTMLElement | null = null;
  private canvas: HTMLCanvasElement | null = null;
  private ctx: CanvasRenderingContext2D | null = null;
  private scrollbarTrack: HTMLElement | null = null;
  private scrollbarThumb: HTMLElement | null = null;
  private cursorVisibleBlink = true;
  private blinkTimer: ReturnType<typeof setInterval> | null = null;
  private customKeyHandler: ((ev: KeyboardEvent) => boolean) | null = null;
  private customWheelHandler: ((ev: WheelEvent) => boolean) | null = null;
  private linkProviders: ILinkProvider[] = [];
  private selection: ISelectionPosition | null = null;
  private selectionRectangular = false;
  private dragAnchor: { x: number; y: number } | null = null;
  private mousePressedButtons = new Set<number>();
  private composing = false;
  private compositionView: HTMLElement | null = null;
  private suppressInputUntil = 0;
  private hoveredLink: ILink | null = null;
  private hoveredRow = -1;
  private hoveredCol = -1;
  private linkLookupSeq = 0;
  private disposed = false;
  private cleanupListeners: (() => void)[] = [];
  private scrollbarDrag: { startY: number; startViewportY: number } | null = null;
  private scrollbarHideTimer: ReturnType<typeof setTimeout> | null = null;
  private pointerInside = false;
  private cellW = 9;
  private cellH = 18;
  private fallbackLines: string[] = [];

  constructor(options: ITerminalOptions = {}) {
    this.cols = Math.max(1, options.cols ?? 80);
    this.rows = Math.max(1, options.rows ?? 24);
    const self = this;
    this._core = {
      _renderService: {
        dimensions: {
          css: {
            cell: { width: 9, height: 18 },
          },
        },
      },
      _linkProviderService: {
        get linkProviders() {
          return self.linkProviders;
        },
      },
    };
    this.options = new Proxy<ITerminalOptions>(
      {
        fontFamily: 'monospace',
        fontSize: 15,
        lineHeight: 1.0,
        cursorStyle: 'block',
        cursorBlink: false,
        scrollback: 1000,
        ...options,
      },
      {
        set(target, prop, value) {
          const prev = target[prop as string];
          target[prop as string] = value;
          if (prop === 'fontSize' || prop === 'fontFamily' || prop === 'lineHeight') {
            self.remeasureCell();
            self.paintNow();
          } else if (prop === 'theme' || prop === 'cursorStyle' || prop === 'cursorBlink') {
            if (prop === 'cursorBlink' && prev !== value) self.syncBlinkTimer();
            self.paintNow();
          } else if (prop === 'disableStdin' && self.textarea) {
            self.textarea.readOnly = Boolean(value);
          }
          return true;
        },
      },
    );
    this.normalBuffer = new DirectBuffer(this, 'normal');
    this.alternateBuffer = new DirectBuffer(this, 'alternate');
    this.buffer = {
      get active() {
        return self.snapshot?.header.alternate_active ? self.alternateBuffer : self.normalBuffer;
      },
      normal: this.normalBuffer,
      alternate: this.alternateBuffer,
    };
  }

  currentSnapshot(): Snapshot | null {
    return this.snapshot;
  }

  getViewportY(): number {
    return this.viewportY;
  }

  open(parent: HTMLElement): void {
    if (this.disposed) return;
    const doc = parent.ownerDocument;
    const root = doc.createElement('div');
    root.className = 'terminal xterm direct-terminal';
    root.style.cssText = 'position:relative;width:100%;height:100%;overflow:hidden;user-select:none;-webkit-user-select:none;outline:none;';

    const screen = doc.createElement('div');
    screen.className = 'xterm-screen';
    screen.style.cssText = 'position:relative;overflow:hidden;';

    const canvas = doc.createElement('canvas');
    canvas.className = 'direct-terminal-canvas';
    canvas.style.cssText = 'display:block;position:absolute;left:0;top:0;';
    screen.appendChild(canvas);

    const textarea = doc.createElement('textarea');
    textarea.className = 'xterm-helper-textarea';
    textarea.setAttribute('aria-label', 'Terminal input');
    textarea.setAttribute('autocorrect', 'off');
    textarea.setAttribute('autocapitalize', 'off');
    textarea.setAttribute('spellcheck', 'false');
    textarea.tabIndex = 0;
    textarea.readOnly = Boolean(this.options.disableStdin);
    textarea.style.cssText = 'position:absolute;left:0;top:0;width:1px;height:18px;opacity:0;padding:0;border:0;margin:0;overflow:hidden;resize:none;z-index:10;pointer-events:none;';
    screen.appendChild(textarea);

    const compView = doc.createElement('div');
    compView.className = 'composition-view';
    compView.style.cssText = 'position:absolute;left:0;top:0;display:none;z-index:12;pointer-events:none;white-space:pre;padding:0 2px;border-bottom:1px solid currentColor;';
    screen.appendChild(compView);

    const track = doc.createElement('div');
    track.className = 'direct-terminal-scrollbar';
    track.style.cssText = 'position:absolute;top:0;right:0;bottom:0;width:var(--soda-scrollbar-size,10px);z-index:15;opacity:0;transition:opacity 0.15s;pointer-events:none;';
    const thumb = doc.createElement('div');
    thumb.className = 'direct-terminal-scrollbar-thumb';
    thumb.style.cssText = 'position:absolute;left:2px;right:2px;top:0;min-height:20px;border-radius:4px;background:var(--soda-scrollbar-thumb,rgba(128,128,128,0.45));cursor:pointer;';
    track.appendChild(thumb);
    root.appendChild(screen);
    root.appendChild(track);

    parent.replaceChildren(root);
    this.element = root;
    this.screenEl = screen;
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.textarea = textarea;
    this.compositionView = compView;
    this.scrollbarTrack = track;
    this.scrollbarThumb = thumb;

    this.remeasureCell();
    this.installDomListeners();
    this.syncBlinkTimer();
    this.paintNow();
  }

  /** Apply a server Snapshot directly and paint synchronously in one frame. */
  applySnapshot(snapshot: Snapshot): void {
    if (this.disposed) return;
    const prev = this.snapshot;
    const h = snapshot.header;
    const wasAlt = prev?.header.alternate_active ?? false;
    const prevBaseY = prev ? prev.header.normal.history : 0;
    const wasAtBottom = !wasAlt && this.viewportY >= prevBaseY;
    const sizeChanged = this.cols !== h.cols || this.rows !== h.rows;

    this.snapshot = snapshot;
    this.cols = Math.max(1, h.cols);
    this.rows = Math.max(1, h.rows);

    // Sync terminal modes from authoritative server snapshot
    const inp = h.input;
    this.modes.applicationCursorKeysMode = inp.application_cursor;
    this.modes.applicationKeypadMode = inp.application_keypad;
    this.modes.bracketedPasteMode = inp.bracketed_paste;
    this.modes.sendFocusMode = inp.focus_reporting;
    this.modes.mouseTrackingMode = inp.mouse_motion
      ? 'any'
      : inp.mouse_drag
        ? 'drag'
        : inp.mouse_click
          ? 'vt200'
          : 'none';

    const nextCursorStyle = h.cursor.shape === 'beam' ? 'bar' : h.cursor.shape === 'underline' ? 'underline' : 'block';
    if (this.options.cursorStyle !== nextCursorStyle) this.options.cursorStyle = nextCursorStyle;
    if (this.options.cursorBlink !== h.cursor.blinking) this.options.cursorBlink = h.cursor.blinking;

    if (h.alternate_active) {
      this.viewportY = 0;
    } else {
      const nextBaseY = h.normal.history;
      if (!prev || wasAtBottom || snapshot.reset) {
        this.viewportY = nextBaseY;
      } else {
        // Preserve scrollback anchor if history trimmed
        const oldLines = prev.header.normal.lines;
        const newLines = h.normal.lines;
        const oldKey = oldLines[this.viewportY];
        let nextY = Math.min(this.viewportY, nextBaseY);
        if (oldKey !== undefined && newLines[nextY] !== oldKey) {
          const found = newLines.indexOf(oldKey);
          if (found >= 0) nextY = Math.min(found, nextBaseY);
        }
        this.viewportY = Math.max(0, nextY);
      }
    }

    if (sizeChanged) {
      this.onResizeEmitter.fire({ cols: this.cols, rows: this.rows });
    }
    this.paintNow();
  }

  resize(cols: number, rows: number): void {
    const nextCols = Math.max(1, Math.floor(cols));
    const nextRows = Math.max(1, Math.floor(rows));
    if (this.cols === nextCols && this.rows === nextRows) return;
    this.cols = nextCols;
    this.rows = nextRows;
    this.onResizeEmitter.fire({ cols: this.cols, rows: this.rows });
    this.paintNow();
  }

  /** Compatibility write for legacy/test paths that don't go through Snapshot. */
  write(data: string | Uint8Array, callback?: () => void): void {
    if (typeof data === 'string' && data.length > 0 && !this.snapshot) {
      const clean = data.replace(/\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g, '');
      if (clean.length > 0) {
        for (const line of clean.split(/\r?\n/)) {
          if (line.length > 0) this.fallbackLines.push(line);
        }
        if (this.fallbackLines.length > 1000) this.fallbackLines.splice(0, this.fallbackLines.length - 1000);
        this.paintNow();
      }
    }
    callback?.();
  }

  reset(): void {
    this.snapshot = null;
    this.fallbackLines = [];
    this.viewportY = 0;
    this.clearSelection();
    this.paintNow();
  }

  clear(): void {
    this.viewportY = this.buffer.active.baseY;
    this.paintNow();
  }

  clearTextureAtlas(): void {
    this.remeasureCell();
    this.paintNow();
  }

  refresh(_start?: number, _end?: number): void {
    this.paintNow();
  }

  focus(): void {
    this.textarea?.focus({ preventScroll: true });
  }

  blur(): void {
    this.textarea?.blur();
  }

  paste(data: string): void {
    if (!data || this.options.disableStdin) return;
    const normalized = data.replace(/\r?\n/g, '\r').replace(/\x1b\[201~/g, '');
    const payload = this.modes.bracketedPasteMode ? `\x1b[200~${normalized}\x1b[201~` : normalized;
    this.onDataEmitter.fire(payload);
  }

  loadAddon(addon: ITerminalAddon): void {
    addon.activate(this);
  }

  attachCustomKeyEventHandler(handler: (ev: KeyboardEvent) => boolean): void {
    this.customKeyHandler = handler;
  }

  attachCustomWheelEventHandler(handler: (ev: WheelEvent) => boolean): void {
    this.customWheelHandler = handler;
  }

  registerLinkProvider(provider: ILinkProvider): IDisposable {
    this.linkProviders.push(provider);
    return {
      dispose: () => {
        const idx = this.linkProviders.indexOf(provider);
        if (idx >= 0) this.linkProviders.splice(idx, 1);
      },
    };
  }

  scrollLines(amount: number): void {
    if (this.snapshot?.header.alternate_active) return;
    const maxY = this.buffer.active.baseY;
    const next = Math.max(0, Math.min(maxY, this.viewportY + amount));
    if (next !== this.viewportY) {
      this.viewportY = next;
      this.flashScrollbar();
      this.onScrollEmitter.fire(this.viewportY);
      this.paintNow();
    }
  }

  scrollPages(pageCount: number): void {
    this.scrollLines(pageCount * Math.max(1, this.rows - 1));
  }

  scrollToLine(line: number): void {
    if (this.snapshot?.header.alternate_active) return;
    const maxY = this.buffer.active.baseY;
    const next = Math.max(0, Math.min(maxY, Math.floor(line)));
    if (next !== this.viewportY) {
      this.viewportY = next;
      this.onScrollEmitter.fire(this.viewportY);
      this.paintNow();
    }
  }

  scrollToTop(): void {
    this.scrollToLine(0);
  }

  scrollToBottom(): void {
    this.scrollToLine(this.buffer.active.baseY);
  }

  hasSelection(): boolean {
    if (!this.selection) return false;
    const { start, end } = this.selection;
    return start.y !== end.y || start.x !== end.x;
  }

  getSelectionPosition(): ISelectionPosition | undefined {
    return this.hasSelection() ? { start: { ...this.selection!.start }, end: { ...this.selection!.end } } : undefined;
  }

  getSelection(): string {
    const sel = this.getSelectionPosition();
    if (!sel) return '';
    const snapshot = this.snapshot;
    if (!snapshot) return '';
    const order = snapshot.header.alternate_active ? snapshot.header.alternate : snapshot.header.normal;
    let out = '';
    const rectMinX = this.selectionRectangular ? Math.min(sel.start.x, sel.end.x) : 0;
    const rectMaxX = this.selectionRectangular ? Math.max(sel.start.x, sel.end.x) : snapshot.header.cols;
    for (let y = sel.start.y; y <= sel.end.y && y < order.lines.length; y++) {
      const row = snapshot.rows.get(order.lines[y]!);
      const startX = this.selectionRectangular ? rectMinX : (y === sel.start.y ? sel.start.x : 0);
      const endX = this.selectionRectangular ? rectMaxX : (y === sel.end.y ? sel.end.x : snapshot.header.cols);
      let line = rowToString(row, false, startX, endX);
      if (this.selectionRectangular || (y < sel.end.y && !row?.wrapped)) line = line.replace(/ +$/u, '');
      out += line;
      if (y < sel.end.y && (this.selectionRectangular || !row?.wrapped)) out += '\n';
    }
    return out;
  }

  select(column: number, row: number, length: number): void {
    if (length <= 0) {
      this.clearSelection();
      return;
    }
    const maxRow = Math.max(0, this.buffer.active.length - 1);
    const startY = Math.max(0, Math.min(maxRow, row));
    const startX = Math.max(0, Math.min(this.cols, column));
    let rem = length;
    let endY = startY;
    let endX = startX;
    while (rem > 0) {
      const take = Math.min(rem, this.cols - endX);
      endX += take;
      rem -= take;
      if (rem > 0 && endY < maxRow) {
        endY++;
        endX = 0;
      } else {
        break;
      }
    }
    this.selection = { start: { x: startX, y: startY }, end: { x: endX, y: endY } };
    this.onSelectionChangeEmitter.fire();
    this.paintNow();
  }

  selectLines(start: number, end: number): void {
    const maxRow = Math.max(0, this.buffer.active.length - 1);
    const y0 = Math.max(0, Math.min(maxRow, Math.min(start, end)));
    const y1 = Math.max(0, Math.min(maxRow, Math.max(start, end)));
    this.selection = { start: { x: 0, y: y0 }, end: { x: this.cols, y: y1 } };
    this.onSelectionChangeEmitter.fire();
    this.paintNow();
  }

  selectAll(): void {
    this.selectLines(0, Math.max(0, this.buffer.active.length - 1));
  }

  clearSelection(): void {
    if (!this.selection) return;
    this.selection = null;
    this.onSelectionChangeEmitter.fire();
    this.paintNow();
  }

  /** Serialize current text content for mirror/read-only sinks. */
  serializeText(maxScrollback = 5000): string {
    const snapshot = this.snapshot;
    if (!snapshot) return this.fallbackLines.join('\r\n');
    const order = snapshot.header.alternate_active ? snapshot.header.alternate : snapshot.header.normal;
    const start = Math.max(0, order.lines.length - (this.rows + maxScrollback));
    const lines: string[] = [];
    for (let i = start; i < order.lines.length; i++) {
      lines.push(rowToString(snapshot.rows.get(order.lines[i]!), true));
    }
    return lines.join('\r\n');
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    if (this.blinkTimer !== null) clearInterval(this.blinkTimer);
    this.blinkTimer = null;
    if (this.scrollbarHideTimer !== null) clearTimeout(this.scrollbarHideTimer);
    this.scrollbarHideTimer = null;
    for (const fn of this.cleanupListeners) fn();
    this.cleanupListeners = [];
    this.linkProviders.length = 0;
    this.onDataEmitter.dispose();
    this.onBinaryEmitter.dispose();
    this.onScrollEmitter.dispose();
    this.onSelectionChangeEmitter.dispose();
    this.onRenderEmitter.dispose();
    this.onResizeEmitter.dispose();
    this.onKeyEmitter.dispose();
    this.element?.remove();
    this.element = undefined;
    this.textarea = undefined;
    this.screenEl = null;
    this.canvas = null;
    this.ctx = null;
  }

  private remeasureCell(): void {
    const fontSize = Number(this.options.fontSize) || 15;
    const lineHeight = Number(this.options.lineHeight) || 1.0;
    const fontFamily = String(this.options.fontFamily || 'monospace');
    let measuredW = fontSize * 0.6;
    if (this.ctx) {
      this.ctx.font = `${fontSize}px ${fontFamily}`;
      const metrics = this.ctx.measureText('MMMMMMMMMM');
      if (metrics.width > 0) measuredW = metrics.width / 10;
    }
    const measuredH = Math.ceil(fontSize * Math.max(1.0, lineHeight) * 1.15);
    this.cellW = Math.max(4, measuredW);
    this.cellH = Math.max(8, measuredH);
    this._core._renderService.dimensions.css.cell = { width: this.cellW, height: this.cellH };
    if (this.textarea) this.textarea.style.height = `${this.cellH}px`;
  }

  private flashScrollbar(): void {
    const track = this.scrollbarTrack;
    if (!track || this.buffer.active.baseY <= 0) return;
    track.style.opacity = '1';
    track.style.pointerEvents = 'auto';
    if (this.scrollbarHideTimer !== null) clearTimeout(this.scrollbarHideTimer);
    this.scrollbarHideTimer = setTimeout(() => {
      this.scrollbarHideTimer = null;
      if (!this.pointerInside && !this.scrollbarDrag && this.scrollbarTrack) {
        this.scrollbarTrack.style.opacity = '0';
        this.scrollbarTrack.style.pointerEvents = 'none';
      }
    }, 900);
  }

  private resetBlink(): void {
    this.cursorVisibleBlink = true;
    if (this.options.cursorBlink) this.syncBlinkTimer();
  }

  private syncBlinkTimer(): void {
    if (this.blinkTimer !== null) {
      clearInterval(this.blinkTimer);
      this.blinkTimer = null;
    }
    this.cursorVisibleBlink = true;
    const focused = typeof document !== 'undefined' && document.activeElement === this.textarea;
    if (this.options.cursorBlink && focused && !this.disposed) {
      this.blinkTimer = setInterval(() => {
        if (this.disposed) return;
        this.cursorVisibleBlink = !this.cursorVisibleBlink;
        this.paintNow();
      }, 530);
    }
  }

  private cellCoordsFromMouse(ev: MouseEvent | WheelEvent): { col: number; row: number; bufferRow: number } | null {
    const rect = this.screenEl?.getBoundingClientRect();
    if (!rect || rect.width <= 0 || rect.height <= 0) return null;
    const cw = rect.width / Math.max(1, this.cols);
    const ch = rect.height / Math.max(1, this.rows);
    const col = Math.max(0, Math.min(this.cols - 1, Math.floor((ev.clientX - rect.left) / cw)));
    const row = Math.max(0, Math.min(this.rows - 1, Math.floor((ev.clientY - rect.top) / ch)));
    const bufferRow = (this.snapshot?.header.alternate_active ? 0 : this.viewportY) + row;
    return { col, row, bufferRow };
  }

  private emitMouseReport(buttonCode: number, col: number, row: number, release: boolean): void {
    const inp = this.snapshot?.header.input;
    if (!inp) return;
    const x = col + 1;
    const y = row + 1;
    if (inp.mouse_sgr) {
      this.onDataEmitter.fire(`\x1b[<${buttonCode};${x};${y}${release ? 'm' : 'M'}`);
    } else {
      const mod = buttonCode & 0x1c;
      const cb = Math.min(255, (release ? 3 | mod : buttonCode) + 32);
      const cx = Math.min(255, x + 32);
      const cy = Math.min(255, y + 32);
      const seq = `\x1b[M${String.fromCharCode(cb, cx, cy)}`;
      if (cb >= 128 || cx >= 128 || cy >= 128) this.onBinaryEmitter.fire(seq);
      else this.onDataEmitter.fire(seq);
    }
  }

  private mouseTrackingActive(ev: MouseEvent | WheelEvent): boolean {
    if (ev.shiftKey) return false;
    const inp = this.snapshot?.header.input;
    return !!(inp && (inp.mouse_click || inp.mouse_drag || inp.mouse_motion));
  }

  private installDomListeners(): void {
    const root = this.element;
    const screen = this.screenEl;
    const textarea = this.textarea;
    const track = this.scrollbarTrack;
    const thumb = this.scrollbarThumb;
    if (!root || !screen || !textarea || !track || !thumb) return;

    const add = <K extends keyof HTMLElementEventMap>(
      el: EventTarget,
      type: K | string,
      fn: EventListenerOrEventListenerObject,
      opts?: AddEventListenerOptions | boolean,
    ) => {
      el.addEventListener(type, fn, opts);
      this.cleanupListeners.push(() => el.removeEventListener(type, fn, opts));
    };

    // Keyboard & IME
    const updateCompositionOverlay = (text: string) => {
      const cv = this.compositionView;
      if (!cv) return;
      if (!text) {
        cv.style.display = 'none';
        cv.textContent = '';
        return;
      }
      const theme = this.options.theme ?? {};
      const fontSize = Number(this.options.fontSize) || 15;
      const fontFamily = String(this.options.fontFamily || 'monospace');
      cv.style.left = textarea.style.left;
      cv.style.top = textarea.style.top;
      cv.style.height = `${this.cellH}px`;
      cv.style.lineHeight = `${this.cellH}px`;
      cv.style.font = `${fontSize}px ${fontFamily}`;
      cv.style.background = theme.background || '#1e1e2e';
      cv.style.color = theme.foreground || '#f8f8f2';
      cv.textContent = text;
      cv.style.display = 'block';
    };
    add(textarea, 'compositionstart', () => {
      this.composing = true;
      updateCompositionOverlay(textarea.value);
    });
    add(textarea, 'compositionupdate', (e: Event) => {
      const ev = e as CompositionEvent;
      updateCompositionOverlay(ev.data || textarea.value);
    });
    add(textarea, 'compositionend', (e: Event) => {
      this.composing = false;
      updateCompositionOverlay('');
      const ev = e as CompositionEvent;
      const text = ev.data ?? '';
      textarea.value = '';
      this.suppressInputUntil = performance.now() + 30;
      if (text && !this.options.disableStdin) {
        this.resetBlink();
        this.onDataEmitter.fire(text);
      }
    });
    add(textarea, 'input', () => {
      if (this.composing) return;
      if (performance.now() < this.suppressInputUntil) {
        textarea.value = '';
        return;
      }
      const text = textarea.value;
      textarea.value = '';
      if (text && !this.options.disableStdin) {
        this.resetBlink();
        this.onDataEmitter.fire(text);
      }
    });
    add(textarea, 'copy', (e: Event) => {
      if (!this.hasSelection()) return;
      const ev = e as ClipboardEvent;
      const selected = this.getSelection();
      if (selected && ev.clipboardData) {
        ev.clipboardData.setData('text/plain', selected);
        ev.preventDefault();
      }
    });
    add(textarea, 'paste', (e: Event) => {
      if (this.options.disableStdin) return;
      const ev = e as ClipboardEvent;
      const text = ev.clipboardData?.getData('text/plain');
      if (!text) return;
      ev.preventDefault();
      this.paste(text);
    });
    add(textarea, 'keydown', (e: Event) => {
      const ev = e as KeyboardEvent;
      if (this.customKeyHandler && !this.customKeyHandler(ev)) return;
      if (this.composing || ev.isComposing || ev.keyCode === 229 || ev.key === 'Process' || ev.key === 'Dead') return;
      if (ev.metaKey && !ev.ctrlKey && !ev.altKey) return;
      const seq = encodeKeyEvent(ev, this.modes.applicationCursorKeysMode);
      if (seq !== null) {
        ev.preventDefault();
        if (!this.options.disableStdin) {
          this.resetBlink();
          this.onKeyEmitter.fire({ key: seq, domEvent: ev });
          this.onDataEmitter.fire(seq);
        }
      }
    });
    add(textarea, 'keyup', (e: Event) => {
      const ev = e as KeyboardEvent;
      if (this.customKeyHandler) this.customKeyHandler(ev);
    });
    add(textarea, 'focus', () => {
      this.syncBlinkTimer();
      if (this.modes.sendFocusMode) this.onDataEmitter.fire('\x1b[I');
      this.paintNow();
    });
    add(textarea, 'blur', () => {
      this.syncBlinkTimer();
      if (this.modes.sendFocusMode) this.onDataEmitter.fire('\x1b[O');
      this.paintNow();
    });

    // Pointer / selection / links / mouse reporting
    add(root, 'mousedown', (e: Event) => {
      const ev = e as MouseEvent;
      if (track.contains(ev.target as Node | null)) return;
      // Prevent browser default on non-focusable canvas/div so Chromium does NOT immediately
      // blur our hidden textarea back to document.body right after `this.focus()`.
      if (!ev.defaultPrevented) ev.preventDefault();
      this.focus();
      const pos = this.cellCoordsFromMouse(ev);
      if (!pos) return;

      if (this.mouseTrackingActive(ev)) {
        const btn = ev.button === 1 ? 1 : ev.button === 2 ? 2 : 0;
        const mod = (ev.altKey ? 8 : 0) | (ev.ctrlKey ? 16 : 0);
        this.mousePressedButtons.add(ev.button);
        this.emitMouseReport(btn | mod, pos.col, pos.row, false);
        return;
      }

      if (ev.button !== 0) return;

      if (ev.detail === 3) {
        this.selectionRectangular = false;
        let startY = pos.bufferRow;
        let endY = pos.bufferRow;
        while (startY > 0 && this.buffer.active.getLine(startY)?.isWrapped) startY--;
        while (endY + 1 < this.buffer.active.length && this.buffer.active.getLine(endY + 1)?.isWrapped) endY++;
        this.selectLines(startY, endY);
        this.dragAnchor = null;
        return;
      }
      if (ev.detail === 2) {
        this.selectionRectangular = false;
        this.selectWordAt(pos.col, pos.bufferRow);
        this.dragAnchor = null;
        return;
      }
      if (ev.shiftKey && this.selection) {
        this.selection = normalizeSelection(this.selection.start, { x: pos.col + 1, y: pos.bufferRow });
        this.onSelectionChangeEmitter.fire();
        this.paintNow();
        return;
      }
      this.selectionRectangular = ev.altKey;
      this.dragAnchor = { x: pos.col, y: pos.bufferRow };
      this.clearSelection();
    });

    const doc = root.ownerDocument;
    add(doc, 'mousemove', (e: Event) => {
      const ev = e as MouseEvent;
      if (this.scrollbarDrag) {
        const trackH = track.clientHeight || 1;
        const maxY = this.buffer.active.baseY;
        const dy = ev.clientY - this.scrollbarDrag.startY;
        const thumbH = thumb.clientHeight || 20;
        const travel = Math.max(1, trackH - thumbH);
        this.scrollToLine(Math.round(this.scrollbarDrag.startViewportY + (dy / travel) * maxY));
        return;
      }
      const pos = this.cellCoordsFromMouse(ev);
      if (this.dragAnchor && pos) {
        const next = normalizeSelection(this.dragAnchor, { x: pos.col + 1, y: pos.bufferRow });
        this.selection = next;
        this.onSelectionChangeEmitter.fire();
        this.paintNow();
        return;
      }
      if (pos && screen.contains(ev.target as Node | null)) {
        if (this.mouseTrackingActive(ev)) {
          const inp = this.snapshot?.header.input;
          if (inp?.mouse_motion || (inp?.mouse_drag && ev.buttons > 0)) {
            const btn = (ev.buttons & 1 ? 0 : ev.buttons & 4 ? 1 : ev.buttons & 2 ? 2 : 3) + 32;
            const mod = (ev.altKey ? 8 : 0) | (ev.ctrlKey ? 16 : 0);
            this.emitMouseReport(btn | mod, pos.col, pos.row, false);
          }
          return;
        }
        this.updateHoveredLink(ev, pos.col, pos.bufferRow);
      } else if (this.hoveredLink) {
        this.clearHoveredLink(ev);
      }
    });

    add(doc, 'mouseup', (e: Event) => {
      const ev = e as MouseEvent;
      if (this.scrollbarDrag) {
        this.scrollbarDrag = null;
        if (!this.pointerInside) {
          track.style.opacity = '0';
          track.style.pointerEvents = 'none';
        }
        return;
      }
      if (this.mousePressedButtons.has(ev.button)) {
        this.mousePressedButtons.delete(ev.button);
        const pos = this.cellCoordsFromMouse(ev);
        const inp = this.snapshot?.header.input;
        if (pos && inp && (inp.mouse_click || inp.mouse_drag || inp.mouse_motion)) {
          const btn = ev.button === 1 ? 1 : ev.button === 2 ? 2 : 0;
          const mod = (ev.altKey ? 8 : 0) | (ev.ctrlKey ? 16 : 0);
          this.emitMouseReport(btn | mod, pos.col, pos.row, true);
        }
      }
      const hadSelection = this.hasSelection();
      this.dragAnchor = null;
      if (!hadSelection && ev.button === 0 && this.hoveredLink && screen.contains(ev.target as Node | null)) {
        const isMac = typeof navigator !== 'undefined' && /mac|iphone|ipad|ipod/i.test(navigator.platform || '');
        const linkMod = isMac ? ev.metaKey : ev.ctrlKey;
        if (linkMod) {
          this.hoveredLink.activate(ev, this.hoveredLink.text);
        }
      }
    });

    add(screen, 'mouseleave', (e: Event) => {
      this.clearHoveredLink(e as MouseEvent);
    });

    // Wheel
    add(screen, 'wheel', (e: Event) => {
      const ev = e as WheelEvent;
      if (ev.defaultPrevented) return;
      if (this.customWheelHandler && !this.customWheelHandler(ev)) return;
      const pos = this.cellCoordsFromMouse(ev);
      if (pos && this.mouseTrackingActive(ev)) {
        const btn = ev.deltaY < 0 ? 64 : 65;
        const mod = (ev.altKey ? 8 : 0) | (ev.ctrlKey ? 16 : 0);
        this.emitMouseReport(btn | mod, pos.col, pos.row, false);
        ev.preventDefault();
        return;
      }
      const lines = ev.deltaMode === 1 ? Math.round(ev.deltaY) : Math.sign(ev.deltaY) * Math.max(1, Math.round(Math.abs(ev.deltaY) / 36));
      if (lines === 0) return;
      if (this.snapshot?.header.alternate_active) {
        if (this.snapshot.header.input.alternate_scroll) {
          const code = lines < 0 ? 'A' : 'B';
          const seq = this.modes.applicationCursorKeysMode ? `\x1bO${code}` : `\x1b[${code}`;
          const count = Math.min(5, Math.abs(lines));
          this.onDataEmitter.fire(seq.repeat(count));
          ev.preventDefault();
        }
        return;
      }
      this.scrollLines(lines);
      ev.preventDefault();
    }, { passive: false });

    // Scrollbar drag
    add(thumb, 'mousedown', (e: Event) => {
      const ev = e as MouseEvent;
      ev.preventDefault();
      ev.stopPropagation();
      this.scrollbarDrag = { startY: ev.clientY, startViewportY: this.viewportY };
    });
    add(track, 'mousedown', (e: Event) => {
      const ev = e as MouseEvent;
      if (ev.target === thumb) return;
      ev.preventDefault();
      const rect = track.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (ev.clientY - rect.top) / Math.max(1, rect.height)));
      this.scrollToLine(Math.round(ratio * this.buffer.active.baseY));
    });
    add(root, 'mouseenter', () => {
      this.pointerInside = true;
      if (this.buffer.active.baseY > 0) {
        track.style.opacity = '1';
        track.style.pointerEvents = 'auto';
      }
    });
    add(root, 'mouseleave', () => {
      this.pointerInside = false;
      if (!this.scrollbarDrag) {
        track.style.opacity = '0';
        track.style.pointerEvents = 'none';
      }
    });
  }

  private selectWordAt(col: number, bufferRow: number): void {
    const snapshot = this.snapshot;
    if (!snapshot) return;
    const order = snapshot.header.alternate_active ? snapshot.header.alternate : snapshot.header.normal;
    const row = snapshot.rows.get(order.lines[bufferRow]!);
    if (!row) return;
    const list: { col: number; width: number; text: string }[] = [];
    for (const c of cells(row)) {
      if (c.width > 0) list.push({ col: c.column, width: c.width, text: c.text });
    }
    const idx = list.findIndex(c => col >= c.col && col < c.col + c.width);
    if (idx < 0) return;
    const isWord = (ch: string) => /[^\s"'`()[\]{}<>:;,]/.test(ch);
    const targetWord = isWord(list[idx]!.text);
    let s = idx;
    let e = idx;
    while (s > 0 && isWord(list[s - 1]!.text) === targetWord) s--;
    while (e + 1 < list.length && isWord(list[e + 1]!.text) === targetWord) e++;
    this.selection = {
      start: { x: list[s]!.col, y: bufferRow },
      end: { x: list[e]!.col + list[e]!.width, y: bufferRow },
    };
    this.onSelectionChangeEmitter.fire();
    this.paintNow();
  }

  private clearHoveredLink(ev: MouseEvent): void {
    if (this.hoveredLink) {
      this.hoveredLink.leave?.(ev, this.hoveredLink.text);
      this.hoveredLink = null;
      this.hoveredRow = -1;
      this.hoveredCol = -1;
      if (this.screenEl) this.screenEl.style.cursor = '';
      this.paintNow();
    }
  }

  private updateHoveredLink(ev: MouseEvent, col: number, bufferRow: number): void {
    const snapshot = this.snapshot;
    if (!snapshot) return;
    const order = snapshot.header.alternate_active ? snapshot.header.alternate : snapshot.header.normal;
    const row = snapshot.rows.get(order.lines[bufferRow]!);
    const isMac = typeof navigator !== 'undefined' && /mac|iphone|ipad|ipod/i.test(navigator.platform || '');
    const modHeld = isMac ? ev.metaKey : ev.ctrlKey;

    // 1. Check OSC 8 hyperlink directly on the cell style (full span range)
    if (row) {
      let spanIdx = 0;
      let curLink: string | null = null;
      let spanStart = 0;
      let hitUri: string | null = null;
      let hitStart = 0;
      let hitEnd = 0;
      for (const cell of cells(row)) {
        const next = row.styles[spanIdx];
        if (next?.column === cell.column) {
          if (hitUri && next.hyperlink !== hitUri) break;
          curLink = next.hyperlink;
          spanStart = cell.column;
          spanIdx++;
        }
        if (!hitUri && cell.column <= col && col < cell.column + Math.max(1, cell.width) && curLink) {
          hitUri = curLink;
          hitStart = spanStart;
          hitEnd = cell.column + Math.max(1, cell.width);
        } else if (hitUri && curLink === hitUri) {
          hitEnd = cell.column + Math.max(1, cell.width);
        }
      }
      if (hitUri) {
        const uri = hitUri;
        const link: ILink = {
          range: { start: { x: hitStart + 1, y: bufferRow + 1 }, end: { x: hitEnd, y: bufferRow + 1 } },
          text: uri,
          decorations: { pointerCursor: modHeld, underline: modHeld },
          activate: (e, text) => this.options.linkHandler?.activate(e, text),
        };
        this.setHoveredLink(ev, link, bufferRow, col);
        return;
      }
    }

    // 2. Check plain URL regex on the line
    const text = rowToString(row, true);
    if (text) {
      URL_REGEX.lastIndex = 0;
      let match: RegExpExecArray | null;
      while ((match = URL_REGEX.exec(text)) !== null) {
        const start = match.index;
        const end = start + match[0].length;
        if (col >= start && col < end) {
          const uri = match[0];
          const link: ILink = {
            range: { start: { x: start + 1, y: bufferRow + 1 }, end: { x: end, y: bufferRow + 1 } },
            text: uri,
            decorations: { pointerCursor: modHeld, underline: modHeld },
            activate: (e, t) => this.options.linkHandler?.activate(e, t),
          };
          this.setHoveredLink(ev, link, bufferRow, col);
          return;
        }
      }
    }

    // 3. Check registered custom link providers (e.g. fileLinks.ts), re-checking on column change too
    if (this.linkProviders.length > 0 && (bufferRow !== this.hoveredRow || col !== this.hoveredCol)) {
      this.hoveredRow = bufferRow;
      this.hoveredCol = col;
      const seq = ++this.linkLookupSeq;
      for (const provider of this.linkProviders) {
        provider.provideLinks(bufferRow + 1, (links) => {
          if (seq !== this.linkLookupSeq || this.disposed || !links) return;
          const hit = links.find(
            (l) =>
              bufferRow + 1 >= l.range.start.y &&
              bufferRow + 1 <= l.range.end.y &&
              col + 1 >= l.range.start.x &&
              col + 1 <= l.range.end.x,
          );
          if (hit) this.setHoveredLink(ev, hit, bufferRow, col);
          else this.clearHoveredLink(ev);
        });
      }
      return;
    }

    if (this.hoveredLink) {
      const l = this.hoveredLink;
      const inRange =
        bufferRow + 1 >= l.range.start.y &&
        bufferRow + 1 <= l.range.end.y &&
        col + 1 >= l.range.start.x &&
        col + 1 <= l.range.end.x;
      if (!inRange) this.clearHoveredLink(ev);
    }
  }

  private setHoveredLink(ev: MouseEvent, link: ILink, bufferRow: number, col: number): void {
    if (this.hoveredLink && this.hoveredLink.text !== link.text) {
      this.hoveredLink.leave?.(ev, this.hoveredLink.text);
    }
    this.hoveredLink = link;
    this.hoveredRow = bufferRow;
    this.hoveredCol = col;
    link.hover?.(ev, link.text);
    if (this.screenEl) {
      this.screenEl.style.cursor = link.decorations?.pointerCursor ? 'pointer' : '';
    }
    this.paintNow();
  }

  private updateScrollbar(): void {
    const track = this.scrollbarTrack;
    const thumb = this.scrollbarThumb;
    if (!track || !thumb) return;
    const baseY = this.buffer.active.baseY;
    if (baseY <= 0 || this.snapshot?.header.alternate_active) {
      track.style.display = 'none';
      track.style.pointerEvents = 'none';
      return;
    }
    track.style.display = 'block';
    const visible = track.style.opacity === '1' || this.pointerInside || !!this.scrollbarDrag;
    track.style.pointerEvents = visible ? 'auto' : 'none';
    const total = baseY + this.rows;
    const trackH = track.clientHeight || this.rows * this.cellH;
    const thumbH = Math.max(20, Math.round((this.rows / total) * trackH));
    const maxTop = Math.max(0, trackH - thumbH);
    const top = baseY > 0 ? Math.round((this.viewportY / baseY) * maxTop) : 0;
    thumb.style.height = `${thumbH}px`;
    thumb.style.top = `${top}px`;
  }

  private paintNow(): void {
    if (this.disposed) return;
    const screen = this.screenEl;
    const canvas = this.canvas;
    const ctx = this.ctx;
    if (!screen || !canvas || !ctx) return;

    const cssW = Math.max(1, Math.round(this.cols * this.cellW));
    const cssH = Math.max(1, Math.round(this.rows * this.cellH));
    screen.style.width = `${cssW}px`;
    screen.style.height = `${cssH}px`;

    const dpr = typeof window !== 'undefined' && window.devicePixelRatio ? window.devicePixelRatio : 1;
    const pixelW = Math.max(1, Math.round(cssW * dpr));
    const pixelH = Math.max(1, Math.round(cssH * dpr));
    if (canvas.width !== pixelW || canvas.height !== pixelH) {
      canvas.width = pixelW;
      canvas.height = pixelH;
      canvas.style.width = `${cssW}px`;
      canvas.style.height = `${cssH}px`;
    }

    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const snapshot = this.snapshot;
    const theme = this.options.theme ?? {};
    const themeBg = theme.background;
    const isTransparentTheme = themeBg === 'transparent' || (typeof themeBg === 'string' && /^rgba\(/i.test(themeBg));
    const defaultBg = isTransparentTheme
      ? themeBg!
      : snapshot
        ? rgbHex(resolveSnapshotColor('background', snapshot))
        : themeBg || '#1e1e2e';
    const defaultFg = snapshot
      ? rgbHex(resolveSnapshotColor('foreground', snapshot))
      : theme.foreground || '#f8f8f2';
    const cursorColor = snapshot
      ? rgbHex(resolveSnapshotColor('cursor', snapshot))
      : theme.cursor || defaultFg;
    const focused = typeof document !== 'undefined' && document.activeElement === this.textarea;
    const selectionBg = (!focused && theme.selectionInactiveBackground) || theme.selectionBackground || 'rgba(139, 233, 253, 0.28)';

    // Always clear first so transparent / semi-transparent rgba backgrounds never accumulate alpha
    ctx.clearRect(0, 0, cssW, cssH);
    if (defaultBg !== 'transparent') {
      ctx.fillStyle = defaultBg;
      ctx.fillRect(0, 0, cssW, cssH);
    }

    const fontSize = Number(this.options.fontSize) || 15;
    const fontFamily = String(this.options.fontFamily || 'monospace');
    const padY = Math.max(0, (this.cellH - fontSize) * 0.5);
    ctx.textBaseline = 'top';

    const sel = this.getSelectionPosition();

    if (snapshot) {
      const h = snapshot.header;
      const order = h.alternate_active ? h.alternate : h.normal;
      const topY = h.alternate_active ? 0 : this.viewportY;

      for (let y = 0; y < this.rows; y++) {
        const lineIdx = topY + y;
        const key = order.lines[lineIdx];
        const row = key !== undefined ? snapshot.rows.get(key) : undefined;
        const py = y * this.cellH;

        if (row) {
          let spanIdx = 0;
          let curStyle: Style | null = null;
          let curFg = defaultFg;
          let curBg = defaultBg;
          let curBold = false;
          let curItalic = false;
          let curHidden = false;
          let curUnderline: Style['underline'] = 'none';
          let curUnderlineColor: string | null = null;
          let curStrike = false;
          let curOverline = false;

          for (const cell of cells(row)) {
            const next = row.styles[spanIdx];
            if (next?.column === cell.column) {
              curStyle = next.style;
              let fg = resolveSnapshotColor(curStyle.foreground, snapshot);
              let bg = resolveSnapshotColor(curStyle.background, snapshot);
              if (curStyle.dim) fg = dimRgb(fg);
              if (curStyle.inverse) [fg, bg] = [bg, fg];
              curFg = rgbHex(fg);
              curBg = rgbHex(bg);
              curBold = curStyle.bold;
              curItalic = curStyle.italic;
              curHidden = curStyle.hidden;
              curUnderline = curStyle.underline;
              curUnderlineColor = curStyle.underline_color ? rgbHex(resolveSnapshotColor(curStyle.underline_color, snapshot)) : null;
              curStrike = curStyle.strikethrough;
              curOverline = curStyle.overline;
              spanIdx++;
            }
            if (cell.width <= 0) continue;
            const px = cell.column * this.cellW;
            const cw = cell.width * this.cellW;

            if (curBg !== defaultBg) {
              ctx.fillStyle = curBg;
              ctx.fillRect(px, py, cw + 0.5, this.cellH + 0.5);
            }

            if (!curHidden && cell.text && cell.text !== ' ' && cell.text !== '\t') {
              ctx.font = `${curItalic ? 'italic ' : ''}${curBold ? 'bold ' : ''}${fontSize}px ${fontFamily}`;
              ctx.fillStyle = curFg;
              ctx.fillText(cell.text, px, py + padY);
            }

            if (curUnderline !== 'none') {
              ctx.strokeStyle = curUnderlineColor ?? curFg;
              ctx.lineWidth = 1;
              const uy = Math.floor(py + this.cellH - 1.5) + 0.5;
              ctx.beginPath();
              if (curUnderline === 'double') {
                ctx.moveTo(px, uy - 2); ctx.lineTo(px + cw, uy - 2);
                ctx.moveTo(px, uy); ctx.lineTo(px + cw, uy);
              } else if (curUnderline === 'curly') {
                const amp = 1.5;
                const step = Math.max(2, cw / 4);
                ctx.moveTo(px, uy);
                for (let x = px; x < px + cw; x += step) {
                  ctx.quadraticCurveTo(x + step * 0.25, uy - amp, x + step * 0.5, uy);
                  ctx.quadraticCurveTo(x + step * 0.75, uy + amp, Math.min(px + cw, x + step), uy);
                }
              } else if (curUnderline === 'dotted') {
                ctx.setLineDash([1, 2]);
                ctx.moveTo(px, uy); ctx.lineTo(px + cw, uy);
              } else if (curUnderline === 'dashed') {
                ctx.setLineDash([3, 2]);
                ctx.moveTo(px, uy); ctx.lineTo(px + cw, uy);
              } else {
                ctx.moveTo(px, uy); ctx.lineTo(px + cw, uy);
              }
              ctx.stroke();
              if (curUnderline === 'dotted' || curUnderline === 'dashed') ctx.setLineDash([]);
            }
            if (curStrike) {
              ctx.strokeStyle = curFg;
              ctx.lineWidth = 1;
              const sy = Math.floor(py + this.cellH * 0.5) + 0.5;
              ctx.beginPath();
              ctx.moveTo(px, sy); ctx.lineTo(px + cw, sy);
              ctx.stroke();
            }
            if (curOverline) {
              ctx.strokeStyle = curFg;
              ctx.lineWidth = 1;
              ctx.beginPath();
              ctx.moveTo(px, py + 0.5); ctx.lineTo(px + cw, py + 0.5);
              ctx.stroke();
            }
          }
        }

        // Selection highlight overlay
        if (sel && lineIdx >= sel.start.y && lineIdx <= sel.end.y) {
          const sx = this.selectionRectangular ? Math.min(sel.start.x, sel.end.x) : (lineIdx === sel.start.y ? sel.start.x : 0);
          const ex = this.selectionRectangular ? Math.max(sel.start.x, sel.end.x) : (lineIdx === sel.end.y ? sel.end.x : this.cols);
          if (ex > sx) {
            ctx.fillStyle = selectionBg;
            ctx.fillRect(sx * this.cellW, py, (ex - sx) * this.cellW, this.cellH);
          }
        }

        // Hovered link underline
        if (
          this.hoveredLink?.decorations?.underline &&
          lineIdx + 1 >= this.hoveredLink.range.start.y &&
          lineIdx + 1 <= this.hoveredLink.range.end.y
        ) {
          const lx0 = (this.hoveredLink.range.start.x - 1) * this.cellW;
          const lx1 = this.hoveredLink.range.end.x * this.cellW;
          ctx.strokeStyle = defaultFg;
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.moveTo(lx0, py + this.cellH - 1.5);
          ctx.lineTo(lx1, py + this.cellH - 1.5);
          ctx.stroke();
        }
      }

      // Cursor rendering & IME textarea anchor
      const cursorRow = h.alternate_active ? order.cursor[1] : order.history + order.cursor[1] - topY;
      const cursorCol = Math.max(0, Math.min(this.cols - 1, order.cursor[0]));
      if (this.textarea && cursorRow >= 0 && cursorRow < this.rows) {
        this.textarea.style.left = `${cursorCol * this.cellW}px`;
        this.textarea.style.top = `${cursorRow * this.cellH}px`;
      }
      if (h.cursor.visible && (!focused || this.cursorVisibleBlink) && cursorRow >= 0 && cursorRow < this.rows) {
        const cx = cursorCol * this.cellW;
        const cy = cursorRow * this.cellH;
        const cursorLineKey = order.lines[topY + cursorRow];
        const cursorRowObj = cursorLineKey !== undefined ? snapshot.rows.get(cursorLineKey) : undefined;
        let cursorCellWidth = 1;
        let cursorChar = '';
        if (cursorRowObj) {
          for (const c of cells(cursorRowObj)) {
            if (c.column === cursorCol) {
              cursorCellWidth = Math.max(1, c.width);
              cursorChar = c.text;
              break;
            }
            if (c.column > cursorCol) break;
          }
        }
        const cw = cursorCellWidth * this.cellW;
        ctx.fillStyle = cursorColor;
        ctx.strokeStyle = cursorColor;
        if (this.options.cursorStyle === 'bar') {
          ctx.fillRect(cx, cy, focused ? 2 : 1, this.cellH);
        } else if (this.options.cursorStyle === 'underline') {
          ctx.fillRect(cx, cy + this.cellH - 2, cw, focused ? 2 : 1);
        } else if (focused) {
          ctx.fillRect(cx, cy, cw, this.cellH);
          if (cursorChar && cursorChar !== ' ' && cursorChar !== '\t') {
            ctx.font = `${fontSize}px ${fontFamily}`;
            ctx.fillStyle = theme.cursorAccent || (defaultBg === 'transparent' ? '#000000' : defaultBg);
            ctx.fillText(cursorChar, cx, cy + padY);
          }
        } else {
          ctx.lineWidth = 1;
          ctx.strokeRect(cx + 0.5, cy + 0.5, cw - 1, this.cellH - 1);
        }
      }
    } else if (this.fallbackLines.length > 0) {
      ctx.font = `${fontSize}px ${fontFamily}`;
      ctx.fillStyle = defaultFg;
      const start = Math.max(0, this.fallbackLines.length - this.rows);
      for (let y = 0; y < this.rows && start + y < this.fallbackLines.length; y++) {
        ctx.fillText(this.fallbackLines[start + y]!, 0, y * this.cellH + padY);
      }
    }

    ctx.restore();
    this.updateScrollbar();
    this.onRenderEmitter.fire({ start: 0, end: Math.max(0, this.rows - 1) });
  }
}

/** Drop-in replacement for `@xterm/addon-search` operating directly on `DirectTerminal`. */
export class DirectSearchAddon implements ITerminalAddon {
  private term: DirectTerminal | null = null;
  private lastPos: { row: number; col: number } | null = null;

  activate(terminal: DirectTerminal): void {
    this.term = terminal;
  }

  dispose(): void {
    this.term = null;
    this.lastPos = null;
  }

  findNext(term: string, _opts?: { caseSensitive?: boolean; regex?: boolean; incremental?: boolean }): boolean {
    return this.search(term, 1);
  }

  findPrevious(term: string, _opts?: { caseSensitive?: boolean; regex?: boolean; incremental?: boolean }): boolean {
    return this.search(term, -1);
  }

  clearDecorations(): void {
    this.lastPos = null;
  }

  private search(query: string, dir: 1 | -1): boolean {
    if (!this.term || !query) return false;
    const buf = this.term.buffer.active;
    const total = buf.length;
    if (total <= 0) return false;
    const needle = query.toLowerCase();
    const startRow = this.lastPos ? this.lastPos.row : dir === 1 ? 0 : total - 1;
    for (let step = 0; step < total; step++) {
      const row = (startRow + step * dir + total) % total;
      const text = (buf.getLine(row)?.translateToString(true) ?? '').toLowerCase();
      const fromCol = step === 0 && this.lastPos ? (dir === 1 ? this.lastPos.col + 1 : Math.max(0, this.lastPos.col - 1)) : (dir === 1 ? 0 : text.length);
      const idx = dir === 1 ? text.indexOf(needle, fromCol) : text.lastIndexOf(needle, fromCol);
      if (idx >= 0) {
        this.lastPos = { row, col: idx };
        this.term.select(idx, row, query.length);
        this.term.scrollToLine(Math.max(0, row - Math.floor(this.term.rows / 2)));
        return true;
      }
    }
    return false;
  }
}

/** Drop-in replacement for `@xterm/addon-serialize` operating directly on `DirectTerminal`. */
export class DirectSerializeAddon implements ITerminalAddon {
  private term: DirectTerminal | null = null;
  activate(terminal: DirectTerminal): void {
    this.term = terminal;
  }
  dispose(): void {
    this.term = null;
  }
  serialize(opts?: { scrollback?: number }): string {
    return this.term?.serializeText(opts?.scrollback ?? 5000) ?? '';
  }
}
