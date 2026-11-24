import type { GraphArrangement, GraphLocation, GraphPosition, GraphWorkspace } from './agent-graph';
import type { UUID } from './protocol';

interface GraphOrigin {
  location: GraphLocation;
  point: GraphPosition;
}

export type GraphMoveScope =
  | { kind: 'workspace'; id: UUID }
  | { kind: 'worktree'; key: string };

export interface GraphMovement {
  base_revision: number;
  scope?: GraphMoveScope;
  origins: readonly GraphOrigin[];
  moves: readonly GraphPosition[];
}

function locations(workspaces: readonly GraphWorkspace[]): ReadonlyMap<UUID, GraphLocation> {
  const byPane = new Map<UUID, GraphLocation>();
  for (const workspace of workspaces) {
    for (const tab of workspace.tabs) {
      for (const pane of tab.panes) {
        byPane.set(pane.pane_id, {
          workspace_id: workspace.workspace_id, tab_id: tab.tab_id, pane_id: pane.pane_id,
        });
      }
    }
  }
  return byPane;
}

export function worktreeMovementPoints(placement: GraphArrangement, key: string): readonly GraphPosition[] | undefined {
  const frame = placement.worktreeFrames.find(frame => frame.key === key);
  if (!frame) return;
  const workspaces = new Set(frame.workspace_ids);
  const points: GraphPosition[] = [];
  for (const [id, location] of locations(placement.workspaces)) {
    if (!workspaces.has(location.workspace_id)) continue;
    const point = placement.positions.get(id);
    // The server accepts a maximum of 64 moves in one revision.
    if (!point || points.length === 64) return;
    points.push(point);
  }
  return points.length ? points : undefined;
}

export function captureMovement(
  placement: GraphArrangement, moves: readonly GraphPosition[], scope?: GraphMoveScope,
): GraphMovement | undefined {
  if (!moves.length) return;
  const byPane = locations(placement.workspaces);
  const seen = new Set<UUID>();
  const origins: GraphOrigin[] = [];
  for (const move of moves) {
    const location = byPane.get(move.pane_id), point = placement.positions.get(move.pane_id);
    if (!location || !point || seen.has(move.pane_id)
        || scope?.kind === 'workspace' && location.workspace_id !== scope.id) return;
    seen.add(move.pane_id);
    origins.push({ location, point });
  }
  const intent = { base_revision: placement.revision, scope, origins, moves };
  return scope?.kind !== 'worktree' || currentWorktree(intent, placement) ? intent : undefined;
}

export function sameMovementOrigin(intent: GraphMovement, latest: GraphArrangement): boolean {
  const byPane = locations(latest.workspaces);
  const scope = intent.scope;
  if (scope?.kind === 'workspace') {
    if (!latest.frames.has(scope.id)) return false;
    const current = [...latest.positions.keys()].filter(pane => byPane.get(pane)?.workspace_id === scope.id);
    if (current.length !== intent.origins.length) return false;
  }
  if (scope?.kind === 'worktree' && !currentWorktree(intent, latest)) return false;
  return intent.origins.every(({ location, point }) => {
    const id = location.pane_id, next = byPane.get(id), current = latest.positions.get(id);
    return next?.workspace_id === location.workspace_id && next.tab_id === location.tab_id
      && current?.x === point.x && current.y === point.y;
  });
}

function currentWorktree(intent: GraphMovement, placement: GraphArrangement): boolean {
  if (intent.scope?.kind !== 'worktree') return false;
  const points = worktreeMovementPoints(placement, intent.scope.key);
  if (!points || points.length !== intent.origins.length) return false;
  const members = new Set(points.map(point => point.pane_id));
  return intent.origins.every(({ location }) => members.has(location.pane_id));
}
