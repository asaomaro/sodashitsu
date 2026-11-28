import { expect, it, vi } from 'vitest';
import { NotificationSummaries } from '../src/notification-summary';
import { OperationError, type Client } from '../src/client';
import type { Notice } from '../src/notifications';

it('rejects a late result after its source watch is invalidated', async () => {
  let finish!: (value: { status: string; revision: string | null; headline: string }) => void;
  let subscription = '';
  const notice: Notice = { workspace_id: crypto.randomUUID(), pane_id: crypto.randomUUID(), run_id: crypto.randomUUID(), notice_id: crypto.randomUUID(), kind: 'waiting' };
  const client = {
    localManagementConnection: () => () => true,
    watchSummarySource: async (pane: unknown, id: string) => { expect(pane).toEqual({ workspace_id: notice.workspace_id, pane_id: notice.pane_id, run_id: notice.run_id }); subscription = id; return { kind: 'claude', session_id: 's' }; },
    unwatchSummarySource: async () => {},
    readNotificationSummary: () => new Promise(resolve => { finish = resolve; }),
  } as unknown as Client;
  const changed = vi.fn(), summaries = new NotificationSummaries(client, changed);
  summaries.setRevision(null, true);
  summaries.update([notice], true);
  await vi.waitFor(() => expect(finish).toBeDefined());
  summaries.sourceChanged(subscription);
  finish({ status: 'ready', revision: null, headline: '古い結果' });
  await Promise.resolve();
  expect(summaries.get(notice)).toBeUndefined();
  expect(summaries.status(notice)).toBe('stale');
  summaries.reset();
});


it('retries a temporary source-watch capacity rejection and uses the eventual result', async () => {
  vi.useFakeTimers();
  try {
    const notice: Notice = { workspace_id: crypto.randomUUID(), pane_id: crypto.randomUUID(), run_id: crypto.randomUUID(), notice_id: crypto.randomUUID(), kind: 'waiting' };
    const watch = vi.fn().mockRejectedValueOnce(new OperationError('capacity')).mockResolvedValue({ kind: 'claude', session_id: 's' });
    const read = vi.fn().mockResolvedValue({ status: 'ready', revision: null, headline: '作業完了' });
    const client = { localManagementConnection: () => () => true, watchSummarySource: watch,
      unwatchSummarySource: async () => {}, readNotificationSummary: read } as unknown as Client;
    const summaries = new NotificationSummaries(client, () => {});
    summaries.setRevision(null, true); summaries.update([notice], true);
    await vi.advanceTimersByTimeAsync(0);
    expect(watch).toHaveBeenCalledTimes(1);
    expect(summaries.status(notice)).toBeUndefined();
    await vi.advanceTimersByTimeAsync(5000);
    expect(watch).toHaveBeenCalledTimes(2);
    expect(read).toHaveBeenCalledTimes(1);
    expect(summaries.get(notice)).toBe('作業完了');
    summaries.reset();
  } finally { vi.useRealTimers(); }
});


it('admits and summarizes the 64th displayed notification', async () => {
  const rows: Notice[] = Array.from({ length: 64 }, () => ({ workspace_id: crypto.randomUUID(), pane_id: crypto.randomUUID(), run_id: crypto.randomUUID(), notice_id: crypto.randomUUID(), kind: 'waiting' as const }));
  const watch = vi.fn().mockResolvedValue({ kind: 'claude', session_id: 's' });
  const read = vi.fn().mockResolvedValue({ status: 'ready', revision: null, headline: '作業完了' });
  const client = { localManagementConnection: () => () => true, watchSummarySource: watch,
    unwatchSummarySource: async () => {}, readNotificationSummary: read } as unknown as Client;
  const summaries = new NotificationSummaries(client, () => {});
  try {
    summaries.setRevision(null, true); summaries.update(rows, true);
    await vi.waitFor(() => expect(summaries.get(rows[63])).toBe('作業完了'));
    expect(watch).toHaveBeenCalledTimes(64);
    expect(read).toHaveBeenCalledTimes(64);
  } finally { summaries.reset(); }
});


it('retains a background notification when the terminal view unsubscribes, but rejects a stopped run', async () => {
  let finish!: (value: { status: string; revision: string | null; headline: string }) => void;
  const notice: Notice = { workspace_id: crypto.randomUUID(), pane_id: crypto.randomUUID(), run_id: crypto.randomUUID(), notice_id: crypto.randomUUID(), kind: 'waiting' };
  const client = { localManagementConnection: () => () => true,
    watchSummarySource: async () => ({ kind: 'claude', session_id: 's' }), unwatchSummarySource: async () => {},
    readNotificationSummary: () => new Promise(resolve => { finish = resolve; }) } as unknown as Client;
  const summaries = new NotificationSummaries(client, () => {});
  try {
    summaries.setRevision(null, true); summaries.update([notice], true);
    await vi.waitFor(() => expect(finish).toBeDefined());
    summaries.observeStatus(notice.pane_id, null);
    finish({ status: 'ready', revision: null, headline: '背景の作業' });
    await vi.waitFor(() => expect(summaries.get(notice)).toBe('背景の作業'));
    summaries.observeStatus(notice.pane_id, { run_id: null });
    expect(summaries.get(notice)).toBeUndefined();
    expect(summaries.status(notice)).toBe('stale');
  } finally { summaries.reset(); }
});
