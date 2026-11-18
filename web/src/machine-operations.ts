import { MachineRequestError, type MachineClient } from './machine-client';
import type { MachineChange, MachineIntent, MachineRecord, MachineReference } from './machine-model';
import type { UUID } from './protocol';

type Action = 'change' | 'status' | 'cancel';
type Transport = Pick<MachineClient, Action>;
type KnownResult = (operation: MachineOperation) => void;
const MAXIMUM = 8;
const LIFETIME_MS = 15 * 60 * 1000;

export interface MachineOperation {
  readonly reference: MachineReference;
  readonly kind: MachineChange['kind'];
  readonly label: string;
  readonly machine: UUID | undefined;
  readonly record: MachineRecord | null;
  readonly error: string | null;
  readonly action: Action | null;
  readonly accepted: boolean | null;
  readonly cancelAttempted: boolean;
}

interface Entry {
  view: MachineOperation;
  readonly key: string;
  readonly deadline: number;
}

export function machineOperationFinished(record: MachineRecord | null): boolean {
  return record?.status === 'succeeded' || record?.status === 'failed' ||
    record?.status === 'cancelled' || record?.status === 'unknown';
}

/** Retains receipts at the root login boundary, including across dialog and workspace changes. */
export class MachineOperations {
  private readonly entries = new Map<UUID, Entry>();
  private authority = new AbortController();
  private expiryTimer: ReturnType<typeof setTimeout> | undefined;

  constructor(private readonly transport: Transport, private readonly changed: () => void,
    private readonly now: () => number = () => performance.now()) {}

  get records(): readonly MachineOperation[] {
    return [...this.entries.values()].map(entry => entry.view).reverse();
  }

  private reap(rejected = false): boolean {
    let changed = false;
    for (const [id, entry] of this.entries) {
      if (entry.view.action === null && (entry.deadline <= this.now() || rejected && entry.view.accepted === false)) {
        this.entries.delete(id);
        changed = true;
      }
    }
    return changed;
  }

  private expire(): void {
    clearTimeout(this.expiryTimer);
    const idle = [...this.entries.values()].filter(entry => entry.view.action === null);
    if (!idle.length) return;
    const next = Math.min(...idle.map(entry => entry.deadline));
    this.expiryTimer = setTimeout(() => {
      if (this.reap()) this.changed();
      this.expire();
    }, Math.max(1, Math.ceil(next - this.now())));
  }

  private update(entry: Entry, fields: Partial<MachineOperation>): void {
    entry.view = Object.freeze({ ...entry.view, ...fields });
    this.expire();
    this.changed();
  }

  change(intent: MachineIntent, label: string): boolean {
    if (this.reap(true)) { this.expire(); this.changed(); }
    const machine = intent.change.kind === 'add' ? undefined : intent.change.machine_id;
    const key = machine ?? `add/${label}`;
    const duplicate = [...this.entries.values()].some(entry => entry.key === key &&
      (entry.view.action !== null || entry.view.accepted !== false && !machineOperationFinished(entry.view.record)));
    if (this.entries.size >= MAXIMUM || this.entries.has(intent.operation_id) || duplicate) return false;
    const reference = Object.freeze({ runtime_id: intent.runtime_id, operation_id: intent.operation_id });
    const entry: Entry = {
      key, deadline: this.now() + LIFETIME_MS,
      view: Object.freeze({ reference, kind: intent.change.kind, label, machine, record: null,
        error: null, action: 'change', accepted: null, cancelAttempted: false }),
    };
    this.entries.set(reference.operation_id, entry);
    this.changed();
    void this.perform(entry, 'change', signal => this.transport.change(intent, signal));
    return true;
  }

  status(operation: UUID, onResult?: KnownResult): boolean { return this.observe(operation, false, onResult); }
  cancel(operation: UUID): boolean { return this.observe(operation, true); }

  private observe(operation: UUID, cancel: boolean, onResult?: KnownResult): boolean {
    const entry = this.entries.get(operation);
    if (!entry || entry.deadline <= this.now() || entry.view.action || entry.view.accepted === false ||
      cancel && (!entry.view.record?.cancel_allowed || entry.view.cancelAttempted)) return false;
    const action = cancel ? 'cancel' : 'status';
    const { reference, machine } = entry.view;
    this.update(entry, { action, error: null, ...(cancel ? { cancelAttempted: true } : {}) });
    void this.perform(entry, action, signal => this.transport[action](reference, { machine, signal }), onResult);
    return true;
  }

  private async perform(entry: Entry, action: Action, work: (signal: AbortSignal) => Promise<MachineRecord>,
    onResult?: KnownResult): Promise<void> {
    const signal = this.authority.signal;
    const id = entry.view.reference.operation_id;
    const live = () => {
      if (signal.aborted || this.entries.get(id) !== entry) return false;
      if (entry.deadline > this.now()) return true;
      this.entries.delete(id);
      this.expire();
      this.changed();
      return false;
    };
    let record: MachineRecord;
    try {
      record = await work(signal);
    } catch (error) {
      if (!live()) return;
      const code = error instanceof MachineRequestError ? error.code : 'machine_outcome_unknown';
      const uncertain = code === 'machine_outcome_unknown' || code === 'machine_unavailable';
      this.update(entry, { error: code, action: null,
        ...(action === 'change' ? { accepted: uncertain ? null : false } : {}),
        ...(action === 'cancel' && !uncertain ? { cancelAttempted: false } : {}) });
      return;
    }
    if (live()) {
      this.update(entry, { record, machine: record.machine_id ?? entry.view.machine, action: null, accepted: true });
      onResult?.(entry.view);
    }
  }

  clear(): void {
    clearTimeout(this.expiryTimer);
    this.authority.abort();
    this.authority = new AbortController();
    this.entries.clear();
    this.changed();
  }
}
