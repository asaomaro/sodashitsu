import { DirectTerminal, type ITheme } from './direct-terminal';
import { cells, type Snapshot, type Color, type RGB, type HostPalette } from './protocol';

export type Terminal = DirectTerminal;

const colorKey = (color: Color) => JSON.stringify(color);
const dim = (rgb: RGB): RGB => rgb.map(c => Math.floor(c * 0.66)) as unknown as RGB;

export function resolveColor(color: Color, snapshot: Snapshot): RGB {
  const h = snapshot.header;
  const override = h.palette.find(([key]) => colorKey(key) === colorKey(color));
  if (override) return override[1];
  if (typeof color === 'string') {
    if (color === 'bright_foreground') return h.host_palette.foreground;
    if (color === 'dim_foreground') return dim(h.host_palette.foreground);
    return h.host_palette[color];
  }
  if ('rgb' in color) return color.rgb;
  if ('dim' in color) return dim(h.host_palette.ansi[color.dim]!);
  return h.host_palette.ansi[color.indexed]!;
}

const hex = (rgb: RGB) => '#' + rgb.map(n => n.toString(16).padStart(2, '0')).join('');

export function theme(snapshot: Snapshot, current: ITheme = {}): ITheme {
  return {
    ...current,
    foreground: hex(resolveColor('foreground', snapshot)),
    background: hex(resolveColor('background', snapshot)),
    cursor: hex(resolveColor('cursor', snapshot)),
  };
}

export function safeLink(uri: string | null): string | null {
  if (!uri || /[\x00-\x20\x7f-\x9f]/u.test(uri)) return null;
  try {
    const url = new URL(uri);
    return ['http:', 'https:'].includes(url.protocol) ? url.href : null;
  } catch {
    return null;
  }
}

/** Direct Snapshot -> DirectTerminal adapter. Zero ANSI re-encoding or VT re-parsing. */
export class NativeDisplay {
  private previous: Snapshot | null = null;
  private disposed = false;
  private painting = 0;
  private hostPalette: HostPalette | null = null;

  constructor(readonly term: DirectTerminal, private readonly scrollbackLimit?: number) {}

  dispose(): void {
    this.disposed = true;
    this.previous = null;
  }

  paintedSnapshot(): Snapshot | null {
    return this.painting ? null : this.previous;
  }

  async apply(snapshot: Snapshot, _paletteOnly = false): Promise<void> {
    if (this.disposed) return;
    if (this.scrollbackLimit !== undefined) {
      const normal = snapshot.header.normal;
      const history = Math.min(normal.history, this.scrollbackLimit);
      if (history !== normal.history) {
        snapshot = {
          ...snapshot,
          header: {
            ...snapshot.header,
            normal: { ...normal, history, lines: normal.lines.slice(normal.history - history) },
          },
        };
      }
    }
    if (this.hostPalette) {
      const palette = this.hostPalette;
      const original = snapshot.header.host_palette;
      snapshot = {
        ...snapshot,
        header: {
          ...snapshot.header,
          host_palette: {
            ...palette,
            ansi: original.ansi.map((color, index) => (index < 16 ? (palette.ansi[index] ?? color) : color)),
          },
        },
      };
    }
    this.painting++;
    try {
      const nextScrollback = Math.min(snapshot.header.limits.scrollback, this.scrollbackLimit ?? snapshot.header.limits.scrollback);
      if (this.term.options.scrollback !== nextScrollback) this.term.options.scrollback = nextScrollback;
      const nextTheme = theme(snapshot, this.term.options.theme);
      const curTheme = this.term.options.theme;
      if (
        !curTheme ||
        curTheme.foreground !== nextTheme.foreground ||
        curTheme.background !== nextTheme.background ||
        curTheme.cursor !== nextTheme.cursor
      ) {
        this.term.options.theme = nextTheme;
      }
      this.term.applySnapshot(snapshot);
      if (!this.disposed) this.previous = snapshot;
    } finally {
      this.painting--;
    }
  }

  async setPalette(palette: HostPalette, snapshot: Snapshot): Promise<void> {
    this.hostPalette = palette;
    await this.apply(snapshot, true);
  }

  configurePalette(palette: HostPalette): void {
    this.hostPalette = palette;
  }

  selectionText(): string {
    const snapshot = this.previous;
    const selection = this.term.getSelectionPosition();
    if (!snapshot || !selection) return '';
    const order = snapshot.header.alternate_active ? snapshot.header.alternate : snapshot.header.normal;
    let result = '';
    for (let y = selection.start.y; y <= selection.end.y && y < order.lines.length; y++) {
      const row = snapshot.rows.get(order.lines[y]!);
      if (!row) continue;
      const start = y === selection.start.y ? selection.start.x : 0;
      const end = y === selection.end.y ? selection.end.x : snapshot.header.cols;
      let line = '';
      for (const cell of cells(row)) {
        if (cell.column >= start && cell.column < end) line += cell.text;
      }
      if (y < selection.end.y && !row.wrapped) line = line.replace(/ +$/u, '');
      result += line;
      if (y < selection.end.y && !row.wrapped) result += '\n';
    }
    return result;
  }
}
