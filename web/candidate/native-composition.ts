import { NativeApps } from './native-apps';
import { DisplayClient } from '../src/display-client';
import type { NotificationZoom } from './native-notification-open';
import { shallowRef } from 'vue';
import type { CodexChildren } from '../src/codex-children';
import { sameSource } from '../src/session-tools';
import type { SubagentSnapshot } from '../src/agent-subagents';
import type { ConversationSource } from '../src/agent-conversation';
import { displayReceiptDeadline, sameDisplayFacts, type DisplayRow, type DisplayTarget } from '../src/agent-display';
import type { StoreAdapter } from '../adopted/packages/web/src/store/StoreAdapter';
import type { TerminalRegistry } from '../adopted/packages/web/src/term/TerminalRegistry';
import { Client, OperationError, type Phase } from '../src/client';
import { uuid, type Document, type Snapshot } from '../src/protocol';
import type { HostPalette, RGB } from '../src/protocol';
import { TERMINAL_PALETTES, THEME_APPEARANCE, type TerminalPalette, type ThemeName } from '@sodashitsu/protocol';
import { nativeConnection } from './native-connection';
import { currentAgentRun, projectSession, type NativeFacts } from './native-projection';
import { NativeTerminalBridge } from './native-terminal';
import { EmbeddedGridLease, EmbeddedNativeRenderer, type EmbeddedTerminalPort } from './native-terminal-components';
import { resizeForFrame } from './native-resize';
import type { DisplayMetadata } from '../src/displays';
import { NativeManagement } from './native-management';
import {FileOperations, type FileWriteTransport} from '../src/file-operations';
import {fileTerminal} from '../src/files';
import {appOperationSettled} from '../src/apps';
import type {WorkspaceProtection, PendingOperation} from '../src/machine-leave';
import { NativePaneMovement } from './native-pane-movement';
import { NativeWorktreeRemoval } from './native-worktree-removal';
import type { OrganizationItems } from '../src/organization-items';
import type { CommandCatalog } from '../src/custom-commands';
import type { ServerEvent } from '@sodashitsu/protocol';
import type { GraphLimitNotice } from '../src/graph-limit-notice';
import type { NotificationPacket } from '../src/notifications';
import type { PaneStatus } from '../src/protocol';

export type WorkspaceRealm = Readonly<{kind:'local'} | {kind:'machine'; scopeId:string}>;
const realmKey = (realm:WorkspaceRealm):string => realm.kind==='local' ? 'local' : `scope/${uuid(realm.scopeId)}`;
type WorkspaceDraft = {text:string;loaded:string;version:string};
type DraftTracking = {drafts:Record<string,WorkspaceDraft>;key:string;document:string;captured:WorkspaceDraft};
type WorkspaceEditorOwner = {realm:string;owner:FileOperations;listeners:Set<()=>void>;workspace:string;tab:string;id:string;identity:string|null;lastIdentity:string|null;generation:number;tracking:DraftTracking|null};
/** Owns the current native connection and the lifetime of its UI projection. */
export class NativeComposition {
  readonly client: Client;
  readonly workspaceEpoch=shallowRef(0);
  readonly workspaceRevision=shallowRef(0);
  private remoteAuthExpired:()=>void=()=>{};
  setRemoteAuthExpired(callback:()=>void):void {this.remoteAuthExpired=callback;}
  private beforeRootLogin:()=>Promise<void>=async()=>{};
  setBeforeRootLogin(callback:()=>Promise<void>):void {this.beforeRootLogin=callback;}
  private workspaceLocalCheck:()=>boolean=()=>false;
  workspaceLocal():boolean{return this.workspaceLocalCheck();}
  private workspaceObservers=new Set<(document:Document|null)=>void>();
  private workspaceEditors=new Map<string,WorkspaceEditorOwner>();
  private activeWorkspaceRealm:WorkspaceRealm = Object.freeze({kind:'local'});
  private workspaceRealmActive = true;
  workspaceRealm():WorkspaceRealm { return this.activeWorkspaceRealm; }
  /** Retire before changing selected ID or clearing the projected session. */
  retireWorkspaceRealm():void {
    this.workspaceEpoch.value++;
    this.workspaceRealmActive = false;
    this.observeWorkspaceEditors(null);
    for(const observer of this.workspaceObservers)observer(null);
  }
  /** Activate the checked scope identity before mounting the destination views. */
  activateWorkspaceRealm(realm:WorkspaceRealm):void {
    const next=realmKey(realm); // reject invalid scope IDs before changing owner
    if(next!==realmKey(this.activeWorkspaceRealm)) {
      if(this.workspaceRealmActive)throw new Error('workspace-realm-not-retired');
      if(this.state)throw new Error('workspace-realm-state-not-cleared');
    }
    this.activeWorkspaceRealm = realm.kind==='local' ? Object.freeze({kind:'local'}) : Object.freeze({kind:'machine',scopeId:realm.scopeId});
    this.workspaceRealmActive = true;
  }
  observeWorkspace(listener:(document:Document|null)=>void):()=>void {this.workspaceObservers.add(listener);return ()=>this.workspaceObservers.delete(listener);}
  private workspaceIdentity(document:Document|null,workspace:string,tabId:string,id:string):string|null {
    const w=document?.snapshot.workspaces.find(w=>w.id===workspace),tab=w?.tabs.find(t=>t.id===tabId);
    if(!w?.project_dir||!tab)return null;
    const binding=tab.views.find(v=>v.id===id&&v.extension_key==='builtin:workspace');
    if(binding)return JSON.stringify([workspace,tabId,w.project_dir,binding.id,binding.extension_key,binding.view_id,binding.target,binding.pane_id]);
    const pane=tab.panes.find(p=>p.content.kind==='app'&&p.content.binding.id===id&&p.content.binding.extension_key==='builtin:workspace');
    return pane&&pane.content.kind==='app'?JSON.stringify([workspace,tabId,w.project_dir,pane.id,pane.content.binding.id,pane.content.binding.extension_key]):null;
  }
  private observeWorkspaceEditors(document:Document|null):void {
    for(const item of this.workspaceEditors.values()){
      if(item.realm!==realmKey(this.activeWorkspaceRealm))continue;
      const identity=this.workspaceIdentity(document,item.workspace,item.tab,item.id);
      if(identity!==item.identity){
        // A transport pause alone does not change the owner. An actual published
        // project/binding change retires its editor document, retaining its receipt.
        if(document && item.lastIdentity!==identity){
          for(const notify of [...item.listeners])notify();
          item.owner.clearDocument();item.lastIdentity=identity;
        }
        item.identity=identity;item.owner.sync(null,++item.generation);for(const notify of [...item.listeners])notify();
      }
    }
  }
  workspaceEditor(realm:WorkspaceRealm,workspace:string,tab:string,id:string,kind:string,listener:()=>void):{owner:FileOperations;generation:()=>number;trackDraft:(drafts:Record<string,WorkspaceDraft>,key:string,document:string,captured:WorkspaceDraft)=>void;release:()=>void} {
    const realmId=realmKey(realm);
    if(!this.workspaceRealmActive || realmId!==realmKey(this.activeWorkspaceRealm))throw new Error('stale-workspace-realm');
    const key=JSON.stringify([realmId,workspace,tab,id,kind]);let item=this.workspaceEditors.get(key);
    if(!item){
      if(this.workspaceEditors.size>=64)for(const [oldKey,old] of this.workspaceEditors){
        const result=old.owner.result;
        if(!old.listeners.size&&!old.owner.busy&&!old.owner.locked&&!old.owner.document?.dirty&&(!result||result.phase==='known'&&result.receipt?.state==='saved')){this.workspaceEditors.delete(oldKey);void old.owner.dispose();if(this.workspaceEditors.size<64)break;}
      }
      if(this.workspaceEditors.size>=64)throw new Error('file_busy');
      const listeners=new Set<()=>void>();
      let created:WorkspaceEditorOwner;
      let owner:FileOperations;
      const composition=this, client=this.client;
      const active=()=>composition.workspaceRealmActive && realmId===realmKey(composition.activeWorkspaceRealm);
      const transport:FileWriteTransport={
        get phase(){return active()?client.phase:'offline';},
        get filesGeneration(){return client.filesGeneration;},
        fileSave(document,text){if(!active())throw new OperationError('stale_connection');return client.fileSave(document,text);},
        fileStatus(document,cancelled){if(!active())throw new OperationError('stale_connection');return client.fileStatus(document,cancelled);},
        fileRead(scope,path,cancelled){if(!active())throw new OperationError('stale_connection');return client.fileRead(scope,path,cancelled);},
      };
      owner=new FileOperations(transport,()=>{
        for(const notify of [...listeners])notify();
        const tracked=created.tracking,result=owner.result;
        if(tracked && result && result.document_id===tracked.document && result.phase==='known' && result.receipt?.state==='saved'){
          const current=tracked.drafts[tracked.key],expected=tracked.captured;
          if(current && current.text===expected.text && current.loaded===expected.loaded && current.version===expected.version)delete tracked.drafts[tracked.key];
          created.tracking=null;
        }
      },realm.kind!=='local');
      created={realm:realmId,owner,listeners,workspace,tab,id,identity:this.workspaceIdentity(this.state,workspace,tab,id),lastIdentity:this.workspaceIdentity(this.state,workspace,tab,id),generation:1,tracking:null};item=created;this.workspaceEditors.set(key,item);
    }
    item.listeners.add(listener);const owned=item;
    return {owner:owned.owner,generation:()=>owned.generation,trackDraft:(drafts,key,document,captured)=>{owned.tracking={drafts,key,document,captured:{...captured}};},release:()=>owned.listeners.delete(listener)};
  }
  resetWorkspaceEditors():void {this.workspaceEpoch.value++;for(const item of this.workspaceEditors.values())void item.owner.dispose();this.workspaceEditors.clear();this.workspaceRealmActive=false;}
  readonly apps:NativeApps;
  private appListeners=new Set<()=>void>();
  onAppsChanged(listener:()=>void):()=>void {this.appListeners.add(listener);return ()=>this.appListeners.delete(listener);}
  readonly faceClient: DisplayClient;
  private faceListeners = new Set<() => void>();
  onFacesChanged(listener:()=>void):()=>void { this.faceListeners.add(listener);return ()=>this.faceListeners.delete(listener); }
  readonly port: ReturnType<typeof nativeConnection>;
  readonly notificationZoom = shallowRef<NotificationZoom | null>(null);
  private state: Document | null = null;
  private organization: { document: Document; value: OrganizationItems } | null = null;
  private frames = new Map<string, Snapshot>();
  private displayRows = new Map<string, DisplayRow>();
  private subagents = new Map<string, { instance:string; snapshot:SubagentSnapshot | CodexChildren }>();
  private displayDeadlines = new Map<string, number>();
  private displayReceipts = new Map<string, {run:string; agent:string; observed:number; deadline:number}>();
  private displayDemand: string[] = [];
  private displayGeneration = 0;
  private displayWatchId: string | null = null;
  private displayWatchTargetsKey = '';
  private displayWatchBusy = false;
  private displayExpiry: ReturnType<typeof setTimeout> | undefined;
  private reports = new Map<string, ConversationSource & { run_id: string; workspace_id: string }>();
  private readonly reportedMetadata = new Map<string, Record<string, string>>();
  private reportDemand = new Map<string, string>();
  private reportInFlight = 0;
  private reportWatches = new Map<string, { pane: string; run: string; workspace: string; connection: string; id: string; started: boolean }>();
  private reportListeners = new Set<(pane: string) => void>();
  private sourceListeners = new Set<(id: string) => void>();
  private questionListeners = new Set<() => void>();
  private notificationListeners = new Set<(packet: NotificationPacket) => void>();
  private paneStatusListeners = new Set<(pane: string, status: PaneStatus | null) => void>();
  private bridge: NativeTerminalBridge | null = null;
  private embeddedPalette: HostPalette | null = null;
  private embeddedRenderers = new Set<EmbeddedNativeRenderer>();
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
    revision: () => number = () => 0, local: () => boolean = () => true) {
    this.workspaceLocalCheck=local;
    this.client = new Client({
      inlineImages: true,
      phase: value => { try { this.phase(value); } catch (error) {
        console.error('Candidate phase update failed:', error instanceof Error ? error.message : String(error));
        throw error;
      } },
      state: value => { this.state = value; this.workspaceRevision.value++; this.observeWorkspaceEditors(value); for(const observer of this.workspaceObservers)observer(value); this.organization = null; try { this.publish(); this.loadOrganization(value); this.loadReportedMetadata(value); this.syncReportedPanes(); this.refreshAgentDisplay(); } catch (error) {
        console.error('Candidate snapshot projection failed:', error instanceof Error ? error.message : String(error));
        throw error;
      } },
      status: pane => { const status=this.client.statuses.get(pane), row=this.displayRows.get(pane); for (const listener of this.paneStatusListeners) listener(pane, status ?? null); if(row && status && (status.status!=='running' || status.run_id!==row.run_id)){this.displayRows.delete(pane);this.displayDeadlines.delete(pane);} this.publishPane(pane); this.syncReportedPanes(); this.refreshAgentDisplay(); },
      render: (snapshot, current) => this.paintTerminal(snapshot, current),
      notice: code => {
        this.noticeListener?.(code);
        if (code === 'origin_or_host_rejected') {
          this.store.onOriginRejectSuspected(true);
        }
      },
      questionsChanged: () => { for (const listener of this.questionListeners) listener(); },
      displays: packet => this.faceClient.receive(packet),
      displayReset: () => this.faceClient?.reset(),
      notifications: packet => { for (const listener of this.notificationListeners) listener(packet); },
      agentDisplayChanged: (id, rows) => { if (id === this.displayWatchId) this.applyAgentDisplay(rows); },
      graphLimit: (connection,notice) => this.graphLimit?.(connection,notice),
      webPreferencesChanged: () => this.preferencesChanged?.(),
      summarySettingsChanged: snapshot => this.summarySettingsChanged?.(snapshot),
      summarySourceChanged: id => { const watch = [...this.reportWatches.values()].find(w => w.id === id); if (watch) { this.retireReport(watch.pane); this.syncReportedPanes(); } for (const listener of this.sourceListeners) listener(id); },
      customCommandsChanged: catalog => { this.port.setCustomCatalog(catalog); this.customChanged?.(catalog); },
      customPopupClosed: (launch,exit) => this.popupClosed?.(launch,exit),
    });
    this.faceClient = new DisplayClient(this.client,()=>{for(const listener of this.faceListeners)listener();});
    this.apps=new NativeApps(this.client,local,()=>{for(const listener of this.appListeners)listener();});
    this.client.enableGraphLimitNotices();
    const movement = new NativePaneMovement(this.client, selection, revision);
    this.port = nativeConnection(this.client, { active, local,
      terminalVisible:()=>{const selected=selection(),tab=this.state?.snapshot.workspaces.find(w=>w.id===selected.workspaceId)?.tabs.find(t=>t.id===selected.tabId);return tab?.app_perspective!=='app';}, frame: pane => this.frames.get(pane), movement,
      organization: () => this.organization?.document === this.state ? this.organization.value : null,
      snapshot: () => this.state ? projectSession(this.state, { ...this.facts, organization: this.organization?.document === this.state ? this.organization.value : null, statuses: this.client.statuses, frames: this.frames, reports: this.reports, agentDisplay: this.displayRows, subagents: this.subagents, reportedMetadata: this.reportedMetadata }) : null,
      onReady: () => { for (const pane of this.frames.keys()) this.publishPane(pane); this.viewSettled?.(); },
      onFitChanged: () => this.firstPaint?.(),
      captureDisplaySeen: pane => this.captureDisplaySeen(pane),
      onGraphEvent: event => this.graphEvent?.(event), onGraphGap: () => this.graphGap?.(), onGraphCatalog:value=>this.graphCatalog?.(value),
      onNotificationTest: message => this.store.applyEvent({ event: 'notification.test', data: { message } }),
      onFitSuppressed: async suppressed => { this.fitSuppressed = suppressed; await this.queueTheme(); },
      awaitTheme: () => this.awaitTheme(), beforeLogin:()=>this.beforeRootLogin() });
    const management = new NativeManagement(this.client, selection, revision, this.apps);
    const removal = new NativeWorktreeRemoval(this.client, selection, revision);
    this.port.prepareWorktreeRemove = (workspaceId,path) => removal.prepare(workspaceId,path);
    this.port.commitWorktreeRemove = (preparation,force) => removal.commit(preparation,force);
    this.port.prepareClose = (kind, id) => management.prepare(kind, id);
    this.port.commitClose = (preparation, linked) => management.commit(preparation, linked);
    this.port.prepareMovement = intent => movement.prepare(intent);
    this.port.commitMovement = preparation => movement.commit(preparation);
    this.port.cancelMovement = preparation => movement.cancel(preparation);
  }

  workspaceProtection():WorkspaceProtection {
    const operations:PendingOperation[]=[];
    let draft=false,canSwitch=true;
    for(const item of this.workspaceEditors.values()) {
      if(item.realm!==realmKey(this.activeWorkspaceRealm))continue;
      const owner=item.owner, result=owner.result;
      draft ||= !!owner.document?.dirty;
      canSwitch &&= !owner.busy;
      if(result && (result.phase==='sent'||result.phase==='unknown'||result.phase==='known'&&result.receipt&&(!fileTerminal(result.receipt.state)||result.receipt.state==='unknown')))operations.push({kind:'file',id:result.document_id});
    }
    for(const value of this.apps.operations.views)
      if(value.sending||value.uncertain||value.attempted&&value.record&&!appOperationSettled(value.record))operations.push({kind:'app',id:value.id});
    for(const value of this.faceClient.operations.views)if(value.needsTracking)operations.push({kind:'display',id:value.id});
    return {canSwitch,draft,operations};
  }

  /** Cross-realm retirement, including the already-offline path. */
  retireMachineTarget():object {
    this.retireWorkspaceRealm();
    const token=this.client.retireTarget();
    this.state=null;this.organization=null;this.appliedConnection=null;
    this.frames.clear();this.subagents.clear();this.reports.clear();this.reportedMetadata.clear();this.reportWatches.clear();
    this.displayRows.clear();this.displayDeadlines.clear();this.displayReceipts.clear();
    this.displayWatchId=null;this.displayWatchTargetsKey='';this.displayGeneration++;clearTimeout(this.displayExpiry);this.bridge?.reset();
    this.facts={host:null,serverVersion:null,scrollbackLines:null};this.apps.close();
    return token;
  }

  /** The display attachment supplies current/visibility; the document supplies both workspace anchors. */
  embeddedTerminalPort(metadata: DisplayMetadata, pane: string, current:()=>boolean,
    focused:(textarea:HTMLTextAreaElement)=>boolean, register:(textarea:HTMLTextAreaElement,valid:()=>boolean)=>()=>void,
    failed:()=>void): EmbeddedTerminalPort {
    return {open:async (terminal,element,textarea,warning,signal)=>{
      let live=true, run:string|null=null, stopState=()=>{}, stopFocus=()=>{}, stopStatus=()=>{};
      let lease:Awaited<ReturnType<Client['observeEmbeddedTerminal']>>|undefined, grid:EmbeddedGridLease|undefined;
      const scope=()=>{
        if(!live||!current()||metadata.format!=='script-html'||metadata.owner.scope==='pane')return false;
        const doc=this.state;if(!doc)return false;
        const source=doc.snapshot.workspaces.find(w=>w.tabs.some(t=>t.panes.some(p=>p.id===metadata.pane_id)));
        return !!source && source.tabs.some(t=>t.panes.some(p=>p.id===pane&&p.content.kind==='terminal'));
      };
      const valid=()=>scope()&&(!run || (()=>{const status=this.client.statuses.get(pane);return !!status&&status.status==='running'&&status.run_id===run;})());
      const renderer=new EmbeddedNativeRenderer(terminal,element);this.embeddedRenderers.add(renderer);if(this.embeddedPalette)renderer.setPalette(this.embeddedPalette);
      const release=()=>{if(!live)return;live=false;signal.removeEventListener('abort',release);stopState();stopStatus();stopFocus();grid?.close();lease?.release();this.embeddedRenderers.delete(renderer);renderer.dispose();};
      const invalidate=()=>{if(!valid()){release();failed();}};
      signal.addEventListener('abort',release,{once:true});
      try {
        if(signal.aborted||!scope())throw new Error('stale display');
        const status=await this.client.observeArrangementPaneStatus(pane,scope);
        if(!scope()||status.status!=='running'||!status.run_id)throw new Error('pane unavailable');
        // Until subscription publishes its verified status, scope alone gates creation.
        const selected=status.run_id;
        lease=await this.client.observeEmbeddedTerminal(pane,selected,scope,(snapshot,guard)=>renderer.paint(snapshot,guard),()=>{release();failed();});
        run=selected;
        if(!valid())throw new Error('stale pane');

        stopFocus=register(textarea,valid);
        stopState=this.observeWorkspace(invalidate);
        const listener=(changed:string)=>{if(changed===pane)invalidate();};
        this.paneStatusListeners.add(listener);stopStatus=()=>this.paneStatusListeners.delete(listener);
        return {input:bytes=>{try{lease?.input(bytes,()=>valid()&&document.hasFocus()&&document.activeElement===textarea&&focused(textarea));}catch(error){this.client.report(error);}},
          resize:size=>{if(!valid()){invalidate();return;} if(size){const snapshot=renderer.latestSnapshot();const target=snapshot&&resizeForFrame({cols:size.cols,rows:size.rows,pixelWidth:size.pixel_width,pixelHeight:size.pixel_height},snapshot);if(!target)return;grid ??= new EmbeddedGridLease(this.client,pane,selected,valid,warning);grid.resize({cols:target[0],rows:target[1],pixel_width:target[2],pixel_height:target[3]});}else {grid?.close();grid=undefined;}},release};
      } catch(error){release();if(!signal.aborted)failed();throw error;}
    }};
  }

  bindRegistry(registry: TerminalRegistry, scrollback?: (limit: number) => number): void { this.bridge = new NativeTerminalBridge(registry, scrollback, (pane,run) => {
    const epoch=this.client.appGeneration,connection=this.client.connectionId;
    return () => !!connection && this.client.appGeneration===epoch && this.client.connectionId===connection && this.client.canResize(pane,run);
  }); }
  async paintTerminal(snapshot: Snapshot, current: () => boolean): Promise<boolean> {
    const pane = snapshot.header.pane_id, run = snapshot.header.run_id;
    const firstForEntry = !this.client.canResize(pane, run);
    const painted = await this.bridge?.render(snapshot, current) ?? false;
    if (painted && current()) {
      this.frames.set(pane, snapshot); this.publishPane(pane);
      if (firstForEntry) {
        const connection = this.client.connectionId;
        queueMicrotask(() => { if (connection && connection === this.client.connectionId && this.client.canResize(pane, run)) this.firstPaint?.(); });
      }
    }
    return painted;
  }
  hideTerminal(pane:string):void { this.bridge?.hide(pane); }
  painted(pane: string): Snapshot | null { return this.bridge?.painted(pane) ?? null; }
  onOpened(listener: () => void): void { this.opened.add(listener); }
  onClosed(listener: () => void): void { this.closed.add(listener); }
  onQuestionsChanged(listener: () => void): void { this.questionListeners.add(listener); }
  onNotificationPacket(listener: (packet: NotificationPacket) => void): void { this.notificationListeners.add(listener); }
  onPaneStatus(listener: (pane: string, status: PaneStatus | null) => void): void { this.paneStatusListeners.add(listener); }
  onFirstPaint(listener: () => void): void { this.firstPaint = listener; }
  onSummarySettingsChanged(listener: (snapshot: import('../src/agent-summary').SummarySettingsSnapshot) => void): void { this.summarySettingsChanged = listener; }
  onPreferencesChanged(listener: () => void): void { this.preferencesChanged = listener; }
  onCustomCommandsChanged(listener: (catalog: CommandCatalog) => void): void { this.customChanged = listener; }
  onCustomPopupClosed(listener: (launch: string, exit: number | null) => void): void { this.popupClosed = listener; }
  private graphCatalog:((value:import('../src/graph-remote-catalog').GraphRemoteCatalog|null)=>void)|undefined;
  onGraphCatalog(listener:(value:import('../src/graph-remote-catalog').GraphRemoteCatalog|null)=>void):void {this.graphCatalog=listener;}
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
    this.embeddedPalette=host;this.bridge?.setPalette(host);for(const renderer of this.embeddedRenderers)renderer.setPalette(host);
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
    const snapshot = projectSession(this.state, { ...this.facts, organization: this.organization?.document === this.state ? this.organization.value : null, statuses: this.client.statuses, frames: this.frames, reports: this.reports, agentDisplay: this.displayRows, subagents: this.subagents, reportedMetadata: this.reportedMetadata });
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
  private loadReportedMetadata(document: Document): void {
    const connection = this.client.connectionId;
    const current = () => !!connection && this.client.connectionId === connection && this.state === document;
    if (!current()) return;
    void this.client.apiJson('GET', '/api/v1/view-model').then(raw => {
      if (!current() || !raw || typeof raw !== 'object') return;
      const items = (raw as { tokens?: unknown; items?: unknown }).tokens ?? (raw as { items?: unknown }).items;
      if (!items || typeof items !== 'object' || Array.isArray(items)) return;
      const next = new Map<string, Record<string, string>>();
      for (const [id, obj] of Object.entries(items as Record<string, unknown>)) {
        if (!obj || typeof obj !== 'object' || Array.isArray(obj)) continue;
        const tokens: Record<string, string> = {};
        for (const [k, v] of Object.entries(obj as Record<string, unknown>)) {
          if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') {
            tokens[k] = String(v);
          }
        }
        if (Object.keys(tokens).length > 0) next.set(id, tokens);
      }
      let changed = next.size !== this.reportedMetadata.size;
      if (!changed) {
        for (const [k, v] of next) {
          if (JSON.stringify(this.reportedMetadata.get(k)) !== JSON.stringify(v)) { changed = true; break; }
        }
      }
      if (!changed) return;
      this.reportedMetadata.clear();
      for (const [k, v] of next) this.reportedMetadata.set(k, v);
      this.publish();
    }).catch(() => { /* Retry on next state update. */ });
  }
  setAgentDisplayDemand(panes: readonly string[]): void {
    const unique=[...new Set(panes)].slice(0,64);
    if(unique.length===this.displayDemand.length&&unique.every((id,i)=>id===this.displayDemand[i]))return;
    this.displayDemand=unique;
    for(const pane of this.displayReceipts.keys())if(!unique.includes(pane))this.displayReceipts.delete(pane);
    this.refreshAgentDisplay();
  }
  private agentRun(pane: string): string | null {
    const workspace=this.state?.snapshot.workspaces.find(w=>w.tabs.some(t=>t.panes.some(p=>p.id===pane)))?.id;
    return currentAgentRun(this.client.statuses.get(pane),this.displayRows.get(pane),workspace,pane);
  }
  captureDisplaySeen(pane: string): (() => Promise<void>) | undefined {
    const row=this.displayRows.get(pane), connection=this.client.connectionId;
    const workspace=this.state?.snapshot.workspaces.find(w=>w.tabs.some(t=>t.panes.some(p=>p.id===pane)))?.id;
    if(!row||row.status!=='observed'||!connection||row.workspace_id!==workspace||this.agentRun(pane)!==row.run_id||this.displayDeadlines.get(pane)===undefined||performance.now()>=this.displayDeadlines.get(pane)!)return;
    const target={workspace_id:row.workspace_id,pane_id:row.pane_id,run_id:row.run_id}, instance=row.agent.id, sequence=row.agent.completion_seq;
    return async()=>{const current=()=>this.client.connectionId===connection&&this.client.state?.snapshot.focus?.pane_id===pane; if(!current())return; await this.client.seenAgentDisplay(target,instance,sequence,current);};
  }
  private applyAgentDisplay(rows: DisplayRow[]): void {
    const old=this.displayRows, oldDeadlines=this.displayDeadlines;
    this.displayRows=new Map(); this.displayDeadlines=new Map();
    const now=performance.now(), wall=Date.now();
    for(const row of rows) {
      if(row.status==='observed') {
        const earlier=this.displayReceipts.get(row.pane_id);
        const same=earlier?.run===row.run_id && earlier.agent===row.agent.id && earlier.observed===row.observed_at_ms;
        const deadline=displayReceiptDeadline(row.expires_at_ms,wall,now,same ? earlier.deadline : undefined);
        this.displayReceipts.set(row.pane_id,{run:row.run_id,agent:row.agent.id,observed:row.observed_at_ms,deadline});
        if(deadline<=now)continue;
        this.displayDeadlines.set(row.pane_id,deadline);
      } else if(row.status==='unknown') {
        const prev=old.get(row.pane_id), prevDeadline=oldDeadlines.get(row.pane_id);
        if(prev?.status==='observed' && prev.workspace_id===row.workspace_id && prev.run_id===row.run_id && prevDeadline!==undefined && prevDeadline>now) {
          this.displayRows.set(row.pane_id,prev);
          this.displayDeadlines.set(row.pane_id,prevDeadline);
          continue;
        }
      }
      this.displayRows.set(row.pane_id,row);
    }
    for(const pane of new Set([...old.keys(),...this.displayRows.keys()]))if(!sameDisplayFacts(old.get(pane),this.displayRows.get(pane)))this.publishPane(pane);
    this.scheduleDisplayExpiry();
    this.syncReportedPanes();
  }
  private scheduleDisplayExpiry(): void {
    clearTimeout(this.displayExpiry);
    if (typeof document !== 'undefined' && document.hidden) return;
    const deadlines=[...this.displayDeadlines.values()];
    if (!deadlines.length) return;
    const wait=Math.max(0,Math.min(...deadlines)-performance.now());
    this.displayExpiry=setTimeout(()=>{
      if (typeof document !== 'undefined' && document.hidden) return;
      const now=performance.now();
      for(const [pane,deadline] of this.displayDeadlines)if(now>=deadline){this.displayDeadlines.delete(pane);this.displayRows.delete(pane);this.publishPane(pane);}
      this.syncReportedPanes(); this.scheduleDisplayExpiry();
    },wait);
  }
  refreshAgentDisplay(): void {
    this.displayGeneration++;
    if (typeof document !== 'undefined' && !document.hidden) this.scheduleDisplayExpiry();
    if(this.displayWatchBusy)return;
    const run=async()=>{
      this.displayWatchBusy=true;
      try { for (;;) {
        const generation=this.displayGeneration, connection=this.client.connectionId, state=this.state;
        if(!connection||!state)break;
        const current=()=>this.client.connectionId===connection&&this.state===state&&this.displayGeneration===generation;
        const ids=this.displayDemand;
        const targets:DisplayTarget[]=[];
        for(const pane of ids) {
          if(!current())break;
          const workspace=state.snapshot.workspaces.find(w=>w.tabs.some(t=>t.panes.some(p=>p.id===pane&&p.content.kind==='terminal')));
          if(!workspace)continue;
          try {
            const known=this.client.statuses.get(pane), prev=this.displayRows.get(pane);
            if(known?.status==='running'&&known.run_id) {
              targets.push({workspace_id:workspace.id,pane_id:pane,run_id:known.run_id});
            } else if(!known && prev && prev.workspace_id===workspace.id) {
              targets.push({workspace_id:workspace.id,pane_id:pane,run_id:prev.run_id});
            } else {
              const status=await this.client.observeArrangementPaneStatus(pane,current);
              if(status.status==='running'&&status.run_id)targets.push({workspace_id:workspace.id,pane_id:pane,run_id:status.run_id});
            }
          }catch {
            const prev=this.displayRows.get(pane);
            if(prev && prev.workspace_id===workspace.id) targets.push({workspace_id:workspace.id,pane_id:pane,run_id:prev.run_id});
          }
        }
        if(!current())continue;
        const targetsKey=targets.map(t=>`${t.workspace_id}:${t.pane_id}:${t.run_id}`).sort().join(',');
        if(this.displayWatchId && targetsKey===this.displayWatchTargetsKey){if(current())break; continue;}
        const id=crypto.randomUUID();this.displayWatchId=id;this.displayWatchTargetsKey=targetsKey;
        const watchAlive=()=>this.client.connectionId===connection&&this.displayWatchId===id;
        const retained=[...this.displayRows.values()].filter(row=>targets.some(target=>target.pane_id===row.pane_id&&target.run_id===row.run_id&&target.workspace_id===row.workspace_id));
        this.applyAgentDisplay(retained);
        try { const rows=await this.client.watchAgentDisplay(id,targets,watchAlive);if(watchAlive())this.applyAgentDisplay(rows); }catch { if(watchAlive())this.displayWatchTargetsKey=''; }
        if(current())break;
      }} finally {this.displayWatchBusy=false;}
    };void run();
  }
  onReportedSessionChanged(listener: (pane: string) => void): () => void { this.reportListeners.add(listener); return () => this.reportListeners.delete(listener); }
  onConversationSourceChanged(listener: (id: string) => void): () => void { this.sourceListeners.add(listener); return () => this.sourceListeners.delete(listener); }
  conversationTarget(pane: string): { pane: { workspace_id: string; pane_id: string; run_id: string }; source: ConversationSource; current: () => boolean } | null {
    const report = this.reports.get(pane), connection = this.client.connectionId;
    const workspace = this.state?.snapshot.workspaces.find(w => w.tabs.some(t => t.panes.some(p => p.id === pane)));
    const currentRun = () => this.agentRun(pane);
    if (!report || !connection || !workspace || report.workspace_id !== workspace.id || currentRun() !== report.run_id) return null;
    const current = () => this.client.connectionId === connection && this.reports.get(pane) === report && currentRun() === report.run_id;
    return { pane: { workspace_id: workspace.id, pane_id: pane, run_id: report.run_id }, source: { kind: report.kind, session_id: report.session_id }, current };
  }
  subagentTarget(pane: string): { pane: import('../src/agent-display').DisplayTarget; instance: string; source: import('../src/agent-conversation').ConversationSource; current: () => boolean } | null {
    const target = this.conversationTarget(pane), row = this.displayRows.get(pane);
    if (!target || !['claude','codex','agy','muse','copilot','grok','cursor'].includes(target.source.kind) || !row || row.status !== 'observed' || row.agent.kind !== target.source.kind ||
        row.workspace_id !== target.pane.workspace_id || row.run_id !== target.pane.run_id) return null;
    const instance = row.agent.id;
    const current = () => { const now = this.displayRows.get(pane); return target.current() && now?.status === 'observed' && now.agent.id === instance && now.workspace_id === target.pane.workspace_id && now.run_id === target.pane.run_id && (this.displayDeadlines.get(pane) ?? 0) > performance.now(); };
    return current() ? { pane: target.pane, instance, source: target.source, current } : null;
  }
  parentPromptTarget(pane:string, revision:string, historical?:import('../src/session-tools').ReportRef): {pane:import('../src/agent-display').DisplayTarget;agent:string;source:import('../src/session-tools').ReportRef;current:()=>boolean}|null {
    const owner=this.subagentTarget(pane), selected=this.subagents.get(pane);
    if(!owner || !['claude','codex'].includes(owner.source.kind) || !selected || selected.instance!==owner.instance)return null;
    const snapshot=selected.snapshot;
    const source='provider' in snapshot ? snapshot.source : snapshot.report_revision ? {...owner.source,report_revision:snapshot.report_revision} : null;
    if(!source || source.report_revision!==revision || historical && !sameSource(source,historical))return null;
    const current=()=>{const now=this.subagents.get(pane);if(!owner.current()||!now||now.instance!==owner.instance)return false;
      const value=now.snapshot, actual='provider' in value?value.source:value.report_revision?{...owner.source,report_revision:value.report_revision}:null;
      return !!actual&&sameSource(actual,source);};
    return current()?{pane:owner.pane,agent:owner.instance,source,current}:null;
  }
  private childSelectionTarget(purpose:'transcript'|'usage',pane:string,agent:string,revision:string,history?:import('../src/session-tools').ReportRef): {pane:import('../src/agent-display').DisplayTarget;before:()=>boolean;current:()=>boolean}|null {
    const owner=this.subagentTarget(pane), selected=this.subagents.get(pane);
    if(!owner || !selected || selected.instance!==owner.instance)return null;
    if(history) {
      const fixed=this.codexHistoryTarget(pane);
      if(!fixed || !sameSource(fixed.source,history) || history.report_revision!==revision || purpose==='usage' && owner.source.kind==='copilot')return null;
      return {pane:fixed.pane,before:fixed.current,current:fixed.current};
    }
    const eligible=(value:SubagentSnapshot | CodexChildren)=>{
      const sourceRevision='provider' in value ? value.source?.report_revision : value.report_revision;
      const row=value.agents.find(row=>row.agent_id===agent);
      if(sourceRevision!==revision||!row)return false;
      if('provider' in value && value.provider!=='codex') {
        if(owner.source.kind!==value.provider || value.provider==='cursor' || (value.provider==='grok' && purpose==='transcript'))return false;
        const child=value.agents.find(item=>item.agent_id===agent);
        return purpose==='transcript' ? child?.transcript_available===true : child?.usage_available===true;
      }
      if(owner.source.kind==='codex' && !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(agent))return false;
      return true;
    };
    if(!eligible(selected.snapshot))return null;
    const before=()=>{const now=this.subagents.get(pane);return !!now&&owner.current()&&now.instance===owner.instance&&eligible(now.snapshot);};
    return {pane:owner.pane,before,current:owner.current};
  }
  childTranscriptTarget(pane:string,agent:string,revision:string,history?:import('../src/session-tools').ReportRef) {
    return this.childSelectionTarget('transcript',pane,agent,revision,history);
  }
  childUsageTarget(pane:string,agent:string,revision:string,startedAt:number|undefined,history?:import('../src/session-tools').ReportRef,birthWitness?:string): {pane:import('../src/agent-display').DisplayTarget;before:()=>boolean;current:()=>boolean}|null {
    const owner=this.childSelectionTarget('usage',pane,agent,revision,history);if(!owner)return null;
    if(history)return owner;
    const entry=()=>this.subagents.get(pane)?.snapshot.agents.find(row=>row.agent_id===agent);
    const grok=this.subagentTarget(pane)?.source.kind==='grok';
    const matchesBirth=()=>{const row=entry();return !!row && row.started_at_ms===startedAt && (!grok || ('birth_witness' in row && row.birth_witness===birthWitness));};
    if(startedAt===undefined || (grok && !birthWitness) || !matchesBirth())return null;
    const current=()=>owner.current()&&(entry()===undefined||matchesBirth());
    return {pane:owner.pane,current,before:()=>current()&&owner.before()&&matchesBirth()};
  }
  codexHistoryTarget(pane: string): { pane: import('../src/agent-display').DisplayTarget; source: import('../src/session-tools').ReportRef; current: () => boolean } | null {
    const owner=this.subagentTarget(pane), value=this.subagents.get(pane);
    if(!owner || !['codex','agy','muse','copilot','grok','cursor'].includes(owner.source.kind) || !value || value.instance!==owner.instance || !('provider' in value.snapshot) || !value.snapshot.source || value.snapshot.provider!=='codex' && value.snapshot.history_available!==true)return null;
    const source=value.snapshot.source;
    const current=()=>{const now=this.subagents.get(pane);return owner.current() && !!now && now.instance===owner.instance && 'provider' in now.snapshot && !!now.snapshot.source && (now.snapshot.provider==='codex'||now.snapshot.history_available===true) && sameSource(now.snapshot.source,source);};
    return current()?{pane:owner.pane,source,current}:null;
  }
  replaceSubagents(pane: string, instance: string | null, snapshot: SubagentSnapshot | CodexChildren | null): void {
    const previous = this.subagents.get(pane);
    if (!instance || !snapshot) { if (previous) { this.subagents.delete(pane); this.publishPane(pane); } return; }
    if (previous?.instance === instance && JSON.stringify(previous.snapshot) === JSON.stringify(snapshot)) return;
    this.subagents.set(pane, { instance, snapshot }); this.publishPane(pane);
  }
  private pumpReports(): void {
    if (this.reportInFlight) return;
    const watch = [...this.reportWatches.values()].find(candidate => !candidate.started);
    if (!watch) return;
    const workspace = this.state?.snapshot.workspaces.find(w => w.tabs.some(t => t.panes.some(p => p.id === watch.pane && p.content.kind === 'terminal')));
    if (!workspace) { this.retireReport(watch.pane); this.pumpReports(); return; }
    watch.started = true;
    this.reportInFlight++;
    const current = () => this.reportWatches.get(watch.pane) === watch && this.client.connectionId === watch.connection && this.agentRun(watch.pane) === watch.run && this.state?.snapshot.workspaces.some(w=>w.id===watch.workspace&&w.tabs.some(t=>t.panes.some(p=>p.id===watch.pane))) === true;
    const target = { workspace_id:workspace.id, pane_id:watch.pane, run_id:watch.run };
    void (async () => {
      try {
        const report = await this.client.watchSummarySource(target, watch.id, current);
        if (!current()) return;
        if (report) this.reports.set(watch.pane, { ...report, run_id:watch.run, workspace_id:watch.workspace }); else this.reports.delete(watch.pane);
        this.publishPane(watch.pane); for(const listener of this.reportListeners)listener(watch.pane);
      } catch { if (current()) this.retireReport(watch.pane); }
    })().finally(() => { this.reportInFlight--; this.pumpReports(); });
  }
  private retireReport(pane: string): void {
    const old = this.reportWatches.get(pane);
    this.reportWatches.delete(pane); const hadReport=this.reports.delete(pane); this.publishPane(pane);
    if(hadReport)for(const listener of this.reportListeners)listener(pane);
    if (old?.started && this.client.connectionId === old.connection)
      void this.client.unwatchSummarySource(old.id, () => this.client.connectionId === old.connection).catch(() => {});
  }
  setConversationDemand(owner: string, pane: string | null): void {
    if (pane) this.reportDemand.set(owner, pane); else this.reportDemand.delete(owner);
    this.syncReportedPanes();
  }
  syncReportedPanes(): void {
    const connection = this.client.connectionId, selected = this.selection();
    const workspace = this.state?.snapshot.workspaces.find(w => w.id === selected.workspaceId);
    const tab = workspace?.tabs.find(t => t.id === selected.tabId);
    const visible = new Set(tab?.panes.filter(p => p.content.kind === 'terminal').map(p => p.id) ?? []);
    for (const pane of this.reportDemand.values()) visible.add(pane);
    for (const [pane, watch] of this.reportWatches) {
      const run = this.agentRun(pane);
      if (!visible.has(pane) || watch.connection !== connection || run !== watch.run || !this.state?.snapshot.workspaces.some(w=>w.id===watch.workspace&&w.tabs.some(t=>t.panes.some(p=>p.id===pane)))) this.retireReport(pane);
    }
    if (!connection || !this.state) return;
    for (const pane of visible) {
      const ownerWorkspace = this.state.snapshot.workspaces.find(w => w.tabs.some(t => t.panes.some(p => p.id === pane && p.content.kind === 'terminal')));
      if (!ownerWorkspace) continue;
      const run=this.agentRun(pane);
      if (!run || this.reportWatches.has(pane)) continue;
      const watch = { pane, run, workspace:ownerWorkspace.id, connection, id:crypto.randomUUID(), started:false };
      this.reportWatches.set(pane, watch);

    }
    this.pumpReports();
  }
  private publishPane(id: string): void {
    if (!this.client.connectionId || !this.state || this.appliedConnection !== this.client.connectionId) return;
    const pane = projectSession(this.state, { ...this.facts, statuses: this.client.statuses, frames: this.frames, reports: this.reports, agentDisplay: this.displayRows, subagents: this.subagents, reportedMetadata: this.reportedMetadata }).panes.find(value => value.id === id);
    if (pane) this.store.updatePane(pane);
  }
  private phase(phase: Phase): void {
    if (phase === 'ready' && !this.wasReady) this.workspaceEpoch.value++;
    if (phase !== 'ready' && this.wasReady) {
      this.workspaceEpoch.value++;
      this.wasReady = false; this.frames.clear(); this.subagents.clear(); this.reports.clear(); this.reportedMetadata.clear(); this.reportWatches.clear(); this.displayRows.clear(); this.displayDeadlines.clear(); this.displayReceipts.clear(); this.displayWatchId=null; this.displayWatchTargetsKey=''; this.displayGeneration++; clearTimeout(this.displayExpiry); this.bridge?.reset();
      this.observeWorkspaceEditors(null);for(const observer of this.workspaceObservers)observer(null);
      this.apps.close();this.state = null; this.organization = null; this.appliedConnection = null;
      this.facts = { host: null, serverVersion: null, scrollbackLines: null };
      for (const listener of this.closed) listener();
    }
    if (phase === 'auth_required') {
      if(this.workspaceLocal()){this.apps.reset();this.faceClient.operations.resetSession();this.store.onAuthRequired();}
      else {this.store.onConnectionState('reconnecting');this.remoteAuthExpired();return;}
    }
    this.store.onConnectionState(phase === 'ready' ? 'open' : phase === 'connecting' ? 'connecting' :
      phase === 'reconnecting' ? 'reconnecting' : 'detached');
    if (phase === 'ready' && !this.wasReady) {
      this.wasReady = true; this.publish();
      const connection = this.client.connectionId;
      void this.queueTheme().catch(error => { if (connection && connection === this.client.connectionId) this.client.report(error); });
      if (this.state) { this.loadOrganization(this.state); this.loadReportedMetadata(this.state); }
      for (const listener of this.opened) {
        try { listener(); } catch (error) {
          console.error('Candidate connection listener failed:', error instanceof Error ? error.message : String(error));
          throw error;
        }
      }
      if (this.workspaceLocal()) void this.client.browserContext().then(context => { if (connection !== this.client.connectionId || !this.wasReady) return; this.updateContext({
        serverVersion: context.server_version,
        host: { os: context.host.os, hostname: context.host.hostname, windowsBuild: null },
        scrollbackLines: context.terminal.default_scrollback_lines,
      }); }).catch(error => this.client.report(error));
    }
  }
}
