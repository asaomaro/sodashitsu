import { describe, expect, it } from 'vitest';
import { coversProtection, DeferredOperations, machineDestination, type PendingOperation, type WorkspaceProtection } from '../src/machine-leave';
import type { MachineCatalog, MachineRow } from '../src/machine-model';

function operation(index: number): PendingOperation {
  return { kind: 'file', id: `00000000-0000-4000-8000-${index.toString(16).padStart(12, '0')}` };
}

describe('protection before a workspace switch', () => {
  it('requires fresh approval for an unreviewed operation, a new draft or a blocked view', () => {
    const protection: WorkspaceProtection = { canSwitch: true, draft: false, operations: [operation(1)] };
    expect(coversProtection(protection, { ...protection, operations: [] })).toBe(true);
    expect(coversProtection(protection, { ...protection, operations: [operation(2)] })).toBe(false);
    expect(coversProtection(protection, { ...protection, operations: [{ ...operation(1), kind: 'app' }] })).toBe(false);
    expect(coversProtection(protection, { ...protection, draft: true })).toBe(false);
    expect(coversProtection(protection, { ...protection, canSwitch: false })).toBe(false);
  });

  it('binds a confirmation to the destination runtime, profile and peer across a physical reconnect', () => {
    const row: MachineRow = {
      id: operation(1).id, label: 'B', target: 'B', remote_state_dir: '/state', enabled: true,
      profile_generation: operation(2).id, status: 'online', connection_id: operation(3).id,
      peer_instance_id: operation(4).id, last_response_ms: null, error: null,
    };
    const catalog: MachineCatalog = { runtime_id: operation(5).id, revision: operation(6).id, machines: [row] };
    const destination = machineDestination(catalog, row);
    expect(destination).not.toBeNull();
    expect(machineDestination(catalog, { ...row, connection_id: operation(8).id })).toBe(destination);
    expect(machineDestination(catalog, { ...row, profile_generation: operation(8).id })).not.toBe(destination);
    expect(machineDestination(catalog, { ...row, peer_instance_id: operation(8).id })).not.toBe(destination);
    expect(machineDestination({ ...catalog, runtime_id: operation(8).id }, row)).not.toBe(destination);
    expect(machineDestination(catalog, { ...row, status: 'paused' })).toBeNull();
  });
});

describe('deferred operation records', () => {
  it('rejects a whole switch that cannot fit and makes room at the expiry boundary', () => {
    let now = 123;
    const ledger = new DeferredOperations(() => now);
    expect(ledger.remember(null, Array.from({ length: 63 }, (_, index) => operation(index)))).toBe(true);
    const before = ledger.records;
    expect(ledger.remember(null, [operation(63), operation(64)])).toBe(false);
    expect(ledger.records).toEqual(before);
    expect(ledger.remember(null, [operation(63)])).toBe(true);
    now += 15 * 60 * 1000 - 1;
    expect(ledger.remember(null, [operation(64)])).toBe(false);
    now++;
    expect(ledger.remember(null, [operation(64)])).toBe(true);
    expect(ledger.records).toEqual([{ ...operation(64), machine: null, expires: now + 15 * 60 * 1000 }]);
  });

  it('keeps only operation identity per machine and clears it when authentication ends', () => {
    const ledger = new DeferredOperations(() => 0);
    const machine = '00000000-0000-4000-8000-000000000099';
    const op = { ...operation(0), draft: 'private text', secret: 'private value' };
    expect(ledger.remember(null, [op, op])).toBe(true);
    expect(ledger.remember(machine, [op])).toBe(true);
    expect(ledger.records).toEqual([
      { ...operation(0), machine: null, expires: 900000 },
      { ...operation(0), machine, expires: 900000 },
    ]);
    ledger.clear();
    expect(ledger.records).toEqual([]);
  });
});
