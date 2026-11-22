import { uuid, type Document, type Pane, type UUID } from './protocol';

const marker = 'soda-native-agent';

export interface DesktopAgentTarget {
  readonly workspace_id: UUID;
  readonly pane_id: UUID;
  readonly run_id: UUID;
}

/** Undefined opens the ordinary app. Null is an invalid dedicated launch. */
export function desktopAgentTarget(fragment: string): DesktopAgentTarget | null | undefined {
  const params = new URLSearchParams(fragment.slice(1));
  if (!params.has(marker)) return undefined;
  if (params.size !== 3 || !params.has('pane') || !params.has('run')) return null;
  try {
    return { workspace_id: uuid(params.get(marker)), pane_id: uuid(params.get('pane')), run_id: uuid(params.get('run')) };
  } catch {
    return null;
  }
}

export function desktopAgentPane(state: Document | null, target: DesktopAgentTarget): Pane | undefined {
  const workspace = state?.snapshot.workspaces.find(item => item.id === target.workspace_id);
  for (const tab of workspace?.tabs ?? []) {
    const pane = tab.panes.find(item => item.id === target.pane_id && item.content.kind === 'terminal');
    if (pane) return pane;
  }
}
