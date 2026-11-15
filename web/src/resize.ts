import type { UUID } from './protocol';

export type Size = readonly [number, number, number, number];
interface Job { pane: UUID; run: UUID; size: Size; generation: number }
/** Latest unsent size per visible pane; accepted HTTP calls keep their original owner. */
export class ResizeScheduler {
  private owners = new Map<UUID, { run: UUID; generation: number }>();
  private jobs = new Map<UUID, Job>();
  private active = 0;
  private generation = 0;
  private disposed = false;
  constructor(private readonly send: (pane: UUID, run: UUID, ...size: Size) => Promise<void>,
    private readonly error: (error: unknown, pane: UUID, run: UUID) => void) {}
  view(owners: ReadonlyMap<UUID, UUID>): void {
    if (owners.size > 64) throw new Error('resize observation limit');
    for (const [pane, previous] of this.owners) if (owners.get(pane) !== previous.run) {
      this.owners.delete(pane); this.jobs.delete(pane);
    }
    for (const [pane, run] of owners) if (!this.owners.has(pane)) {
      this.owners.set(pane, { run, generation: ++this.generation });
    }
  }
  resize(pane: UUID, run: UUID, ...size: Size): void {
    const owner = this.owners.get(pane);
    if (this.disposed || owner?.run !== run) return;
    this.jobs.set(pane, { pane, run, size, generation: owner.generation }); this.pump();
  }
  dispose(): void { this.disposed = true; this.owners.clear(); this.jobs.clear(); }
  private pump(): void {
    if (this.disposed) return;
    // A pane with a request already in progress must wait for its own latest
    // value rather than issuing two sizes that could complete in reverse order.
    for (const [pane, job] of this.jobs) {
      if (this.active >= 2) return;
      if (this.inFlight.has(pane)) continue;
      this.jobs.delete(pane);
      if (this.owners.get(pane)?.generation !== job.generation) continue;
      this.active++; this.inFlight.add(pane);
      void this.send(job.pane, job.run, ...job.size).catch(error => {
        // Visibility only cancels unsent jobs. This request was already sent;
        // its outcome still belongs to the captured pane/run after a switch.
        if (!this.disposed) this.error(error, job.pane, job.run);
      }).finally(() => { this.active--; this.inFlight.delete(pane); this.pump(); });
    }
  }
  private inFlight = new Set<UUID>();
}
