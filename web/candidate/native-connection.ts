import type { ConnectionPort, LoginResult } from '@sodashitsu/client-core';
import type { LayoutNode, MethodName, ParamsOf, ResultOf, SessionSnapshot } from '@sodashitsu/protocol';
import { Client, OperationError } from '../src/client';
import type { Snapshot } from '../src/protocol';
import type { WorkspaceEdit } from '../src/workspace';
import type { LaunchCwd, LaunchIntent, LaunchReply } from '../src/terminal-launch';
import type { OrganizationRequest } from '../src/workspace-organization';
import { resizeForFrame } from './native-resize';

export interface NativeViewFacts {
  active(): string | null;
  frame(pane: string): Snapshot | undefined;
  onReady?(): void;
  snapshot?(): SessionSnapshot | null;
}
function containsSplit(layout: LayoutNode, id: string): boolean {
  return layout.type === 'split' && (layout.id === id || containsSplit(layout.a, id) || containsSplit(layout.b, id));
}

/** Candidate adapter. Unconnected operations fail rather than reporting success. */
export function nativeConnection(client: Client, view?: NativeViewFacts): ConnectionPort {
  let starting: Promise<void> | null = null;
  let viewing: Promise<void> = Promise.resolve();
  let viewRevision = 0;
  const serialized = new Map<string, Promise<unknown>>();
  function serial<T>(key: string, operation: () => Promise<T>): Promise<T> {
    const connection = client.connectionId;
    if (!connection) return Promise.reject(new OperationError('stale_connection'));
    const scopedKey = `${connection}:${key}`;
    const run = () => {
      if (client.connectionId !== connection) throw new OperationError('stale_connection');
      return operation();
    };
    const previous = serialized.get(scopedKey);
    const result = previous ? previous.then(run, error => {
      if (client.connectionId !== connection) throw new OperationError('stale_connection');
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
      const sourceId = intent.kind === 'split_pane' ? intent.pane_id : newCwd?.policy === 'follow' ? newCwd.sourcePaneId : undefined;
      if (sourceId && !initial.panes.some(p => p.id === sourceId)) throw new OperationError('stale_connection');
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
    if (view && method === 'client.view') {
      const input = params as ParamsOf<'client.view'>;
      const panes = input.visible.map(item => item.paneId);
      const selected = view.active();
      const revision = ++viewRevision;
      viewing = client.view(panes, selected && panes.includes(selected) ? selected : null);
      await viewing;
      if (revision !== viewRevision) throw new OperationError('stale_connection');
      view.onReady?.();
      for (const item of input.visible) {
        const frame = view.frame(item.paneId), status = client.statuses.get(item.paneId);
        if (!frame || !status?.run_id || status.run_id !== frame.header.run_id || !client.canResize(item.paneId, status.run_id)) continue;
        const size = resizeForFrame(item, frame);
        if (!size || size[0] === frame.header.cols && size[1] === frame.header.rows) continue;
        if (revision !== viewRevision) throw new OperationError('stale_connection');
        await client.resize(item.paneId, status.run_id, ...size);
      }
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
      if (!input.workspaceId || input.plugin || input.nativeView) throw new OperationError('unavailable');
      const connection = client.connectionId;
      let { reply, snapshot } = await launch({ kind: 'add_tab', workspace_id: input.workspaceId }, input.newCwd);
      let labelOutcomeUnknown = false;
      if (input.label) {
        try { if (connection !== client.connectionId) throw new OperationError('stale_connection');
          await edit({ op: 'rename_tab', tab_id: reply.tab_id, label: input.label });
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
      await edit({ op: 'focus_pane', pane_id: paneId });
      if (client.state?.snapshot.focus?.pane_id !== paneId) throw new OperationError('focus_changed');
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
      throw new OperationError('confirmation_required');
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
      await organize({ op: 'set_membership', workspace_id: workspace.id, expected_group_id: workspace.groupId,
        destination: group ? { group_id: group.id, expected_label: group.label } : null });
      return {} as ResultOf<M>;
    }
    if (view?.snapshot && method === 'item.move_by') {
      const input = params as ParamsOf<'item.move_by'>, snapshot = view.snapshot(), item = input.item;
      if (!snapshot || item.kind === 'ungrouped') throw new OperationError('unavailable');
      if (item.kind === 'workspace') {
        const workspace = snapshot.workspaces.find(w => w.id === item.workspaceId);
        if (!workspace) throw new OperationError('stale_connection');
        const peers = snapshot.workspaces.filter(w => w.groupId === workspace.groupId);
        const index = peers.findIndex(w => w.id === workspace.id), neighbor = peers[index + (input.direction === 'previous' ? -1 : 1)];
        if (!neighbor) return { moved: false } as ResultOf<M>;
        const result = await organize({ op: 'move_workspace', workspace_id: workspace.id, expected_group_id: workspace.groupId,
          direction: input.direction, expected_neighbor_id: neighbor.id });
        return { moved: result === 'changed' } as ResultOf<M>;
      } else {
        const index = snapshot.groups.findIndex(g => g.id === item.groupId);
        if (index < 0) throw new OperationError('stale_connection');
        const neighbor = snapshot.groups[index + (input.direction === 'previous' ? -1 : 1)];
        if (!neighbor) return { moved: false } as ResultOf<M>;
        const result = await organize({ op: 'move_group', group_id: item.groupId, direction: input.direction, expected_neighbor_id: neighbor.id });
        return { moved: result === 'changed' } as ResultOf<M>;
      }
    }
    throw new Error(`Not connected to native operation: ${method}`);
  }
  return {
    async login(token, method): Promise<LoginResult> {
      if (method && method !== 'token') return { ok: false, reason: 'http_error', status: 501 };
      try {
        await client.authenticate(token);
        return { ok: true };
      } catch (error) {
        if (error instanceof OperationError) {
          if (error.code === 'unauthorized') return { ok: false, reason: 'bad_token' };
          if (error.code === 'forbidden') return { ok: false, reason: 'origin_rejected' };
          if (error.code === 'busy') return { ok: false, reason: 'rate_limited', retryAfterSeconds: null };
        }
        return { ok: false, reason: 'network_error' };
      }
    },
    connect() {
      if (starting) return;
      starting = client.start().catch(error => client.report(error)).finally(() => { starting = null; });
    },
    logout: () => client.logout(),
    request,
    sendInput(pane, value) {
      try { client.input(pane, typeof value === 'string' ? new TextEncoder().encode(value) : value); }
      catch (error) { client.report(error); }
    },
  };
}
