import type { TerminalRegistry, TermEntry } from '../adopted/packages/web/src/term/TerminalRegistry';
import { cells, type HostPalette, type Snapshot } from '../src/protocol';
import { NativeDisplay } from '../src/terminal';
import { TerminalImages } from '../src/terminal-images';

function visibleNonEmptyRowCount(snapshot: Snapshot): number {
  const h = snapshot?.header;
  if (!h || !snapshot.rows) return 0;
  const order = h.alternate_active ? h.alternate : h.normal;
  if (!order?.lines) return 0;
  const start = h.alternate_active ? 0 : order.history;
  let count = 0;
  for (let i = start; i < order.lines.length; i++) {
    const row = snapshot.rows.get(order.lines[i]!);
    if (!row) continue;
    for (const cell of cells(row)) {
      if (cell.text.trim().length > 0) {
        count++;
        break;
      }
    }
  }
  return count;
}

const RESIZE_SETTLE_WINDOW_MS = 1000;
const RESIZE_BLANK_HOLD_CAP_MS = 500;

function isDepletedResizeFrame(preResizeRows: number, nextRows: number): boolean {
  if (preResizeRows <= 0) return false;
  if (nextRows === 0) return true;
  return preResizeRows >= 4 && nextRows <= Math.max(2, Math.floor(preResizeRows * 0.2));
}

type Target = { entry: TermEntry; display: NativeDisplay; images: TerminalImages; chain: Promise<void>; snapshot?: Snapshot;
  accepted?: Snapshot; lastResizeAt?: number; preResizeRows?: number; holdStartedAt?: number; wakeHold?: () => void;
  owner: () => boolean; dispose: () => void };

/** Paint only into the currently mounted source terminal; no legacy wire decoding. */
export class NativeTerminalBridge {
  private displays = new Map<string, Target>();
  private scrollbackByEntry = new WeakMap<TermEntry, number>();
  private palette: HostPalette | null = null;
  constructor(private readonly registry: TerminalRegistry, private readonly scrollback: (limit: number) => number = limit => limit,
    private readonly owner: (pane:string,run:string)=>()=>boolean = () => () => true) {}
  painted(pane: string): Snapshot | null { const target=this.displays.get(pane);
    return target?.accepted && this.registry.get(pane)===target.entry && this.registry.isVisible(pane) && target.owner() ? target.accepted : null; }

  async render(snapshot: Snapshot, current: () => boolean): Promise<boolean> {
    const pane = snapshot.header.pane_id;
    const entry = this.registry.get(pane);
    if (!entry || !this.registry.isVisible(pane) || !current()) return false;
    let target = this.displays.get(pane);
    if (target && target.entry !== entry) {
      target.dispose();
      this.displays.delete(pane);
      target = undefined;
    }
    if (!target) {
      let limit = this.scrollbackByEntry.get(entry);
      if (limit === undefined) {
        limit = this.scrollback(snapshot.header.limits.scrollback);
        this.scrollbackByEntry.set(entry, limit);
      }
      const display = new NativeDisplay(entry.term, limit);
      let targetRef:Target;
      const images = new TerminalImages(entry.term, value => this.displays.get(pane) === targetRef &&
        this.registry.get(pane) === entry && this.registry.isVisible(pane) && targetRef.owner() && display.paintedSnapshot() === value);
      const subscriptions = [entry.term.onScroll(images.refresh), entry.term.onSelectionChange(images.refresh), entry.term.onRender(images.refresh)];
      const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(images.refresh);
      observer?.observe(entry.element);const screen=entry.element.querySelector('.xterm-screen');if(screen)observer?.observe(screen);
      targetRef = { entry, display, images, chain: Promise.resolve(), owner: () => false,
        dispose: () => { targetRef.wakeHold?.(); targetRef.wakeHold = undefined; observer?.disconnect();for(const subscription of subscriptions)subscription.dispose();images.clear();display.dispose(); } };
      target = targetRef;
      if (this.palette) target.display.configurePalette(this.palette);
      this.displays.set(pane, target);
    }
    target.snapshot = snapshot;
    // Immediately wake any resize-blank hold so the redrawn frame paints with 0ms added delay.
    target.wakeHold?.();
    target.wakeHold = undefined;
    const currentTarget = target;
    const painting = target.chain.catch(() => {}).then(async () => {
      if (!current() || this.registry.get(pane) !== entry || !this.registry.isVisible(pane)) return;
      // Coalesce burst snapshots (e.g. rapid resize drag or fast output): skip stale queued frames.
      if (currentTarget.snapshot !== snapshot) return;
      // Suppress transient blank or mid-redraw depleted frames emitted by apps right after SIGWINCH:
      // hold up to RESIZE_BLANK_HOLD_CAP_MS while waking immediately when the redrawn frame arrives.
      const prev = currentTarget.display.paintedSnapshot();
      const now = performance.now();
      if (prev?.header && snapshot.header && (prev.header.cols !== snapshot.header.cols || prev.header.rows !== snapshot.header.rows)) {
        const prevRows = visibleNonEmptyRowCount(prev);
        if (currentTarget.lastResizeAt === undefined || now - currentTarget.lastResizeAt >= RESIZE_SETTLE_WINDOW_MS) {
          currentTarget.preResizeRows = prevRows;
        } else if (prevRows > (currentTarget.preResizeRows ?? 0)) {
          currentTarget.preResizeRows = prevRows;
        }
        currentTarget.lastResizeAt = now;
        currentTarget.holdStartedAt = undefined;
      } else if (currentTarget.lastResizeAt !== undefined && now - currentTarget.lastResizeAt >= RESIZE_SETTLE_WINDOW_MS) {
        currentTarget.preResizeRows = undefined;
        currentTarget.holdStartedAt = undefined;
      }
      const recentResize = currentTarget.lastResizeAt !== undefined && now - currentTarget.lastResizeAt < RESIZE_SETTLE_WINDOW_MS;
      const preRows = currentTarget.preResizeRows ?? 0;
      const prevRowsNow = prev?.header ? visibleNonEmptyRowCount(prev) : 0;
      const nextRows = prev?.header && snapshot.header ? visibleNonEmptyRowCount(snapshot) : -1;
      const holdCap =
        recentResize && nextRows >= 0 && isDepletedResizeFrame(preRows, nextRows)
          ? RESIZE_BLANK_HOLD_CAP_MS
          : !recentResize && prevRowsNow >= 4 && nextRows === 0
            ? 120
            : 0;
      if (holdCap > 0) {
        const started = currentTarget.holdStartedAt ?? now;
        currentTarget.holdStartedAt = started;
        const remaining = holdCap - (now - started);
        if (remaining > 0) {
          await new Promise<void>(resolve => {
            const timer = setTimeout(() => {
              if (currentTarget.wakeHold === done) currentTarget.wakeHold = undefined;
              resolve();
            }, remaining);
            const done = () => {
              clearTimeout(timer);
              resolve();
            };
            currentTarget.wakeHold = done;
          });
          if (!current() || this.registry.get(pane) !== entry || !this.registry.isVisible(pane)) return;
          if (currentTarget.snapshot !== snapshot) return;
        }
        currentTarget.holdStartedAt = undefined;
      } else if (nextRows > 0) {
        currentTarget.holdStartedAt = undefined;
      }
      await currentTarget.display.apply(snapshot);
      if (!current() || this.displays.get(pane) !== currentTarget || this.registry.get(pane) !== entry || !this.registry.isVisible(pane)) return;
      currentTarget.owner=this.owner(pane,snapshot.header.run_id);
      const painted=currentTarget.display.paintedSnapshot();if(painted){currentTarget.accepted=painted;currentTarget.images.update(painted);}
    });
    target.chain = painting;
    await painting;
    return current() && this.registry.get(pane) === entry && this.registry.isVisible(pane);
  }

  setPalette(palette: HostPalette): void {
    this.palette = palette;
    for (const [pane, target] of this.displays) {
      const repaint = target.chain.catch(() => {}).then(async () => {
        if (this.displays.get(pane) !== target || this.registry.get(pane) !== target.entry || !this.registry.isVisible(pane) || !target.snapshot) return;
        await target.display.setPalette(palette, target.snapshot);
        if(this.displays.get(pane)!==target||this.registry.get(pane)!==target.entry||!this.registry.isVisible(pane)||!target.owner())return;
        const painted=target.display.paintedSnapshot();if(painted){target.accepted=painted;target.images.update(painted);}
      });
      target.chain = repaint;
      void repaint.catch(error => console.error('Candidate terminal theme failed:', error instanceof Error ? error.message : String(error)));
    }
  }

  reset(): void {
    for (const target of this.displays.values()) target.dispose();
    this.displays.clear();
  }
  hide(pane:string):void {
    const target=this.displays.get(pane);
    if(target){
      // Keep `target.display` (and its previous snapshot state) alive across tab/workspace switches
      // so returning to the pane repaints incrementally without a blank reset flash.
      target.wakeHold?.();
      target.wakeHold=undefined;
      target.images.clear();
      target.accepted=undefined;
      target.owner=()=>false;
    }
  }
}
