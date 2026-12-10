import { expect, it, vi } from 'vitest';
import { createNativeMachines } from './native-machines';
import { MachineRequestError, type MachineClient } from '../src/machine-client';
import type { MachineCatalog, MachineReference } from '../src/machine-model';

const runtime = '10000000-0000-4000-8000-000000000001';
const revision = '10000000-0000-4000-8000-000000000002';
const machine = '10000000-0000-4000-8000-000000000003';
const catalog: MachineCatalog = { runtime_id: runtime, revision, machines: [] };
const record = (ref: MachineReference) => ({ ...ref, machine_id: machine, status: 'succeeded' as const,
  error: null, save_effect: 'replaced' as const, cleanup_incomplete: false, cancel_allowed: false });
const flush = async () => { for (let i = 0; i < 8; i++) await Promise.resolve(); };

it('coalesces reads and cannot restore authority from a late invalidated catalog', async () => {
  let resolve!: (v: MachineCatalog) => void;
  const get = vi.fn((_signal?: AbortSignal) => new Promise<MachineCatalog>(r => { resolve = r; }));
  const client = { catalog: get } as unknown as MachineClient;
  const owner = createNativeMachines(client);
  const first = owner.refresh(), second = owner.refresh();
  expect(second).toBe(first); await flush(); expect(get).toHaveBeenCalledTimes(1);
  const signal = get.mock.calls[0]![0] as AbortSignal;
  owner.invalidate(); expect(signal.aborted).toBe(true);
  resolve(catalog); await first;
  expect(owner.ready.value).toBe(false); expect(owner.catalog.value).toBeNull();
  owner.observe(catalog); expect(owner.catalog.value).toEqual(catalog);
  owner.dispose(); expect(owner.ready.value).toBe(false);
});

it('retains unknown receipt across view cleanup, checks the same id without replay, and clears on logout', async () => {
  let captured!: MachineReference;
  const change = vi.fn(async (intent: MachineReference) => {
    captured = { runtime_id: intent.runtime_id, operation_id: intent.operation_id };
    throw new MachineRequestError('machine_outcome_unknown', captured);
  });
  const status = vi.fn(async (ref: MachineReference) => record(ref));
  const client = { change, status, cancel: vi.fn(), catalog: vi.fn(async () => catalog) } as unknown as MachineClient;
  const owner = createNativeMachines(client); owner.observe(catalog);
  expect(owner.change({kind:'add',label:'remote',target:'host',remote_state_dir:'/state'}, 'remote')).toBe(true);
  await flush();
  // A screen only stops its polling; the root-owned object and receipt remain.
  expect(owner.records.value).toHaveLength(1);
  expect(owner.records.value[0]?.accepted).toBeNull();
  expect(owner.status(captured.operation_id)).toBe(true); await flush();
  expect(status.mock.calls[0]?.[0]).toEqual(captured);
  expect(change).toHaveBeenCalledTimes(1);
  expect(owner.records.value[0]?.record?.status).toBe('succeeded');
  owner.dispose(); expect(owner.records.value).toHaveLength(0);
  expect(owner.status(captured.operation_id)).toBe(false);
});

it('ignores a catalog completing after dispose', async () => {
  let resolve!: (v: MachineCatalog) => void;
  const owner = createNativeMachines({catalog: () => new Promise<MachineCatalog>(r => { resolve = r; })} as unknown as MachineClient);
  const loading = owner.refresh(); await flush(); owner.dispose(); resolve(catalog); await loading;
  expect(owner.catalog.value).toBeNull(); expect(owner.ready.value).toBe(false);
});
