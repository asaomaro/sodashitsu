import type { StoreAdapter } from '../adopted/packages/web/src/store/StoreAdapter';
import type { TerminalRegistry } from '../adopted/packages/web/src/term/TerminalRegistry';
import { Client, type Phase } from '../src/client';
import type { Document, Snapshot } from '../src/protocol';
import type { HostPalette, RGB } from '../src/protocol';
import { TERMINAL_PALETTES, THEME_APPEARANCE, type TerminalPalette, type ThemeName } from '@sodashitsu/protocol';
import { nativeConnection } from './native-connection';
import { projectSession, type NativeFacts } from './native-projection';
import { NativeTerminalBridge } from './native-terminal';
import { NativeManagement } from './native-management';
import { NativePaneMovement } from './native-pane-movement';
import { NativeWorktreeRemoval } from './native-worktree-removal';
import type { OrganizationItems } from '../src/organization-items';
import type { CommandCatalog } from '../src/custom-commands';
import type { ServerEvent } from '@sodashitsu/protocol';
import type { GraphLimitNotice } from '../src/graph-limit-notice';

/** Owns the current native connection and the lifetime of its UI projection. */
export class NativeComposition {
  readonly client: Client;
  readonly port: ReturnType<typeof nativeConnection>;
  private state: Document | null = null;
  private organization: { document: Document; value: OrganizationItems } | null = null;
  private frames = new Map<string, Snapshot>();
  private bridge: NativeTerminalBridge | null = null;
  private opened = new Set<() => void>();
  private closed = new Set<() => void>();
  private firstPaint: (() => void) | null = null;
  private preferencesChanged: (() => void) | null = null;
  private customChanged: ((catalog: CommandCatalog) => void) | null = null;
  private popupClosed: ((launch: string, exit: number | null) => void) | null = null;
  private graphEvent: ((event: ServerEvent) => void) | null = null;
  private graphGap: (() => void) | null = null;
  private graphLimit: ((connection:string,notice:GraphLimitNotice)=>void) | null = null;
  private noticeListener: ((code:string)=>void) | null = null;
  private viewSettled: (()=>void) | null = null;
  private wasReady = false;
  private themeName: ThemeName | null = null;
  private fitSuppressed = false;
  private themeTransition: { connection: string; done: Promise<void> } | null = null;
  private appliedConnection: string | null = null;
  private facts: Omit<NativeFacts, 'statuses' | 'frames'> = { host: null, serverVersion: null, scrollbackLines: null };

  constructor(private readonly store: StoreAdapter, private readonly active: () => string | null,
    selection: () => { workspaceId: string | null; tabId: string | null; paneId: string | null } = () => ({ workspaceId: null, tabId: null, paneId: null }),
    revision: () => number = () => 0) {
    this.client = new Client({
      inlineImages: true,
      phase: value => { try { this.phase(value); } catch (error) {
        console.error('Candidate phase update failed:', error instanceof Error ? error.message : String(error));
        throw error;
      } },
      state: value => { this.state = value; this.organization = null; try { this.publish(); this.loadOrganization(value); } catch (error) {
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
      notice: code => { this.noticeListener?.(code); },
      graphLimit: (connection,notice) => this.graphLimit?.(connection,notice),
      webPreferencesChanged: () => this.preferencesChanged?.(),
      customCommandsChanged: catalog => { this.port.setCustomCatalog(catalog); this.customChanged?.(catalog); },
      customPopupClosed: (launch,exit) => this.popupClosed?.(launch,exit),
    });
    this.client.enableGraphLimitNotices();
    const movement = new NativePaneMovement(this.client, selection, revision);
    this.port = nativeConnection(this.client, { active, frame: pane => this.frames.get(pane), movement,
      organization: () => this.organization?.document === this.state ? this.organization.value : null,
      snapshot: () => this.state ? projectSession(this.state, { ...this.facts, organization: this.organization?.document === this.state ? this.organization.value : null, statuses: this.client.statuses, frames: this.frames }) : null,
      onReady: () => { for (const pane of this.frames.keys()) this.publishPane(pane); this.viewSettled?.(); },
      onFitChanged: () => this.firstPaint?.(),
      onGraphEvent: event => this.graphEvent?.(event), onGraphGap: () => this.graphGap?.(),
      onFitSuppressed: async suppressed => { this.fitSuppressed = suppressed; await this.queueTheme(); },
      awaitTheme: () => this.awaitTheme() });
    const management = new NativeManagement(this.client, selection, revision);
    const removal = new NativeWorktreeRemoval(this.client, selection, revision);
    this.port.prepareWorktreeRemove = (workspaceId,path) => removal.prepare(workspaceId,path);
    this.port.commitWorktreeRemove = (preparation,force) => removal.commit(preparation,force);
    this.port.prepareClose = (kind, id) => management.prepare(kind, id);
    this.port.commitClose = (preparation, linked) => management.commit(preparation, linked);
    this.port.prepareMovement = intent => movement.prepare(intent);
    this.port.commitMovement = preparation => movement.commit(preparation);
    this.port.cancelMovement = preparation => movement.cancel(preparation);
  }

  bindRegistry(registry: TerminalRegistry, scrollback?: (limit: number) => number): void { this.bridge = new NativeTerminalBridge(registry, scrollback, (pane,run) => {
    const epoch=this.client.appGeneration,connection=this.client.connectionId;
    return () => !!connection && this.client.appGeneration===epoch && this.client.connectionId===connection && this.client.canResize(pane,run);
  }); }
  hideTerminal(pane:string):void { this.bridge?.hide(pane); }
  painted(pane: string): Snapshot | null { return this.bridge?.painted(pane) ?? null; }
  onOpened(listener: () => void): void { this.opened.add(listener); }
  onClosed(listener: () => void): void { this.closed.add(listener); }
  onFirstPaint(listener: () => void): void { this.firstPaint = listener; }
  onPreferencesChanged(listener: () => void): void { this.preferencesChanged = listener; }
  onCustomCommandsChanged(listener: (catalog: CommandCatalog) => void): void { this.customChanged = listener; }
  onCustomPopupClosed(listener: (launch: string, exit: number | null) => void): void { this.popupClosed = listener; }
  onGraphEvent(listener:(event:ServerEvent)=>void):void { this.graphEvent=listener; }
  onGraphGap(listener:()=>void):void { this.graphGap=listener; }
  onGraphLimit(listener:(connection:string,notice:GraphLimitNotice)=>void):void { this.graphLimit=listener; }
  onNotice(listener:(code:string)=>void):void { this.noticeListener=listener; }
  onViewSettled(listener:()=>void):void { this.viewSettled=listener; }
  setTerminalPalette(palette: TerminalPalette): void {
    const rgb = (value: string): RGB => {
      if (!/^#[0-9a-f]{6}$/i.test(value)) throw new Error('invalid terminal palette');
      return [1, 3, 5].map(offset => parseInt(value.slice(offset, offset + 2), 16)) as unknown as RGB;
    };
    const host: HostPalette = { foreground: rgb(palette.foreground), background: rgb(palette.background),
      cursor: rgb(palette.cursor), ansi: palette.ansi.map(rgb) };
    this.bridge?.setPalette(host);
  }
  sendTheme(name: ThemeName): void {
    this.themeName = name;
    const connection = this.client.connectionId;
    void this.queueTheme().catch(error => { if (connection && connection === this.client.connectionId) this.client.report(error); });
  }
  private queueTheme(): Promise<void> {
    const connection = this.client.connectionId;
    if (!connection || this.client.phase !== 'ready' || !this.themeName) return Promise.resolve();
    const done = this.publishTheme();
    this.themeTransition = { connection, done };
    return done;
  }
  private async awaitTheme(): Promise<void> {
    const connection = this.client.connectionId;
    if (!connection) throw new Error('stale connection');
    while (true) {
      const transition = this.themeTransition;
      if (!transition || transition.connection !== connection) throw new Error('theme not sent for connection');
      await transition.done;
      if (this.client.connectionId !== connection) throw new Error('stale connection');
      if (this.themeTransition === transition) return;
    }
  }
  private async publishTheme(): Promise<void> {
    if (!this.themeName || !this.client.connectionId || this.client.phase !== 'ready') return;
    const palette = TERMINAL_PALETTES[this.themeName];
    const rgb = (value: string): RGB => [1, 3, 5].map(offset => parseInt(value.slice(offset, offset + 2), 16)) as unknown as RGB;
    await this.client.terminalTheme({ appearance: THEME_APPEARANCE[this.themeName], foreground: rgb(palette.foreground),
      background: rgb(palette.background), cursor: rgb(palette.cursor), ansi: palette.ansi.map(rgb), fit_suppressed: this.fitSuppressed });
  }
  updateContext(facts: Omit<NativeFacts, 'statuses' | 'frames'>): void {
    this.facts = facts;
    this.store.updateContext({ host: facts.host, serverVersion: facts.serverVersion,
      limits: facts.scrollbackLines === null ? null : { scrollbackLines: facts.scrollbackLines } });
  }

  private publish(): void {
    const connection = this.client.connectionId;
    if (!connection || !this.state) return;
    const snapshot = projectSession(this.state, { ...this.facts, organization: this.organization?.document === this.state ? this.organization.value : null, statuses: this.client.statuses, frames: this.frames });
    if (this.appliedConnection !== connection) {
      this.appliedConnection = connection;
      this.store.applySnapshot(snapshot, connection);
    } else this.store.updateSnapshot(snapshot, connection);
  }
  private loadOrganization(document: Document): void {
    const connection = this.client.connectionId;
    const current = () => !!connection && this.client.connectionId === connection && this.state === document;
    if (!current()) return;
    void this.client.organizationItems(document, current).then(value => {
      if (!current()) return;
      this.organization = { document, value }; this.publish();
    }).catch(() => { /* The next snapshot or explicit operation can retry. */ });
  }
  private publishPane(id: string): void {
    if (!this.client.connectionId || !this.state || this.appliedConnection !== this.client.connectionId) return;
    const pane = projectSession(this.state, { ...this.facts, statuses: this.client.statuses, frames: this.frames }).panes.find(value => value.id === id);
    if (pane) this.store.updatePane(pane);
  }
  private phase(phase: Phase): void {
    if (phase !== 'ready' && this.wasReady) {
      this.wasReady = false; this.frames.clear(); this.bridge?.reset();
      this.state = null; this.organization = null; this.appliedConnection = null;
      this.facts = { host: null, serverVersion: null, scrollbackLines: null };
      for (const listener of this.closed) listener();
    }
    if (phase === 'auth_required') this.store.onAuthRequired();
    this.store.onConnectionState(phase === 'ready' ? 'open' : phase === 'connecting' ? 'connecting' :
      phase === 'reconnecting' ? 'reconnecting' : 'detached');
    if (phase === 'ready' && !this.wasReady) {
      this.wasReady = true; this.publish();
      const connection = this.client.connectionId;
      void this.queueTheme().catch(error => { if (connection && connection === this.client.connectionId) this.client.report(error); });
      if (this.state) this.loadOrganization(this.state);
      for (const listener of this.opened) {
        try { listener(); } catch (error) {
          console.error('Candidate connection listener failed:', error instanceof Error ? error.message : String(error));
          throw error;
        }
      }
      void this.client.browserContext().then(context => { if (connection !== this.client.connectionId || !this.wasReady) return; this.updateContext({
        serverVersion: context.server_version,
        host: { os: context.host.os, hostname: context.host.hostname, windowsBuild: null },
        scrollbackLines: context.terminal.default_scrollback_lines,
      }); }).catch(error => this.client.report(error));
    }
  }
}
