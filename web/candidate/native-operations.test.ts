import { describe, expect, it, vi } from 'vitest';
import type { SessionSnapshot } from '@sodashitsu/protocol';
import type { Client } from '../src/client';
import { nativeConnection } from './native-connection';

describe('native workspace operation bridge', () => {
  it('persists workspace focus through the pane belonging to the current snapshot', async () => {
    const snapshot = { workspaces: [{ id: 'w', activeTabId: 't' }], tabs: [{ id: 't', focusedPaneId: 'p' }], panes: [{ id: 'p' }] } as SessionSnapshot;
    const edit = vi.fn(async () => ({ updated: true }));
    const client = { connectionId: 'c', edit, refreshState: vi.fn(async () => {}),
      state: { snapshot: { focus: { pane_id: 'p' } } } } as unknown as Client;
    const port = nativeConnection(client, { active: () => null, frame: () => undefined, snapshot: () => snapshot });
    await port.request('workspace.focus', { workspaceId: 'w' });
    expect(edit).toHaveBeenCalledWith({ op: 'focus_pane', pane_id: 'p' });
    expect(client.refreshState).toHaveBeenCalledOnce();
  });

  it('preserves the pane set confirmed before a tab close', async () => {
    const edit = vi.fn(async () => ({ closed: true }));
    const client = { connectionId: 'c', edit, refreshState: vi.fn(async () => {}) } as unknown as Client;
    const port = nativeConnection(client);
    await expect(port.request('tab.close', { tabId: 't' })).rejects.toMatchObject({ code: 'confirmation_required' });
    expect(edit).not.toHaveBeenCalled();
    await port.request('tab.close', { tabId: 't', expectedPaneIds: ['a', 'b'] });
    expect(edit).toHaveBeenCalledWith({ op: 'close_tab', tab_id: 't', expected_pane_ids: ['a', 'b'] });
  });

  it('does not report success if the connection retires after an accepted mutation', async () => {
    const client = { connectionId: 'c' as string | null, edit: vi.fn(async () => { client.connectionId = null; }),
      refreshState: vi.fn(async () => {}) };
    const port = nativeConnection(client as unknown as Client);
    await expect(port.request('pane.rename', { paneId: 'p', label: 'name' })).rejects.toMatchObject({ code: 'outcome_unknown' });
  });

  it('uses observed run status for follow and returns only the refreshed created pane', async () => {
    const old = { id: 'old', tabId: 't' }, added = { id: 'new', tabId: 't' };
    const snapshot = { workspaces: [{ id: 'w', activeTabId: 't', tabIds: ['t'] }],
      tabs: [{ id: 't', workspaceId: 'w', focusedPaneId: 'old', layout: { type: 'split', id: 's', dir: 'right', ratio: 0.5,
        a: { type: 'pane', paneId: 'old' }, b: { type: 'pane', paneId: 'new' } } }], panes: [old, added] } as SessionSnapshot;
    const launch = vi.fn(async () => ({ workspace_id: 'w', tab_id: 't', pane_id: 'new', split_id: 's', cwd_fallback: false }));
    const client = { connectionId: 'c', launch, refreshState: vi.fn(async () => {}),
      observeArrangementPaneStatus: vi.fn(async () => ({ pane_id: 'old', run_id: 'last-run', status: 'exited' })) } as unknown as Client;
    const port = nativeConnection(client, { active: () => 'old', frame: () => undefined, snapshot: () => snapshot });
    const result = await port.request('pane.split', { paneId: 'old', direction: 'right', newCwd: { policy: 'follow' } });
    expect(launch).toHaveBeenCalledWith({ kind: 'split_pane', pane_id: 'old', direction: 'right', ratio: 0.5 },
      { policy: 'follow', source: { pane_id: 'old', run_id: 'last-run', running: false } });
    expect(result.pane.id).toBe('new');
  });
});
