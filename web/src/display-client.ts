import { OperationError, type Client } from './client';
import { ProtocolError, uuid, type UUID } from './protocol';
import { displayAction, displayCapabilities, displayKey, displayMetadata, displayPanes, sameDisplay,
  type DisplayAction, type DisplayCapabilities, type DisplayMetadata, type DisplayPacket, type DisplayReport, type DisplayTarget } from './displays';
import { DisplayOperations, type DisplayOperationView } from './display-operations';
import type { Format } from './display-frame/protocol';
import type { FrameFailure } from './display-frame/host';
type ConsumerFailure=FrameFailure|'focus_steal';

export type DisplayTransport = Pick<Client, 'phase' | 'displayGeneration' | 'displaySubscribe' | 'displayFrame' | 'displayContent' | 'displayMutate' | 'displayOperation'>;
export interface DisplayRenderer { render(format: Format, content: string): boolean; data(raw: string): boolean; close(): void }
export interface DisplayView {
  readonly metadata: DisplayMetadata; readonly instance: UUID; readonly collapsed: boolean;
  readonly phase: 'waiting' | 'preparing' | 'ready' | 'failed'; readonly error: string | null; readonly retryable: boolean;
}
export interface DisplayAttachment {
  current():boolean; ready(): void; action(value: DisplayAction): DisplayOperationView | null; failed(reason: ConsumerFailure): void; close(): void;
}
interface Slot {
  metadata: DisplayMetadata; instance: UUID; subscription: UUID; epoch: number;
  collapsed: boolean; cancelled: boolean; renderer: DisplayRenderer | null; blank: boolean; rendered: boolean;
  error: string | null; reported: boolean; queued: boolean; closeQueued: boolean; pipeline: boolean;
  body: string | null; wake: Promise<void>; signal: () => void; cancellation: Promise<void>; cancel: () => void;
  job: Promise<void> | null;
  hidden: boolean; staleData: boolean;
}
interface FailedVersion { target: DisplayTarget; kind: DisplayMetadata['kind']; format: Format; reason: string }
const noCaps: DisplayCapabilities = { panel: false, band: false, actions: false, script_html: false, collapse: false };
const newId = () => uuid(crypto.randomUUID());
const targetOf = (value: DisplayTarget): DisplayTarget => ({ pane_id: value.pane_id, id: value.id, version: value.version });
const errorCode = (error: unknown) => error instanceof ProtocolError ? 'protocol_error' : error instanceof OperationError ? error.code : 'unavailable';

/** Current view/renderer ownership only. This class never substitutes for server authorization. */
export class DisplayClient {
  readonly operations: DisplayOperations;
  readonly #slots = new Map<UUID, Slot>();
  readonly #jobs = new Set<Slot>();
  readonly #server = new Map<string, Promise<unknown>>();
  readonly #reported = new Map<UUID, FailedVersion>();
  readonly #collapse = new Map<UUID, boolean>();
  #failureLimit = false;
  #panes = new Set<UUID>(); #caps = noCaps; #subscription: UUID | null = null;
  #metadataReady = false;
  get metadataReady():boolean {return this.#metadataReady;}
  #active = false; #disposed = false; #revision = 0; #signature = ''; #reconciling: Promise<void> | null = null;
  #problem: string | null = null;
  #disposal: Promise<void> | null = null;
  constructor(readonly transport: DisplayTransport, readonly changed: () => void = () => {}) {
    this.operations = new DisplayOperations(transport, () => {
      for (const operation of this.operations.views) {
        const failed = operation.target ? this.#reported.get(operation.target.id) : null;
        if (failed && operation.target && sameDisplay(failed.target, operation.target) && operation.kind === 'report'
          && operation.record?.status === 'succeeded' && operation.record.result && 'closed' in operation.record.result) this.#reported.delete(operation.target.id);
      }
      changed();
    });
  }
  get problem(): string | null { return this.#problem; }
  get layoutLease(): string | null { return this.#active && this.#subscription && this.transport.phase==='ready' ? `${this.transport.displayGeneration}/${this.#subscription}` : null; }
  get views(): readonly DisplayView[] {
    return [...this.#slots.values()].map(slot => ({ metadata: displayMetadata(slot.metadata), instance: slot.instance,
      collapsed: slot.collapsed, phase: slot.error ? 'failed' as const : slot.rendered ? 'ready' as const : slot.pipeline ? 'preparing' as const : 'waiting' as const,
      error: slot.error, retryable: !!slot.error && !slot.reported && !this.#failureLimit }));
  }
  #context(subscription: UUID, epoch: number): boolean {
    return !this.#disposed && this.#active && this.transport.phase === 'ready' && this.transport.displayGeneration === epoch && this.#subscription === subscription;
  }
  #listed(slot: Slot): boolean { return this.#context(slot.subscription, slot.epoch) && this.#slots.get(slot.metadata.id) === slot; }
  #current(slot: Slot): boolean { return this.#listed(slot) && !slot.cancelled; }
  #slot(metadata: DisplayMetadata, collapsed: boolean): Slot {
    let signal!: () => void, cancel!: () => void;
    const failed = this.#reported.get(metadata.id);
    return { metadata, instance: newId(), subscription: this.#subscription!, epoch: this.transport.displayGeneration,
      collapsed, cancelled: false, renderer: null, blank: false, rendered: false, error: this.#failureLimit ? 'observation_limit' : failed?.target.version === metadata.version ? failed.reason : null,
      reported: failed?.target.version === metadata.version, queued: false, closeQueued: false, pipeline: false, body: null,
      wake: new Promise<void>(resolve => { signal = resolve; }), signal,
      cancellation: new Promise<void>(resolve => { cancel = resolve; }), cancel, job: null, hidden: false, staleData: false };
  }
  view(panes: UUID[], capabilities: DisplayCapabilities) {
    if (this.#disposed) return;
    const ids = displayPanes(panes), caps = displayCapabilities(capabilities);
    this.operations.setConnected(this.transport.phase === 'ready');
    this.#panes = new Set(ids); this.#caps = caps;
    if (this.transport.phase !== 'ready') { this.reset(); return; }
    const signature = `${this.transport.displayGeneration}/${[...ids].sort().join(',')}/${JSON.stringify(caps)}`;
    if (this.#active && signature === this.#signature) return;
    this.#active = true; this.#signature = signature; this.#renew();
  }
  #renew() {
    this.#revision++; this.#subscription = null; this.#metadataReady=false; this.#problem = null;
    this.#clear(); this.changed(); this.#reconcile();
  }
  #reconcile() {
    if (this.#reconciling || this.#disposed || !this.#active) return;
    const job = Promise.resolve().then(async () => {
      let attempted = -1;
      while (!this.#disposed && this.#active && this.transport.phase === 'ready') {
        // Drain our old resource RPCs before placing a replacement in the existing finite control queue.
        await Promise.allSettled([...this.#server.values()]);
        if (this.#disposed || !this.#active || this.transport.phase !== 'ready') return;
        const revision = this.#revision, epoch = this.transport.displayGeneration;
        if (attempted === revision) return;
        attempted = revision;
        try {
          const subscription = uuid(await this.transport.displaySubscribe([...this.#panes], this.#caps, subscription => {
            if (this.#disposed || !this.#active || this.transport.phase !== 'ready' || revision !== this.#revision || epoch !== this.transport.displayGeneration) return;
            this.#subscription = uuid(subscription); this.#problem = null; this.changed();
          }));
          if (this.#disposed || !this.#active || this.transport.phase !== 'ready') return;
          if (revision !== this.#revision || epoch !== this.transport.displayGeneration) continue;
          if (this.#subscription !== subscription) throw new ProtocolError(); return;
        } catch (error) {
          if (revision !== this.#revision || epoch !== this.transport.displayGeneration) continue;
          this.#problem = errorCode(error); this.changed(); return;
        }
      }
    });
    this.#reconciling = job;
    void job.finally(() => {
      if (this.#reconciling === job) this.#reconciling = null;
      if (!this.#disposed && this.#active && !this.#subscription && !this.#problem && this.transport.phase === 'ready') this.#reconcile();
    }).catch(() => {});
  }
  reset() {
    if (this.#disposed) return;
    this.#active = false; this.#revision++; this.#signature = ''; this.#subscription = null; this.#metadataReady=false;
    this.operations.setConnected(false); this.#clear(); this.changed();
  }
  #clear() { for (const slot of this.#slots.values()) this.#cancelSlot(slot); this.#slots.clear(); }
  receive(packet: DisplayPacket): boolean {
    if (!this.#active || this.#disposed || packet.subscription !== this.#subscription) return true;
    if (packet.event === 'displays_changed') { this.#metadata(packet.displays); return true; }
    const slot = this.#slots.get(packet.id);
    if (!slot || !sameDisplay(slot.metadata, packet) || slot.collapsed || slot.hidden || slot.cancelled || slot.error || slot.staleData) return true;
    if (!slot.rendered || !slot.renderer || slot.metadata.format !== 'script-html') return false;
    return slot.renderer.data(packet.data_json);
  }
  #accepts(metadata: Pick<DisplayMetadata, 'kind' | 'format'>): boolean { return (metadata.kind === 'panel' ? this.#caps.panel : this.#caps.band) && (metadata.format !== 'script-html' || this.#caps.script_html); }
  #metadata(displays: DisplayMetadata[]) {
    const ids = new Set(displays.map(value => value.id));
    for (const metadata of displays) if (!this.#panes.has(metadata.pane_id) || !this.#accepts(metadata)) throw new ProtocolError();
    for (const [id, failed] of this.#reported) {
      const incoming = displays.find(m => m.id === id);
      if (incoming && !sameDisplay(incoming, failed.target) || this.#panes.has(failed.target.pane_id) && !ids.has(id) && this.#accepts(failed)) this.#reported.delete(id);
    }
    for (const [id, slot] of this.#slots) if (!ids.has(id)) { this.#slots.delete(id); this.#cancelSlot(slot); }
    for (const metadata of displays) {
      const old = this.#slots.get(metadata.id);
      if (old && sameDisplay(old.metadata, metadata)) {
        if (JSON.stringify(old.metadata) !== JSON.stringify(metadata)) throw new ProtocolError();
        continue;
      }
      this.#slots.set(metadata.id, this.#slot(metadata, this.#collapse.get(metadata.id) ?? metadata.collapsed));
      if (old) this.#cancelSlot(old);
    }
    const keys = new Set(displays.map(metadata => metadata.id));
    for (const key of this.#collapse.keys()) if (!keys.has(key)) this.#collapse.delete(key);
    this.#metadataReady=true; this.changed(); this.#pump();
  }
  attach(target: DisplayTarget, renderer: DisplayRenderer): DisplayAttachment | null {
    const slot = this.#slots.get(target.id);
    if (!slot || !sameDisplay(slot.metadata, target) || !this.#current(slot) || slot.collapsed || slot.hidden || slot.error || slot.renderer || this.#failureLimit) { renderer.close(); return null; }
    slot.renderer = renderer; this.#pump();
    const current = () => this.#current(slot) && slot.renderer === renderer && !slot.collapsed && !slot.hidden;
    return {
      current,
      ready: () => { if (current()) { slot.blank = true; slot.signal(); } },
      action: value => {
        if (!current() || !slot.rendered || slot.error) return null;
        return this.operations.submit(newId(), { kind: 'action', target: targetOf(slot.metadata), ...displayAction(value) });
      },
      failed: reason => { if (current()) this.#failure(slot, reason); },
      close: () => { if (current()) this.#replace(slot, slot.collapsed); else renderer.close(); },
    };
  }
  collapse(target: DisplayTarget, collapsed: boolean) {
    const slot = this.#slots.get(target.id);
    if (!slot || !sameDisplay(slot.metadata, target) || !this.#listed(slot) || slot.collapsed === collapsed) return;
    this.#collapse.set(target.id, collapsed); this.#replace(slot, collapsed);
  }
  /** Ordinary-face layout eligibility; independent of the user's persisted collapse. */
  visibility(target: DisplayTarget, visible: boolean) {
    const slot = this.#slots.get(target.id);
    if (!slot || !sameDisplay(slot.metadata, target) || !this.#listed(slot) || slot.hidden === !visible) return;
    const next = this.#slot(slot.metadata, slot.collapsed);
    next.hidden = !visible; next.staleData = slot.staleData || slot.queued;
    this.#slots.set(slot.metadata.id, next); this.#cancelSlot(slot); this.changed(); this.#pump();
  }
  /** Apply ordinary layout without changing the independent app disclosure state. */
  ordinary(target: DisplayTarget, collapsed: boolean, visible: boolean) {
    const slot = this.#slots.get(target.id);
    if (!slot || !sameDisplay(slot.metadata, target) || !this.#listed(slot) || (slot.collapsed === collapsed && slot.hidden === !visible)) return;
    const next = this.#slot(slot.metadata, collapsed);
    next.hidden = !visible; next.staleData = slot.staleData || slot.queued;
    this.#slots.set(slot.metadata.id, next); this.#cancelSlot(slot); this.changed(); this.#pump();
  }
  /** Return a formerly ordinary face to the app's disclosure and renderer ownership. */
  releaseOrdinary(target: DisplayTarget) {
    const slot = this.#slots.get(target.id);
    if (!slot || !sameDisplay(slot.metadata, target) || !this.#listed(slot)) return;
    const collapsed = this.#collapse.get(target.id) ?? slot.metadata.collapsed;
    if (!slot.hidden && slot.collapsed === collapsed) return;
    const next = this.#slot(slot.metadata, collapsed);
    next.staleData = slot.staleData || slot.queued;
    this.#slots.set(slot.metadata.id, next); this.#cancelSlot(slot); this.changed(); this.#pump();
  }
  retry(target: DisplayTarget) {
    const slot = this.#slots.get(target.id);
    if (slot && sameDisplay(slot.metadata, target) && this.#listed(slot) && slot.error && !slot.reported && !slot.collapsed) this.#replace(slot, false);
  }
  #replace(slot: Slot, collapsed: boolean) {
    const next = this.#slot(slot.metadata, collapsed);
    next.hidden = slot.hidden; next.staleData = slot.staleData || slot.queued;
    this.#slots.set(slot.metadata.id, next); this.#cancelSlot(slot); this.changed(); this.#pump();
  }
  dismiss(target: DisplayTarget): DisplayOperationView {
    const slot = this.#slots.get(target.id);
    if (!slot || !sameDisplay(slot.metadata, target) || !this.#listed(slot)) throw new OperationError('not_found');
    // The server's metadata removes the face after actual closure; do not invent success locally.
    return this.operations.submit(newId(), { kind: 'dismiss', target: targetOf(slot.metadata) });
  }
  #cancelSlot(slot: Slot) {
    if (slot.cancelled) return;
    slot.cancelled = true; slot.cancel(); slot.signal(); slot.body = null;
    if (slot.queued && !slot.closeQueued) {
      slot.closeQueued = true;
      // Queue immediately, before a replacement renderer for the same target can queue ready.
      void this.#resource(slot, 'closed').catch(() => {
        if (this.#context(slot.subscription, slot.epoch)) this.#renew();
      });
    }
    const renderer = slot.renderer; slot.renderer = null; renderer?.close();
  }
  #resource(slot: Slot, state: 'ready' | 'closed', applied?: () => void): Promise<boolean> {
    const key = `${slot.subscription}/${displayKey(slot.metadata)}`, previous = this.#server.get(key) ?? Promise.resolve();
    const result = previous.catch(() => {}).then(async () => {
      if (!this.#context(slot.subscription, slot.epoch)) return false;
      const current = this.#slots.get(slot.metadata.id);
      // A newer version / absent face has already invalidated the old server registration.
      if (!current || !sameDisplay(current.metadata, slot.metadata)) return false;
      if (state === 'ready' && (!this.#current(slot) || slot.collapsed || slot.hidden || !slot.renderer)) return false;
      return this.transport.displayFrame(slot.subscription, targetOf(slot.metadata), state, () => {
        if (state === 'ready' && this.#current(slot) && !slot.collapsed && !slot.hidden) { slot.staleData = false; applied?.(); }
      });
    });
    this.#server.set(key, result);
    void result.finally(() => { if (this.#server.get(key) === result) this.#server.delete(key); }).catch(() => {});
    return result;
  }
  #failure(slot: Slot, reason: ConsumerFailure) {
    const report: DisplayReport = reason === 'unsupported' ? 'render_failed' : reason;
    if (!this.#reported.has(slot.metadata.id) && this.#reported.size >= 64) this.#failureLimit = true;
    else this.#reported.set(slot.metadata.id, { target: targetOf(slot.metadata), kind: slot.metadata.kind, format: slot.metadata.format, reason });
    slot.reported = true; slot.error = reason;
    // Closing the realm is immediate. Server closure remains a caller-known, non-replayed intent.
    this.#cancelSlot(slot);
    try { this.operations.submit(newId(), { kind: 'report', target: targetOf(slot.metadata), reason: report }); }
    catch (error) { this.#problem = errorCode(error); }
    this.changed(); this.#pump();
  }
  #pump() {
    if (this.#disposed || !this.#active || !this.#subscription || this.#failureLimit) return;
    for (const slot of this.#slots.values()) {
      if (this.#jobs.size >= 2) break;
      if (!this.#current(slot) || slot.pipeline || !slot.renderer || slot.collapsed || slot.error || slot.rendered) continue;
      slot.pipeline = true; this.#jobs.add(slot);
      slot.job = Promise.resolve().then(() => this.#pipeline(slot));
      void slot.job.catch(() => { this.#problem = 'protocol_error'; });
    }
  }
  async #pipeline(slot: Slot) {
    try {
      if (!this.#current(slot) || !slot.renderer || slot.collapsed) return;
      const content = await this.transport.displayContent(targetOf(slot.metadata), slot.cancellation);
      if (!this.#current(slot) || !slot.renderer || slot.collapsed) return;
      slot.body = content;
      await slot.wake;
      if (!this.#current(slot) || !slot.renderer || !slot.blank || slot.collapsed) return;
      slot.queued = true;
      await this.#resource(slot, 'ready', () => this.#render(slot));
      if (!this.#current(slot) || !slot.renderer || slot.collapsed) return;
      if (!slot.rendered) throw new ProtocolError();
    } catch (error) {
      if (this.#current(slot)) {
        slot.error = errorCode(error);
        // Read failures/busy are local observations, not grounds to close another client's face.
        this.#cancelSlot(slot); this.changed();
      }
    } finally {
      slot.body = null; slot.pipeline = false; this.#jobs.delete(slot); this.#pump();
    }
  }
  #render(slot: Slot) {
    if (!this.#current(slot) || !slot.renderer || slot.collapsed || slot.rendered || slot.body === null) return;
    // Apply at the actual RPC reply, before the ordered consumer can deliver author data.
    slot.rendered = true;
    let accepted: boolean;
    try { accepted = slot.renderer.render(slot.metadata.format, slot.body); } catch { accepted = false; }
    if (!accepted) { slot.rendered = false; this.#failure(slot, 'render_failed'); return; }
    slot.body = null; this.changed();
  }
  dispose(): Promise<void> {
    if (this.#disposal) return this.#disposal;
    this.#active = false; this.#revision++; this.#subscription = null;
    this.#clear(); const operations = this.operations.dispose(); this.#disposed = true;
    // Application teardown also closes Client's physical socket. Standalone consumers
    // release the resource subscription; caller cancellation cannot replay a mutation.
    const pending = [...this.#jobs].map(slot => slot.job!).concat([...this.#server.values()].map(job => job.then(() => {})));
    this.#disposal = Promise.resolve().then(async () => {
      const unsubscribe = this.transport.phase === 'ready' ? this.transport.displaySubscribe([], this.#caps) : Promise.resolve();
      const results = await Promise.allSettled([...pending, operations, unsubscribe]);
      const failed = results.find(result => result.status === 'rejected'); if (failed?.status === 'rejected') throw failed.reason;
    });
    return this.#disposal;
  }
}
