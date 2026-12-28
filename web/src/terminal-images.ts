import type { DirectTerminal as Terminal } from './direct-terminal';
import type { InlineImage, Snapshot } from './protocol';

interface ImageUrl { readonly data: string; readonly url: string }

/** Paint the native image tiles over xterm's current viewport without consuming any VT or input. */
export class TerminalImages {
  private snapshot: Snapshot | null = null;
  private layer: HTMLElement | null = null;
  private readonly images = new Map<string, ImageUrl>();
  private frame: number | null = null;

  constructor(private readonly term: Terminal, private readonly current: (snapshot: Snapshot) => boolean) {}

  update(snapshot: Snapshot): void {
    if (this.frame !== null) cancelAnimationFrame(this.frame);
    this.frame = null;
    if (!snapshot.graphics) { this.clear(); return; }
    if (this.snapshot?.header.run_id !== snapshot.header.run_id ||
        this.snapshot?.header.pane_id !== snapshot.header.pane_id) this.clear();
    this.snapshot = snapshot;
    for (const [id, image] of this.images) {
      if (snapshot.graphics.assets.get(id)?.data !== image.data) {
        URL.revokeObjectURL(image.url);
        this.images.delete(id);
      }
    }
    this.paint();
  }

  refresh = (): void => {
    if (!this.snapshot || this.frame !== null) return;
    const snapshot = this.snapshot;
    this.frame = requestAnimationFrame(() => {
      this.frame = null;
      if (this.snapshot === snapshot && this.current(snapshot)) this.paint();
    });
  };

  clear(): void {
    if (this.frame !== null) cancelAnimationFrame(this.frame);
    this.frame = null;
    this.snapshot = null;
    this.layer?.remove();
    this.layer = null;
    for (const image of this.images.values()) URL.revokeObjectURL(image.url);
    this.images.clear();
  }

  private url(asset: InlineImage): string {
    const existing = this.images.get(asset.id);
    if (existing) return existing.url;
    const bytes = Uint8Array.from(atob(asset.data), character => character.charCodeAt(0));
    const url = URL.createObjectURL(new Blob([bytes], { type: 'image/png' }));
    this.images.set(asset.id, { data: asset.data, url });
    return url;
  }

  private paint(): void {
    const snapshot = this.snapshot;
    const graphics = snapshot?.graphics;
    const screen = this.term.element?.querySelector<HTMLElement>('.xterm-screen');
    if (!snapshot || !graphics || !screen) return;
    const { header } = snapshot;
    const buffer = this.term.buffer.active;
    const alternate = header.alternate_active;
    const rect = screen.getBoundingClientRect();
    if (!rect.width || !rect.height || this.term.cols !== header.cols || this.term.rows !== header.rows ||
        (buffer.type === 'alternate') !== alternate) {
      this.layer?.replaceChildren();
      return;
    }
    const order = alternate ? header.alternate : header.normal;
    const top = alternate ? 0 : buffer.viewportY;
    const cellWidth = rect.width / header.cols;
    const cellHeight = rect.height / header.rows;
    const cursorRow = order.history + order.cursor[1];
    const cursorColumn = Math.min(order.cursor[0], header.cols - 1);
    const selection = this.term.getSelectionPosition();
    const fragment = screen.ownerDocument.createDocumentFragment();
    for (let row = 0; row < header.rows; row++) {
      const index = top + row;
      const key = order.lines[index];
      const spans = key === undefined ? undefined : graphics.rows.get(key);
      if (!spans) continue;
      for (const span of spans) {
        const asset = graphics.assets.get(span.image)!;
        const end = span.column + span.length;
        const cursor = header.cursor.visible && index === cursorRow && span.column <= cursorColumn && end > cursorColumn;
        const selected = selection && index >= selection.start.y && index <= selection.end.y &&
          (index > selection.start.y || end > selection.start.x) &&
          (index < selection.end.y || span.column < selection.end.x);
        const image = screen.ownerDocument.createElement('div');
        image.className = 'terminal-image-tile';
        Object.assign(image.style, {
          left: `${span.column * cellWidth}px`,
          top: `${row * cellHeight}px`,
          width: `${span.length * cellWidth}px`,
          height: `${cellHeight}px`,
          backgroundImage: `url("${this.url(asset)}")`,
          backgroundSize: `${asset.cols * cellWidth}px ${asset.rows * cellHeight}px`,
          backgroundPosition: `${-span.x * cellWidth}px ${-span.y * cellHeight}px`,
          opacity: cursor || selected ? '0.55' : '',
        });
        fragment.append(image);
      }
    }
    if (!fragment.childNodes.length) {
      this.layer?.remove();
      this.layer = null;
      return;
    }
    if (!this.layer) {
      this.layer = screen.ownerDocument.createElement('div');
      this.layer.className = 'terminal-inline-images';
      this.layer.setAttribute('aria-hidden', 'true');
      screen.append(this.layer);
    }
    this.layer.replaceChildren(fragment);
  }
}
