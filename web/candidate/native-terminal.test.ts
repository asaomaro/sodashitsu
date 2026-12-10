import { describe, expect, it, vi } from 'vitest';
import type { Snapshot } from '../src/protocol';
import type { TerminalRegistry } from '../adopted/packages/web/src/term/TerminalRegistry';
import { NativeTerminalBridge } from './native-terminal';

let finish: (() => void) | undefined;
const observed = vi.hoisted(() => ({ limits: [] as number[], updates: [] as unknown[], clears: 0 }));
vi.mock('../src/terminal', () => ({
  NativeDisplay: class {
    snapshot: unknown = null;
    painting = false;
    constructor(_term: unknown, limit: number) { observed.limits.push(limit); }
    async apply(snapshot:unknown) { this.painting=true;await new Promise<void>(resolve => { finish = resolve; }); this.snapshot={painted:snapshot};this.painting=false; }
    dispose() {}
    paintedSnapshot() { return this.painting?null:this.snapshot; }
  },
}));
vi.mock('../src/terminal-images', () => ({ TerminalImages: class { update(value:unknown) { observed.updates.push(value); } refresh() {} clear() { observed.clears++; } } }));
const entry = () => ({ term: { onScroll: () => ({dispose(){}}), onSelectionChange: () => ({dispose(){}}), onRender: () => ({dispose(){}}) }, element: {querySelector:()=>null} });

describe('native terminal ownership', () => {
  it('does not accept an old paint after its connection is retired', async () => {
    const terminal = entry();
    const registry = { get: () => terminal, isVisible: () => true } as unknown as TerminalRegistry;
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
    let terminal = entry(), preference = 1000;
    const registry = { get: () => terminal, isVisible: () => true } as unknown as TerminalRegistry;
    const bridge = new NativeTerminalBridge(registry, limit => Math.min(preference, limit));
    const snapshot = { header: { pane_id: 'pane', limits: { scrollback: 5000 } } } as Snapshot;
    const paint = async () => { finish = undefined; const pending = bridge.render(snapshot, () => true); await vi.waitFor(() => expect(finish).toBeTypeOf('function')); finish!(); await pending; };
    await paint();preference = 2000;bridge.reset();await paint();
    terminal = entry();await paint();
    expect(observed.limits).toEqual([1000, 1000, 2000]);
  });
  it('updates image ownership from the painted snapshot and clears it when hidden',async()=>{
    observed.updates.length=0;observed.clears=0;const terminal=entry();
    const registry={get:()=>terminal,isVisible:()=>true} as unknown as TerminalRegistry;
    const bridge=new NativeTerminalBridge(registry),snapshot={header:{pane_id:'pane',run_id:'run',limits:{scrollback:5000}}} as Snapshot;
    finish=undefined;const pending=bridge.render(snapshot,()=>true);await vi.waitFor(()=>expect(finish).toBeTypeOf('function'));finish!();await pending;
    expect(observed.updates).toEqual([{painted:snapshot}]);bridge.hide('pane');expect(observed.clears).toBe(1);
  });
  it('keeps the last accepted input modes during a later paint, while ownership remains current',async()=>{
    const terminal=entry();let live=true;const registry={get:()=>terminal,isVisible:()=>true} as unknown as TerminalRegistry;
    const bridge=new NativeTerminalBridge(registry,undefined,()=>()=>live),first={header:{pane_id:'pane',run_id:'run',limits:{scrollback:5000}}} as Snapshot;
    finish=undefined;const initial=bridge.render(first,()=>true);await vi.waitFor(()=>expect(finish).toBeTypeOf('function'));finish!();await initial;
    const accepted=bridge.painted('pane');expect(accepted).toEqual({painted:first});
    finish=undefined;const next=bridge.render({...first,reset:false},()=>true);await vi.waitFor(()=>expect(finish).toBeTypeOf('function'));
    expect(bridge.painted('pane')).toBe(accepted);live=false;expect(bridge.painted('pane')).toBeNull();finish!();await next;
    bridge.hide('pane');expect(bridge.painted('pane')).toBeNull();
  });
});
