import type { TerminalRegistry, TermEntry } from '../adopted/packages/web/src/term/TerminalRegistry';
import type { Snapshot } from '../src/protocol';
import { NativeDisplay } from '../src/terminal';

/** Paint only into the currently mounted source terminal; no legacy wire decoding. */
export class NativeTerminalBridge {
  private displays = new Map<string, { entry: TermEntry; display: NativeDisplay }>();
  constructor(private readonly registry: TerminalRegistry) {}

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
      target = { entry, display: new NativeDisplay(entry.term) };
      this.displays.set(pane, target);
    }
    await target.display.apply(snapshot);
    return current() && this.registry.get(pane) === entry && this.registry.isVisible(pane);
  }

  reset(): void {
    for (const { display } of this.displays.values()) display.dispose();
    this.displays.clear();
  }
}
