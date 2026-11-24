import type { GraphArrangement, GraphLocation, GraphPosition, GraphWorkspace } from './agent-graph';
import type { UUID } from './protocol';

interface GraphOrigin {
  location: GraphLocation;
  point: GraphPosition;
}

export interface GraphMovement {
  base_revision: number;
  workspace?: UUID;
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

export function captureMovement(
  placement: GraphArrangement, moves: readonly GraphPosition[], workspace?: UUID,
): GraphMovement | undefined {
  if (!moves.length) return;
  const byPane = locations(placement.workspaces);
  const seen = new Set<UUID>();
  const origins: GraphOrigin[] = [];
  for (const move of moves) {
    const location = byPane.get(move.pane_id), point = placement.positions.get(move.pane_id);
    if (!location || !point || seen.has(move.pane_id)
        || workspace !== undefined && location.workspace_id !== workspace) return;
    seen.add(move.pane_id);
    origins.push({ location, point });
  }
  return { base_revision: placement.revision, workspace, origins, moves };
}

export function sameMovementOrigin(intent: GraphMovement, latest: GraphArrangement): boolean {
  const byPane = locations(latest.workspaces);
  if (intent.workspace !== undefined) {
    if (!latest.frames.has(intent.workspace)) return false;
    const current = [...latest.positions.keys()].filter(pane => byPane.get(pane)?.workspace_id === intent.workspace);
    if (current.length !== intent.origins.length) return false;
  }
  return intent.origins.every(({ location, point }) => {
    const id = location.pane_id, next = byPane.get(id), current = latest.positions.get(id);
    return next?.workspace_id === location.workspace_id && next.tab_id === location.tab_id
      && current?.x === point.x && current.y === point.y;
  });
}
