import type { LayoutNode, SessionSnapshot, HostInfo } from '@sodashitsu/protocol';
import type { Document, Layout, Pane, PaneStatus, Snapshot, Tab, Workspace } from '../src/protocol';

/** Domain fields that the native state actually supplies. Other display facts
 * (host, live pane status and dimensions) must be obtained from their owners. */
export interface NativeProjection {
  workspaces: Workspace[];
  tabs: Array<{ workspaceId: string; tab: Tab; layout: LayoutNode }>;
  panes: Array<{ tabId: string; pane: Pane }>;
  groups: Document['snapshot']['groups'];
  focus: Document['snapshot']['focus'];
}

export function projectLayout(layout: Layout): LayoutNode {
  if (layout.kind === 'pane') return { type: 'pane', paneId: layout.pane_id };
  return { type: 'split', id: layout.id, dir: layout.direction, ratio: layout.ratio,
    a: projectLayout(layout.first), b: projectLayout(layout.second) };
}

export function projectNativeState(document: Document): NativeProjection {
  const tabs: NativeProjection['tabs'] = [], panes: NativeProjection['panes'] = [];
  for (const workspace of document.snapshot.workspaces) {
    for (const tab of workspace.tabs) {
      tabs.push({ workspaceId: workspace.id, tab, layout: projectLayout(tab.layout) });
      for (const pane of tab.panes) panes.push({ tabId: tab.id, pane });
    }
  }
  return { workspaces: document.snapshot.workspaces, tabs, panes,
    groups: document.snapshot.groups, focus: document.snapshot.focus };
}

export interface NativeFacts {
  serverVersion: string | null;
  host: HostInfo | null;
  scrollbackLines: number | null;
  statuses: ReadonlyMap<string, PaneStatus>;
  frames: ReadonlyMap<string, Snapshot>;
}

/** Convert only observed facts. Undefined agent/git means not observed, not absent. */
export function projectSession(document: Document, facts: NativeFacts): SessionSnapshot {
  const native = projectNativeState(document);
  const groups = Object.fromEntries(native.groups.map(group => [group.id, [] as string[]]));
  const ungrouped: string[] = [];
  for (const workspace of native.workspaces) {
    const list = workspace.group_id && groups[workspace.group_id];
    (list || ungrouped).push(`w:${workspace.id}`);
  }
  return {
    protocol: null, serverVersion: facts.serverVersion, host: facts.host,
    limits: facts.scrollbackLines === null ? null : { scrollbackLines: facts.scrollbackLines },
    workspaces: native.workspaces.map(w => ({ id: w.id, label: w.label, cwd: w.cwd,
      ...(w.project_dir === null ? {} : { projectDir: w.project_dir }),
      tabIds: w.tabs.map(t => t.id), activeTabId: w.active_tab_id, groupId: w.group_id,
      git: undefined, autoLabel: null })),
    groups: native.groups,
    layout: { top: [...native.groups.map(g => `g:${g.id}`), 'u'], groups, ungrouped },
    focus: native.focus && { workspaceId: native.focus.workspace_id, tabId: native.focus.tab_id, paneId: native.focus.pane_id },
    tabs: native.tabs.map(({ workspaceId, tab, layout }) => ({ id: tab.id, workspaceId, label: tab.label,
      layout, focusedPaneId: tab.focused_pane_id, zoomedPaneId: tab.zoomed_pane_id, sizeOwnerClientId: null })),
    panes: native.panes.map(({ tabId, pane }) => {
      const status = facts.statuses.get(pane.id), observed = facts.frames.get(pane.id);
      const frame = status?.status === 'running' && status.run_id === observed?.header.run_id ? observed : undefined;
      return { id: pane.id, tabId, label: pane.label,
        cwd: pane.content.kind === 'terminal' ? pane.content.cwd : null,
        shell: pane.content.kind === 'terminal' ? pane.content.shell : null,
        cols: frame?.header.cols ?? null, rows: frame?.header.rows ?? null,
        status: status?.status === 'running' ? 'running' : status?.status === 'failed' ? 'failed' : 'unknown',
        failure: status?.status === 'failed' ? status.error : null, busy: null,
        title: frame?.header.metadata.title ?? null, rightClick: null,
        agent: undefined, agentSession: undefined };
    }),
  };
}
