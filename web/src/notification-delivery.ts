import { sameNotice, type Notice, type NotificationView } from './notifications';
import type { UUID } from './protocol';

const MAX_DELIVERIES = 8;

export interface NotificationSettings {
  readonly toast: boolean;
  readonly desktop: boolean;
}

export const defaultNotificationSettings: NotificationSettings = { toast: true, desktop: false };
export type DesktopPermission = NotificationPermission | 'unavailable';

export interface DesktopNotifications {
  permission(): DesktopPermission;
  requestPermission(): Promise<DesktopPermission>;
  show(notice: Notice, label: string, open: () => void, closed: () => void): (() => void) | null;
}

export function browserNotifications(window: Window & typeof globalThis, machine?: UUID): DesktopNotifications {
  const permission = (): DesktopPermission => window.Notification?.permission ?? 'unavailable';
  return {
    permission,
    async requestPermission() {
      if (permission() !== 'default') return permission();
      try { return await window.Notification.requestPermission(); }
      catch { return permission(); }
    },
    show(notice, label, open, closed) {
      if (permission() !== 'granted') return null;
      try {
        const popup = new window.Notification(notice.kind === 'completed' ? 'ペインの作業が完了しました' : 'ペインで入力を待っています', {
          body: label, tag: `sodashitsu:${machine ?? 'local'}:${notice.pane_id}`,
        });
        popup.onclick = open;
        popup.onclose = closed;
        popup.onerror = closed;
        return () => {
          popup.onclick = null;
          popup.onclose = null;
          popup.onerror = null;
          try { popup.close(); } catch { /* The permission or device may have changed. */ }
        };
      } catch { return null; }
    },
  };
}

interface Delivery {
  readonly notice: Notice;
  toast: boolean;
  opening: boolean;
  closeDesktop: (() => void) | null;
  desktopPending: boolean;
  desktopTimer?: ReturnType<typeof setTimeout>;
}

interface DeliveryScreen {
  readonly foreground: boolean;
  readonly visiblePanes: readonly UUID[];
}

export class NotificationDelivery {
  private known: Set<UUID> | null = null;
  private readonly entries = new Map<UUID, Delivery>();
  private settings = defaultNotificationSettings;

  constructor(
    private readonly desktop: DesktopNotifications,
    private readonly screen: () => DeliveryScreen,
    private readonly label: (notice: Notice) => string,
    private readonly openPane: (
      notice: Notice, fromDesktop: boolean, current: () => boolean, commit: () => boolean,
    ) => void | Promise<void>,
    private readonly observe: (toasts: readonly Notice[]) => void,
    private readonly archive: (notice: Notice) => void = () => {},
    private readonly defer: (notice: Notice) => void = () => {},
    private readonly summary: (notice: Notice) => { status?: string; headline?: string } = () => ({ status: 'disabled' }),
  ) {}

  configure(settings: NotificationSettings): void {
    this.settings = settings;
    this.refreshPermission();
  }

  refreshPermission(): DesktopPermission {
    const permission = this.desktop.permission();
    let changed = false;
    for (const entry of this.entries.values()) {
      if (!this.settings.toast && entry.toast) { this.archive(entry.notice); entry.toast = false; changed = true; }
      if (!this.settings.desktop || permission !== 'granted') this.stopDesktop(entry);
      this.prune(entry);
    }
    if (changed) this.publish();
    return permission;
  }

  update(view: NotificationView): void {
    const before = this.known;
    this.known = view.phase === 'ready' ? new Set(view.live.map(notice => notice.notice_id)) : null;
    const waiting = new Map(view.waiting.map(notice => [notice.pane_id, notice]));
    let changed = false;
    for (const entry of this.entries.values()) {
      const stillWaiting = waiting.get(entry.notice.pane_id);
      if (view.phase !== 'ready' || !stillWaiting || !sameNotice(stillWaiting, entry.notice)) {
        changed = entry.toast || changed;
        this.remove(entry);
      }
    }
    if (this.known && before) {
      const screen = this.screen(), permission = this.desktop.permission();
      for (const notice of view.waiting) {
        if (before.has(notice.notice_id)) continue;
        if (screen.foreground && screen.visiblePanes.includes(notice.pane_id)) continue;
        const toast = this.settings.toast;
        const desktop = !screen.foreground && this.settings.desktop && permission === 'granted';
        if (!toast) this.archive(notice);
        if (!toast && !desktop) continue;
        if (this.entries.size === MAX_DELIVERIES) {
          const oldest = this.entries.values().next().value!;
          changed = oldest.toast || changed;
          this.archive(oldest.notice);
          this.remove(oldest);
        }
        const entry: Delivery = { notice, toast, opening: false, closeDesktop: null, desktopPending: desktop };
        this.entries.set(notice.pane_id, entry);
        if (desktop) {
          entry.desktopTimer = setTimeout(() => this.deliverDesktop(entry), 15000);
          this.summaryChanged();
        }
        this.prune(entry);
        changed = toast || changed;
      }
    }
    if (changed) this.publish();
  }

  screenChanged(): void { if (this.screen().foreground) for (const entry of this.entries.values()) if (entry.desktopPending) { this.stopDesktop(entry); this.prune(entry); } }

  cancelDesktop(): void { for (const entry of this.entries.values()) { this.stopDesktop(entry); this.prune(entry); } }

  candidates(): readonly Notice[] { return [...this.entries.values()].filter(entry => entry.desktopPending).map(entry => entry.notice); }

  summaryChanged(): void {
    for (const entry of this.entries.values()) {
      const status = this.summary(entry.notice).status;
      if (status === 'stale') { this.stopDesktop(entry); this.prune(entry); }
      else if (entry.desktopPending && (status === 'ready' || status === 'disabled' || status === 'error')) this.deliverDesktop(entry);
    }
  }

  private deliverDesktop(entry: Delivery): void {
    if (!entry.desktopPending || this.entries.get(entry.notice.pane_id) !== entry) return;
    entry.desktopPending = false; clearTimeout(entry.desktopTimer);
    const screen = this.screen();
    if (!screen.foreground && this.settings.desktop && this.desktop.permission() === 'granted') {
      const headline = this.summary(entry.notice).headline;
      entry.closeDesktop = this.desktop.show(entry.notice, headline ? `${headline}\n${this.label(entry.notice)}` : this.label(entry.notice),
        () => { void this.open(entry, true); }, () => this.desktopClosed(entry));
    }
    this.prune(entry);
  }

  openToast(notice: Notice): void {
    const entry = this.entries.get(notice.pane_id);
    if (entry?.toast && sameNotice(notice, entry.notice)) void this.open(entry, false);
  }

  closeToast(notice: Notice): void {
    const entry = this.entries.get(notice.pane_id);
    if (!entry?.toast || !sameNotice(notice, entry.notice)) return;
    this.archive(entry.notice);
    this.remove(entry);
    this.defer(entry.notice);
    this.publish();
  }

  private async open(entry: Delivery, fromDesktop: boolean): Promise<void> {
    const current = () => this.entries.get(entry.notice.pane_id) === entry &&
      (fromDesktop ? !!entry.closeDesktop && this.desktop.permission() === 'granted' : entry.toast);
    if (entry.opening || !current()) return;
    entry.opening = true;
    try {
      await this.openPane(entry.notice, fromDesktop, current, () => {
        if (!current()) return false;
        const toast = entry.toast;
        this.remove(entry);
        if (toast) this.publish();
        return true;
      });
    } finally {
      entry.opening = false;
    }
  }

  private desktopClosed(entry: Delivery): void {
    if (this.entries.get(entry.notice.pane_id) !== entry || !entry.closeDesktop) return;
    this.stopDesktop(entry);
    this.prune(entry);
  }

  private stopDesktop(entry: Delivery): void {
    entry.desktopPending = false; clearTimeout(entry.desktopTimer);
    const close = entry.closeDesktop;
    entry.closeDesktop = null;
    close?.();
  }

  private remove(entry: Delivery): void {
    if (this.entries.get(entry.notice.pane_id) !== entry) return;
    this.entries.delete(entry.notice.pane_id);
    this.stopDesktop(entry);
  }

  private prune(entry: Delivery): void {
    if (!entry.toast && !entry.closeDesktop && !entry.desktopPending) this.entries.delete(entry.notice.pane_id);
  }

  private publish(): void {
    this.observe([...this.entries.values()].filter(entry => entry.toast).map(entry => entry.notice));
  }
}
