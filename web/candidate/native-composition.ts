import type { StoreAdapter } from '../adopted/packages/web/src/store/StoreAdapter';
import type { TerminalRegistry } from '../adopted/packages/web/src/term/TerminalRegistry';
import { Client, type Phase } from '../src/client';
import type { Document, Snapshot } from '../src/protocol';
import { nativeConnection } from './native-connection';
import { projectSession, type NativeFacts } from './native-projection';
import { NativeTerminalBridge } from './native-terminal';

/** Owns the current native connection and the lifetime of its UI projection. */
export class NativeComposition {
  readonly client: Client;
  readonly port: ReturnType<typeof nativeConnection>;
  private state: Document | null = null;
  private frames = new Map<string, Snapshot>();
  private bridge: NativeTerminalBridge | null = null;
  private opened = new Set<() => void>();
  private closed = new Set<() => void>();
  private firstPaint: (() => void) | null = null;
  private wasReady = false;
  private appliedConnection: string | null = null;
  private facts: Omit<NativeFacts, 'statuses' | 'frames'> = { host: null, serverVersion: null, scrollbackLines: null };

  constructor(private readonly store: StoreAdapter, private readonly active: () => string | null) {
    this.client = new Client({
      phase: value => { try { this.phase(value); } catch (error) {
        console.error('Candidate phase update failed:', error instanceof Error ? error.message : String(error));
        throw error;
      } },
      state: value => { this.state = value; try { this.publish(); } catch (error) {
        console.error('Candidate snapshot projection failed:', error instanceof Error ? error.message : String(error));
        throw error;
      } },
      status: pane => this.publishPane(pane),
      render: async (snapshot, current) => {
        const pane = snapshot.header.pane_id, run = snapshot.header.run_id;
        const firstForEntry = !this.client.canResize(pane, run);
        const painted = await this.bridge?.render(snapshot, current) ?? false;
        if (painted && current()) {
          this.frames.set(pane, snapshot); this.publishPane(pane);
          if (firstForEntry) {
            const connection = this.client.connectionId;
            // Client marks the entry painted after this hook returns.
            setTimeout(() => {
              if (connection && connection === this.client.connectionId && this.client.canResize(pane, run)) this.firstPaint?.();
            }, 0);
          }
        }
        return painted;
      },
      notice: code => console.warn('Candidate connection:', code),
    });
    this.port = nativeConnection(this.client, { active, frame: pane => this.frames.get(pane),
      snapshot: () => this.state ? projectSession(this.state, { ...this.facts, statuses: this.client.statuses, frames: this.frames }) : null,
      onReady: () => { for (const pane of this.frames.keys()) this.publishPane(pane); } });
  }

  bindRegistry(registry: TerminalRegistry): void { this.bridge = new NativeTerminalBridge(registry); }
  onOpened(listener: () => void): void { this.opened.add(listener); }
  onClosed(listener: () => void): void { this.closed.add(listener); }
  onFirstPaint(listener: () => void): void { this.firstPaint = listener; }
  updateContext(facts: Omit<NativeFacts, 'statuses' | 'frames'>): void {
    this.facts = facts;
    this.store.updateContext({ host: facts.host, serverVersion: facts.serverVersion,
      limits: facts.scrollbackLines === null ? null : { scrollbackLines: facts.scrollbackLines } });
  }

  private publish(): void {
    const connection = this.client.connectionId;
    if (!connection || !this.state) return;
    const snapshot = projectSession(this.state, { ...this.facts, statuses: this.client.statuses, frames: this.frames });
    if (this.appliedConnection !== connection) {
      this.appliedConnection = connection;
      this.store.applySnapshot(snapshot, connection);
    } else this.store.updateSnapshot(snapshot, connection);
  }
  private publishPane(id: string): void {
    if (!this.client.connectionId || !this.state || this.appliedConnection !== this.client.connectionId) return;
    const pane = projectSession(this.state, { ...this.facts, statuses: this.client.statuses, frames: this.frames }).panes.find(value => value.id === id);
    if (pane) this.store.updatePane(pane);
  }
  private phase(phase: Phase): void {
    if (phase !== 'ready' && this.wasReady) {
      this.wasReady = false; this.frames.clear(); this.bridge?.reset();
      this.state = null; this.appliedConnection = null;
      this.facts = { host: null, serverVersion: null, scrollbackLines: null };
      for (const listener of this.closed) listener();
    }
    if (phase === 'auth_required') this.store.onAuthRequired();
    this.store.onConnectionState(phase === 'ready' ? 'open' : phase === 'connecting' ? 'connecting' :
      phase === 'reconnecting' ? 'reconnecting' : 'detached');
    if (phase === 'ready' && !this.wasReady) {
      this.wasReady = true; this.publish();
      for (const listener of this.opened) {
        try { listener(); } catch (error) {
          console.error('Candidate connection listener failed:', error instanceof Error ? error.message : String(error));
          throw error;
        }
      }
      const connection = this.client.connectionId;
      void this.client.browserContext().then(context => { if (connection !== this.client.connectionId || !this.wasReady) return; this.updateContext({
        serverVersion: context.server_version,
        host: { os: context.host.os, hostname: context.host.hostname, windowsBuild: null },
        scrollbackLines: context.terminal.default_scrollback_lines,
      }); }).catch(error => this.client.report(error));
    }
  }
}
