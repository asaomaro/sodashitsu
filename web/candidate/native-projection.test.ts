import { describe, expect, it } from 'vitest';
import type { Document } from '../src/protocol';
import { projectNativeState } from './native-projection';

describe('native snapshot projection', () => {
  it('preserves native ordering, identities and split layout without inventing facts', () => {
    const document: Document = { schema_version: 1, snapshot: { saved_ms: 0,
      groups: [], focus: { workspace_id: 'w', tab_id: 't', pane_id: 'b' },
      workspaces: [{ id: 'w', label: 'work', cwd: '/work', project_dir: null, group_id: null,
        active_tab_id: 't', tabs: [{ id: 't', label: 'tab', focused_pane_id: 'b', zoomed_pane_id: null,
          layout: { kind: 'split', id: 's', direction: 'down', ratio: 0.4,
            first: { kind: 'pane', pane_id: 'a' }, second: { kind: 'pane', pane_id: 'b' } },
          panes: [{ id: 'a', label: null, content: { kind: 'terminal', cwd: '/work', shell: '/bin/sh' } },
            { id: 'b', label: null, content: { kind: 'terminal', cwd: '/work', shell: '/bin/sh' } }], views: [] }] }] } };
    const result = projectNativeState(document);
    expect(result.panes.map(({ tabId, pane }) => [tabId, pane.id])).toEqual([['t', 'a'], ['t', 'b']]);
    expect(result.tabs[0]?.layout).toEqual({ type: 'split', id: 's', dir: 'down', ratio: 0.4,
      a: { type: 'pane', paneId: 'a' }, b: { type: 'pane', paneId: 'b' } });
    expect(result.focus).toEqual(document.snapshot.focus);
    expect(result).not.toHaveProperty('host');
  });
});
