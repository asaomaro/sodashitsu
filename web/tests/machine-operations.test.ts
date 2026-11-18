import { afterEach, describe, expect, it, vi } from 'vitest';
import { MachineRequestError } from '../src/machine-client';
import type { MachineIntent, MachineRecord } from '../src/machine-model';
import { MachineOperations } from '../src/machine-operations';

const runtime = '00000000-0000-4000-8000-000000000001';
const revision = '00000000-0000-4000-8000-000000000002';
const machine = '00000000-0000-4000-8000-000000000003';
const rename = (operation_id = crypto.randomUUID()): MachineIntent => ({
  runtime_id: runtime, expected_revision: revision, operation_id,
  change: { kind: 'rename', label: 'B', machine_id: machine },
});
const receipt = (intent: MachineIntent, status: MachineRecord['status'] = 'accepted'): MachineRecord => ({
  runtime_id: intent.runtime_id, operation_id: intent.operation_id, machine_id: machine, status,
  error: null, save_effect: 'none', cleanup_incomplete: false, cancel_allowed: status === 'accepted',
});
const advance = async () => { for (let count = 0; count < 6; count++) await Promise.resolve(); };
const stores: MachineOperations[] = [];
afterEach(() => {
  for (const store of stores.splice(0)) store.clear();
  vi.useRealTimers();
});

function fixture(now?: () => number) {
  const transport = {
    change: vi.fn<(intent: MachineIntent, signal?: AbortSignal) => Promise<MachineRecord>>(),
    status: vi.fn<(request: Pick<MachineIntent, 'runtime_id' | 'operation_id'>, options?: { machine?: string; signal?: AbortSignal }) => Promise<MachineRecord>>(),
    cancel: vi.fn<(request: Pick<MachineIntent, 'runtime_id' | 'operation_id'>, options?: { machine?: string; signal?: AbortSignal }) => Promise<MachineRecord>>(),
  };
  const store = new MachineOperations(transport, vi.fn(), now);
  stores.push(store);
  return { transport, store };
}

describe('root machine operation ownership', () => {
  it('keeps the actual reference after a lost reply, coalesces overlap and reads without replay', async () => {
    const { transport, store } = fixture();
    const intent = rename();
    transport.change.mockRejectedValue(new MachineRequestError('machine_outcome_unknown', intent));
    transport.status.mockResolvedValue(receipt(intent, 'succeeded'));
    expect(store.change(intent, 'B')).toBe(true);
    expect(store.change(rename(), 'B')).toBe(false);
    expect(store.status(intent.operation_id)).toBe(false);
    await advance();
    expect(store.records[0]).toMatchObject({ accepted: null, action: null, error: 'machine_outcome_unknown' });
    expect(store.change(rename(), 'B')).toBe(false);
    const result = vi.fn();
    expect(store.status(intent.operation_id, result)).toBe(true);
    expect(store.status(intent.operation_id)).toBe(false);
    expect(transport.status.mock.calls[0]).toEqual([
      { runtime_id: runtime, operation_id: intent.operation_id }, { machine, signal: expect.any(AbortSignal) },
    ]);
    await advance();
    expect(store.records[0]).toMatchObject({ accepted: true, record: { status: 'succeeded' } });
    expect(result).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
      reference: { runtime_id: runtime, operation_id: intent.operation_id }, record: { ...receipt(intent, 'succeeded') },
    }));
    expect(transport.change).toHaveBeenCalledTimes(1);
    expect(store.change(rename(), 'B')).toBe(true);
    await advance();
    expect(result).toHaveBeenCalledTimes(1);
  });

  it('allows only one unknown cancellation of an accepted receipt and keeps status lookup available', async () => {
    const { transport, store } = fixture();
    const intent = rename();
    transport.change.mockResolvedValue(receipt(intent));
    transport.cancel.mockRejectedValue(new MachineRequestError('machine_outcome_unknown', intent));
    transport.status.mockResolvedValue(receipt(intent, 'cancelled'));
    expect(store.change(intent, 'B')).toBe(true);
    await advance();
    expect(store.cancel(intent.operation_id)).toBe(true);
    expect(store.cancel(intent.operation_id)).toBe(false);
    await advance();
    expect(store.cancel(intent.operation_id)).toBe(false);
    expect(store.status(intent.operation_id)).toBe(true);
    await advance();
    expect(store.records[0]?.record?.status).toBe('cancelled');
    expect(transport.cancel).toHaveBeenCalledTimes(1);
  });

  it('invalidates the in-flight result at the root login boundary', async () => {
    const { transport, store } = fixture();
    const intent = rename();
    let resolve!: (value: MachineRecord) => void;
    transport.change.mockReturnValue(new Promise<MachineRecord>(accept => { resolve = accept; }));
    expect(store.change(intent, 'B')).toBe(true);
    const signal = transport.change.mock.calls[0]?.[1];
    expect(signal?.aborted).toBe(false);
    store.clear();
    expect(signal?.aborted).toBe(true);
    resolve(receipt(intent));
    await advance();
    expect(store.records).toEqual([]);
    expect(store.status(intent.operation_id)).toBe(false);
  });

  it('retains eight actual receipts until their expiry and frees definitely rejected slots', async () => {
    let now = 0;
    const { transport, store } = fixture(() => now);
    const intent = rename();
    transport.change.mockRejectedValueOnce(new MachineRequestError('machine_invalid'));
    expect(store.change(intent, 'B')).toBe(true);
    await advance();
    expect(store.records[0]?.accepted).toBe(false);
    expect(store.status(intent.operation_id)).toBe(false);
    transport.change.mockImplementation(async input => receipt(input, 'succeeded'));
    for (let count = 0; count < 8; count++) {
      expect(store.change(rename(), 'B')).toBe(true);
      await advance();
    }
    expect(store.records).toHaveLength(8);
    now = 899999;
    expect(store.change(rename(), 'B')).toBe(false);
    now++;
    expect(store.change(rename(), 'B')).toBe(true);
    expect(store.records).toHaveLength(1);
  });

  it('expires an idle receipt without another user action and blocks its late status and cancel requests', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const { transport, store } = fixture();
    const intent = rename();
    transport.change.mockResolvedValue(receipt(intent));
    expect(store.change(intent, 'B')).toBe(true);
    await advance();
    await vi.advanceTimersByTimeAsync(900000);
    expect(store.records).toEqual([]);
    expect(store.status(intent.operation_id)).toBe(false);
    expect(store.cancel(intent.operation_id)).toBe(false);
    expect(transport.status).not.toHaveBeenCalled();
    expect(transport.cancel).not.toHaveBeenCalled();
  });

  it('keeps the request alive through expiry and does not publish its late success', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const { transport, store } = fixture();
    const intent = rename();
    let deliver!: (value: MachineRecord) => void;
    transport.change.mockResolvedValue(receipt(intent));
    transport.status.mockReturnValue(new Promise<MachineRecord>(resolve => { deliver = resolve; }));
    expect(store.change(intent, 'B')).toBe(true);
    await advance();
    await vi.advanceTimersByTimeAsync(899999);
    expect(store.status(intent.operation_id)).toBe(true);
    await vi.advanceTimersByTimeAsync(1);
    expect(transport.status.mock.calls[0]?.[1]?.signal?.aborted).toBe(false);
    expect(store.records[0]?.action).toBe('status');
    deliver(receipt(intent, 'succeeded'));
    await advance();
    expect(store.records).toEqual([]);
  });
});
