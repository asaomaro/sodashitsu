import { OperationError } from './client';
import { ProtocolError, uuid, type UUID } from './protocol';
import { displayIntent, displayOperation, displayOperationSettled, displayTarget,
  type DisplayIntent, type DisplayOperation, type DisplayOperationKind, type DisplayTarget } from './displays';

export interface OperationTransport {
  displayMutate(id: UUID, intent: DisplayIntent): Promise<DisplayOperation>;
  displayOperation(id: UUID, kind: DisplayOperationKind, cancelled?: Promise<void>): Promise<DisplayOperation>;
}
export interface DisplayOperationView {
  readonly id: UUID; readonly kind: DisplayOperationKind; readonly sending: boolean; readonly reading: boolean;
  readonly polls: number; readonly record: DisplayOperation | null; readonly error: string | null;
  readonly automatic: boolean;
  readonly target: DisplayTarget | null;
  readonly needsTracking: boolean;
  readonly forgetAllowed: boolean;
}
interface Entry {
  id: UUID; intent: DisplayIntent; sending: boolean; polls: number; record: DisplayOperation | null; error: string | null;
  timer: ReturnType<typeof setTimeout> | null; read: Promise<void> | null; cancel: (() => void) | null; automatic: boolean;
  sendUncertain: boolean;
}
const OPERATION_LIMIT = 32, AUTO_READ_LIMIT = 30, OBSERVATION_MS = 2000;
const uncertainSendErrors = new Set(['outcome_unknown', 'unavailable', 'stale_connection', 'protocol_error', 'internal']);
/** One application-lifetime owner. Closing a dialog never disposes accepted operations. */
export class DisplayOperations {
  readonly #entries = new Map<UUID, Entry>();
  readonly #writes = new Set<Promise<void>>();
  #connected = false; #disposed = false; #generation = 0;
  #disposal: Promise<void> | null = null;
  constructor(readonly transport: OperationTransport, readonly changed: () => void = () => {}) {}
  get views(): readonly DisplayOperationView[] { return [...this.#entries.values()].map(entry => this.#view(entry)); }
  get(id: UUID): DisplayOperationView | null { const entry = this.#entries.get(id); return entry ? this.#view(entry) : null; }
  #needsTracking(entry: Entry): boolean {
    return entry.sending || (entry.record
      ? entry.record.status === 'uncertain' || !displayOperationSettled(entry.record)
      : entry.sendUncertain);
  }
  #view(entry: Entry): DisplayOperationView {
    return { id: entry.id, kind: entry.intent.kind, sending: entry.sending, reading: entry.read !== null,
      polls: entry.polls, record: entry.record ? displayOperation(entry.record, entry.intent.kind) : null,
      error: entry.error, automatic: entry.automatic && entry.polls < AUTO_READ_LIMIT,
      needsTracking: this.#needsTracking(entry),
      forgetAllowed: this.#forgettable(entry),
      target: entry.intent.kind === 'settings' ? null : displayTarget(entry.intent.target) };
  }
  #current(entry: Entry): boolean { return !this.#disposed && this.#entries.get(entry.id) === entry; }
  #settled(entry: Entry): boolean { return entry.record !== null && displayOperationSettled(entry.record); }
  #forgettable(entry: Entry): boolean {
    if (entry.sending || entry.read || (!entry.record && !entry.sendUncertain)) return false;
    if (this.#settled(entry)) return entry.record?.status === 'uncertain';
    return !entry.automatic || entry.polls >= AUTO_READ_LIMIT;
  }
  forget(input: UUID): void {
    const id = uuid(input), entry = this.#entries.get(id);
    if (!entry || !this.#current(entry) || !this.#forgettable(entry)) throw new OperationError('busy');
    if (entry.timer) clearTimeout(entry.timer);
    this.#entries.delete(id);
    this.changed();
  }
  #error(error: unknown): string { return error instanceof ProtocolError ? 'protocol_error' : error instanceof OperationError ? error.code : 'unavailable'; }
  submit(inputId: UUID, input: DisplayIntent): DisplayOperationView {
    const id = uuid(inputId), intent = displayIntent(input);
    if (this.#disposed || !this.#connected) throw new OperationError('unavailable');
    if (this.#entries.has(id)) throw new OperationError('conflict');
    if (this.#entries.size >= OPERATION_LIMIT) {
      const old = [...this.#entries.values()].find(entry => !entry.read && !this.#needsTracking(entry));
      if (!old) throw new OperationError('busy');
      if (old.timer) clearTimeout(old.timer); this.#entries.delete(old.id);
    }
    // A full immutable intent, fixed before any HTTP call. Never passed back to an author frame.
    if (intent.kind !== 'settings') Object.freeze(intent.target);
    if (intent.kind === 'action' && intent.data) Object.freeze(intent.data);
    Object.freeze(intent);
    const entry: Entry = { id, intent, sending: true, polls: 0, record: null, error: null,
      timer: null, read: null, cancel: null, automatic: true, sendUncertain: false };
    this.#entries.set(id, entry);
    const write = this.#send(entry);
    this.#writes.add(write);
    void write.then(() => this.#writes.delete(write), () => this.#writes.delete(write));
    this.changed();
    return this.#view(entry);
  }
  async #send(entry: Entry) {
    try {
      const result = displayOperation(await this.transport.displayMutate(entry.id, entry.intent), entry.intent.kind);
      if (result.operation_id !== entry.id) throw new ProtocolError();
      if (this.#current(entry)) { entry.record = result; entry.error = null; }
    } catch (error) {
      if (this.#current(entry)) {
        entry.error = this.#error(error);
        entry.sendUncertain = uncertainSendErrors.has(entry.error);
      }
    } finally {
      if (this.#current(entry)) { entry.sending = false; this.#schedule(entry); this.changed(); }
    }
  }
  setConnected(connected: boolean) {
    if (this.#disposed || this.#connected === connected) return;
    this.#connected = connected; this.#generation++;
    for (const entry of this.#entries.values()) {
      if (entry.timer) clearTimeout(entry.timer); entry.timer = null;
      entry.cancel?.();
      if (connected) this.#schedule(entry);
    }
    this.changed();
  }
  #schedule(entry: Entry) {
    if (!this.#current(entry) || !this.#connected || entry.sending || entry.read || entry.timer || this.#settled(entry) || !entry.automatic || entry.polls >= AUTO_READ_LIMIT) return;
    entry.timer = setTimeout(() => { entry.timer = null; void this.#observe(entry, true); }, OBSERVATION_MS);
  }
  #observe(entry: Entry, automatic: boolean): Promise<void> {
    if (entry.read) return entry.read;
    if (!this.#current(entry) || !this.#connected || entry.sending || automatic && (entry.polls >= AUTO_READ_LIMIT || !entry.automatic)) return Promise.resolve();
    if (entry.timer) clearTimeout(entry.timer); entry.timer = null;
    if (automatic) entry.polls++;
    const generation = this.#generation;
    const cancelled = new Promise<void>(resolve => { entry.cancel = resolve; });
    const job = Promise.resolve().then(async () => {
      try {
        if (!this.#current(entry) || generation !== this.#generation || !this.#connected) return;
        const result = displayOperation(await this.transport.displayOperation(entry.id, entry.intent.kind, cancelled), entry.intent.kind);
        if (result.operation_id !== entry.id) throw new ProtocolError();
        if (!this.#current(entry) || generation !== this.#generation) return;
        entry.record = result; entry.error = null;
      } catch (error) {
        if (!this.#current(entry) || generation !== this.#generation) return;
        entry.error = this.#error(error);
        // Expired/not-found is never evidence of non-execution. Retain the ID for manual reads.
        if (entry.error === 'not_found' || entry.error === 'protocol_error') entry.automatic = false;
      } finally {
        if (this.#current(entry)) {
          entry.cancel?.(); entry.cancel = null; entry.read = null;
          this.#schedule(entry); this.changed();
        }
      }
    });
    entry.read = job; this.changed(); return job;
  }
  async read(id: UUID): Promise<DisplayOperationView> {
    const entry = this.#entries.get(uuid(id)); if (!entry) throw new OperationError('not_found');
    if (this.#disposed || !this.#connected) throw new OperationError('unavailable');
    await this.#observe(entry, false); return this.#view(entry);
  }
  /** Retire only local observations when the authenticated session changes.
   * Server-owned writes continue; #writes keeps their physical promises until settled. */
  resetSession():void {
    if(this.#disposed)return;
    this.#connected=false;this.#generation++;
    for(const entry of this.#entries.values()) {if(entry.timer)clearTimeout(entry.timer);entry.cancel?.();}
    this.#entries.clear();this.changed();
  }
  dispose(): Promise<void> {
    if (this.#disposal) return this.#disposal;
    this.#disposed = true; this.#generation++;
    const pending = [...this.#writes];
    for (const entry of this.#entries.values()) {
      if (entry.timer) clearTimeout(entry.timer); entry.timer = null; entry.cancel?.();
      if (entry.read) pending.push(entry.read);
    }
    // Accepted server mutation ownership is unaffected; only this UI observation ends.
    this.#disposal = Promise.allSettled(pending).then(() => {});
    return this.#disposal;
  }
}
