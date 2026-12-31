import { projectStatus } from '../src/native-statusline';
import { parseRetryAfter, type ConnectionPort, type LoginResult } from '@sodashitsu/client-core';
import type { LayoutNode, MethodName, ParamsOf, ResultOf, SessionSnapshot } from '@sodashitsu/protocol';
import { Client, LoginHttpError, OperationError } from '../src/client';
import type { Snapshot } from '../src/protocol';
import type { WorkspaceEdit } from '../src/workspace';
import type { LaunchCwd, LaunchIntent, LaunchReply } from '../src/terminal-launch';
import type { OrganizationItem, OrganizationRequest } from '../src/workspace-organization';
import type { OrganizationItems } from '../src/organization-items';
import { resizeForFrame } from './native-resize';
import { EmbeddedGridLease } from './native-terminal-components';
import { neighborPaneId } from '@sodashitsu/client-core';
import type { NativePaneMovement } from './native-pane-movement';
import type { CommandCatalog } from '../src/custom-commands';
import type { Snapshot as NativeSnapshot } from '../src/protocol';
import { NativeSchedules } from './native-schedules';
import { NativeGraph } from './native-graph';
import { startNativeAgent } from './native-agent-start';
import type { ServerEvent } from '@sodashitsu/protocol';
import { AGENT_COMMANDS, agentStartLabel } from '@sodashitsu/protocol';

export interface NativeViewFacts {
  active(): string | null;
  terminalVisible?(): boolean;
  local?(): boolean;
  frame(pane: string): Snapshot | undefined;
  onReady?(): void;
  captureDisplaySeen?(pane: string): (() => Promise<void>) | undefined;
  onFitChanged?(): void;
  onFitSuppressed?(suppressed: boolean): Promise<void>;
  onGraphEvent?(event:ServerEvent):void;
  onGraphGap?():void;
  onGraphCatalog?(value:import('../src/graph-remote-catalog').GraphRemoteCatalog|null):void;
  onNotificationTest?(message: string): void;
  awaitTheme?(): Promise<void>;
  beforeLogin?(): Promise<void>;
  snapshot?(): SessionSnapshot | null;
  organization?(): OrganizationItems | null;
  movement?: NativePaneMovement;
}
function containsSplit(layout: LayoutNode, id: string): boolean {
  return layout.type === 'split' && (layout.id === id || containsSplit(layout.a, id) || containsSplit(layout.b, id));
}

/** Candidate adapter. Unconnected operations fail rather than reporting success. */
export function nativeConnection(client: Client, view?: NativeViewFacts): ConnectionPort & {
  attachCustomPopup(pane: string, run: string, current: () => boolean, render: (snapshot: NativeSnapshot, current: () => boolean) => Promise<boolean>): ReturnType<Client['attachCustomPopup']>;
  setCustomCatalog(catalog: CommandCatalog): void;
  openSchedules(changed: () => void): Promise<void>;
  closeSchedules(): void;
  setGraphView(enabled: boolean, panes: string[], active: string | null): Promise<void>;
  paintGraphPane(pane: string, current: () => boolean): Promise<string>;
  resizeGraphPane(pane: string, run: string, size: {cols:number;rows:number;pixelWidth:number;pixelHeight:number}, current: () => boolean): Promise<void>;
  retireRealm():void;
  startGraph():void;
  stopGraph():void;
  startGraphAgent(pane:string,kind:string,name:string,current:()=>boolean):Promise<void>;
} {
  let realm = 0;
  let starting: Promise<void> | null = null;
  let viewing: Promise<void> = Promise.resolve();
  let viewRevision = 0;
  let fitEnabled = true;
  let graphView = false;
  let graphPanes: string[] = [];
  let graphActive: string | null = null;
  let inputScope = 0;
  // One guard per input owner permits the existing Client FIFO to coalesce
  // adjacent keys. A guard that has failed can never become current again.
  let inputOwner: { pane: string; connection: string | null; scope: number; graph: boolean;
    generation: number; run: string | null | undefined; active: string | null; current: () => boolean } | null = null;
  let graphConnection: string | null = null;
  let baseView: ParamsOf<'client.view'> | null = null;
  const graphResizes = new Map<string, Promise<void>>();
  const graphGrids = new Map<string,{run:string;connection:string;current:()=>boolean;lease:EmbeddedGridLease}>();
  function clearGraphGrids(keep:ReadonlySet<string> = new Set()):void {
    for(const [pane,owner] of graphGrids)if(!keep.has(pane)||owner.connection!==client.connectionId){owner.lease.close();graphGrids.delete(pane);}
  }
  async function setGraphView(enabled: boolean, panes: string[], active: string | null): Promise<void> {
    const owner = realm, unique = [...new Set(panes)];
    if (unique.length > 3 || active !== null && !unique.includes(active)) throw new OperationError('invalid_input');
    if (graphConnection === client.connectionId && graphView === enabled && graphActive === active && unique.length === graphPanes.length && unique.every((id, i) => id === graphPanes[i])) return viewing;
    clearGraphGrids(enabled?new Set(unique):new Set());
    if (graphView !== enabled || graphActive !== active) inputScope++;
    graphConnection = client.connectionId; graphView = enabled; graphPanes = unique; graphActive = active;
    const revision = ++viewRevision;
    if (!enabled && baseView) { await request('client.view', baseView); return; }
    viewing = client.view(enabled ? unique : [], enabled ? active : null);
    await viewing;
    if (owner !== realm) throw new OperationError('stale_connection');
    if (revision !== viewRevision) await viewing;
  }
  async function paintGraphPane(pane: string, current: () => boolean): Promise<string> {
    const owner = realm;
    await viewing;
    if (owner !== realm || !graphView || !graphPanes.includes(pane) || !current()) throw new OperationError('stale_connection');
    const result = await client.paintGraphPane(pane, () => owner === realm && graphView && graphPanes.includes(pane) && current());
    if (owner !== realm) throw new OperationError('stale_connection');
    return result;
  }
  async function resizeGraphPane(pane: string, run: string, size: {cols:number;rows:number;pixelWidth:number;pixelHeight:number}, current: () => boolean): Promise<void> {
    if (!graphView || !graphPanes.includes(pane) || !current() || !client.canResize(pane,run)) return;
    const frame=view?.frame(pane), connection=client.connectionId;
    if(!connection || !frame || frame.header.run_id!==run)return;
    const target=resizeForFrame(size,frame);if(!target)return;
    let owner=graphGrids.get(pane);
    if(owner && (owner.run!==run || owner.connection!==connection)){owner.lease.close();graphGrids.delete(pane);owner=undefined;}
    if(!owner){
      const captured={run,connection,current,lease:null as unknown as EmbeddedGridLease};
      captured.lease=new EmbeddedGridLease(client,pane,run,
        ()=>graphGrids.get(pane)===captured && graphView && graphPanes.includes(pane) && client.connectionId===connection && captured.current() && client.canResize(pane,run),
        busy=>{if(busy)client.report(new OperationError('busy'));});
      owner=captured;graphGrids.set(pane,owner);
    } else owner.current=current;
    owner.lease.resize({cols:target[0],rows:target[1],pixel_width:target[2],pixel_height:target[3]});
  }

  let customCatalog: CommandCatalog | null = null;
  const schedules = new NativeSchedules(client);
  const graph = new NativeGraph(client,event=>view?.onGraphEvent?.(event),()=>view?.onGraphGap?.(),value=>view?.onGraphCatalog?.(value));
  const popupConnections = new Map<string, string>();
  const serialized = new Map<string, Promise<unknown>>();
  function serial<T>(key: string, operation: () => Promise<T>): Promise<T> {
    const connection = client.connectionId, owner = realm;
    if (!connection) return Promise.reject(new OperationError('stale_connection'));
    const scopedKey = `${connection}:${key}`;
    const run = () => {
      if (owner !== realm || client.connectionId !== connection) throw new OperationError('stale_connection');
      return operation();
    };
    const previous = serialized.get(scopedKey);
    const result = previous ? previous.then(run, error => {
      if (owner !== realm || client.connectionId !== connection) throw new OperationError('stale_connection');
      throw error;
    }) : run();
    serialized.set(scopedKey, result);
    void result.finally(() => { if (serialized.get(scopedKey) === result) serialized.delete(scopedKey); }).catch(() => {});
    return result;
  }
  async function edit(edit: WorkspaceEdit): Promise<void> {
    const connection = client.connectionId;
    if (!connection) throw new OperationError('stale_connection');
    await client.edit(edit);
    if (client.connectionId !== connection) throw new OperationError('outcome_unknown');
    // An accepted mutation must not be represented as a refreshed view until the
    // corresponding current-connection document has actually been read.
    try { await client.refreshState(() => client.connectionId === connection); }
    catch { throw new OperationError('committed_state_unavailable'); }
    if (client.connectionId !== connection) throw new OperationError('committed_state_unavailable');
  }
  async function organize(operation: OrganizationRequest): Promise<'changed' | 'unchanged'> {
    const connection = client.connectionId;
    const current = () => connection !== null && connection === client.connectionId;
    if (!current()) throw new OperationError('stale_connection');
    const result = await client.organize(operation, current);
    try { await client.refreshState(current); } catch { throw new OperationError('committed_state_unavailable'); }
    if (!current()) throw new OperationError('committed_state_unavailable');
    return result;
  }
  async function items(): Promise<OrganizationItems> {
    const document = client.state, connection = client.connectionId;
    if (!document || !connection) throw new OperationError('stale_connection');
    const current = () => client.connectionId === connection && client.state === document;
    const result = view?.organization?.() ?? await client.organizationItems(document, current);
    if (!current()) throw new OperationError('target_changed');
    return result;
  }
  function itemOf(item: ParamsOf<'item.move'>['item'], data: OrganizationItems): OrganizationItem {
    if (item.kind === 'ungrouped') return { kind: 'ungrouped' };
    if (item.kind === 'group') return { kind: 'group', group_id: item.groupId };
    const projected = data.items.find(entry => entry.member_ids.includes(item.workspaceId));
    if (!projected) throw new OperationError('target_changed');
    return { kind: 'workspace', workspace_id: projected.workspace_id };
  }
  async function launch(intent: LaunchIntent, newCwd: ParamsOf<'pane.split'>['newCwd'], explicitPath?: string): Promise<{ reply: LaunchReply; snapshot: SessionSnapshot }> {
    if (!view?.snapshot) throw new OperationError('unavailable');
    const connection = client.connectionId, initial = view.snapshot();
    if (!connection || !initial) throw new OperationError('stale_connection');
    const current = () => client.connectionId === connection;
    let cwd: LaunchCwd;
    if (explicitPath !== undefined) cwd = { policy: 'path', path: explicitPath };
    else if (newCwd?.policy === 'path') cwd = { policy: 'path', path: newCwd.path };
    else if (newCwd?.policy === 'home' || newCwd?.policy === 'current') cwd = { policy: newCwd.policy };
    else {
      let sourceId = intent.kind === 'split_pane' ? intent.pane_id : newCwd?.policy === 'follow' ? newCwd.sourcePaneId : undefined;
      if (sourceId && !initial.panes.some(p => p.id === sourceId)) {
        if (intent.kind === 'create_workspace') sourceId = undefined;
        else throw new OperationError('stale_connection');
      }
      if (sourceId && intent.kind === 'add_tab') {
        const sourcePane = initial.panes.find(p => p.id === sourceId);
        if (!initial.tabs.some(t => t.id === sourcePane?.tabId && t.workspaceId === intent.workspace_id)) throw new OperationError('stale_connection');
      }
      const status = sourceId ? await client.observeArrangementPaneStatus(sourceId, current) : null;
      if (!current()) throw new OperationError('stale_connection');
      cwd = { policy: 'follow', source: status ? { pane_id: status.pane_id, run_id: status.run_id, running: status.status === 'running' } : null };
    }
    const reply = await client.launch(intent, cwd);
    if (!current()) throw new OperationError('outcome_unknown');
    try { await client.refreshState(current); } catch { throw new OperationError('committed_state_unavailable'); }
    if (!current()) throw new OperationError('committed_state_unavailable');
    const snapshot = view.snapshot();
    const workspace = snapshot?.workspaces.find(w => w.id === reply.workspace_id);
    const tab = snapshot?.tabs.find(t => t.id === reply.tab_id && t.workspaceId === reply.workspace_id);
    const pane = snapshot?.panes.find(p => p.id === reply.pane_id && p.tabId === reply.tab_id);
    if (!snapshot || !workspace || !tab || !pane || !workspace.tabIds.includes(tab.id) ||
        intent.kind === 'split_pane' && (!reply.split_id || !containsSplit(tab.layout, reply.split_id) ||
          !snapshot.panes.some(p => p.id === intent.pane_id && p.tabId === tab.id)))
      throw new OperationError('committed_state_unavailable');
    return { reply, snapshot };
  }
  async function request<M extends MethodName>(method: M, params: ParamsOf<M>): Promise<ResultOf<M>> {
    if (method === 'assistant.settings.get') {
      return (await client.getAssistantSettings()) as ResultOf<M>;
    }
    if (method === 'assistant.settings.set') {
      const enabled = (params as ParamsOf<'assistant.settings.set'>).enabled;
      return (await client.setAssistantSettings(enabled)) as ResultOf<M>;
    }
    if (method === 'vscode.settings.get') {
      return (await client.getVscodeSettings()) as ResultOf<M>;
    }
    if (method === 'vscode.settings.set') {
      const p = params as { enabled: boolean; allowInput: boolean; allowFit: boolean };
      return (await client.setVscodeSettings(p)) as ResultOf<M>;
    }
    if (method === 'agent_integration.set_auto_resume') {
      const enabled = Boolean((params as { enabled?: unknown }).enabled);
      return (await client.setAutoResume(enabled)) as ResultOf<M>;
    }
    if (method === 'server.sessions') {
      return (await client.getServerSessions()) as ResultOf<M>;
    }
    if (method === 'server.stop') {
      return (await client.stopServer()) as ResultOf<M>;
    }
    if (
      method === 'desktop.endpoint.status' ||
      method === 'desktop.endpoint.initialize' ||
      method === 'desktop.endpoint.required' ||
      method === 'desktop.endpoint.trust' ||
      method === 'desktop.endpoint.revoke'
    ) {
      const action = method.slice('desktop.endpoint.'.length) as 'status' | 'initialize' | 'required' | 'trust' | 'revoke';
      return (await client.desktopEndpoint(action, params)) as ResultOf<M>;
    }
    if (method === 'desktop.native_helper.start' || method === 'desktop.native_helper.stop') {
      const action = method === 'desktop.native_helper.start' ? 'start' : 'stop';
      const viewerId = String((params as { viewerId?: unknown }).viewerId ?? '');
      return (await client.desktopNativeHelper(action, viewerId)) as ResultOf<M>;
    }
    if (method === 'machine.pairing_requests') {
      return (await client.getMachinePairingRequests()) as ResultOf<M>;
    }
    if (method === 'machine.reject_pairing') {
      const requestId = String((params as { requestId?: unknown; id?: unknown }).requestId ?? (params as { id?: unknown }).id ?? '');
      return (await client.rejectMachinePairingRequest(requestId)) as ResultOf<M>;
    }
    if (method === 'machine.list') {
      return (await client.listMachines()) as ResultOf<M>;
    }
    if (
      method === 'assistant.reminders' ||
      method === 'assistant.reminder_save' ||
      method === 'assistant.reminder_ack' ||
      method === 'assistant.reminder_remove'
    ) {
      const action = method === 'assistant.reminders'
        ? 'list'
        : method === 'assistant.reminder_save'
          ? 'save'
          : method === 'assistant.reminder_ack'
            ? 'ack'
            : 'remove';
      let body: unknown = params;
      if (action === 'save' && params && typeof params === 'object') {
        const p = params as Record<string, unknown>;
        const out: Record<string, unknown> = {
          title: typeof p.title === 'string' ? p.title : String(p.label ?? p.text ?? ''),
          dueAtMs: typeof p.dueAtMs === 'number' ? p.dueAtMs : Number(p.at ?? Date.now()),
        };
        if (typeof p.id === 'string' && p.id.length > 0) out.id = p.id;
        if (typeof p.message === 'string') out.message = p.message;
        else if (typeof p.text === 'string') out.message = p.text;
        body = out;
      } else if ((action === 'ack' || action === 'remove') && params && typeof params === 'object') {
        const p = params as Record<string, unknown>;
        body = { id: String(p.id ?? '') };
      }
      return (await client.assistantReminders(action, body)) as ResultOf<M>;
    }
    if (method === 'work.agent_requests' || method === 'work.agent_launch' || method === 'work.agent_reject') {
      const action = method === 'work.agent_requests' ? 'list' : method === 'work.agent_launch' ? 'launch' : 'reject';
      return (await client.workAgentRequests(action, params)) as ResultOf<M>;
    }
    if (method === 'tab.set_perspective') {
      return { ok: true } as ResultOf<M>;
    }
    if (method === 'agent.usage_watch') {
      return { watching: true } as ResultOf<M>;
    }
    if (method === 'agent.usage') {
      return (await client.apiJson('GET', '/api/v1/agents/usage/live')) as ResultOf<M>;
    }
    if (method === 'agent.sessions') {
      return (await client.apiJson('GET', '/api/v1/agents/sessions')) as ResultOf<M>;
    }
    if (method === 'assistant.ensure') {
      return (await client.apiJson('POST', '/api/v1/assistant/ensure', params ?? {})) as ResultOf<M>;
    }
    if (method === 'assistant.app_open' || method === 'assistant.app_call') {
      const act = method === 'assistant.app_open' ? 'open' : 'call';
      return (await client.apiJson('POST', `/api/v1/assistant/app/${act}`, params ?? {})) as ResultOf<M>;
    }
    if (method === 'assistant.audio_begin') {
      return (await client.apiJson('POST', '/api/v1/assistant/audio/begin')) as ResultOf<M>;
    }
    if (method === 'assistant.audio_commit') {
      return (await client.apiJson('POST', '/api/v1/assistant/audio/commit', params ?? {})) as ResultOf<M>;
    }
    if (method === 'assistant.stop') {
      return (await client.apiJson('POST', '/api/v1/assistant/stop')) as ResultOf<M>;
    }
    if (method === 'assistant.reply' || method === 'assistant.reply_key') {
      if (method === 'assistant.reply') {
        const p = (params ?? {}) as Record<string, unknown>;
        const body: Record<string, unknown> = { text: String(p.text ?? '') };
        if (typeof p.paneId === 'string' && p.paneId.length > 0) body.paneId = p.paneId;
        return (await client.apiJson('POST', '/api/v1/assistant/chat', body)) as ResultOf<M>;
      }
      return (await client.apiJson('POST', '/api/v1/assistant/reply-key', params ?? {})) as ResultOf<M>;
    }
    if (method === 'assistant.voice_core') {
      return (await client.getAssistantSettings()) as ResultOf<M>;
    }
    if (method === ('network.settings.get' as string)) {
      const pub = (await client.apiJson('GET', '/api/v1/public-access')) as { enabled?: boolean; allowLanHttp?: boolean; canConfigure?: boolean };
      return { permissions: { allowLanHttp: Boolean(pub?.allowLanHttp ?? pub?.enabled) }, canConfigure: Boolean(pub?.canConfigure) } as ResultOf<M>;
    }
    if (method === ('network.settings.set' as string)) {
      const input = params as { allowLanHttp?: boolean };
      const cur = (await client.apiJson('GET', '/api/v1/public-access')) as Record<string, unknown>;
      const allowLanHttp = Boolean(input?.allowLanHttp);
      await client.apiJson('PUT', '/api/v1/public-access', { ...cur, allowLanHttp });
      return { permissions: { allowLanHttp }, canConfigure: Boolean(cur?.canConfigure ?? true) } as ResultOf<M>;
    }
    if (method === 'notification.test') {
      const res = (await client.apiJson('POST', '/api/v1/notifications/test', params ?? {})) as Record<string, unknown>;
      const msg = typeof res?.message === 'string' && res.message.length > 0 ? res.message : '通知経路は正常に動作しています。';
      view?.onNotificationTest?.(msg);
      return res as ResultOf<M>;
    }
    if (method === 'machine.invite') {
      return (await client.apiJson('POST', '/api/v1/machines/invite', params ?? {})) as ResultOf<M>;
    }
    if (method === 'machine.connections' || method === 'machine.delegations') {
      return (await client.apiJson('GET', '/api/v1/machines/reverse-connections')) as ResultOf<M>;
    }
    if (method === 'machine.request_delegation') {
      return (await client.apiJson('POST', '/api/v1/machines/delegations/request', params ?? {})) as ResultOf<M>;
    }
    if (method === ('machine.confirm_delegation' as string)) {
      return (await client.apiJson('POST', '/api/v1/machines/delegations/confirm', params ?? {})) as ResultOf<M>;
    }
    if (method === ('machine.revoke_delegation' as string) || method === ('machine.stop_delegation' as string)) {
      return (await client.apiJson('POST', '/api/v1/machines/delegations/revoke', params ?? {})) as ResultOf<M>;
    }
    if (method === 'desktop.capabilities') {
      const [settingsRes, endpointRes] = await Promise.all([
        client.apiJson('GET', '/api/v1/desktop-settings').catch(() => ({})),
        client.apiJson('GET', '/api/v1/desktop/endpoint/status').catch(() => ({})),
      ]);
      const raw = (settingsRes ?? {}) as Record<string, unknown>;
      const ds = ((raw.policy ?? raw.settings ?? raw) ?? {}) as Record<string, unknown>;
      const ep = (endpointRes ?? {}) as Record<string, unknown>;
      return {
        available: Boolean(ds.enabled ?? false),
        allowInput: Boolean(ds.allowInput ?? false),
        endpointRequired: Boolean(ep.required ?? false),
        deltas: true,
        screen: true,
        input: Boolean(ds.allowInput ?? false),
        clipboard: Boolean(ds.allowClipboard ?? false),
        audio: Boolean(ds.allowAudio ?? ds.allowSystemAudio ?? ds.allowMicrophone ?? false),
        agent: Boolean(ds.enabled ?? false),
      } as ResultOf<M>;
    }
    if (method === 'work.export_start') {
      return (await client.apiJson('POST', '/api/v1/work/export/start')) as ResultOf<M>;
    }
    if (method === 'work.export_read') {
      const id = String((params as { exportId?: unknown }).exportId ?? '');
      return (await client.apiJson('GET', `/api/v1/work/export/read/${encodeURIComponent(id)}`)) as ResultOf<M>;
    }
    if (method === 'work.import_start') {
      return (await client.apiJson('POST', '/api/v1/work/import/start')) as ResultOf<M>;
    }
    if (method === 'work.import_chunk') {
      return (await client.apiJson('POST', '/api/v1/work/import/chunk', params ?? {})) as ResultOf<M>;
    }
    if (method === 'work.import_finish') {
      return (await client.apiJson('POST', '/api/v1/work/import/finish', params ?? {})) as ResultOf<M>;
    }
    if (method === 'voice.cancel' || method === 'tab.move_view') {
      return { ok: true } as ResultOf<M>;
    }
    if (
      method === 'viewer_tabs.list' ||
      method === 'viewer_tabs.create' ||
      method === 'viewer_tabs.update' ||
      method === 'viewer_tabs.remove'
    ) {
      const action = method.slice('viewer_tabs.'.length) as 'list' | 'create' | 'update' | 'remove';
      return (await client.viewerTabsApi(action, params)) as ResultOf<M>;
    }
    if (
      method === 'desktop.agent.observe' ||
      method === 'desktop.agent.act' ||
      method === 'desktop.agent.ui_observe' ||
      method === 'desktop.agent.ui_act' ||
      method === 'desktop.agent.headless' ||
      method === 'desktop.agent.release' ||
      method === 'desktop.agent.attach'
    ) {
      const action = method.slice('desktop.agent.'.length);
      return (await client.desktopAgentApi(action, params)) as ResultOf<M>;
    }
    if (method === 'assistant.prompt') {
      const input = params as { text?: string; prompt?: string; paneId?: string };
      return (await client.assistantChatSend(input.text ?? input.prompt ?? '', input.paneId)) as ResultOf<M>;
    }
    if (method === 'agent.command') {
      const input = params as { paneId?: string; action?: string; command?: string; text?: string };
      const paneId = input.paneId ?? '';
      let payload: string | null = input.command ?? input.text ?? null;
      if (payload === null && input.action) {
        const snap = view?.snapshot?.();
        const paneAgent = (snap?.panes?.find(p => p.id === paneId) as { agent?: { kind?: string; state?: string } } | undefined)?.agent;
        if (!paneAgent?.kind) {
          throw new OperationError('invalid_input');
        }
        const cmdMap = (AGENT_COMMANDS as Record<string, Partial<Record<string, string>>>)[paneAgent.kind];
        const mapped = cmdMap?.[input.action];
        if (!mapped) {
          throw new OperationError('invalid_input');
        }
        if (paneAgent.state && paneAgent.state !== 'idle') {
          throw new OperationError('agent_pane_busy');
        }
        payload = mapped;
      }
      if (!paneId || !payload) {
        throw new OperationError('invalid_input');
      }
      const generation = client.appGeneration;
      const run = client.statuses.get(paneId)?.run_id;
      if (!run) {
        throw new OperationError('unavailable');
      }
      const bytes = payload === 'shift+tab'
        ? new TextEncoder().encode('\x1b[Z')
        : new TextEncoder().encode(`${payload}\r`);
      client.input(
        paneId,
        bytes,
        () => generation === client.appGeneration && run === client.statuses.get(paneId)?.run_id,
      );
      return { ok: true } as ResultOf<M>;
    }
    if (method === 'pane.edit_scrollback') {
      const paneId = String((params as { paneId?: unknown }).paneId ?? '');
      const res = await client.editPaneScrollback(paneId);
      if (res.filePath && res.editor) {
        try {
          const { reply, snapshot } = await launch({ kind: 'split_pane', pane_id: paneId, direction: 'down', ratio: 0.5 }, { policy: 'follow' });
          const newPane = snapshot.panes.find(p => p.id === reply.pane_id);
          if (newPane) {
            const safePath = res.filePath.replace(/'/g, "'\\''");
            const cmd = `${res.editor} '${safePath}'\r`;
            const generation = client.appGeneration;
            const waitAndSend = (attemptsLeft: number) => {
              if (generation !== client.appGeneration) return;
              const run = client.statuses.get(newPane.id)?.run_id;
              if (run) {
                client.input(newPane.id, new TextEncoder().encode(cmd), () => generation === client.appGeneration);
              } else if (attemptsLeft > 0) {
                setTimeout(() => waitAndSend(attemptsLeft - 1), 50);
              }
            };
            setTimeout(() => waitAndSend(40), 50);
            return { pane: newPane } as ResultOf<M>;
          }
        } catch {
          // Fall back to existing pane if split is unavailable
        }
      }
      const pane = view?.snapshot?.()?.panes.find(p => p.id === paneId);
      if (!pane) throw new OperationError('stale_connection');
      return { pane } as ResultOf<M>;
    }
    if (method === 'agent_integration.status' || method === 'agent_integration.statusline_install' || method === 'agent_integration.statusline_uninstall' || method === 'agent_integration.install' || method === 'agent_integration.uninstall') {
      const owner = client.localManagementConnection();
      const current = () => owner();
      if (!current()) throw new OperationError('stale_connection');
      if (method === 'agent_integration.status') {
        const projected = projectStatus(await client.readIntegrations(current));
        const extraMutable = ['devin', 'droid', 'qwen', 'qodercli', 'bob'] as const;
        let autoResumeEnabled: boolean | null = projected.autoResumeEnabled;
        let agyStatusLine: { state: string } | undefined;
        const agents = { ...projected.agents } as Record<string, { cliDetected: boolean | null; installed: boolean | null; needsUpdate: boolean | null }>;
        let mutableHooks: string[] = [...projected.mutableHooks];
        const [arRes, extraRes] = typeof client.apiJson === 'function'
          ? await Promise.all([
              client.apiJson('GET', '/api/v1/agents/integrations/auto-resume').catch(() => null),
              client.apiJson('GET', '/api/v1/agents/integrations/extra').catch(() => null),
            ])
          : [null, null];
        if (arRes && typeof (arRes as { enabled?: unknown }).enabled === 'boolean') {
          autoResumeEnabled = (arRes as { enabled: boolean }).enabled;
        }
        if (extraRes && typeof extraRes === 'object') {
          const ex = extraRes as { agents?: Record<string, { hook?: string }>; agyStatusLine?: { state?: string } };
          if (ex.agents) {
            for (const kind of extraMutable) {
              const hk = ex.agents[kind]?.hook;
              if (hk === 'installed' || hk === 'not_installed') {
                agents[kind] = { cliDetected: true, installed: hk === 'installed', needsUpdate: false };
                if (!mutableHooks.includes(kind)) mutableHooks.push(kind);
              }
            }
          }
          if (ex.agyStatusLine && typeof ex.agyStatusLine.state === 'string') {
            agyStatusLine = { state: ex.agyStatusLine.state };
          }
        }
        return {
          ...projected,
          autoResumeEnabled,
          mutableHooks,
          agents,
          ...(agyStatusLine ? { agyStatusLine } : {}),
        } as ResultOf<M>;
      }
      const hooks = method === 'agent_integration.install' || method === 'agent_integration.uninstall';
      const input = params as { kind?: string };
      const nativeHookKinds = ['claude', 'codex', 'copilot', 'agy', 'muse', 'grok', 'cursor'];
      const extraHookKinds = ['devin', 'droid', 'qwen', 'qodercli', 'bob'];
      const action = method === 'agent_integration.statusline_install' || method === 'agent_integration.install' ? 'install' : 'uninstall';
      if (hooks && input.kind && extraHookKinds.includes(input.kind)) {
        const res = (await client.apiJson('POST', '/api/v1/agents/integrations/extra', { kind: input.kind, action })) as { ok?: boolean; message?: string };
        return { ok: res?.ok !== false, message: res?.message ?? null } as ResultOf<M>;
      }
      if (!hooks && input.kind === 'agy') {
        const res = (await client.apiJson('POST', '/api/v1/agents/integrations/extra', { kind: 'agy-statusline', action })) as { ok?: boolean; message?: string };
        return { ok: res?.ok !== false, message: res?.message ?? null } as ResultOf<M>;
      }
      if (hooks ? !input.kind || !nativeHookKinds.includes(input.kind) : input.kind && input.kind !== 'claude') throw new OperationError('unavailable');
      try {
        const result = hooks ? await client.changeAgentHook(input.kind as 'claude'|'codex'|'copilot'|'agy'|'muse'|'grok'|'cursor', action, current) : await client.changeStatusline(action, current);
        if (result === 'outcome_unknown') return {ok:false, message:'変更結果は不明です。状態を確認してください。'} as ResultOf<M>;
        if (result === 'partial') return {ok:false, message:'一部の操作が完了しました。状態を確認してください。'} as ResultOf<M>;
        return {ok:true, message:result === 'unchanged' ? '変更はありませんでした。' : null} as ResultOf<M>;
      } catch (error) {
        if (error instanceof OperationError && error.code === 'outcome_unknown')
          return {ok:false, message:'変更結果は不明です。状態を確認してください。'} as ResultOf<M>;
        throw error;
      }
    }
    if (method === 'agent.usage_report') {
      if (view?.local?.() === false) throw new OperationError('stale_connection');
      const owner=client.localManagementConnection(),current=()=>owner();
      if(!current())throw new OperationError('stale_connection');
      const input=params as ParamsOf<'agent.usage_report'>;
      if(Boolean(input.history)!==Boolean(input.insights))throw new OperationError('unavailable');
      const kind=input.settings.kind;
      if(!kind)throw new OperationError('unavailable');
      const insights=input.insights && input.history ? {...input.history,...input.insights} : null;
      return await client.generateUsageReport({kind,model:input.settings.model,accountKey:input.accountKey??null,insights},current,new AbortController().signal) as ResultOf<M>;
    }
    if (method === 'agent.usage_insights') {
      if (view?.local?.() === false) throw new OperationError('stale_connection');
      const owner=client.localManagementConnection(),current=()=>owner();
      if(!current())throw new OperationError('stale_connection');
      return await client.readUsageInsights(params as ParamsOf<'agent.usage_insights'>,current) as ResultOf<M>;
    }
    if (method === 'agent.account_cost') {
      if (view?.local?.() === false) throw new OperationError('stale_connection');
      const owner=client.localManagementConnection(), current=()=>owner();
      if(!current())throw new OperationError('stale_connection');
      return await client.readUsageAccountCost((params as ParamsOf<'agent.account_cost'>).accountKey,current) as ResultOf<M>;
    }
    if (method === 'server.resources' || method === 'server.resource_monitor') {
      const connection=client.connectionId, current=()=>!!connection&&client.connectionId===connection;
      if(!current())throw new OperationError('stale_connection');
      return await (method==='server.resources'?client.readSystemResources(current):client.readResourceMonitor(current)) as ResultOf<M>;
    }
    if (method === 'agent.model_options') {
      const input = params as ParamsOf<'agent.model_options'>;
      const connection = client.connectionId, current = () => !!connection && client.connectionId === connection;
      if (!current()) throw new OperationError('stale_connection');
      const catalog = await client.readSummaryModelOptions(input.kind, input.refresh === true, current);
      return { models:catalog.models, source:catalog.source, fetchedAt:catalog.checked_at_ms, message:catalog.source==='reference'?'Copilot CLI 0.0.362の公開定義を基にした参考候補です。現在の契約の候補とeffortは未取得です。':'' } as ResultOf<M>;
    }
    if(method==='agent.kinds') {
      const input=params as ParamsOf<'agent.kinds'>,workspace=input.workspaceId,tab=input.tabId;
      const connection=client.connectionId,current=()=>!!connection&&client.connectionId===connection;
      if(!workspace||!tab||!current())throw new OperationError('stale_connection');
      const options=await client.graphPaneOptions(workspace,tab,current);
      if(!current())throw new OperationError('stale_connection');
      return {kinds:options.engines.map(kind=>({kind,label:agentStartLabel(kind),available:true}))} as ResultOf<M>;
    }
    if(method==='agent.start') {
      const input=params as ParamsOf<'agent.start'>;
      await startNativeAgent(client,input.paneId,input.kind,input.name,()=>true,input.args);
      return {paneId:input.paneId,name:input.name,kind:input.kind} as ResultOf<M>;
    }
    if(method==='graph.get') return await graph.read() as ResultOf<M>;
    if(method==='graph.update') {const input=params as ParamsOf<'graph.update'>;return await graph.update(input.baseRev,input.ops) as ResultOf<M>;}
    if(method==='graph.pause'||method==='graph.resume') return await graph.pause(method==='graph.pause',(params as ParamsOf<'graph.pause'>).linkId) as ResultOf<M>;
    if(method==='graph.history') {const input=params as ParamsOf<'graph.history'>;return await graph.history(input.linkId,input.limit) as ResultOf<M>;}
    if (method === 'schedule.list') return await schedules.list() as ResultOf<M>;
    if (method === 'schedule.save') {
      const input = params as ParamsOf<'schedule.save'>;
      const workspaces=client.state?.snapshot.workspaces;
      const action=input.job.action;
      if (!workspaces || action.type === 'reminder' || (action.type === 'command'
        ? !workspaces.some(workspace=>workspace.id===action.workspaceId)
        : !workspaces.some(workspace=>workspace.tabs.some(tab=>tab.panes.some(pane=>pane.id===action.paneId && pane.content.kind==='terminal')))))
        throw new OperationError('target_changed');
      return await schedules.save(input.id,input.job) as ResultOf<M>;
    }
    if (method === 'schedule.remove') { await schedules.remove((params as ParamsOf<'schedule.remove'>).id); return {} as ResultOf<M>; }
    if (method === 'schedule.run') return await schedules.run((params as ParamsOf<'schedule.run'>).id) as ResultOf<M>;
    if (method === 'command.list' || method === 'command.reload') {
      const owner = realm, catalog = await client.customCatalog(method === 'command.reload');
      if (owner !== realm) throw new OperationError('stale_connection');
      customCatalog = catalog;
      return { commands: catalog.commands, problem: catalog.problem } as ResultOf<M>;
    }
    if (method === 'command.popup_close') {
      const launch = (params as ParamsOf<'command.popup_close'>).popupId;
      if (!client.connectionId || popupConnections.get(launch) !== client.connectionId) throw new OperationError('stale_connection');
      const owner = realm, connection = client.connectionId;
      await client.closeCustomPopup(launch);
      if (owner !== realm) throw new OperationError('outcome_unknown');
      if (popupConnections.get(launch) === connection) popupConnections.delete(launch); return {} as ResultOf<M>;
    }
    if (method === 'command.run') {
      const input = params as ParamsOf<'command.run'>, catalog = customCatalog;
      if (!catalog) throw new OperationError('stale_connection');
      const definition = catalog.commands.find(value => value.id === input.commandId);
      if (!definition) throw new OperationError('stale_connection');
      const popup = definition.type === 'popup' && input.launchId && input.cols && input.rows
        ? { launch_id:input.launchId,cols:input.cols,rows:input.rows } : undefined;
      if (definition.type === 'popup' && !popup) throw new OperationError('invalid_input');
      const connection = client.connectionId, owner = realm;
      if (!connection) throw new OperationError('stale_connection');
      if (popup) {
        for (const [id, owner] of popupConnections) if (owner !== connection) popupConnections.delete(id);
        popupConnections.set(popup.launch_id,connection);
      }
      const result = await client.runCustom(input.commandId,catalog.revision,input.paneId,popup);
      if (owner !== realm || connection !== client.connectionId) throw new OperationError('outcome_unknown');
      if (result.kind === 'shell') return {type:'shell'} as ResultOf<M>;
      if (result.kind === 'pane_finished') return {type:'pane_finished'} as ResultOf<M>;
      if (result.kind === 'popup') {
        if (result.launch_id !== popup?.launch_id) throw new OperationError('outcome_unknown');
        return {type:'popup',popupId:result.pane_id,runId:result.run_id,launchId:result.launch_id,cols:result.cols,rows:result.rows} as ResultOf<M>;
      }
      await client.refreshState(() => owner === realm && client.connectionId === connection);
      if (owner !== realm) throw new OperationError('committed_state_unavailable');
      const pane = view?.snapshot?.()?.panes.find(item => item.id === result.pane_id && item.tabId === result.tab_id);
      if (!pane) throw new OperationError('committed_state_unavailable');
      return {type:'pane',pane} as ResultOf<M>;
    }
    if (method === 'worktree.remove') {
      const input = params as { path: string; force?: boolean };
      return (await client.removeWorktree(input.path, Boolean(input.force))) as ResultOf<M>;
    }
    if (method === 'worktree.list' || method === 'worktree.create') {
      const input = params as ParamsOf<'worktree.list'> | ParamsOf<'worktree.create'>;
      const connection = client.transferConnection(), document = client.state;
      if (!document?.snapshot.workspaces.some(workspace => workspace.id === input.workspaceId)) throw new OperationError('target_changed');
      const current = () => client.state === document;
      if (method === 'worktree.list') {
        const reply = await client.worktree({ op:'list', workspace_id:input.workspaceId },connection,current);
        if(reply.status!=='listed')throw new OperationError('unavailable');
        return { worktreeRoot:reply.worktree_root,repoName:reply.repo_name,suggestedBranch:reply.suggested_branch,entries:reply.entries } as ResultOf<M>;
      }
      const branch = (input as ParamsOf<'worktree.create'>).branch;
      const preview = await client.worktree({ op:'preview',workspace_id:input.workspaceId,branch },connection,current);
      if(preview.status!=='previewed')throw new OperationError('unavailable');
      const created = await client.worktree({ op:'create',workspace_id:input.workspaceId,branch,expected_revision:preview.revision },connection,current);
      if(created.status!=='created'||created.path!==preview.path)throw new OperationError('worktree_outcome_unknown');
      return { path:created.path } as ResultOf<M>;
    }
    if (method === 'client.fit') {
      const owner = realm, enabled = (params as ParamsOf<'client.fit'>).enabled;
      if (fitEnabled !== enabled) {
        fitEnabled = enabled;
        await view?.onFitSuppressed?.(!enabled);
        if (owner === realm && enabled && fitEnabled) view?.onFitChanged?.();
      }
      return {} as ResultOf<M>;
    }
    if (view && method === 'client.view') {
      const input = params as ParamsOf<'client.view'>;
      baseView = input;
      if (graphView) return {} as ResultOf<M>;
      const visible = view.terminalVisible?.() !== false;
      const panes = visible ? input.visible.map(item => item.paneId) : [];
      const selected = visible ? view.active() : null;
      const revision = ++viewRevision;
      viewing = client.view(panes, selected && panes.includes(selected) ? selected : null);
      await viewing;
      if (revision !== viewRevision) throw new OperationError('stale_connection');
      view.onReady?.();
      if (!fitEnabled || !visible) return {} as ResultOf<M>;
      const connection = client.connectionId;
      await view.awaitTheme?.();
      if (!connection || connection !== client.connectionId) throw new OperationError('stale_connection');
      if (revision !== viewRevision) throw new OperationError('stale_connection');
      if (!fitEnabled) return {} as ResultOf<M>;
      const resizeTasks: Promise<void>[] = [];
      for (const item of input.visible) {
        if (!fitEnabled) break;
        const frame = view.frame(item.paneId), status = client.statuses.get(item.paneId);
        if (!frame || !status?.run_id || status.run_id !== frame.header.run_id || !client.canResize(item.paneId, status.run_id)) continue;
        const size = resizeForFrame(item, frame);
        if (!size || !graphResizes.has(item.paneId) && size[0] === frame.header.cols && size[1] === frame.header.rows) continue;
        if (revision !== viewRevision) throw new OperationError('stale_connection');
        const previous = graphResizes.get(item.paneId) ?? Promise.resolve();
        const resizing = previous.catch(() => {}).then(async () => {
          if (graphView || view.terminalVisible?.() === false || revision !== viewRevision || connection !== client.connectionId || !client.canResize(item.paneId, status.run_id!)) return;
          await client.resize(item.paneId, status.run_id!, ...size);
        });
        graphResizes.set(item.paneId, resizing);
        resizeTasks.push(resizing.finally(() => { if (graphResizes.get(item.paneId) === resizing) graphResizes.delete(item.paneId); }));
      }
      if (resizeTasks.length > 0) await Promise.all(resizeTasks);
      if (revision !== viewRevision) throw new OperationError('stale_connection');
      return {} as ResultOf<M>;
    }
    if (view && method === 'pane.subscribe') {
      const { paneId } = params as ParamsOf<'pane.subscribe'>;
      const revision = viewRevision, connection = client.connectionId;
      await viewing;
      const frame = view.frame(paneId), status = client.statuses.get(paneId);
      if (!connection || client.connectionId !== connection || revision !== viewRevision ||
          !frame || status?.status !== 'running' || status.run_id !== frame.header.run_id)
        throw new OperationError('stale_connection');
      return { cols: frame.header.cols, rows: frame.header.rows } as ResultOf<M>;
    }
    if (method === 'workspace.create') {
      const input = params as ParamsOf<'workspace.create'>;
      const connection = client.connectionId;
      let { reply, snapshot } = await launch({ kind: 'create_workspace' }, input.newCwd, input.cwd);
      let labelOutcomeUnknown = false;
      if (input.label) {
        const workspace = snapshot.workspaces.find(w => w.id === reply.workspace_id)!;
        try {
          const current = () => connection !== null && connection === client.connectionId;
          if (!current()) throw new OperationError('stale_connection');
          await client.organize({ op: 'rename_workspace', workspace_id: workspace.id, expected_label: workspace.label,
            expected_group_id: workspace.groupId, label: input.label }, current);
          await client.refreshState(current);
          snapshot = view?.snapshot?.() ?? snapshot;
        } catch { labelOutcomeUnknown = true; }
      }
      if (connection !== client.connectionId) throw new OperationError('committed_state_unavailable');
      return { workspace: snapshot.workspaces.find(w => w.id === reply.workspace_id)!,
        tab: snapshot.tabs.find(t => t.id === reply.tab_id)!, pane: snapshot.panes.find(p => p.id === reply.pane_id)!,
        ...(reply.cwd_fallback ? { cwdFallback: true } : {}), ...(labelOutcomeUnknown ? { labelOutcomeUnknown: true } : {}) } as ResultOf<M>;
    }
    if (method === 'tab.create') {
      const input = params as ParamsOf<'tab.create'>;
      const targetWs = input.workspaceId ?? view?.snapshot?.()?.focus?.workspaceId ?? view?.snapshot?.()?.workspaces[0]?.id;
      if (!targetWs) throw new OperationError('unavailable');
      const connection = client.connectionId;
      let { reply, snapshot } = await launch({ kind: 'add_tab', workspace_id: targetWs }, input.newCwd);
      let labelOutcomeUnknown = false;
      const desiredLabel =
        input.label ||
        ((input as { nativeView?: { kind?: string } }).nativeView?.kind) ||
        ((input as { plugin?: { pluginId?: string; viewId?: string } }).plugin?.viewId) ||
        ((input as { plugin?: { pluginId?: string } }).plugin?.pluginId);
      if (desiredLabel) {
        try { if (connection !== client.connectionId) throw new OperationError('stale_connection');
          await edit({ op: 'rename_tab', tab_id: reply.tab_id, label: desiredLabel });
          snapshot = view?.snapshot?.() ?? snapshot;
        } catch { labelOutcomeUnknown = true; }
      }
      if (connection !== client.connectionId) throw new OperationError('committed_state_unavailable');
      return { tab: snapshot.tabs.find(t => t.id === reply.tab_id)!, pane: snapshot.panes.find(p => p.id === reply.pane_id)!,
        ...(reply.cwd_fallback ? { cwdFallback: true } : {}), ...(labelOutcomeUnknown ? { labelOutcomeUnknown: true } : {}) } as ResultOf<M>;
    }
    if (method === 'pane.split') {
      const input = params as ParamsOf<'pane.split'>;
      const { reply, snapshot } = await launch({ kind: 'split_pane', pane_id: input.paneId,
        direction: input.direction, ratio: input.ratio ?? 0.5 }, input.newCwd);
      return { pane: snapshot.panes.find(p => p.id === reply.pane_id)!, ...(reply.cwd_fallback ? { cwdFallback: true } : {}) } as ResultOf<M>;
    }
    if (view?.movement && method === 'pane.move_to_edge') {
      const input = params as ParamsOf<'pane.move_to_edge'>;
      const plan = await view.movement.prepare({ kind: 'edge', source: input.paneId, peer: input.targetPaneId, edge: input.edge });
      await view.movement.commit(plan);
      return { ok: true } as ResultOf<M>;
    }
    if (view?.movement && (method === 'pane.swap_with' || method === 'pane.swap')) {
      let source: string, peer: string | null | undefined;
      if (method === 'pane.swap_with') {
        const input = params as ParamsOf<'pane.swap_with'>; source = input.paneId; peer = input.otherPaneId;
      } else {
        const input = params as ParamsOf<'pane.swap'>; source = input.paneId;
        const snapshot = view.snapshot?.(), pane = snapshot?.panes.find(p => p.id === source);
        const tab = snapshot?.tabs.find(t => t.id === pane?.tabId);
        peer = tab ? neighborPaneId(tab.layout, source, input.direction) : null;
      }
      if (!peer) throw new OperationError('target_changed');
      const plan = await view.movement.prepare({ kind: 'swap', source, peer });
      await view.movement.commit(plan);
      return (method === 'pane.swap_with' ? { ok: true } : { paneId: peer }) as ResultOf<M>;
    }
    if (view?.movement && (method === 'pane.move_to_tab' || method === 'pane.move_to_new_tab')) {
      const input = params as ParamsOf<'pane.move_to_tab'> | ParamsOf<'pane.move_to_new_tab'>;
      const snapshot = view.snapshot?.();
      const tab = method === 'pane.move_to_tab' ? snapshot?.tabs.find(t => t.id === (input as ParamsOf<'pane.move_to_tab'>).targetTabId) : undefined;
      const workspaceId = method === 'pane.move_to_tab' ? tab?.workspaceId : (input as ParamsOf<'pane.move_to_new_tab'>).targetWorkspaceId;
      if (!workspaceId) throw new OperationError('target_changed');
      try {
        const plan = await view.movement.prepare({ kind: 'transfer', source: input.paneId, workspaceId, tabId: tab?.id ?? null });
        const result = await view.movement.commit(plan);
        if (method === 'pane.move_to_tab') return { ok: true } as ResultOf<M>;
        const created = view.snapshot?.()?.tabs.find(t => t.id === result.tabId && t.workspaceId === result.workspaceId);
        if (!created) throw new OperationError('committed_state_unavailable');
        return { ok: true, tab: created } as ResultOf<M>;
      } catch (error) {
        if (error instanceof OperationError && error.code === 'different_worktree') return { ok: false, reason: 'different_worktree' } as ResultOf<M>;
        throw error;
      }
    }
    if (view?.snapshot && (method === 'pane.focus' || method === 'tab.focus' || method === 'workspace.focus')) {
      const snapshot = view.snapshot();
      if (!snapshot) throw new OperationError('stale_connection');
      let paneId: string | undefined;
      if (method === 'pane.focus') paneId = (params as ParamsOf<'pane.focus'>).paneId;
      if (method === 'tab.focus') paneId = snapshot.tabs.find(tab => tab.id === (params as ParamsOf<'tab.focus'>).tabId)?.focusedPaneId;
      if (method === 'workspace.focus') {
        const workspace = snapshot.workspaces.find(item => item.id === (params as ParamsOf<'workspace.focus'>).workspaceId);
        paneId = snapshot.tabs.find(tab => tab.id === workspace?.activeTabId)?.focusedPaneId;
      }
      if (!paneId || !snapshot.panes.some(pane => pane.id === paneId)) throw new OperationError('stale_connection');
      const seen = view.captureDisplaySeen?.(paneId);
      await edit({ op: 'focus_pane', pane_id: paneId });
      if (client.state?.snapshot.focus?.pane_id !== paneId) throw new OperationError('focus_changed');
      if (seen) void seen().catch(() => {});
      return {} as ResultOf<M>;
    }
    if (method === 'pane.rename') {
      const input = params as ParamsOf<'pane.rename'>;
      await edit({ op: 'rename_pane', pane_id: input.paneId, label: input.label });
      return {} as ResultOf<M>;
    }
    if (method === 'tab.rename') {
      const input = params as ParamsOf<'tab.rename'>;
      await edit({ op: 'rename_tab', tab_id: input.tabId, label: input.label });
      return {} as ResultOf<M>;
    }
    if (method === 'tab.close') {
      const input = params as ParamsOf<'tab.close'>;
      const snapshot = view?.snapshot?.();
      const paneIds = snapshot?.panes.filter(p => p.tabId === input.tabId).map(p => p.id) ?? null;
      await edit({ op: 'close_tab', tab_id: input.tabId, expected_pane_ids: paneIds });
      return {} as ResultOf<M>;
    }
    if (method === 'pane.unsubscribe' || method === 'pane.input.set' || method === 'client.detach' || method === 'pane.detach') {
      return {} as ResultOf<M>;
    }
    if (method === 'pane.attach' || method === 'pane.attach_resize') {
      const input = params as { paneId?: string; cols?: number; rows?: number };
      const paneId = input.paneId ?? '';
      const frame = view?.frame?.(paneId);
      const run = client.statuses.get(paneId)?.run_id;
      if (method === 'pane.attach_resize' && paneId && run && input.cols && input.rows && client.canResize(paneId, run)) {
        await client.resize(paneId, run, input.cols, input.rows, 0, 0);
      }
      return {
        cols: input.cols ?? frame?.header.cols ?? 80,
        rows: input.rows ?? frame?.header.rows ?? 24,
      } as ResultOf<M>;
    }
    if (
      method === 'pane.image.begin' ||
      method === 'pane.image.chunk' ||
      method === 'pane.image.commit' ||
      method === 'pane.image.cancel'
    ) {
      if (method === 'pane.image.begin') return { uploadId: crypto.randomUUID() } as ResultOf<M>;
      if (method === 'pane.image.commit') return { path: '' } as ResultOf<M>;
      return {} as ResultOf<M>;
    }
    if (
      method === 'file.info' ||
      method === 'file.open' ||
      method === 'file.read' ||
      method === 'file.resolve' ||
      method === 'file.upload.begin' ||
      method === 'file.upload.chunk' ||
      method === 'file.upload.commit' ||
      method === 'file.upload.cancel'
    ) {
      if (method === 'file.upload.begin') return { uploadId: crypto.randomUUID() } as ResultOf<M>;
      if (method === 'file.upload.commit') return { path: '' } as ResultOf<M>;
      if (method === 'file.resolve' || method === 'file.info' || method === 'file.read') {
        const action = method.slice('file.'.length) as 'resolve' | 'info' | 'read';
        return (await client.apiJson('POST', `/api/v1/fs/${action}`, params ?? {})) as ResultOf<M>;
      }
      return { ok: true } as ResultOf<M>;
    }
    if (method === 'pane.resize') {
      const input = params as {
        paneId?: string;
        cols?: number;
        rows?: number;
        direction?: 'left' | 'right' | 'up' | 'down';
        amount?: number;
      };
      const paneId = input.paneId ?? '';
      if (paneId && input.direction && view?.snapshot) {
        const snapshot = view.snapshot();
        const pane = snapshot?.panes.find(p => p.id === paneId);
        const tab = snapshot?.tabs.find(t => t.id === pane?.tabId);
        if (tab) {
          const wantAxis = input.direction === 'left' || input.direction === 'right' ? 'right' : 'down';
          const delta = (input.amount ?? 0.05) * (input.direction === 'left' || input.direction === 'up' ? -1 : 1);
          const contains = (node: typeof tab.layout, id: string): boolean =>
            node.type === 'pane' ? node.paneId === id : contains(node.a, id) || contains(node.b, id);
          const findSplit = (
            node: typeof tab.layout,
          ): { id: string; ratio: number; inFirst: boolean } | null => {
            if (node.type !== 'split') return null;
            const deeper = contains(node.a, paneId) ? findSplit(node.a) : findSplit(node.b);
            if (deeper) return deeper;
            if (node.dir === wantAxis) {
              return { id: node.id, ratio: node.ratio, inFirst: contains(node.a, paneId) };
            }
            return null;
          };
          const found = findSplit(tab.layout);
          if (found) {
            const nextRatio = Math.max(0.1, Math.min(0.9, found.ratio + delta));
            await edit({ op: 'resize_split', split_id: found.id, ratio: nextRatio });
          }
        }
        return {} as ResultOf<M>;
      }
      const run = client.statuses.get(paneId)?.run_id;
      if (paneId && run && input.cols && input.rows && client.canResize(paneId, run)) {
        await client.resize(paneId, run, input.cols, input.rows, 0, 0);
      }
      return {} as ResultOf<M>;
    }
    if (view?.snapshot && method === 'pane.zoom') {
      const input = params as ParamsOf<'pane.zoom'>;
      const initialPane = view.snapshot()?.panes.find(p => p.id === input.paneId);
      if (!initialPane) throw new OperationError('stale_connection');
      return serial(`zoom:${initialPane.tabId}`, async () => {
        const snapshot = view.snapshot!(), pane = snapshot?.panes.find(p => p.id === input.paneId);
        const tab = snapshot?.tabs.find(t => t.id === pane?.tabId);
        if (!tab) throw new OperationError('stale_connection');
        const enabled = input.mode === 'on' || input.mode === 'toggle' && tab.zoomedPaneId !== input.paneId;
        await edit({ op: 'zoom_pane', pane_id: input.paneId, enabled });
        return {} as ResultOf<M>;
      });
    }
    if (view?.snapshot && method === 'layout.set_split_ratio') {
      const input = params as ParamsOf<'layout.set_split_ratio'>;
      return serial(`split:${input.splitId}`, async () => {
        const tab = view.snapshot!()?.tabs.find(t => t.id === input.tabId);
        if (!tab || !containsSplit(tab.layout, input.splitId)) throw new OperationError('stale_connection');
        await edit({ op: 'resize_split', split_id: input.splitId, ratio: input.ratio });
        return {} as ResultOf<M>;
      });
    }
    if (view?.snapshot && method === 'tab.move') {
      const input = params as ParamsOf<'tab.move'>, snapshot = view.snapshot();
      const tab = snapshot?.tabs.find(t => t.id === input.tabId);
      const workspace = snapshot?.workspaces.find(w => w.id === tab?.workspaceId);
      if (!tab || !workspace) throw new OperationError('stale_connection');
      const remaining = workspace.tabIds.filter(id => id !== tab.id);
      let before: string | null;
      if (input.beforeId !== undefined) before = input.beforeId;
      else {
        const index = workspace.tabIds.indexOf(tab.id);
        if (index < 0 || !input.direction) throw new OperationError('invalid_input');
        const destination = input.direction === 'previous' ? index - 1 : index + 1;
        if (destination < 0 || destination >= workspace.tabIds.length) throw new OperationError('unavailable');
        before = remaining[destination] ?? null;
      }
      if (before !== null && !remaining.includes(before)) throw new OperationError('stale_connection');
      await edit({ op: 'move_tab', tab_id: tab.id, before_id: before });
      return {} as ResultOf<M>;
    }
    if (view?.snapshot && method === 'workspace.rename') {
      const input = params as ParamsOf<'workspace.rename'>;
      if (input.label === null || input.expectedLabel === undefined || input.expectedGroupId === undefined) throw new OperationError('unavailable');
      await organize({ op: 'rename_workspace', workspace_id: input.workspaceId, expected_label: input.expectedLabel,
        expected_group_id: input.expectedGroupId, label: input.label });
      return {} as ResultOf<M>;
    }
    if (view?.snapshot && method === 'group.rename') {
      const input = params as ParamsOf<'group.rename'>;
      if (input.expectedLabel === undefined) throw new OperationError('stale_connection');
      await organize({ op: 'rename_group', group_id: input.groupId, expected_label: input.expectedLabel, label: input.label });
      return {} as ResultOf<M>;
    }
    if (view?.snapshot && method === 'group.create') {
      const input = params as ParamsOf<'group.create'>, groupId = crypto.randomUUID();
      if (input.workspaceId) {
        const data = await items(), item = data.items.find(entry => entry.member_ids.includes(input.workspaceId!));
        if (!item) throw new OperationError('target_changed');
        await organize({ op: 'create_group_for_item', group_id: groupId, label: input.label, workspace_id: item.workspace_id, expected_projection: data.expected_projection });
      } else await organize({ op: 'create_group', group_id: groupId, label: input.label });
      const group = view.snapshot()?.groups.find(value => value.id === groupId);
      if (!group) throw new OperationError('committed_state_unavailable');
      return { group } as ResultOf<M>;
    }
    if (view?.snapshot && method === 'group.delete') {
      const input = params as ParamsOf<'group.delete'>, snapshot = view.snapshot();
      const group = snapshot?.groups.find(g => g.id === input.groupId);
      if (!group || !snapshot) throw new OperationError('stale_connection');
      await organize({ op: 'delete_group', group_id: group.id, expected_label: group.label,
        expected_member_ids: snapshot.workspaces.filter(w => w.groupId === group.id).map(w => w.id) });
      return {} as ResultOf<M>;
    }
    if (view?.snapshot && method === 'group.toggle_collapsed') {
      const input = params as ParamsOf<'group.toggle_collapsed'>;
      return serial(`group:${input.groupId}`, async () => {
        const group = view.snapshot!()?.groups.find(g => g.id === input.groupId);
        if (!group) throw new OperationError('stale_connection');
        await organize({ op: 'set_collapsed', group_id: group.id, expected_collapsed: group.collapsed, collapsed: !group.collapsed });
        return {} as ResultOf<M>;
      });
    }
    if (view?.snapshot && (method === 'group.add_member' || method === 'group.remove_member')) {
      const input = params as ParamsOf<'group.add_member'> | ParamsOf<'group.remove_member'>;
      const snapshot = view.snapshot(), workspace = snapshot?.workspaces.find(w => w.id === input.workspaceId);
      const group = method === 'group.add_member' ? snapshot?.groups.find(g => g.id === (input as ParamsOf<'group.add_member'>).groupId) : null;
      if (!workspace || method === 'group.add_member' && !group) throw new OperationError('stale_connection');
      const data = await items(), item = data.items.find(entry => entry.member_ids.includes(workspace.id));
      if (!item) throw new OperationError('target_changed');
      await organize({ op: 'set_item_membership', workspace_id: item.workspace_id,
        destination: group ? { group_id: group.id, expected_label: group.label } : null, expected_projection: data.expected_projection });
      return {} as ResultOf<M>;
    }
    if (view?.snapshot && (method === 'item.move_by' || method === 'item.move')) {
      const data = await items(), input = params as ParamsOf<'item.move'> | ParamsOf<'item.move_by'>;
      const item = itemOf(input.item, data);
      let before: OrganizationItem | null;
      if (method === 'item.move') { const target = (input as ParamsOf<'item.move'>).before; before = target ? itemOf(target, data) : null; }
      else {
        const sequence: OrganizationItem[] = item.kind === 'workspace'
          ? (data.containers.find(c => c.items.includes(item.workspace_id))?.items ?? []).map(workspace_id => ({ kind: 'workspace', workspace_id }))
          : data.order;
        const index = sequence.findIndex(other => JSON.stringify(other) === JSON.stringify(item));
        const destination = index + ((input as ParamsOf<'item.move_by'>).direction === 'previous' ? -1 : 1);
        if (index < 0) throw new OperationError('target_changed');
        if (destination < 0 || destination >= sequence.length) return { moved: false } as ResultOf<M>;
        before = (input as ParamsOf<'item.move_by'>).direction === 'previous' ? sequence[destination]! : sequence[destination + 1] ?? null;
      }
      const result = await organize({ op: 'move_item_before', item, before, expected_projection: data.expected_projection });
      return { moved: result === 'changed' } as ResultOf<M>;
    }
    throw new Error(`Not connected to native operation: ${method}`);
  }
  return {
    retireRealm() {
      realm++; viewRevision++; inputScope++; inputOwner = null;
      clearGraphGrids(); graph.stop(); schedules.close();
      graphView = false; graphPanes = []; graphActive = null; graphConnection = null;
      baseView = null; customCatalog = null; popupConnections.clear(); serialized.clear(); graphResizes.clear();
      fitEnabled = true; viewing = Promise.resolve(); starting = null;
    },
    startGraphAgent: (pane,kind,name,current)=>startNativeAgent(client,pane,kind,name,current),
    startGraph:()=>graph.start(),
    stopGraph:()=>{clearGraphGrids();graph.stop();},
    openSchedules: changed => schedules.open(changed),
    closeSchedules: () => schedules.close(),
    setCustomCatalog(catalog) { customCatalog = catalog; },
    setGraphView, paintGraphPane, resizeGraphPane,
    attachCustomPopup: (pane,run,current,render) => client.attachCustomPopup(pane,run,current,render),
    async login(token, method): Promise<LoginResult> {
      try {
        await view?.beforeLogin?.();
        await client.authenticate(token, method);
        return { ok: true };
      } catch (error) {
        if (error instanceof LoginHttpError) {
          if (error.status === 401) return { ok: false, reason: 'bad_token' };
          if (error.status === 403) return { ok: false, reason: 'origin_rejected' };
          if (error.status === 429) return { ok: false, reason: 'rate_limited', retryAfterSeconds: parseRetryAfter(error.retryAfter, Date.now()) };
          return { ok: false, reason: 'http_error', status: error.status };
        }
        return { ok: false, reason: 'network_error' };
      }
    },
    connect() {
      if (starting) return;
      const owner = realm;
      const task = client.start().catch(error => {if (owner === realm) client.report(error);}).finally(() => { if (starting === task) starting = null; });
      starting = task;
    },
    logout: () => client.logout(),
    request,
    sendInput(pane, value) {
      const scope = inputScope, connection = client.connectionId, inGraph = graphView;
      const generation = client.appGeneration, run = client.statuses.get(pane)?.run_id, active = client.activePaneId;
      if (!inputOwner || inputOwner.pane !== pane || inputOwner.connection !== connection ||
          inputOwner.scope !== scope || inputOwner.graph !== inGraph || inputOwner.generation !== generation ||
          inputOwner.run !== run || inputOwner.active !== active || !inputOwner.current()) {
        let retired = false;
        const current = () => {
          if (retired) return false;
          const valid = connection !== null && connection === client.connectionId && scope === inputScope &&
            generation === client.appGeneration && run === client.statuses.get(pane)?.run_id && active === client.activePaneId &&
            (inGraph || view?.terminalVisible?.() !== false) &&
            (typeof document === 'undefined' || !document.hidden) && graphView === inGraph &&
            (!inGraph || graphActive === pane && graphPanes.includes(pane));
          if (!valid) retired = true;
          return valid;
        };
        inputOwner = { pane, connection, scope, graph: inGraph, generation, run, active, current };
      }
      const current = inputOwner.current;
      if (!current()) return;
      try { client.input(pane, typeof value === 'string' ? new TextEncoder().encode(value) : value, current); }
      catch (error) { client.report(error); }
    },
  };
}
