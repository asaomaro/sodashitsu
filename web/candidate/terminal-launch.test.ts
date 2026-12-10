import { describe, expect, it } from 'vitest';
import { launchBody, launchReply } from '../src/terminal-launch';

const workspace = '11111111-1111-4111-8111-111111111111';
const tab = '22222222-2222-4222-8222-222222222222';
const pane = '33333333-3333-4333-8333-333333333333';
const split = '44444444-4444-4444-8444-444444444444';

describe('terminal launch wire contract', () => {
  it('keeps the observed last run when the source is not running', () => {
    const body = launchBody({ kind: 'add_tab', workspace_id: workspace },
      { policy: 'follow', source: { pane_id: pane, run_id: split, running: false } });
    expect(JSON.parse(body).cwd.source).toEqual({ pane_id: pane, run_id: split, running: false });
  });
  it('rejects malformed replies and validates returned membership', () => {
    const reply = { workspace_id: workspace, tab_id: tab, pane_id: pane, split_id: null, cwd_fallback: false };
    expect(launchReply(reply, { kind: 'add_tab', workspace_id: workspace })).toEqual(reply);
    expect(() => launchReply({ ...reply, extra: true }, { kind: 'create_workspace' })).toThrow();
    expect(() => launchReply(reply, { kind: 'add_tab', workspace_id: split })).toThrow();
    expect(() => launchReply(reply, { kind: 'split_pane', pane_id: pane, direction: 'right', ratio: 0.5 })).toThrow();
  });
});
