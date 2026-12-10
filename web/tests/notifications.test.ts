import { describe, expect, it } from 'vitest';
import {
  emptyNotificationView, inboxNotices, liveNotices, notificationPacket, notificationReceipt, NotificationScreen,
  type Decision, type DecisionReceipt, type InboxNotices, type LiveNotices, type Notice, type NotificationView, type SharedDecisions,
} from '../src/notifications';

const id = (serial: number) => `00000000-0000-0000-0000-${serial.toString(16).padStart(12, '0')}`;
const row: Notice = {
  workspace_id: id(1), pane_id: id(10), run_id: id(11), notice_id: id(12), kind: 'waiting',
};
const other: Notice = {
  workspace_id: id(2), pane_id: id(20), run_id: id(21), notice_id: id(22), kind: 'waiting',
};

function pending<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const result = new Promise<T>((success, error) => { resolve = success; reject = error; });
  return { result, resolve, reject };
}

const live = (workspace_id: string, watch_id: string, notices: Notice[], revision = 1n): LiveNotices =>
  ({ workspace_id, watch_id, notices, revision });
const shared = (revision = 0n, state?: 'deferred' | 'resolved', notice = row): SharedDecisions =>
  ({ revision, notices: state ? [{ ...notice, status: state, at: 1 }] : [] });

function harness() {
  let count = 100;
  let view: NotificationView = emptyNotificationView;
  const liveCalls: Array<ReturnType<typeof pending<LiveNotices>> & { workspace: string; watch: string; current: () => boolean }> = [];
  const inboxCalls: Array<ReturnType<typeof pending<InboxNotices>> & { watch: string; current: () => boolean }> = [];
  const retired: Array<{ watch: string; current: () => boolean }> = [];
  const sharedCalls: Array<ReturnType<typeof pending<SharedDecisions>>> = [];
  const updates: Array<ReturnType<typeof pending<DecisionReceipt>> & { request: Decision; current: () => boolean }> = [];
  const screen = new NotificationScreen({
    subscribeLive: (workspace, watch, current) => {
      const request = { ...pending<LiveNotices>(), workspace, watch, current };
      liveCalls.push(request);
      return request.result;
    },
    subscribeInbox: (watch, current) => {
      const request = { ...pending<InboxNotices>(), watch, current }; inboxCalls.push(request); return request.result;
    },
    unsubscribeInbox: async (watch, current) => { retired.push({ watch, current }); },
    subscribeDecisions: () => {
      const request = pending<SharedDecisions>();
      sharedCalls.push(request);
      return request.result;
    },
    updateDecision: (request, current) => {
      const reply = { ...pending<DecisionReceipt>(), request, current };
      updates.push(reply);
      return reply.result;
    },
  }, value => { view = value; }, () => id(++count));
  const resolveLive = (index: number, notices = [row]) => {
    const call = liveCalls[index]!;
    call.resolve(live(call.workspace, call.watch, notices));
  };
  return { screen, liveCalls, inboxCalls, retired, sharedCalls, updates, resolveLive, view: () => view };
}

describe('notifications protocol', () => {
  it('strictly decodes the cross-workspace inbox and rejects duplicate owners and malformed envelopes', () => {
    const envelope = { watch_id: id(5), revision: '1', notices: [row, other] };
    expect(inboxNotices(envelope).notices).toEqual([row, other]);
    expect(notificationPacket({ event: 'notification_inbox_changed', ...envelope }, 100)?.type).toBe('inbox');
    expect(() => inboxNotices({ ...envelope, workspace_id: row.workspace_id })).toThrow();
    expect(() => inboxNotices({ ...envelope, notices: [row, { ...other, pane_id: row.pane_id }] })).toThrow();
    expect(() => inboxNotices({ ...envelope, notices: [row, { ...other, notice_id: row.notice_id }] })).toThrow();
    expect(() => inboxNotices({ ...envelope, revision: '0' })).toThrow();
    expect(() => inboxNotices({ ...envelope, revision: '18446744073709551616' })).toThrow();
    expect(() => inboxNotices({ ...envelope, notices: Array.from({ length: 65 }, (_, i) => ({ ...row, pane_id: id(i + 1000), notice_id: id(i + 2000) })) })).toThrow();
  });
  it('accepts canonical revision values and validates both envelopes independently', () => {
    const first = { workspace_id: row.workspace_id, watch_id: id(5), revision: '1', notices: [row] };
    expect(liveNotices(first).revision).toBe(1n);
    const event = { event: 'notification_live_changed', ...first, revision: '18446744073709551615' };
    expect(notificationPacket(event, 1024)?.snapshot.revision).toBe(18446744073709551615n);
    for (const revision of ['0', '01', '+1', '-1', '18446744073709551616', 123]) {
      expect(() => liveNotices({ ...first, revision })).toThrow();
      expect(() => notificationPacket({ ...event, revision }, 1024)).toThrow();
    }
    expect(() => notificationPacket(event, 196609)).toThrow();
    expect(() => liveNotices({ ...first, notices: [row, { ...row, notice_id: id(30) }] })).toThrow();
    expect(() => liveNotices({ ...first, notices: [other] })).toThrow();
  });

  it('verifies the decoded receipt belongs to the actual pane, run, and notice', () => {
    const request = {
      workspace_id: row.workspace_id, pane_id: row.pane_id, run_id: row.run_id, notice_id: row.notice_id,
      status: 'resolved' as const,
    };
    const valid = { revision: '2', record: { ...row, status: 'resolved', at: 10 } };
    expect(notificationReceipt(valid, request).record.notice_id).toBe(row.notice_id);
    expect(() => notificationReceipt({ ...valid, record: { ...valid.record, run_id: id(23) } }, request)).toThrow();
    expect(() => notificationReceipt({ ...valid, record: { ...valid.record, status: 'deferred' } }, request)).toThrow();
  });
});

describe('notification screen', () => {
  it('retains a known decision receipt after the live row disappears first', async () => {
    const h = harness(); h.screen.selectInbox(1, true);
    const first = h.inboxCalls[0]!;
    first.resolve({ watch_id: first.watch, revision: 1n, notices: [row] });
    h.sharedCalls[0]!.resolve(shared()); await Promise.resolve();
    const deciding = h.screen.decide(row, 'resolved');
    h.screen.receive({ type: 'inbox', snapshot: { watch_id: first.watch, revision: 2n, notices: [] } });
    const receipt: DecisionReceipt = { revision: 2n, record: { ...row, status: 'resolved', at: 1 } };
    h.updates[0]!.resolve(receipt);
    expect(await deciding).toEqual(receipt);
    expect(h.view().live).toEqual([]);
  });
  it('joins inbox and shared decisions across workspaces, ignores old watches and retires only its old watch', async () => {
    const h = harness();
    h.screen.selectInbox(1, true);
    const first = h.inboxCalls[0]!;
    h.sharedCalls[0]!.resolve(shared()); await Promise.resolve();
    expect(h.view().phase).toBe('loading');
    first.resolve({ watch_id: first.watch, revision: 1n, notices: [row, other] }); await Promise.resolve();
    expect(h.view().waiting).toEqual([row, other]);
    const decision = h.screen.decide(other, 'resolved');
    h.screen.receive({ type: 'shared', snapshot: shared(3n, 'resolved', other) });
    h.updates[0]!.resolve({ revision: 2n, record: { ...other, status: 'deferred', at: 1 } });
    await decision;
    expect(h.view().waiting).toEqual([row]);
    h.screen.select(row.workspace_id, 1, true);
    expect(h.retired.map(item => item.watch)).toEqual([first.watch]);
    expect(h.retired[0]!.current()).toBe(true);
    h.screen.receive({ type: 'inbox', snapshot: { watch_id: first.watch, revision: 2n, notices: [other] } });
    h.resolveLive(0); h.sharedCalls[1]!.resolve(shared()); await Promise.resolve();
    expect(h.view().waiting).toEqual([row]);
    h.screen.selectInbox(2, true);
    expect(h.retired[0]!.current()).toBe(false);
  });
  it.each(['live', 'shared'])('requires both initial replies when %s arrives first', async first => {
    const h = harness();
    h.screen.select(row.workspace_id, 1, true);
    if (first === 'live') h.resolveLive(0);
    else h.sharedCalls[0]!.resolve(shared());
    await Promise.resolve();
    expect(h.view().phase).toBe('loading');
    expect(h.view().waiting).toEqual([]);
    await h.screen.decide(row, 'deferred');
    expect(h.updates).toHaveLength(0);
    if (first === 'live') h.sharedCalls[0]!.resolve(shared());
    else h.resolveLive(0);
    await Promise.resolve();
    expect(h.view().waiting).toEqual([row]);
  });

  it('leaves resolved state ahead of an old delayed deferred receipt', async () => {
    const h = harness();
    h.screen.select(row.workspace_id, 1, true);
    h.resolveLive(0);
    h.sharedCalls[0]!.resolve(shared());
    await Promise.resolve();
    const action = h.screen.decide(row, 'deferred');
    expect(h.view().pending).toBe(row.notice_id);
    h.screen.receive({ type: 'shared', snapshot: shared(2n, 'resolved') });
    h.updates[0]!.resolve({ revision: 1n, record: { ...row, status: 'deferred', at: 1 } });
    await action;
    expect(h.view()).toMatchObject({ waiting: [], deferred: [], pending: null });
    await h.screen.decide(row, 'deferred');
    expect(h.updates).toHaveLength(1);
  });

  it('uses a partial receipt without skipping an intermediate full snapshot', async () => {
    const h = harness();
    const second = { ...row, pane_id: id(60), run_id: id(61), notice_id: id(62) };
    h.screen.select(row.workspace_id, 1, true);
    h.resolveLive(0, [row, second]);
    h.sharedCalls[0]!.resolve(shared());
    await Promise.resolve();
    const action = h.screen.decide(row, 'deferred');
    h.updates[0]!.resolve({ revision: 3n, record: { ...row, status: 'deferred', at: 3 } });
    await action;
    h.screen.receive({ type: 'shared', snapshot: shared(2n, 'resolved', second) });
    expect(h.view().waiting).toEqual([]);
    expect(h.view().deferred).toEqual([row]);
  });

  it('drops the first A watch after A to B to A, and clears an old write on disconnect', async () => {
    const h = harness();
    h.screen.select(row.workspace_id, 1, true);
    h.screen.select(other.workspace_id, 1, true);
    h.resolveLive(1, [other]);
    h.sharedCalls[1]!.resolve(shared());
    await Promise.resolve();
    expect(h.view().waiting).toEqual([other]);
    const action = h.screen.decide(other, 'deferred');
    expect(h.updates[0]!.current()).toBe(true);
    h.screen.select(null, 2, false);
    expect(h.view()).toMatchObject({ phase: 'disconnected', pending: null, waiting: [] });
    expect(h.updates[0]!.current()).toBe(false);
    h.screen.select(row.workspace_id, 2, true);
    const newer = { ...row, notice_id: id(90) };
    h.resolveLive(2, [newer]);
    h.sharedCalls[2]!.resolve(shared());
    h.resolveLive(0);
    h.sharedCalls[0]!.resolve(shared(1n, 'deferred'));
    h.updates[0]!.resolve({ revision: 2n, record: { ...other, status: 'deferred', at: 4 } });
    await action;
    const old = h.liveCalls[0]!;
    h.screen.receive({ type: 'live', snapshot: live(old.workspace, old.watch, [row], 99n) });
    expect(h.view()).toMatchObject({ phase: 'ready', waiting: [newer], deferred: [] });
    expect(h.updates).toHaveLength(1);
    expect(old.current()).toBe(false);
  });

  it.each(['notification_changed', 'notification_not_found'])('reports %s while the old row is still present', async code => {
    const h = harness();
    h.screen.select(row.workspace_id, 1, true);
    h.resolveLive(0);
    h.sharedCalls[0]!.resolve(shared());
    await Promise.resolve();
    const action = h.screen.decide(row, 'deferred');
    h.updates[0]!.reject(Object.assign(new Error('changed'), { code }));
    await action;
    expect(h.view()).toMatchObject({ waiting: [row], deferred: [], pending: null, feedback: 'changed' });
  });

  it('prevents a paced update from being sent after the notice is resolved elsewhere', async () => {
    const initial = pending<LiveNotices>();
    const dispatch = pending<void>();
    const packets: Decision[] = [];
    let view = emptyNotificationView;
    const watch = id(71);
    const screen = new NotificationScreen({
      subscribeLive: () => initial.result,
      subscribeDecisions: async () => shared(),
      updateDecision: async (decision, current) => {
        await dispatch.result;
        if (!current()) throw Object.assign(new Error('outdated'), { code: 'stale_connection' });
        packets.push(decision);
        return { revision: 3n, record: { ...row, status: 'resolved', at: 3 } };
      },
    }, value => { view = value; }, () => watch);
    screen.select(row.workspace_id, 1, true);
    initial.resolve(live(row.workspace_id, watch, [row]));
    await Promise.resolve();
    const action = screen.decide(row, 'deferred');
    expect(view.pending).toBe(row.notice_id);
    screen.receive({ type: 'shared', snapshot: shared(2n, 'resolved') });
    dispatch.resolve();
    await action;
    expect(packets).toEqual([]);
    expect(view).toMatchObject({ waiting: [], deferred: [], pending: null, feedback: null });
  });
});

it('accepts completed and timestamped waiting notices without weakening the old wire shape', () => {
  const envelope = { workspace_id: row.workspace_id, watch_id: id(5), revision: '1' };
  const completed = { ...row, kind: 'completed', occurred_at: 42 };
  expect(liveNotices({ ...envelope, notices: [completed] }).notices[0]).toEqual(completed);
  expect(liveNotices({ ...envelope, notices: [{ ...row, occurred_at: 41 }] }).notices[0].occurred_at).toBe(41);
  expect(() => liveNotices({ ...envelope, notices: [{ ...row, kind: 'completed' }] })).toThrow();
  expect(() => liveNotices({ ...envelope, notices: [{ ...row, occurred_at: -1 }] })).toThrow();
});
