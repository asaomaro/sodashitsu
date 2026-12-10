import type { UUID } from './protocol';

export type Size = readonly [number, number, number, number];
export interface ResizeObservation { size: Size; snapshotGrid: readonly [number, number] }
interface Job { pane: UUID; run: UUID; size: Size; generation: number }
interface Owner { run: UUID; generation: number; success?: Size }
const equal = (a: Size | undefined, b: Size) => !!a && a.every((value, index) => value === b[index]);
/** Latest unsent size per visible pane; accepted HTTP calls keep their original owner. */
export class ResizeScheduler {
  private owners = new Map<UUID, Owner>();
  private jobs = new Map<UUID, Job>();
  private inFlight = new Map<UUID, Job>();
  private active = 0;
  private generation = 0;
  private epoch: number | undefined;
  private disposed = false;
  constructor(private readonly send: (pane: UUID, run: UUID, ...size: Size) => Promise<void | 'resized' | 'deferred'>,
    private readonly error: (error: unknown, pane: UUID, run: UUID) => void) {}
  view(owners: ReadonlyMap<UUID, UUID>, epoch: number): void {
    if (owners.size > 64) throw new Error('resize observation limit');
    if (epoch !== this.epoch) { this.owners.clear(); this.jobs.clear(); this.epoch = epoch; }
    for (const [pane, previous] of this.owners) if (owners.get(pane) !== previous.run) {
      this.owners.delete(pane); this.jobs.delete(pane);
    }
    for (const [pane, run] of owners) if (!this.owners.has(pane)) {
      this.owners.set(pane, { run, generation: ++this.generation });
    }
  }
  resize(pane: UUID, run: UUID, observation: ResizeObservation): void {
    const owner = this.owners.get(pane), size = observation.size;
    if (this.disposed || owner?.run !== run) return;
    const active = this.inFlight.get(pane);
    if (active?.generation === owner.generation && equal(active.size, size)) {
      this.jobs.delete(pane); return;
    }
    const pending = this.jobs.get(pane);
    if (pending?.generation === owner.generation && equal(pending.size, size)) return;
    if (!active && !pending && equal(owner.success, size) && observation.snapshotGrid[0] === size[0] && observation.snapshotGrid[1] === size[1]) return;
    this.jobs.set(pane, { pane, run, size, generation: owner.generation }); this.pump();
  }
  dispose(): void { this.disposed = true; this.owners.clear(); this.jobs.clear(); }
  private pump(): void {
    if (this.disposed) return;
    for (const [pane, job] of this.jobs) {
      if (this.active >= 2) return;
      if (this.inFlight.has(pane)) continue;
      this.jobs.delete(pane);
      if (this.owners.get(pane)?.generation !== job.generation) continue;
      this.active++; this.inFlight.set(pane, job);
      void this.send(job.pane, job.run, ...job.size).then(result => {
        const owner = this.owners.get(pane);
        if (!this.disposed && owner?.generation === job.generation) owner.success = result === 'deferred' ? undefined : job.size;
      }, error => {
        const owner = this.owners.get(pane);
        if (owner?.generation === job.generation) owner.success = undefined;
        if (!this.disposed) this.error(error, job.pane, job.run);
      }).finally(() => { this.active--; this.inFlight.delete(pane); this.pump(); });
    }
  }
}
