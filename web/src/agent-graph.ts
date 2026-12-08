import { agentKinds, agentName, type AgentKind } from './agent-observation';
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
  agent: 'claude' | 'codex' | 'copilot' | 'agy' | 'muse' | null;
  subagents: { count: number; count_incomplete: boolean } | null;
  named_agent?: { id: UUID; kind: AgentKind; name: string; expires_at: number; fresh_for_ms: number; deadline: number };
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

export function localGraph(value: unknown, started = performance.now()): GraphWorkspace[] {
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
            const hasName = !!rawPane && typeof rawPane === 'object' && Object.hasOwn(rawPane, 'named_agent');
            const row = object(rawPane, hasName ? ['pane_id', 'label', 'kind', 'run_id', 'agent', 'subagents', 'named_agent'] : ['pane_id', 'label', 'kind', 'run_id', 'agent', 'subagents']);
            const { kind, agent } = row;
            if (kind !== 'terminal' && kind !== 'app') throw new ProtocolError();
            if (agent !== null && agent !== 'claude' && agent !== 'codex' && agent !== 'copilot' && agent !== 'agy' && agent !== 'muse') throw new ProtocolError();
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
            const paneId = readId(row.pane_id);
            let named_agent: GraphPane['named_agent'];
            if (hasName) {
              const named = object(row.named_agent, ['id', 'kind', 'name', 'expires_at', 'fresh_for_ms']);
              const id = uuid(named.id), workspaceId = uuid(workspace.workspace_id);
              if (kind !== 'terminal' || run === null || new Set([workspaceId, paneId, run, id]).size !== 4 ||
                  typeof named.kind !== 'string' || !agentKinds.includes(named.kind as AgentKind)) throw new ProtocolError();
              const fresh_for_ms = integer(named.fresh_for_ms, 1, 5000);
              named_agent = { id, kind: named.kind as AgentKind, name: agentName(named.name),
                expires_at: integer(named.expires_at, 1, Number.MAX_SAFE_INTEGER), fresh_for_ms, deadline: started + fresh_for_ms };
            }
            return { pane_id: paneId, ...(named_agent ? {named_agent} : {}), label: row.label === null ? null : label(row.label),
              kind, run_id: run, agent, subagents };
          }),
        };
      }),
    };
  });
  if ([...groupIds].some(id => ids.has(id))) throw new ProtocolError();
  return graph;
}
export interface GraphPosition {
  pane_id: UUID;
  x: number;
  y: number;
}

interface GraphFrameBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface GraphWorkspaceFrame extends GraphFrameBounds {
  workspace_id: UUID;
}

export interface GraphWorktreeFrame extends GraphFrameBounds {
  key: string;
  workspace_ids: UUID[];
}

export interface GraphArrangement {
  revision: number;
  workspaces: GraphWorkspace[];
  positions: ReadonlyMap<UUID, GraphPosition>;
  frames: ReadonlyMap<UUID, GraphWorkspaceFrame>;
  worktreeFrames: readonly GraphWorktreeFrame[];
  unplaced: ReadonlySet<UUID>;
}

export interface GraphMove {
  base_revision: number;
  worktree_key?: string;
  moves: readonly GraphPosition[];
}

function bounded(value: unknown, min: number, max: number): number {
  if (typeof value !== 'number' || !Number.isFinite(value) || value < min || value > max) {
    throw new ProtocolError();
  }
  return value;
}

const coordinateLimit = 1_000_000;
const frameBounds = coordinateLimit + 320;

function frameRectangle(fields: Record<string, unknown>): GraphFrameBounds {
  const x = bounded(fields.x, -frameBounds, frameBounds);
  const y = bounded(fields.y, -frameBounds, frameBounds);
  const width = bounded(fields.width, 1, frameBounds - x);
  const height = bounded(fields.height, 1, frameBounds - y);
  return { x, y, width, height };
}

function worktreeFrames(value: unknown, workspaces: readonly GraphWorkspace[], frames: ReadonlyMap<UUID, GraphWorkspaceFrame>): GraphWorktreeFrame[] {
  const ungrouped = new Set(workspaces.map(workspace => workspace.workspace_id));
  const keys = new Set<string>();
  return collection(value, true).map(raw => {
    const fields = object(raw, ['key', 'workspace_ids', 'x', 'y', 'width', 'height']);
    const key = text(fields.key, 43);
    if (!/^[A-Za-z0-9_-]{43}$/.test(key) || keys.has(key)) throw new ProtocolError();
    keys.add(key);
    const members = collection(fields.workspace_ids, false).map(uuid);
    if (members.length < 2) throw new ProtocolError();
    const outer = frameRectangle(fields);
    let hasFrame = false;
    for (const member of members) {
      if (!ungrouped.delete(member)) throw new ProtocolError();
      const child = frames.get(member);
      if (!child) continue;
      hasFrame = true;
      if (child.x < outer.x || child.y < outer.y
          || child.x + child.width > outer.x + outer.width + 1e-8
          || child.y + child.height > outer.y + outer.height + 1e-8) throw new ProtocolError();
    }
    if (!hasFrame) throw new ProtocolError();
    return { key, workspace_ids: members, ...outer };
  });
}

export function graphArrangement(value: unknown, started = performance.now()): GraphArrangement {
  const fields = object(value, ['workspaces', 'revision', 'positions', 'frames', 'worktree_frames', 'unplaced']);
  const workspaces = localGraph({ workspaces: fields.workspaces }, started);
  const revision = integer(fields.revision, 0, Number.MAX_SAFE_INTEGER);
  const paneWorkspace = new Map<UUID, UUID>();
  for (const workspace of workspaces) {
    for (const tab of workspace.tabs) {
      for (const pane of tab.panes) paneWorkspace.set(pane.pane_id, workspace.workspace_id);
    }
  }

  const positions = new Map<UUID, GraphPosition>();
  const framed = new Set<UUID>();
  for (const raw of collection(fields.positions, true)) {
    const { pane_id, x, y } = object(raw, ['pane_id', 'x', 'y']);
    const paneId = uuid(pane_id);
    const workspace = paneWorkspace.get(paneId);
    if (workspace === undefined || positions.has(paneId)) throw new ProtocolError();
    framed.add(workspace);
    positions.set(paneId, {
      pane_id: paneId,
      x: bounded(x, -coordinateLimit, coordinateLimit),
      y: bounded(y, -coordinateLimit, coordinateLimit),
    });
  }
  const unplaced = new Set<UUID>();
  for (const value of collection(fields.unplaced, true)) {
    const paneId = uuid(value);
    if (!paneWorkspace.has(paneId) || positions.has(paneId) || unplaced.has(paneId)) throw new ProtocolError();
    unplaced.add(paneId);
  }
  if (positions.size + unplaced.size !== paneWorkspace.size) throw new ProtocolError();

  const frames = new Map<UUID, GraphWorkspaceFrame>();
  for (const raw of collection(fields.frames, true)) {
    const fields = object(raw, ['workspace_id', 'x', 'y', 'width', 'height']);
    const workspaceId = uuid(fields.workspace_id);
    if (!framed.delete(workspaceId)) throw new ProtocolError();
    frames.set(workspaceId, { workspace_id: workspaceId, ...frameRectangle(fields) });
  }
  if (framed.size) throw new ProtocolError();
  for (const [id, point] of positions) {
    const frame = frames.get(paneWorkspace.get(id)!);
    if (!frame || point.x < frame.x || point.y < frame.y
        || point.x + 200 > frame.x + frame.width + 1e-8
        || point.y + 80 > frame.y + frame.height + 1e-8) {
      throw new ProtocolError();
    }
  }
  return { revision, workspaces, positions, frames, worktreeFrames: worktreeFrames(fields.worktree_frames, workspaces, frames), unplaced };
}
