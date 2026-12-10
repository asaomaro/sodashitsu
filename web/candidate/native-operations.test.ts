import { describe, expect, it, vi } from 'vitest';
import type { SessionSnapshot } from '@sodashitsu/protocol';
import type { Client } from '../src/client';
import { nativeConnection } from './native-connection';

function snapshotFixture(value: object): SessionSnapshot {
  return { protocol: null, serverVersion: null, host: null, focus: null, limits: null,
    workspaces: [], tabs: [], panes: [], groups: [], ...value };
}

describe('native workspace operation bridge', () => {
  it('persists workspace focus through the pane belonging to the current snapshot', async () => {
    const snapshot = snapshotFixture({ workspaces: [{ id: 'w', activeTabId: 't' }], tabs: [{ id: 't', focusedPaneId: 'p' }], panes: [{ id: 'p' }] });
    const edit = vi.fn(async () => ({ updated: true }));
    const client = { connectionId: 'c', edit, refreshState: vi.fn(async () => {}),
      state: { snapshot: { focus: { pane_id: 'p' } } } } as unknown as Client;
    const port = nativeConnection(client, { active: () => null, frame: () => undefined, snapshot: () => snapshot });
    await port.request('workspace.focus', { workspaceId: 'w' });
    expect(edit).toHaveBeenCalledWith({ op: 'focus_pane', pane_id: 'p' });
    expect(client.refreshState).toHaveBeenCalledOnce();
  });

  it('captures the display tuple before focus and acknowledges only after commit', async () => {
    const snapshot = snapshotFixture({workspaces:[{id:'w',activeTabId:'t'}],tabs:[{id:'t',focusedPaneId:'p'}],panes:[{id:'p'}]});
    let finish!: () => void;
    const edit=vi.fn(()=>new Promise<{updated:boolean}>(resolve=>{finish=()=>resolve({updated:true});}));
    const seen=vi.fn(async()=>{}),capture=vi.fn(()=>seen);
    const client={connectionId:'c',edit,refreshState:vi.fn(async()=>{}),state:{snapshot:{focus:{pane_id:'p'}}}} as unknown as Client;
    const port=nativeConnection(client,{active:()=>null,frame:()=>undefined,snapshot:()=>snapshot,captureDisplaySeen:capture});
    const focus=port.request('workspace.focus',{workspaceId:'w'});
    expect(capture).toHaveBeenCalledWith('p');expect(seen).not.toHaveBeenCalled();
    finish();await focus;expect(seen).toHaveBeenCalledOnce();
  });

  it('does not bypass the prepared close witness even when pane ids are supplied', async () => {
    const edit = vi.fn(async () => ({ closed: true }));
    const client = { connectionId: 'c', edit, refreshState: vi.fn(async () => {}) } as unknown as Client;
    const port = nativeConnection(client);
    await expect(port.request('tab.close', { tabId: 't' })).rejects.toMatchObject({ code: 'confirmation_required' });
    await expect(port.request('tab.close', { tabId: 't', expectedPaneIds: ['a', 'b'] })).rejects.toMatchObject({ code: 'confirmation_required' });
    expect(edit).not.toHaveBeenCalled();
  });

  it('does not report success if the connection retires after an accepted mutation', async () => {
    const client = { connectionId: 'c' as string | null, edit: vi.fn(async () => { client.connectionId = null; }),
      refreshState: vi.fn(async () => {}) };
    const port = nativeConnection(client as unknown as Client);
    await expect(port.request('pane.rename', { paneId: 'p', label: 'name' })).rejects.toMatchObject({ code: 'outcome_unknown' });
  });

  it('uses observed run status for follow and returns only the refreshed created pane', async () => {
    const old = { id: 'old', tabId: 't' }, added = { id: 'new', tabId: 't' };
    const snapshot = snapshotFixture({ workspaces: [{ id: 'w', activeTabId: 't', tabIds: ['t'] }],
      tabs: [{ id: 't', workspaceId: 'w', focusedPaneId: 'old', layout: { type: 'split', id: 's', dir: 'right', ratio: 0.5,
        a: { type: 'pane', paneId: 'old' }, b: { type: 'pane', paneId: 'new' } } }], panes: [old, added] });
    const launch = vi.fn(async () => ({ workspace_id: 'w', tab_id: 't', pane_id: 'new', split_id: 's', cwd_fallback: false }));
    const client = { connectionId: 'c', launch, refreshState: vi.fn(async () => {}),
      observeArrangementPaneStatus: vi.fn(async () => ({ pane_id: 'old', run_id: 'last-run', status: 'exited' })) } as unknown as Client;
    const port = nativeConnection(client, { active: () => 'old', frame: () => undefined, snapshot: () => snapshot });
    const result = await port.request('pane.split', { paneId: 'old', direction: 'right', newCwd: { policy: 'follow' } });
    expect(launch).toHaveBeenCalledWith({ kind: 'split_pane', pane_id: 'old', direction: 'right', ratio: 0.5 },
      { policy: 'follow', source: { pane_id: 'old', run_id: 'last-run', running: false } });
    expect(result.pane.id).toBe('new');
  });

  it('uses one explicit tab destination and preserves group compare-and-set values', async () => {
    const snapshot = snapshotFixture({ workspaces: [{ id: 'w', label: 'work', groupId: null, tabIds: ['a', 'b', 'c'] }],
      tabs: [{ id: 'a', workspaceId: 'w' }, { id: 'b', workspaceId: 'w' }, { id: 'c', workspaceId: 'w' }],
      panes: [], groups: [{ id: 'g', label: 'old', collapsed: false }] });
    const edit = vi.fn(async () => ({ updated: true })), organize = vi.fn(async () => 'changed');
    const client = { connectionId: 'c', edit, organize, refreshState: vi.fn(async () => {}) } as unknown as Client;
    const port = nativeConnection(client, { active: () => null, frame: () => undefined, snapshot: () => snapshot });
    await port.request('tab.move', { tabId: 'a', beforeId: null });
    expect(edit).toHaveBeenCalledOnce();
    expect(edit).toHaveBeenCalledWith({ op: 'move_tab', tab_id: 'a', before_id: null });
    await port.request('group.rename', { groupId: 'g', label: 'new', expectedLabel: 'shown' });
    expect(organize).toHaveBeenCalledWith({ op: 'rename_group', group_id: 'g', label: 'new', expected_label: 'shown' }, expect.any(Function));
  });

  it('does not send a second split edit while the first result is unresolved', async () => {
    let finish!: () => void;
    const first = new Promise<void>(resolve => { finish = resolve; });
    const edit = vi.fn().mockImplementationOnce(() => first).mockResolvedValue({ updated: true });
    const snapshot = snapshotFixture({ tabs: [{ id: 't', layout: { type: 'split', id: 's', dir: 'right', ratio: 0.5,
      a: { type: 'pane', paneId: 'a' }, b: { type: 'pane', paneId: 'b' } } }], panes: [], workspaces: [], groups: [] });
    const client = { connectionId: 'c', edit, refreshState: vi.fn(async () => {}) } as unknown as Client;
    const port = nativeConnection(client, { active: () => null, frame: () => undefined, snapshot: () => snapshot });
    const one = port.request('layout.set_split_ratio', { tabId: 't', splitId: 's', ratio: 0.4 });
    const two = port.request('layout.set_split_ratio', { tabId: 't', splitId: 's', ratio: 0.6 });
    expect(edit).toHaveBeenCalledTimes(1);
    finish();
    await Promise.all([one, two]);
    expect(edit).toHaveBeenCalledTimes(2);
    expect(edit).toHaveBeenLastCalledWith({ op: 'resize_split', split_id: 's', ratio: 0.6 });
  });

  it('never sends an old queued edit after the connection changes', async () => {
    let finish!: () => void;
    const first = new Promise<void>(resolve => { finish = resolve; });
    const edit = vi.fn().mockImplementationOnce(() => first).mockResolvedValue({ updated: true });
    const snapshot = snapshotFixture({ tabs: [{ id: 't', layout: { type: 'split', id: 's', dir: 'right', ratio: 0.5,
      a: { type: 'pane', paneId: 'a' }, b: { type: 'pane', paneId: 'b' } } }], panes: [], workspaces: [], groups: [] });
    const client = { connectionId: 'old', edit, refreshState: vi.fn(async () => {}) };
    const port = nativeConnection(client as unknown as Client, { active: () => null, frame: () => undefined, snapshot: () => snapshot });
    const one = port.request('layout.set_split_ratio', { tabId: 't', splitId: 's', ratio: 0.4 });
    const two = port.request('layout.set_split_ratio', { tabId: 't', splitId: 's', ratio: 0.6 });
    client.connectionId = 'new';
    const three = port.request('layout.set_split_ratio', { tabId: 't', splitId: 's', ratio: 0.7 });
    await three;
    const oldResult = expect(one).rejects.toMatchObject({ code: 'outcome_unknown' });
    const queuedResult = expect(two).rejects.toMatchObject({ code: 'stale_connection' });
    finish();
    await Promise.all([oldResult, queuedResult]);
    expect(edit).toHaveBeenCalledTimes(2);
    expect(edit).toHaveBeenLastCalledWith({ op: 'resize_split', split_id: 's', ratio: 0.7 });
  });
});
