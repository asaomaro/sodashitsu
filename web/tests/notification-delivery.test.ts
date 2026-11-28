import { describe, expect, it, vi } from 'vitest';
import { browserNotifications, NotificationDelivery, type DesktopPermission } from '../src/notification-delivery';
import { emptyNotificationView, type Notice } from '../src/notifications';
import type { UUID } from '../src/protocol';

function id(number: number): UUID {
  return `00000000-0000-4000-8000-${String(number).padStart(12, '0')}`;
}

function waiting(number: number, pane = number): Notice {
  return { workspace_id: id(100), pane_id: id(pane), run_id: id(100 + number), notice_id: id(200 + number), kind: 'waiting' };
}

function fixture() {
  let permission: DesktopPermission = 'granted';
  let foreground = false, visiblePanes: UUID[] = [], shown: readonly Notice[] = [];
  const popups: { notice: Notice; click: () => void; closed: () => void; close: ReturnType<typeof vi.fn> }[] = [];
  const openPane = vi.fn((notice: Notice, fromDesktop: boolean, current: () => boolean, commit: () => boolean):
    void | Promise<void> => { if (current()) commit(); });
  const delivery = new NotificationDelivery({
    permission: () => permission,
    requestPermission: async () => permission,
    show(notice, _label, click, closed) {
      const close = vi.fn();
      popups.push({ notice, click, closed, close });
      return close;
    },
  }, () => ({ foreground, visiblePanes }), notice => notice.pane_id, openPane, toasts => { shown = toasts; });
  const ready = (waiting: readonly Notice[], live = waiting) =>
    delivery.update({ ...emptyNotificationView, phase: 'ready', live, waiting });
  return {
    delivery, openPane, popups, ready, shown: () => shown,
    screen(focused: boolean, ...panes: UUID[]) { foreground = focused; visiblePanes = panes; },
    permission(value: DesktopPermission) { permission = value; return delivery.refreshPermission(); },
  };
}

describe('waiting notification delivery', () => {
  it('uses the first live set as baseline and routes new notices by focus and visible pane', () => {
    const h = fixture(), first = waiting(1), visible = waiting(2), hidden = waiting(3), background = waiting(4);
    h.delivery.configure({ toast: true, desktop: true });
    h.ready([first]);
    h.screen(true, visible.pane_id);
    h.ready([first, visible, hidden]);
    expect(h.shown()).toEqual([hidden]);
    expect(h.popups).toEqual([]);
    h.screen(false, visible.pane_id);
    h.ready([visible, hidden, background]);
    expect(h.shown()).toEqual([hidden, background]);
    expect(h.popups.map(p => p.notice)).toEqual([background]);
  });

  it('retires decisions and scopes without replaying still-live or repeated UUIDs', () => {
    const h = fixture(), first = waiting(1), second = waiting(2);
    h.delivery.configure({ toast: true, desktop: true });
    h.ready([]);
    h.ready([first]);
    h.ready([], [first]);
    expect(h.shown()).toEqual([]);
    expect(h.popups[0].close).toHaveBeenCalledTimes(1);
    h.ready([first]);
    expect(h.shown()).toEqual([]);
    h.ready([first, second]);
    h.delivery.update({ ...emptyNotificationView, phase: 'loading' });
    h.ready([second]);
    h.popups[1].click();
    expect(h.openPane).not.toHaveBeenCalled();
    expect(h.popups[1].close).toHaveBeenCalledTimes(1);
    expect(h.shown()).toEqual([]);
  });

  it('counts a notice once and handles device choices independently', () => {
    const h = fixture(), rows = Array.from({ length: 9 }, (_, i) => waiting(i + 1));
    h.delivery.configure({ toast: true, desktop: true });
    h.ready([]);
    for (let count = 1; count <= rows.length; count++) h.ready(rows.slice(0, count));
    expect(h.shown()).toEqual(rows.slice(1));
    expect(h.popups[0].close).toHaveBeenCalledTimes(1);
    expect(h.popups.slice(1).every(popup => !popup.close.mock.calls.length)).toBe(true);
    h.permission('denied');
    expect(h.shown()).toEqual(rows.slice(1));
    expect(h.popups.every(popup => popup.close.mock.calls.length === 1)).toBe(true);
    h.permission('granted');
    h.ready(rows);
    expect(h.popups).toHaveLength(9);
    h.delivery.configure({ toast: false, desktop: true });
    const next = waiting(10);
    h.ready([...rows, next]);
    expect(h.shown()).toEqual([]);
    expect(h.popups.at(-1)?.notice).toEqual(next);
  });

  it('rejects replaced or closed callbacks while preserving the active route', async () => {
    const h = fixture(), first = waiting(1), replacement = waiting(2, 1);
    h.delivery.configure({ toast: true, desktop: true });
    h.ready([]);
    h.ready([first]);
    h.ready([replacement]);
    h.popups[0].closed();
    h.popups[0].click();
    h.delivery.closeToast(first);
    expect(h.shown()).toEqual([replacement]);
    expect(h.openPane).not.toHaveBeenCalled();
    h.delivery.closeToast(replacement);
    expect(h.shown()).toEqual([]);
    expect(h.popups[1].close).toHaveBeenCalledTimes(1);
    h.popups[1].click();
    await Promise.resolve();
    expect(h.openPane).not.toHaveBeenCalled();
  });

  it('does not navigate when the validated route has since closed', async () => {
    const h = fixture(), row = waiting(1);
    let complete!: () => void, committed: boolean | undefined;
    const delay = new Promise<void>(resolve => { complete = resolve; });
    h.openPane.mockImplementationOnce(async (_notice, _desktop, _current, commit) => {
      await delay;
      committed = commit();
    });
    h.delivery.configure({ toast: true, desktop: true });
    h.ready([]);
    h.ready([row]);
    h.popups[0].click();
    h.popups[0].click();
    expect(h.openPane).toHaveBeenCalledTimes(1);
    const stillOwned = h.openPane.mock.calls[0][2];
    expect(stillOwned()).toBe(true);
    h.delivery.configure({ toast: true, desktop: false });
    expect(stillOwned()).toBe(false);
    complete();
    await Promise.resolve();
    expect(committed).toBe(false);
    expect(h.shown()).toEqual([row]);
  });

  it('uses a pane-scoped browser tag and detaches the actual out-of-date object', async () => {
    const request = vi.fn(async () => 'granted');
    const objects: Popup[] = [];
    class Popup {
      static permission = 'default';
      static requestPermission = request;
      onclick: (() => void) | null = null;
      onclose: (() => void) | null = null;
      onerror: (() => void) | null = null;
      close = vi.fn();
      constructor(readonly title: string, readonly options: NotificationOptions) { objects.push(this); }
    }
    const desktop = browserNotifications({ Notification: Popup } as unknown as Window & typeof globalThis, id(90));
    expect(desktop.permission()).toBe('default');
    expect(await desktop.requestPermission()).toBe('granted');
    expect(request).toHaveBeenCalledTimes(1);
    Popup.permission = 'granted';
    const open = vi.fn(), closed = vi.fn(), row = waiting(1);
    const first = desktop.show(row, 'target', open, closed);
    const second = desktop.show(waiting(2, 1), 'target', open, closed);
    expect(objects.map(p => p.options)).toEqual(Array.from({ length: 2 }, () => ({
      body: 'target', tag: `sodashitsu:${id(90)}:${row.pane_id}`,
    })));
    first?.();
    expect(objects[0].onclick).toBeNull();
    expect(objects[0].onclose).toBeNull();
    expect(objects[0].onerror).toBeNull();
    expect(objects[0].close).toHaveBeenCalledTimes(1);
    objects[1].onclick?.();
    expect(open).toHaveBeenCalledTimes(1);
    expect(objects[1].close).not.toHaveBeenCalled();
    second?.();
    let toasts: readonly Notice[] = [];
    const delivery = new NotificationDelivery(desktop,
      () => ({ foreground: false, visiblePanes: [] }), () => '', () => {},
      rows => { toasts = rows; });
    delivery.configure({ toast: true, desktop: true });
    delivery.update({ ...emptyNotificationView, phase: 'ready' });
    delivery.update({ ...emptyNotificationView, phase: 'ready', live: [row], waiting: [row] });
    const error = objects[2].onerror;
    error?.();
    expect(objects[2].close).toHaveBeenCalledTimes(1);
    expect(objects[2].onclick).toBeNull();
    expect(toasts).toEqual([row]);
    error?.();
    expect(objects[2].close).toHaveBeenCalledTimes(1);

    const unavailable = browserNotifications({} as Window & typeof globalThis);
    expect(await unavailable.requestPermission()).toBe('unavailable');
    expect(unavailable.show(row, '', open, closed)).toBeNull();
  });
});

describe('summary delivery deadline', () => {
  it('delivers the fallback once at 15 seconds and does not redeliver a late headline', () => {
    vi.useFakeTimers();
    try {
      const row = waiting(20), bodies: string[] = [];
      let result: { status?: string; headline?: string } = { status: 'summarizing' };
      const delivery = new NotificationDelivery({ permission: () => 'granted', requestPermission: async () => 'granted',
        show(_notice, label) { bodies.push(label); return () => {}; },
      }, () => ({ foreground: false, visiblePanes: [] }), () => 'pane', () => {}, () => {}, () => {}, () => {}, () => result);
      delivery.configure({ toast: true, desktop: true });
      delivery.update({ ...emptyNotificationView, phase: 'ready' });
      delivery.update({ ...emptyNotificationView, phase: 'ready', live: [row], waiting: [row] });
      vi.advanceTimersByTime(14999); expect(bodies).toEqual([]);
      vi.advanceTimersByTime(1); expect(bodies).toEqual(['pane']);
      result = { status: 'ready', headline: '完了' }; delivery.summaryChanged();
      expect(bodies).toEqual(['pane']);
    } finally { vi.useRealTimers(); }
  });
  it('cancels a pending delivery when the window regains focus', () => {
    vi.useFakeTimers();
    try {
      const row = waiting(23), bodies: string[] = []; let foreground = false;
      const delivery = new NotificationDelivery({ permission: () => 'granted', requestPermission: async () => 'granted',
        show(_notice, label) { bodies.push(label); return () => {}; },
      }, () => ({ foreground, visiblePanes: [] }), () => 'pane', () => {}, () => {}, () => {}, () => {}, () => ({ status: 'waiting' }));
      delivery.configure({ toast: true, desktop: true });
      delivery.update({ ...emptyNotificationView, phase: 'ready' });
      delivery.update({ ...emptyNotificationView, phase: 'ready', live: [row], waiting: [row] });
      foreground = true; delivery.screenChanged(); foreground = false;
      vi.advanceTimersByTime(15000); expect(bodies).toEqual([]);
    } finally { vi.useRealTimers(); }
  });
  it('uses a ready headline and cancels a stale candidate', () => {
    vi.useFakeTimers();
    try {
      const a = waiting(21), b = waiting(22), bodies: string[] = [];
      const states = new Map<UUID, { status?: string; headline?: string }>();
      const delivery = new NotificationDelivery({ permission: () => 'granted', requestPermission: async () => 'granted',
        show(_notice, label) { bodies.push(label); return () => {}; },
      }, () => ({ foreground: false, visiblePanes: [] }), () => 'pane', () => {}, () => {}, () => {}, () => {}, row => states.get(row.notice_id) ?? {});
      delivery.configure({ toast: true, desktop: true });
      delivery.update({ ...emptyNotificationView, phase: 'ready' });
      delivery.update({ ...emptyNotificationView, phase: 'ready', live: [a, b], waiting: [a, b] });
      states.set(a.notice_id, { status: 'ready', headline: '確認待ち' }); states.set(b.notice_id, { status: 'stale' });
      delivery.summaryChanged(); vi.advanceTimersByTime(15000);
      expect(bodies).toEqual(['確認待ち\npane']);
    } finally { vi.useRealTimers(); }
  });
});
