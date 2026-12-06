import type { Client } from "../../../../../src/client";
import type { MachineScope } from "../../../../../src/machine-model";
import type { MachineTransport } from "../../../../../src/machine-scope";

/** A checked native open. The owner supplies the matching scope and transport. */
export type PreparedMachine = { kind: "local" } | { kind: "machine"; scope: MachineScope; transport: MachineTransport };
export interface SwitchTarget { workspaceId: string; tabId?: string; paneId?: string }
export interface MachineSwitcherPorts {
  selectedId(): string;
  /** False for a suspended current realm; selecting it must prepare again. */
  readyHere(id: string): boolean;
  isSelectable(id: string): boolean;
  /** Root catalog/authority and origin are rechecked by this callback after each await. */
  prepare(id: string, signal: AbortSignal, current: () => boolean): Promise<PreparedMachine>;
  valid(id: string, destination: PreparedMachine): boolean;
  /** Checks leave protection. Its confirmation must be revalidated in valid(). */
  approve(id: string, destination: PreparedMachine, current: () => boolean): Promise<boolean>;
  report(error: unknown): void;
  selectMachine(id: string): void;
  setViewScope(id: string): void;
  setSeenScope(id: string): void;
  rememberView(workspaceId: string, tabId: string): void;
  forgetStoredView(): void;
  focusWorkspaceHere(workspaceId: string): void;
  resetNotifications(): void;
  resetBaseline(): void;
  clearSession(): void;
  resetView(): void;
  /** Retires Client and realm owners synchronously, before selectedId is changed. */
  retire(): ReturnType<Client["retireTarget"]>;
  nextTick(): Promise<void>;
  disposeTerminals(): void;
  /** Must install the destination even if suspended, consuming the single-use token. */
  install(token: ReturnType<Client["retireTarget"]>, destination: PreparedMachine): void;
  /** Starts only a currently authorized target; does not await WebSocket readiness. */
  start(): void;
  /** Check projected workspace/tab/pane, resolve omitted tab from actual state, then focus once. */
  focusOnReady(target: SwitchTarget, current: () => boolean): void;
}

export class MachineSwitcher {
  private generation = 0;
  private preflight: AbortController | null = null;
  private commit: Promise<void> = Promise.resolve();
  private committing = false;
  private pendingFocus: { generation: number; id: string; target: SwitchTarget } | undefined;
  constructor(private readonly ports: MachineSwitcherPorts) {}

  async switchTo(id: string, target?: SwitchTarget, opts: { force?: boolean } = {}): Promise<boolean> {
    const p = this.ports, generation = ++this.generation;
    this.preflight?.abort();
    const controller = new AbortController(); this.preflight = controller;
    this.pendingFocus = undefined;
    const current = () => generation === this.generation && !controller.signal.aborted;
    if (!this.committing && id === p.selectedId() && p.readyHere(id)) {
      if (target) p.focusWorkspaceHere(target.workspaceId);
      return false;
    }
    if (!opts.force && !p.isSelectable(id)) return false;
    let destination: PreparedMachine;
    try { destination = await p.prepare(id, controller.signal, current); }
    catch (error) { if (current()) p.report(error); return false; }
    const discard = () => { if (destination.kind === "machine") destination.transport.dispose(); };
    if (!current()) { discard(); return false; }
    let release!: () => void;
    const prior = this.commit;
    this.commit = new Promise<void>(resolve => { release = resolve; });
    await prior;
    let installed = false;
    let token: ReturnType<Client["retireTarget"]> | undefined;
    try {
      if (!current()) return false;
      if (id === p.selectedId() && p.readyHere(id)) {
        if (target) p.focusWorkspaceHere(target.workspaceId);
        return false;
      }
      if (!p.valid(id, destination)) return false;
      if (!await p.approve(id, destination, current) || !current() || !p.valid(id, destination)) return false;
      this.committing = true;
      token = p.retire();
      p.selectMachine(id); p.setViewScope(id); p.setSeenScope(id);
      if (target?.tabId) p.rememberView(target.workspaceId, target.tabId); else p.forgetStoredView();
      p.resetNotifications(); p.resetBaseline(); p.clearSession(); p.resetView();
      await p.nextTick();
      p.disposeTerminals();
      // Retirement is irreversible: finish the handoff even if a newer intent arrived.
      // Never start a destination whose checked physical binding is no longer current.
      const valid = p.valid(id, destination);
      if (!valid && destination.kind === "machine") destination.transport.suspend();
      p.install(token, destination); installed = true;
      if (!valid) { if (current()) p.report(new Error("machine_changed")); return false; }
      if (current() && target) this.pendingFocus = { generation, id, target };
      p.start();
      return current();
    } catch (error) {
      // A rejected Vue flush must still consume the retirement token. The
      // destination is installed without starting it, so retry remains possible.
      if (token && !installed) {
        if (destination.kind === "machine") destination.transport.suspend();
        p.install(token, destination); installed = true;
      }
      if (current()) p.report(error);
      return false;
    } finally { if (!installed) discard(); this.committing = false; release(); }
  }

  onOpened(): void {
    const pending = this.pendingFocus;
    if (!pending || pending.generation !== this.generation || pending.id !== this.ports.selectedId()) return;
    this.pendingFocus = undefined;
    this.ports.focusOnReady(pending.target, () => pending.generation === this.generation && pending.id === this.ports.selectedId());
  }
  /** Wait for an already-retired handoff; invalidated preflights cannot commit. */
  settled():Promise<void> { return this.commit; }
  /** Root logout/forced invalidation cancels preflight and suppresses stale focus. */
  invalidate(): void { this.generation++; this.preflight?.abort(); this.preflight = null; this.pendingFocus = undefined; }
}
