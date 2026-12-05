import { describe, expect, it, vi } from 'vitest';
import type { Snapshot } from '../src/protocol';
import type { TerminalRegistry } from '../adopted/packages/web/src/term/TerminalRegistry';
import { NativeTerminalBridge } from './native-terminal';

let finish: (() => void) | undefined;
vi.mock('../src/terminal', () => ({
  NativeDisplay: class {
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
    const snapshot = { header: { pane_id: 'pane' } } as Snapshot;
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
});
