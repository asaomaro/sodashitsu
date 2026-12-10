import type { Document } from '../src/protocol';
import { OperationError } from '../src/client';
import type { ClosePreparation } from '@sodashitsu/client-core';

type Kind = ClosePreparation['kind'];
/** Resolve the requested object without changing the user's view or claiming a terminal lease. */
export function closeTarget(document: Document, kind: Kind, id: string) {
  const workspace = document.snapshot.workspaces.find(workspace =>
    kind === 'workspace' ? workspace.id === id : workspace.tabs.some(tab =>
      kind === 'tab' ? tab.id === id : tab.panes.some(pane => pane.id === id)));
  const tab = workspace?.tabs.find(tab => kind === 'workspace' ? tab.id === workspace.active_tab_id :
    kind === 'tab' ? tab.id === id : tab.panes.some(pane => pane.id === id));
  if (!workspace || !tab) throw new OperationError('target_changed');
  const terminalIds = tab.panes.filter(pane => pane.content.kind === 'terminal').map(pane => pane.id).sort();
  const visible = tab.zoomed_pane_id ? terminalIds.filter(pane => pane === tab.zoomed_pane_id) : terminalIds;
  const preferred = tab.zoomed_pane_id ?? tab.focused_pane_id;
  const selected = kind === 'pane' ? id : visible.includes(preferred) ? preferred : visible[0];
  if (!selected || !visible.includes(selected)) throw new OperationError(kind === 'pane' ? 'close_pane_unavailable' : 'target_changed');
  return { workspace, tab, selected, terminalIds, preferred };
}
