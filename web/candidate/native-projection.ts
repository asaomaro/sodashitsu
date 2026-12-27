import type { CodexChildren } from '../src/codex-children';
import type { ConversationSource } from '../src/agent-conversation';
import type { SubagentSnapshot } from '../src/agent-subagents';
import type { DisplayRow } from '../src/agent-display';
import { agentStartLabel, type LayoutNode, type SessionSnapshot, type HostInfo } from '@sodashitsu/protocol';
import type { Document, Layout, Pane, PaneStatus, Snapshot, Tab, Workspace } from '../src/protocol';
import type { OrganizationItems } from '../src/organization-items';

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

/** Remove the app anchor from work layout without changing any saved split or UUID. */
export function workLayout(layout:Layout,appPane:string):LayoutNode|null {
  if(layout.kind==='pane')return layout.pane_id===appPane ? null : projectLayout(layout);
  const a=workLayout(layout.first,appPane),b=workLayout(layout.second,appPane);
  if(!a)return b;if(!b)return a;
  return {type:'split',id:layout.id,dir:layout.direction,ratio:layout.ratio,a,b};
}

export function projectNativeState(document: Document): NativeProjection {
  const tabs: NativeProjection['tabs'] = [], panes: NativeProjection['panes'] = [];
  for (const workspace of document.snapshot.workspaces) {
    for (const tab of workspace.tabs) {
      const app=tab.app_perspective ? tab.panes.find(p=>p.content.kind==='app') : undefined;
      tabs.push({ workspaceId: workspace.id, tab, layout: app ? (workLayout(tab.layout,app.id) ?? projectLayout(tab.layout)) : projectLayout(tab.layout) });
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
  organization?: OrganizationItems | null;
  agentDisplay?: ReadonlyMap<string, DisplayRow>;
  subagents?: ReadonlyMap<string, { instance: string; snapshot: SubagentSnapshot | CodexChildren }>;
  reports?: ReadonlyMap<string, ConversationSource & { run_id: string; workspace_id: string }>;
  reportedMetadata?: ReadonlyMap<string, Record<string, string>>;
}

/** A known status takes precedence over any retained frame or display observation. */
export function currentAgentRun(status: PaneStatus | undefined, row: DisplayRow | undefined, workspace: string | undefined, pane: string): string | null {
  if (status) return status.pane_id === pane && status.status === 'running' ? status.run_id : null;
  return row && row.pane_id === pane && row.workspace_id === workspace ? row.run_id : null;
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
  const organization = facts.organization;
  if (organization) {
    for (const key of Object.keys(groups)) groups[key] = [];
    ungrouped.length = 0;
    const workspaceFacts = new Map(organization.workspaces.map(w => [w.workspace_id, w]));
    for (const container of organization.containers) {
      const list = container.group_id === null ? ungrouped : groups[container.group_id]!;
      for (const id of container.items) { const fact = workspaceFacts.get(id)!; list.push(fact.repo_key && fact.representative ? `r:${fact.repo_key}` : `w:${id}`); }
    }
  }
  const top: NonNullable<SessionSnapshot['layout']>['top'] = native.groups.map(group => `g:${group.id}`);
  const ungroupedAt = document.ungrouped_before_group_id
    ? top.indexOf(`g:${document.ungrouped_before_group_id}`) : -1;
  top.splice(ungroupedAt < 0 ? top.length : ungroupedAt, 0, 'u');
  return {
    protocol: null, serverVersion: facts.serverVersion, host: facts.host,
    limits: facts.scrollbackLines === null ? null : { scrollbackLines: facts.scrollbackLines },
    workspaces: native.workspaces.map(w => ({ id: w.id, label: w.label, cwd: w.cwd,
      ...(w.project_dir === null ? {} : { projectDir: w.project_dir }),
      ...(facts.reportedMetadata?.get(w.id) ? { tokens: facts.reportedMetadata.get(w.id) } : {}),
      tabIds: w.tabs.map(t => t.id), activeTabId: w.active_tab_id, groupId: w.group_id,
      git: (() => { const fact = organization?.workspaces.find(item => item.workspace_id === w.id); return fact ? {
        branch: fact.branch, ahead: null, behind: null, repoKey: fact.repo_key, worktreeKey: fact.worktree_key,
        isLinkedWorktree: fact.is_main === null ? null : !fact.is_main,
      } : undefined; })(), representative: organization?.workspaces.find(item => item.workspace_id === w.id)?.representative, autoLabel: null })),
    groups: native.groups,
    layout: { top, groups, ungrouped },
    focus: (() => {
      if (native.focus) {
        return { workspaceId: native.focus.workspace_id, tabId: native.focus.tab_id, paneId: native.focus.pane_id };
      }
      const firstWs = native.workspaces[0];
      const firstTab = firstWs?.tabs.find(t => t.id === firstWs.active_tab_id) ?? firstWs?.tabs[0];
      if (firstWs && firstTab) {
        return { workspaceId: firstWs.id, tabId: firstTab.id, paneId: firstTab.focused_pane_id };
      }
      return null;
    })(),
    tabs: native.tabs.map(({ workspaceId, tab, layout }) => {
      const ws = native.workspaces.find(w => w.id === workspaceId);
      const tabIndex = ws ? ws.tabs.findIndex(t => t.id === tab.id) : 0;
      const effectiveLabel = tab.label && tab.label.trim().length > 0 ? tab.label : String(Math.max(1, tabIndex + 1));
      return { id: tab.id, workspaceId, label: effectiveLabel,
      layout, focusedPaneId: tab.focused_pane_id, zoomedPaneId: tab.zoomed_pane_id, sizeOwnerClientId: null,
      ...(()=>{const pane=tab.app_perspective ? tab.panes.find(p=>p.content.kind==='app') : undefined;
        if(!pane || pane.content.kind!=='app' || !tab.app_perspective)return {};
        return {nativeApp:{paneId:pane.id,instanceId:pane.content.binding.id,extensionKey:pane.content.binding.extension_key,perspective:tab.app_perspective},displayPaneId:pane.id};})(),
      views:tab.views.map(v=>({id:v.id,extensionKey:v.extension_key,viewId:v.view_id,display:v.id.replaceAll('-',''),paneId:v.pane_id,target:v.target,placement:v.placement})),
    }; }),
    panes: native.panes.map(({ tabId, pane }) => {
      const status = facts.statuses.get(pane.id), observed = facts.frames.get(pane.id);
      const frame = status?.status === 'running' && status.run_id === observed?.header.run_id ? observed : undefined;
      return { id: pane.id, tabId, label: pane.label,
        ...(pane.content.kind==='app' ? {virtual:true as const} : {}),
        ...(facts.reportedMetadata?.get(pane.id) ? { tokens: facts.reportedMetadata.get(pane.id) } : {}),
        cwd: pane.content.kind === 'terminal' ? pane.content.cwd : null,
        shell: pane.content.kind === 'terminal' ? pane.content.shell : null,
        cols: frame?.header.cols ?? null, rows: frame?.header.rows ?? null,
        status: status?.status === 'running' ? 'running' : status?.status === 'failed' ? 'failed' : 'unknown',
        failure: status?.status === 'failed' ? status.error : null, busy: null,
        title: frame?.header.metadata.title ?? null, rightClick: null,
        agent: (() => { const row=facts.agentDisplay?.get(pane.id), workspace=native.tabs.find(t=>t.tab.id===tabId)?.workspaceId; const run=currentAgentRun(status,row,workspace,pane.id); if (!row || row.workspace_id!==workspace || row.run_id!==run || row.status==='unknown') return undefined; if(row.status==='absent') return null; if(row.status!=='observed') return undefined; const a=row.agent; return {instanceId:a.id,kind:a.kind,label:agentStartLabel(a.kind),state:a.state,since:a.since_ms,completionSeq:a.completion_seq,serverSeenSeq:a.seen_seq,verified:a.kind==='claude'||a.kind==='codex',...(a.name?{name:a.name}:{}), ...(() => { const entry=facts.subagents?.get(pane.id), value=entry?.snapshot, report=facts.reports?.get(pane.id); return entry?.instance===a.id && value && 'provider' in value && value.source && report && report.workspace_id===workspace && report.run_id===run && report.kind===value.source.kind && report.session_id===value.source.session_id && a.kind===value.source.kind && (value.provider==='codex'||value.history_available===true) ? {canRequestChildHistory:true} : {}; })(), ...(() => { const entry=facts.subagents?.get(pane.id), value=entry?.snapshot; return entry?.instance===a.id && value?.count !== null && value !== undefined ? { subagents: { count:value.count, countIncomplete:value.count_incomplete, listTruncated:value.list_truncated, ...('provider' in value ? {countBasis:'alive' as const,canRequestHistory:!!value.source&&(value.provider==='codex'||value.history_available===true)} : {}), items:value.agents.map(child=>({id:child.agent_id,...(child.agent_type===null?{}:{type:child.agent_type}),...('description' in child && child.description!==null?{description:child.description}:{}),state:'state' in child ? child.state : 'unknown' as const,...('model' in child && child.model!==null ? {model:child.model,modelBasis:child.model_basis ?? undefined} : {}),...('reasoning_effort' in child && child.reasoning_effort!==null ? {reasoningEffort:child.reasoning_effort,reasoningEffortBasis:child.reasoning_effort_basis ?? undefined} : {}),...('provider' in value ? (value.source && value.provider==='codex' && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(child.agent_id) && child.agent_id!=='00000000-0000-0000-0000-000000000000' ? {canRequestTranscript:true,canRequestUsage:true,reportRevision:value.source.report_revision} : value.source && value.provider!=='codex' && 'transcript_available' in child && 'usage_available' in child ? {canRequestTranscript:child.transcript_available===true,canRequestUsage:child.usage_available===true,reportRevision:value.source.report_revision} : {}) : value.report_revision?{canRequestTranscript:true,canRequestUsage:true,reportRevision:value.report_revision}:{}),...('birth_witness' in child && typeof child.birth_witness==='string' ? {birthWitness:child.birth_witness} : {}),...(child.started_at_ms===null?{}:{startedAt:child.started_at_ms})})) } } : {}; })()}; })(), agentSession: (() => { const report = facts.reports?.get(pane.id), row=facts.agentDisplay?.get(pane.id), workspace=native.tabs.find(t=>t.tab.id===tabId)?.workspaceId; const run=currentAgentRun(status,row,workspace,pane.id); return report && report.workspace_id === workspace && report.run_id === run ? { kind: report.kind, sessionId: report.session_id } : undefined; })() };
    }),
  };
}
