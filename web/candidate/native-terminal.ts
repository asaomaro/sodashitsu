import type { TerminalRegistry, TermEntry } from '../adopted/packages/web/src/term/TerminalRegistry';
import type { HostPalette, Snapshot } from '../src/protocol';
import { NativeDisplay } from '../src/terminal';

/** Paint only into the currently mounted source terminal; no legacy wire decoding. */
export class NativeTerminalBridge {
  private displays = new Map<string, { entry: TermEntry; display: NativeDisplay; chain: Promise<void>; snapshot?: Snapshot }>();
  private scrollbackByEntry = new WeakMap<TermEntry, number>();
  private palette: HostPalette | null = null;
  constructor(private readonly registry: TerminalRegistry, private readonly scrollback: (limit: number) => number = limit => limit) {}

  async render(snapshot: Snapshot, current: () => boolean): Promise<boolean> {
    const pane = snapshot.header.pane_id;
    const entry = this.registry.get(pane);
    if (!entry || !this.registry.isVisible(pane) || !current()) return false;
    let target = this.displays.get(pane);
    if (target && target.entry !== entry) {
      target.display.dispose();
      this.displays.delete(pane);
      target = undefined;
    }
    if (!target) {
      let limit = this.scrollbackByEntry.get(entry);
      if (limit === undefined) {
        limit = this.scrollback(snapshot.header.limits.scrollback);
        this.scrollbackByEntry.set(entry, limit);
      }
      target = { entry, display: new NativeDisplay(entry.term, limit), chain: Promise.resolve() };
      if (this.palette) target.display.configurePalette(this.palette);
      this.displays.set(pane, target);
    }
    target.snapshot = snapshot;
    const currentTarget = target;
    const painting = target.chain.catch(() => {}).then(async () => {
      if (!current() || this.registry.get(pane) !== entry || !this.registry.isVisible(pane)) return;
      await currentTarget.display.apply(snapshot);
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
      });
      target.chain = repaint;
      void repaint.catch(error => console.error('Candidate terminal theme failed:', error instanceof Error ? error.message : String(error)));
    }
  }

  reset(): void {
    for (const { display } of this.displays.values()) display.dispose();
    this.displays.clear();
  }
}
