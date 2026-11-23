import { integer, object, ProtocolError, text, uuid, workspacePaneLimit, type UUID } from './protocol';

export interface GraphLocation {
  workspace_id: UUID;
  tab_id: UUID;
  pane_id: UUID;
}

export interface GraphPane {
  pane_id: UUID;
  label: string | null;
  kind: 'terminal' | 'app';
  run_id: UUID | null;
  agent: 'claude' | 'codex' | 'copilot' | null;
  subagents: { count: number; count_incomplete: boolean } | null;
}

export interface GraphTab {
  tab_id: UUID;
  label: string;
  panes: GraphPane[];
}

export interface GraphWorkspace {
  workspace_id: UUID;
  label: string;
  group_id: UUID | null;
  tabs: GraphTab[];
}

function collection(value: unknown, allowEmpty: boolean): unknown[] {
  if (!Array.isArray(value) || value.length > workspacePaneLimit || !allowEmpty && !value.length) {
    throw new ProtocolError();
  }
  return value;
}

function label(value: unknown): string {
  return text(value, 16 * 1024);
}

export function localGraph(value: unknown): GraphWorkspace[] {
  const { workspaces } = object(value, ['workspaces']);
  const ids = new Set<UUID>();
  const groupIds = new Set<UUID>();
  let paneCount = 0;
  const readId = (value: unknown): UUID => {
    const id = uuid(value);
    if (ids.has(id)) throw new ProtocolError();
    ids.add(id);
    return id;
  };
  const graph = collection(workspaces, true).map(rawWorkspace => {
    const workspace = object(rawWorkspace, ['workspace_id', 'label', 'group_id', 'tabs']);
    const group = workspace.group_id === null ? null : uuid(workspace.group_id);
    if (group) groupIds.add(group);
    return {
      workspace_id: readId(workspace.workspace_id),
      label: label(workspace.label),
      group_id: group,
      tabs: collection(workspace.tabs, false).map(rawTab => {
        const tab = object(rawTab, ['tab_id', 'label', 'panes']);
        return {
          tab_id: readId(tab.tab_id),
          label: label(tab.label),
          panes: collection(tab.panes, false).map((rawPane): GraphPane => {
            if (++paneCount > workspacePaneLimit) throw new ProtocolError();
            const row = object(rawPane, ['pane_id', 'label', 'kind', 'run_id', 'agent', 'subagents']);
            const { kind, agent } = row;
            if (kind !== 'terminal' && kind !== 'app') throw new ProtocolError();
            if (agent !== null && agent !== 'claude' && agent !== 'codex' && agent !== 'copilot') throw new ProtocolError();
            const run = row.run_id === null ? null : uuid(row.run_id);
            if ((kind === 'app' && run !== null) || (run === null && (agent !== null || row.subagents !== null))) {
              throw new ProtocolError();
            }
            let subagents: GraphPane['subagents'] = null;
            if (row.subagents !== null) {
              const result = object(row.subagents, ['count', 'count_incomplete']);
              if (agent !== 'claude' || typeof result.count_incomplete !== 'boolean') throw new ProtocolError();
              subagents = { count: integer(result.count, 0, 256), count_incomplete: result.count_incomplete };
            }
            return { pane_id: readId(row.pane_id), label: row.label === null ? null : label(row.label),
              kind, run_id: run, agent, subagents };
          }),
        };
      }),
    };
  });
  if ([...groupIds].some(id => ids.has(id))) throw new ProtocolError();
  return graph;
}
