import { describe, expect, it, vi } from 'vitest';
import { NativeHistory, type HistoryOwner, type HistoryPort } from './native-history';
import type { HistoryCatalogue, HistoryChild, HistorySession } from '../src/agent-history';

const row: HistorySession = { kind: 'codex', session_id: 'session-one', title: 'one', cwd: null, updated_at: 1 };
const source = { workspace_id: 'w', pane_id: 'p', run_id: 'r' };
const child: HistoryChild = { workspace_id: 'w', tab_id: 't', pane_id: 'new', run_id: 'new-run' };
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}
const tick = () => new Promise(resolve => setTimeout(resolve, 0));
function setup() {
  const port: HistoryPort = {
    agentSessions: vi.fn(async () => ({ sessions: [row], partial: false })),
    agentResume: vi.fn(async (_source, _row, _before, _current, sent) => { sent(); return child; }),
    refreshState: vi.fn(async () => {}),
    currentForkChild: vi.fn(async () => true),
  };
  const history = new NativeHistory(port, () => {});
  let run = 'r';
  const owner: HistoryOwner = { source, tab: 't', current: () => run === 'r', childPresent: () => true };
  return { port, history, owner, changeRun: () => { run = 'different-run'; } };
}

describe('native history', () => {
  it('discards an old search and coalesces pending searches to the latest', async () => {
    const { port, history } = setup();
    const first = deferred<HistoryCatalogue>();
    vi.mocked(port.agentSessions).mockReturnValueOnce(first.promise).mockResolvedValueOnce({ sessions: [row], partial: false });
    history.search({ query: 'old' }, () => true);
    history.search({ query: 'middle' }, () => true);
    history.search({ query: 'new' }, () => true);
    first.resolve({ sessions: [{ ...row, title: 'stale' }], partial: true });
    await tick();
    expect(vi.mocked(port.agentSessions).mock.calls.map(call => call[0].query)).toEqual(['old', 'new']);
    expect(history.rows).toEqual([row]);
    expect(history.partial).toBe(false);
  });

  it('accepts a verified child in a new tab of the same workspace', async () => {
    const { port, history, owner } = setup();
    history.rows = [row];
    const scoped = { ...owner, tab: 'source-tab', childPresent: (value: HistoryChild) =>
      value.workspace_id === source.workspace_id && value.tab_id === 't' && value.pane_id === child.pane_id };
    expect(await history.resume(row, scoped)).toEqual(child);
    expect(vi.mocked(port.currentForkChild).mock.calls.map(call => call[0])).toEqual([
      source, { workspace_id: child.workspace_id, pane_id: child.pane_id, run_id: child.run_id },
    ]);
  });

  it('does not repeat a dispatched resume when its outcome is unknown', async () => {
    const { port, history, owner } = setup();
    history.rows = [row];
    vi.mocked(port.agentResume).mockImplementation(async (_source, _row, _before, _current, sent) => {
      sent(); throw Object.assign(new Error('unknown'), { code: 'outcome_unknown' });
    });
    expect(await history.resume(row, owner)).toBeNull();
    expect(port.agentResume).toHaveBeenCalledTimes(1);
    expect(history.error).toContain('結果を確認できません');
  });

  it('does not select a child after the source workspace project changes', async () => {
    const { port, history, owner } = setup();
    history.rows = [row];
    const pending = deferred<HistoryChild>();
    let project = '/first';
    const scoped = { ...owner, current: () => project === '/first' };
    vi.mocked(port.agentResume).mockImplementation((_source, _row, before, _current, sent) => {
      expect(before()).toBe(true); sent(); return pending.promise;
    });
    const result = history.resume(row, scoped);
    project = '/second'; pending.resolve(child);
    expect(await result).toBeNull();
    expect(port.currentForkChild).not.toHaveBeenCalled();
  });

  it('does not select a child when the same pane changes run during resume', async () => {
    const { port, history, owner, changeRun } = setup();
    history.rows = [row];
    const pending = deferred<HistoryChild>();
    vi.mocked(port.agentResume).mockImplementation((_source, _row, before, _current, sent) => {
      expect(before()).toBe(true); sent(); return pending.promise;
    });
    const result = history.resume(row, owner);
    changeRun(); pending.resolve(child);
    expect(await result).toBeNull();
    expect(port.currentForkChild).not.toHaveBeenCalled();
  });
});
