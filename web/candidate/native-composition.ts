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
  private reports = new Map<string, { kind: 'claude' | 'codex' | 'copilot'; session_id: string; run_id: string }>();
  private reportDemand = new Map<string, string>();
  private reportInFlight = 0;
  private reportWatches = new Map<string, { pane: string; run: string; connection: string; id: string; started: boolean }>();
  private sourceListeners = new Set<(id: string) => void>();
  private bridge: NativeTerminalBridge | null = null;
  private opened = new Set<() => void>();
  private closed = new Set<() => void>();
  private firstPaint: (() => void) | null = null;
  private summarySettingsChanged: ((snapshot: import('../src/agent-summary').SummarySettingsSnapshot) => void) | null = null;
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
    private readonly selection: () => { workspaceId: string | null; tabId: string | null; paneId: string | null } = () => ({ workspaceId: null, tabId: null, paneId: null }),
    revision: () => number = () => 0) {
    this.client = new Client({
      inlineImages: true,
      phase: value => { try { this.phase(value); } catch (error) {
        console.error('Candidate phase update failed:', error instanceof Error ? error.message : String(error));
        throw error;
      } },
      state: value => { this.state = value; this.organization = null; try { this.publish(); this.loadOrganization(value); this.syncReportedPanes(); } catch (error) {
        console.error('Candidate snapshot projection failed:', error instanceof Error ? error.message : String(error));
        throw error;
      } },
      status: pane => { this.publishPane(pane); this.syncReportedPanes(); },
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
      summarySettingsChanged: snapshot => this.summarySettingsChanged?.(snapshot),
      summarySourceChanged: id => { const watch = [...this.reportWatches.values()].find(w => w.id === id); if (watch) { this.retireReport(watch.pane); this.syncReportedPanes(); } for (const listener of this.sourceListeners) listener(id); },
      customCommandsChanged: catalog => { this.port.setCustomCatalog(catalog); this.customChanged?.(catalog); },
      customPopupClosed: (launch,exit) => this.popupClosed?.(launch,exit),
    });
    this.client.enableGraphLimitNotices();
    const movement = new NativePaneMovement(this.client, selection, revision);
    this.port = nativeConnection(this.client, { active, frame: pane => this.frames.get(pane), movement,
      organization: () => this.organization?.document === this.state ? this.organization.value : null,
      snapshot: () => this.state ? projectSession(this.state, { ...this.facts, organization: this.organization?.document === this.state ? this.organization.value : null, statuses: this.client.statuses, frames: this.frames, reports: this.reports }) : null,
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
  onSummarySettingsChanged(listener: (snapshot: import('../src/agent-summary').SummarySettingsSnapshot) => void): void { this.summarySettingsChanged = listener; }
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
    const snapshot = projectSession(this.state, { ...this.facts, organization: this.organization?.document === this.state ? this.organization.value : null, statuses: this.client.statuses, frames: this.frames, reports: this.reports });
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
  onConversationSourceChanged(listener: (id: string) => void): () => void { this.sourceListeners.add(listener); return () => this.sourceListeners.delete(listener); }
  conversationTarget(pane: string): { pane: { workspace_id: string; pane_id: string; run_id: string }; source: { kind: 'claude' | 'codex' | 'copilot'; session_id: string }; current: () => boolean } | null {
    const report = this.reports.get(pane), connection = this.client.connectionId;
    const workspace = this.state?.snapshot.workspaces.find(w => w.tabs.some(t => t.panes.some(p => p.id === pane)));
    if (!report || !connection || !workspace || this.client.statuses.get(pane)?.run_id !== report.run_id) return null;
    const current = () => this.client.connectionId === connection && this.reports.get(pane) === report && this.client.statuses.get(pane)?.run_id === report.run_id;
    return { pane: { workspace_id: workspace.id, pane_id: pane, run_id: report.run_id }, source: { kind: report.kind, session_id: report.session_id }, current };
  }
  private pumpReports(): void {
    if (this.reportInFlight || document.hidden) return;
    const watch = [...this.reportWatches.values()].find(candidate => !candidate.started);
    if (!watch) return;
    const workspace = this.state?.snapshot.workspaces.find(w => w.tabs.some(t => t.panes.some(p => p.id === watch.pane && p.content.kind === 'terminal')));
    if (!workspace) { this.retireReport(watch.pane); this.pumpReports(); return; }
    watch.started = true;
    this.reportInFlight++;
    const current = () => this.reportWatches.get(watch.pane) === watch && this.client.connectionId === watch.connection && this.client.statuses.get(watch.pane)?.run_id === watch.run;
    const target = { workspace_id:workspace.id, pane_id:watch.pane, run_id:watch.run };
    void (async () => {
      try {
        await this.client.watchSummarySource(target, watch.id, current);
        if (!current()) return;
        const report = await this.client.reportedSession(target, current);
        if (!current()) return;
        if (report) this.reports.set(watch.pane, { ...report, run_id:watch.run }); else this.reports.delete(watch.pane);
        this.publishPane(watch.pane);
      } catch { if (current()) this.retireReport(watch.pane); }
    })().finally(() => { this.reportInFlight--; this.pumpReports(); });
  }
  private retireReport(pane: string): void {
    const old = this.reportWatches.get(pane);
    this.reportWatches.delete(pane); this.reports.delete(pane); this.publishPane(pane);
    if (old?.started && this.client.connectionId === old.connection)
      void this.client.unwatchSummarySource(old.id, () => this.client.connectionId === old.connection).catch(() => {});
  }
  setConversationDemand(owner: string, pane: string | null): void {
    if (pane) this.reportDemand.set(owner, pane); else this.reportDemand.delete(owner);
    this.syncReportedPanes();
  }
  syncReportedPanes(): void {
    if (document.hidden) { for (const pane of [...this.reportWatches.keys()]) this.retireReport(pane); return; }
    const connection = this.client.connectionId, selected = this.selection();
    const workspace = this.state?.snapshot.workspaces.find(w => w.id === selected.workspaceId);
    const tab = workspace?.tabs.find(t => t.id === selected.tabId);
    const visible = new Set(tab?.panes.filter(p => p.content.kind === 'terminal').map(p => p.id) ?? []);
    for (const pane of this.reportDemand.values()) visible.add(pane);
    for (const [pane, watch] of this.reportWatches) {
      const status = this.client.statuses.get(pane);
      if (!visible.has(pane) || watch.connection !== connection || status?.status !== 'running' || status.run_id !== watch.run) this.retireReport(pane);
    }
    if (!connection || !this.state) return;
    for (const pane of visible) {
      const ownerWorkspace = this.state.snapshot.workspaces.find(w => w.tabs.some(t => t.panes.some(p => p.id === pane && p.content.kind === 'terminal')));
      if (!ownerWorkspace) continue;
      const status = this.client.statuses.get(pane);
      if (status?.status !== 'running' || !status.run_id || this.reportWatches.has(pane)) continue;
      const watch = { pane, run:status.run_id, connection, id:crypto.randomUUID(), started:false };
      this.reportWatches.set(pane, watch);

    }
    this.pumpReports();
  }
  private publishPane(id: string): void {
    if (!this.client.connectionId || !this.state || this.appliedConnection !== this.client.connectionId) return;
    const pane = projectSession(this.state, { ...this.facts, statuses: this.client.statuses, frames: this.frames, reports: this.reports }).panes.find(value => value.id === id);
    if (pane) this.store.updatePane(pane);
  }
  private phase(phase: Phase): void {
    if (phase !== 'ready' && this.wasReady) {
      this.wasReady = false; this.frames.clear(); this.reports.clear(); this.reportWatches.clear(); this.bridge?.reset();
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
