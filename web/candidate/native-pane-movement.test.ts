import { describe, expect, it, vi } from 'vitest';
import { Client, OperationError } from '../src/client';
import { domain, P, R, T, W, C } from '../tests/fixtures';
import { NativePaneMovement } from './native-pane-movement';

const peerRun = '66666666-6666-4666-8666-666666666666';
const split = '77777777-7777-4777-8777-777777777777';
function fixture() {
  const document = domain(), tab = document.snapshot.workspaces[0]!.tabs[0]!;
  tab.panes.push({ id: C, label: null, content: { kind: 'terminal', cwd: '/tmp', shell: '/bin/sh' } });
  tab.layout = { kind: 'split', id: split, direction: 'right', ratio: 0.5,
    first: { kind: 'pane', pane_id: P }, second: { kind: 'pane', pane_id: C } };
  const hash = Array(32).fill(1), changed = Array(32).fill(2);
  const runs = [{ pane_id: P, run_id: R }, { pane_id: C, run_id: peerRun }].sort((a, b) => a.pane_id.localeCompare(b.pane_id));
  const screen = { workspace_id: W, tab_id: T, selected_pane_id: P, layout_digest: hash,
    visible_runs: runs, input: runs.find(r => r.pane_id === P), saved_focus: document.snapshot.focus };
  const connection = { id: W, current: () => true };
  const before = { edit_connection_id: W, screen, observed_digest: hash };
  const after = { edit_connection_id: W, screen: { ...screen, layout_digest: changed }, observed_digest: changed };
  const intent = { kind: 'move_edge', peer_id: C, edge: 'right' };
  const plan = { before, intent, split_id: split, after, plan_digest: changed };
  const source = { pane_id: P, label: null, running: true, visible: true }, peer = { pane_id: C, label: null, running: true, visible: true };
  const transferHttp = vi.fn(async (path: string, body: any) => {
    if (path === 'screen') return { screen, layout: tab.layout, zoomed_pane_id: null, terminal_ids: [P, C].sort() };
    if (body.op === 'begin') return { op: 'begun', before, source, peers: [peer], boundary: null };
    if (body.op === 'prepare') return { op: 'prepared', plan };
    if (body.op === 'apply') return { op: 'applied', after };
    if (body.op === 'verify') return { op: 'verified' };
    throw new Error('unexpected request');
  });
  const client = { state: document, statuses: new Map([[P, { status: 'running', run_id: R }], [C, { status: 'running', run_id: peerRun }]]),
    canResize: () => true, transferConnection: () => connection, transferHttp, refreshState: vi.fn(async () => {}),
    currentPaneStatus: vi.fn(async () => true) } as unknown as Client;
  let selected = C, revision = 0;
  const movement = new NativePaneMovement(client, () => ({ workspaceId: W, tabId: T, paneId: selected }), () => revision);
  return { movement, transferHttp, plan, setSelected(id: string) { selected = id; revision++; } };
}

describe('native pane movement', () => {
  it('moves the explicitly dragged source even when a different pane was selected', async () => {
    const f = fixture();
    const preparing = f.movement.prepare({ kind: 'edge', source: P, peer: C, edge: 'right' });
    f.setSelected(P); // The source UI focuses the dragged pane after pointerup.
    const plan = await preparing;
    await expect(f.movement.commit(plan)).resolves.toEqual({ workspaceId: W, tabId: T });
    expect(f.transferHttp).toHaveBeenCalledWith('arrange', expect.objectContaining({ op: 'prepare', intent: { kind: 'move_edge', peer_id: C, edge: 'right' } }), expect.anything(), expect.any(Function));
  });
  it('keeps an unknown apply for explicit verification and never resends it', async () => {
    const f = fixture();
    const preparing = f.movement.prepare({ kind: 'edge', source: P, peer: C, edge: 'right' });
    f.setSelected(P);
    const plan = await preparing;
    f.transferHttp.mockImplementationOnce(async () => { throw new OperationError('outcome_unknown'); });
    await expect(f.movement.commit(plan)).rejects.toMatchObject({ code: 'movement_outcome_unknown' });
    await expect(f.movement.prepare({ kind: 'edge', source: P, peer: C, edge: 'right' })).rejects.toMatchObject({ code: 'previous_verified' });
    expect(f.transferHttp.mock.calls.filter(([, body]) => body.op === 'apply')).toHaveLength(1);
    expect(f.transferHttp.mock.calls.filter(([, body]) => body.op === 'verify')).toHaveLength(1);
  });
  it('rejects a different user selection before applying the prepared operation', async () => {
    const f = fixture();
    const preparing = f.movement.prepare({ kind: 'edge', source: P, peer: C, edge: 'right' });
    f.setSelected(P);
    const plan = await preparing;
    f.setSelected(C);
    await expect(f.movement.commit(plan)).rejects.toMatchObject({ code: 'target_changed' });
    expect(f.transferHttp.mock.calls.filter(([, body]) => body.op === 'apply')).toHaveLength(0);
  });
});
