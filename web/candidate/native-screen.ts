import { Client, OperationError } from '../src/client';
import { capture, type Run } from '../src/pane-transfer';
import type { Document } from '../src/protocol';

export type Selection = { workspaceId: string | null; tabId: string | null; paneId: string | null };
export function nativeScreenProjection(client: Client, selection: Selection, sourcePane: string):
  { document: Document; expected: Parameters<typeof capture>[1] } {
  const document = client.state, workspace = document?.snapshot.workspaces.find(w => w.id === selection.workspaceId);
  const tab = workspace?.tabs.find(t => t.id === selection.tabId);
  if (!document || !workspace || !tab || !tab.panes.some(p => p.id === sourcePane && p.content.kind === 'terminal') ||
      tab.zoomed_pane_id && tab.zoomed_pane_id !== sourcePane) throw new OperationError('target_changed');
  const terminal_ids = tab.panes.filter(p => p.content.kind === 'terminal').map(p => p.id).sort();
  const visible = tab.zoomed_pane_id ? [tab.zoomed_pane_id] : terminal_ids;
  const runs: Run[] = [];
  for (const id of visible) {
    const status = client.statuses.get(id);
    if (!status) throw new OperationError('target_changed');
    if (status.status === 'running') {
      if (!status.run_id || !client.canResize(id, status.run_id)) throw new OperationError('target_changed');
      runs.push({ pane_id: id, run_id: status.run_id });
    }
  }
  runs.sort((a, b) => a.pane_id.localeCompare(b.pane_id));
  return { document, expected: { workspace_id: workspace.id, tab_id: tab.id, selected_pane_id: sourcePane,
    layout: structuredClone(tab.layout), zoomed_pane_id: tab.zoomed_pane_id, terminal_ids, visible_runs: runs,
    input: runs.find(run => run.pane_id === sourcePane) ?? null, saved_focus: document.snapshot.focus } };
}
