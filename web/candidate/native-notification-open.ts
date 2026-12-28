import { DirectTerminal as Terminal } from '../src/direct-terminal';
import { NativeDisplay } from '../src/terminal';
import type { Client } from '../src/client';
import type { Notice } from '../src/notifications';
import type { Snapshot } from '../src/protocol';

export interface NotificationZoom { connection:string; workspace:string; tab:string; pane:string; originalPane:string|null; shared:string|null }
export function notificationZoomRetainsFocus(override: NotificationZoom, focusedPane: string | null, modalOpen: boolean): boolean {
  return focusedPane === override.pane || (modalOpen && focusedPane === override.originalPane);
}
export function notificationZoomFor(tab: {id:string; workspaceId:string; zoomedPaneId?:string|null}, override: NotificationZoom | null, connection:string|null): string|null|undefined {
  return override && override.connection === connection && override.workspace === tab.workspaceId && override.tab === tab.id &&
    override.shared === (tab.zoomedPaneId ?? null) ? override.pane : tab.zoomedPaneId;
}

interface OpenHooks {
  current(): boolean;
  // Called once, synchronously, only after a confirmed prepaint.
  commit(): boolean;
  committed(): boolean;
  painted(): boolean;
  render(snapshot: Snapshot, current: () => boolean): Promise<boolean>;
  finish(): void;
  rollbackAllowed(): boolean;
  rollback(): void;
}

/** A private prepaint has no keyboard handler, resize ownership, or visible host. */
function provisionalStage() {
  const node = document.createElement('div');
  Object.assign(node.style, { position: 'fixed', left: '-10000px', top: '0', width: '800px', height: '500px', visibility: 'hidden', pointerEvents: 'none' });
  node.setAttribute('aria-hidden', 'true'); node.inert = true;
  document.body.append(node);
  const terminal = new Terminal({ disableStdin: true, allowProposedApi: true });
  let display: NativeDisplay | undefined;
  try { terminal.open(node); display = new NativeDisplay(terminal); }
  catch (error) { terminal.dispose(); node.remove(); throw error; }
  let closed = false;
  return {
    async render(snapshot: Snapshot, current: () => boolean): Promise<boolean> {
      if (closed || !current()) return false;
      await display!.apply(snapshot);
      return !closed && current() && display!.paintedSnapshot() !== null;
    },
    close(): void { if (closed) return; closed = true; display?.dispose(); terminal.dispose(); node.remove(); },
  };
}

/** Move only after exact source confirmation and a physical paint; never replay on failure. */
export async function openNativeNotification(client: Client, notice: Notice, hooks: OpenHooks,
  makeStage: typeof provisionalStage = provisionalStage): Promise<boolean> {
  if (!hooks.current()) return false;
  let stage: ReturnType<typeof provisionalStage> | undefined;
  let lease: Awaited<ReturnType<Client['prepareNotification']>> | undefined;
  let committed = false, finished = false, promoted = false;
  try {
    lease = await client.prepareNotification(notice, hooks.current, async (snapshot, current) => {
      if (!hooks.current() || !current() || snapshot.header.pane_id !== notice.pane_id || snapshot.header.run_id !== notice.run_id) return false;
      if (promoted) return hooks.render(snapshot, () => hooks.current() && current());
      stage ??= makeStage();
      return stage.render(snapshot, () => hooks.current() && current());
    });
    if (!hooks.current() || !await client.confirmNotification(notice, hooks.current) || !hooks.current()) return false;
    if (!lease.promote()) return false;
    promoted = true;
    committed = true;
    if (!hooks.commit()) return false;
    const deadline = performance.now() + 5000;
    while (hooks.committed() && performance.now() < deadline) {
      if (hooks.painted()) {
        if (!hooks.committed()) return false;
        hooks.finish(); finished = true; return true;
      }
      // A modal preserves the prior input owner, so Client.view cannot complete
      // the now-visible target through its active-pane path.
      await client.completeNotificationHandover(notice, hooks.current);
      await new Promise(resolve => setTimeout(resolve, 25));
    }
    return false;
  } catch { return false; }
  finally {
    lease?.release(); stage?.close();
    if (committed && !finished && hooks.rollbackAllowed()) hooks.rollback();
  }
}
