import { afterEach, describe, expect, it, vi } from 'vitest';
import { nextTick, ref, watch } from 'vue';
import type { ConnectionPort } from '@sodashitsu/client-core';
import type { Snapshot } from '../src/protocol';
import type { StoreAdapter } from '../adopted/packages/web/src/store/StoreAdapter';
import type { TerminalRegistry } from '../adopted/packages/web/src/term/TerminalRegistry';
import { ViewSync } from '../adopted/packages/web/src/term/ViewSync';
import { NativeComposition } from './native-composition';

const fixture = vi.hoisted(() => ({ hooks: null as null | { render: (snapshot: unknown, current: () => boolean) => Promise<boolean> }, painted: false }));
vi.mock('../src/client', () => ({ Client: class {
  connectionId = 'connection'; statuses = new Map();
  constructor(hooks: typeof fixture.hooks) { fixture.hooks = hooks; }
  canResize() { return fixture.painted; }
  enableGraphLimitNotices() {}
} }));
vi.mock('./native-terminal', () => ({ NativeTerminalBridge: class {
  async render() { return true; }
  reset() {}
} }));

afterEach(() => { vi.useRealTimers(); fixture.hooks = null; fixture.painted = false; });

describe('view refresh wiring', () => {
  it('commits an unchanged view after selection and after a pane first paints', async () => {
    vi.useFakeTimers();
    const request = vi.fn(async () => ({}));
    const registry = { get: () => undefined, takePendingSubscriptions: () => [], markAllUnsubscribed() {} } as unknown as TerminalRegistry;
    const sync = new ViewSync({ conn: { request } as unknown as ConnectionPort, registry, getScrollbackLines: () => 0 });
    const store = { updatePane() {} } as unknown as StoreAdapter;
    const selected = ref('a');
    const composition = new NativeComposition(store, () => selected.value);
    composition.bindRegistry(registry);
    composition.onFirstPaint(() => sync.refresh());
    const stop = watch(selected, () => sync.refresh(), { flush: 'post' });
    const element = { getBoundingClientRect: () => ({ width: 900, height: 540 }) } as HTMLElement;
    sync.attachCommitter(() => sync.commit({ workspaceId: 'w', tabId: 't', visible: [{ paneId: 'a', element }] }));
    sync.onConnectionOpened();
    expect(request).toHaveBeenCalledTimes(1);
    selected.value = 'b';
    await nextTick();
    expect(request).toHaveBeenCalledTimes(2);
    await fixture.hooks!.render({ header: { pane_id: 'a', run_id: 'run' } } as Snapshot, () => true);
    fixture.painted = true;
    await vi.runAllTimersAsync();
    expect(request).toHaveBeenCalledTimes(3);
    // The same run is hidden and reattached: a new entry is not painted yet,
    // even though the previous frame remains in the projection cache.
    fixture.painted = false;
    await fixture.hooks!.render({ header: { pane_id: 'a', run_id: 'run' } } as Snapshot, () => true);
    fixture.painted = true;
    await vi.runAllTimersAsync();
    expect(request).toHaveBeenCalledTimes(4);
    stop();
  });
});
