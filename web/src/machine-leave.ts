import type { UUID } from './protocol';
import type { MachineCatalog, MachineRow } from './machine-model';

export type PendingKind = 'file' | 'app' | 'display';
export interface PendingOperation {
  readonly kind: PendingKind;
  readonly id: UUID;
}

export interface WorkspaceProtection {
  readonly canSwitch: boolean;
  readonly draft: boolean;
  readonly operations: readonly PendingOperation[];
}

export function coversProtection(approved: WorkspaceProtection, current: WorkspaceProtection): boolean {
  return current.canSwitch && (!current.draft || approved.draft) && current.operations.every(operation =>
    approved.operations.some(previous => previous.kind === operation.kind && previous.id === operation.id));
}

export function machineDestination(catalog: MachineCatalog | null, machine: MachineRow | undefined): string | null {
  return catalog && machine?.status === 'online'
    ? JSON.stringify([catalog.runtime_id, machine.id, machine.profile_generation, machine.peer_instance_id])
    : null;
}

export interface DeferredOperation extends PendingOperation {
  readonly machine: UUID | null;
  readonly expires: number;
}
const maximum = 64;
const lifetime = 15 * 60 * 1000;

export class DeferredOperations {
  private entries = new Map<string, DeferredOperation>();
  constructor(private readonly now: () => number = () => performance.now()) {}

  get records(): readonly DeferredOperation[] {
    this.expire();
    return [...this.entries.values()];
  }

  clear(): void { this.entries.clear(); }

  remember(machine: UUID | null, operations: readonly PendingOperation[]): boolean {
    this.expire();
    const next = new Map(this.entries);
    const expires = this.now() + lifetime;
    for (const { kind, id } of operations) {
      const key = `${machine ?? 'local'}/${kind}/${id}`;
      if (!next.has(key)) next.set(key, Object.freeze({ machine, kind, id, expires }));
      if (next.size > maximum) return false;
    }
    this.entries = next;
    return true;
  }

  private expire(): void {
    const now = this.now();
    for (const [key, record] of this.entries) {
      if (record.expires <= now) this.entries.delete(key);
    }
  }
}
