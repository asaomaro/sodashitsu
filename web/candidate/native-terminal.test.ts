import { describe, expect, it, vi } from 'vitest';
import type { Snapshot } from '../src/protocol';
import type { TerminalRegistry } from '../adopted/packages/web/src/term/TerminalRegistry';
import { NativeTerminalBridge } from './native-terminal';

let finish: (() => void) | undefined;
const observed = vi.hoisted(() => ({ limits: [] as number[] }));
vi.mock('../src/terminal', () => ({
  NativeDisplay: class {
    constructor(_term: unknown, limit: number) { observed.limits.push(limit); }
    async apply() { await new Promise<void>(resolve => { finish = resolve; }); }
    dispose() {}
  },
}));

describe('native terminal ownership', () => {
  it('does not accept an old paint after its connection is retired', async () => {
    const entry = { term: {} };
    const registry = { get: () => entry, isVisible: () => true } as unknown as TerminalRegistry;
    const bridge = new NativeTerminalBridge(registry);
    let live = true;
    const snapshot = { header: { pane_id: 'pane', limits: { scrollback: 5000 } } } as Snapshot;
    const painting = bridge.render(snapshot, () => live);
    live = false;
    finish?.();
    expect(await painting).toBe(false);
  });

  it('refuses to paint an unmounted terminal', async () => {
    const registry = { get: () => undefined, isVisible: () => false } as unknown as TerminalRegistry;
    const bridge = new NativeTerminalBridge(registry);
    expect(await bridge.render({ header: { pane_id: 'pane' } } as Snapshot, () => true)).toBe(false);
  });
  it('keeps each terminal entry’s history setting across a reconnect', async () => {
    observed.limits.length = 0;
    let entry = { term: {} }, preference = 1000;
    const registry = { get: () => entry, isVisible: () => true } as unknown as TerminalRegistry;
    const bridge = new NativeTerminalBridge(registry, limit => Math.min(preference, limit));
    const snapshot = { header: { pane_id: 'pane', limits: { scrollback: 5000 } } } as Snapshot;
    const paint = async () => { finish = undefined; const pending = bridge.render(snapshot, () => true); await vi.waitFor(() => expect(finish).toBeTypeOf('function')); finish!(); await pending; };
    await paint();preference = 2000;bridge.reset();await paint();
    entry = { term: {} };await paint();
    expect(observed.limits).toEqual([1000, 1000, 2000]);
  });
});
