import {focusAssistantPanelView,type AssistantPinnedTarget} from "./assistantPanelView.js";
import {useNormalSessionStore} from "./normalSession.js";
import type { AgentInfo, AgentIntegrationStatusResult, AgentUsageChangedEvent, AskClosedEvent, AskOpenedEvent, DisplayMessageEvent, DisplayRemovedEvent, DisplayUpdatedEvent, GraphChangedEvent, GraphFiredEvent, MachineStatus, PrefsChangedEvent, ServerEvent, SessionSnapshot } from "@sodashitsu/protocol";
import type { Pinia } from "pinia";
import type { ConnectionState, StorePort } from "@sodashitsu/client-core";
import { useAgentForkStore } from "./agentFork.js";
import { useCommandsStore } from "./commands.js";
import { useSessionStore } from "./session.js";
import { useViewStore } from "./view.js";
import { repairView } from "@sodashitsu/client-core";

export interface StoreAdapterOptions {
  /** Immutable, explicitly opened reply target; never used by the ordinary UI. */
  assistantTarget?: AssistantPinnedTarget;
  pinia: Pinia;
  onAuthRequired: () => void;
  onConnectionState: (s: ConnectionState) => void;
  /** `pane.exited`（シェルの終了。design「エラー処理」）。省略可——直後に `pane.closed` が届く。 */
  onPaneExited?: (paneId: string, exitCode: number) => void;
  /** `client.error`（要求 id の無い不正なフレームへの通知）。省略可。 */
  onClientError?: (code: string, message: string) => void;
  /** `StorePort.onOriginRejectSuspected`（D107）。省略可（省けば手がかりを出さない）。 */
  onOriginRejectSuspected?: (suspected: boolean) => void;
  /**
   * エージェントの状態が変わった（20260920-agent-notifications）。**`prev` は本物の前の値**——
   * `session` は前の値を持たないので、ここで更新の直前に読んで渡す。
   * `next` は `null` を取りうる（`PaneAgentStatusChangedEvent.data.agent`）。省略可。
   */
  onAgentChanged?: (paneId: string, prev: AgentInfo | null, next: AgentInfo | null) => void;
  /**
   * スナップショットを適用した（初回・再接続のたび）。**`first` は初回かどうか**——
   * 初回は基準線にし、再接続では「まだ知らせていないもの」だけを知らせる（AC14）。
   * `session.clientId` の有無では判定できない（再接続でも埋まる）ので、`StoreAdapter` 自身が持つ。省略可。
   */
  onSnapshotApplied?: (panes: { paneId: string; agent: AgentInfo | null }[], first: boolean) => void;
  /** pane が閉じた。**`pane.exited` とは別のイベント**（待ち行列と判定済みの掃除に要る）。省略可。 */
  onPaneClosed?: (paneId: string) => void;
  /** pane の直結の所有者が変わった（`pane.attach_changed`。20261008-graph-first の X7）。`clientId` は所有者で、直結が終われば null。グラフの上の窓が、奪われたことを知るのに使う。省略可。 */
  onPaneAttachChanged?: (paneId: string, clientId: string | null) => void;
  /** 公式フック連携の導入状態・自動再開設定が変わった（20260923-agent-session-resume）。省略可。 */
  onAgentIntegrationChanged?: (status: AgentIntegrationStatusResult) => void;
  /**
   * 保存した SSH のマシンの一覧が変わった（`machine.changed`。20260927-multi-host-machines）。**画面の接続がローカルを向いているときだけ**
   * 意味を持つ（リモートを向いていればそのマシンの登録簿）——使うかは呼び出し側（`main.ts`）が決める。省略可。
   */
  onMachinesChanged?: (machines: MachineStatus[]) => void;
  /** 共有の設定が保存された（`prefs.changed`。20260927-cli-mode）。反映するかは `actions/PrefsSync.ts` が決める。省略可。 */
  onPrefsChanged?: (data: PrefsChangedEvent["data"]) => void;
  /**
   * 連携のグラフのイベント（`graph.changed`・`graph.fired`。20260927-agent-graph）。グラフは手元の `soda serve` のものなので、
   * **画面の接続がローカルを向いているときだけ**当てる（別のマシンを向いていればローカルの軽い接続から受ける）——決めるのは呼び出し側（`main.ts`）。省略可。
   */
  onGraphEvent?: (e: GraphChangedEvent | GraphFiredEvent) => void;
  /**
   * 質問のフォームのイベント（`ask.opened`・`ask.closed`。20261002-sodactl-ask）。**中身は載っていない**（id だけ）——`AskController` が `ask.get` で取る。
   * 画面の接続（選択中のマシン）のイベントだけが来る。省略可。
   */
  onNotificationState?:(state:import("@sodashitsu/protocol").NotificationState)=>void;
  onAskEvent?: (e: AskOpenedEvent | AskClosedEvent) => void;
  /** 表示の面のイベント（`display.updated`・`display.removed`。20261007-soda-extensions）。**見出しだけ**——`DisplayController` が中身を `display.get` で取る。省略可。 */
  onDisplayEvent?: (e: DisplayUpdatedEvent | DisplayRemovedEvent | DisplayMessageEvent) => void;
  /**
   * 利用状況の差分（`agent.usage_changed`。20261010-agent-usage PR3）。**見ていると知らせた接続（`agent.usage_watch`）にだけ**届く。
   * 画面の接続（選択中のマシン）のものだけが来る。省略可。
   */
  onUsageChanged?: (data: AgentUsageChangedEvent["data"]) => void;
  /** 拡張の一覧・状態が変わった（`extension.changed`。20261007-ext-host）。**中身は載っていない**——`ExtensionController` が `extension.list` で取り直す。省略可。 */
  onExtensionChanged?: () => void;
}

/**
 * `StorePort` の実装（architecture.md「store/StoreAdapter」）。snapshot とイベントを各ストアに反映する。
 * 認証・接続状態（`onAuthRequired`/`onConnectionState`）は `store/view`（T16）の関心事だが、
 * `store/session`（T14）が先に作られる依存の順序（T14→T16）に合わせ、注入したコールバックへ委ねる
 * （T26 で `store/view` の該当メソッドを bind する）。
 */
export class StoreAdapter implements StorePort {
  /** 最初のスナップショットを適用したか（`onSnapshotApplied` の `first`）。 */
  #appliedSnapshot = false;
  private readonly pairingToasts = new Map<string, number>();

  constructor(private readonly opts: StoreAdapterOptions) {}

  /** 次の snapshot を初回（通知の基準線）として扱う（マシンの切り替え。20260927-multi-host-machines）。 */
  resetBaseline(): void {
    this.#appliedSnapshot = false;
  }

  applySnapshot(s: SessionSnapshot, clientId: string): void {
    const session = useSessionStore(this.opts.pinia);
    session.applySnapshot(s, clientId);
    const first = !this.#appliedSnapshot;
    this.#appliedSnapshot = true;
    this.opts.onSnapshotApplied?.(
      s.panes.flatMap((p) => p.agent === undefined ? [] : [{ paneId: p.id, agent: p.agent }]),
      first,
    );
    // `client.hello` のたび（初回・再接続のたび）に表示を復元する（design「フォーカスと表示」）。
    // `view.restoreView`（T16）はここまで呼び出し元が無かった——T26 で結線した。
    if(!this.opts.assistantTarget)useViewStore(this.opts.pinia).restoreView((workspaceId, tabId) => {
      const tab = session.normal.tabs.get(tabId);
      return tab && tab.workspaceId === workspaceId ? tab.focusedPaneId : null;
    }, useNormalSessionStore(this.opts.pinia).focus);
    this.applyViewRepair();
  }

  /** Current-connection refresh: retain the operator's local selection. */
  updateSnapshot(s: SessionSnapshot, clientId: string): void {
    const selected = useViewStore(this.opts.pinia).focusedPaneId;
    useSessionStore(this.opts.pinia).applySnapshot(s, clientId);
    const successor = selected && !s.panes.some(p => p.id === selected) && s.focus && s.panes.some(p => p.id === s.focus!.paneId)
      ? s.focus.paneId : undefined;
    this.applyViewRepair(successor);
  }

  /** Update live pane observations without replaying session restoration. */
  updatePane(pane: SessionSnapshot['panes'][number]): void {
    useSessionStore(this.opts.pinia).paneUpserted(pane);
  }

  updateContext(snapshot: Pick<SessionSnapshot, 'host' | 'limits' | 'serverVersion'>): void {
    const session = useSessionStore(this.opts.pinia);
    session.host = snapshot.host;
    session.limits = snapshot.limits;
    session.serverVersion = snapshot.serverVersion;
  }

  applyEvent(e: ServerEvent): void {
    this.applyEventToSession(e);
    // `successorPaneId`（20260925-pane-replace-focus-hint）: pane.closed が運ぶ後継ヒントを、
    // この1回の repair 呼び出しだけへ渡す（使い捨て。保持しない）。
    this.applyViewRepair(e.event === "pane.closed" ? e.data.successorPaneId : undefined);
  }

  /**
   * 表示中の pane / tab / workspace が閉じられていたら、残っているものへ表示と焦点を移す（D97）。
   * 構造のイベント以外では何も変わらない（`repairView` が null を返す）ので、毎回呼んでよい。
   * ダイアログを開いている間は、焦点そのものではなく「閉じたときに戻す先」を差し替える（焦点を動かすと
   * `TerminalPane` が `term.focus()` してダイアログからフォーカスを奪うため）。
   */
  private applyViewRepair(successorHint?: string): void {
    const view = useViewStore(this.opts.pinia);
    view.withViewRepair(() => this.repairViewNow(successorHint));
  }

  private repairViewNow(successorHint?: string): void {
    const session = useSessionStore(this.opts.pinia);
    const view = useViewStore(this.opts.pinia);
    if(this.opts.assistantTarget){
      if(!focusAssistantPanelView(this.opts.assistantTarget,session,view))view.clearNormalView();
      return;
    }
    // グラフ画面（20260927-agent-graph）もダイアログと同じく、開いている間は「閉じたときに戻す先」を差し替える。
    const dialogOpen = view.modalOpen;
    const focused = dialogOpen ? (view.preDialogFocusPaneId ?? view.preGraphFocusPaneId ?? view.preAskFocusPaneId ?? view.preExtensionApprovalFocusPaneId ?? view.focusedPaneId) : view.focusedPaneId;
    if(session.normal.hiddenPaneIds.size && !session.normal.tabs.size) {view.clearNormalView();return;}
    const next = repairView({ workspaceId: view.workspaceId, tabId: view.tabId, focusedPaneId: focused }, useNormalSessionStore(this.opts.pinia), successorHint);
    if (!next) return;
    if (!next.workspaceId || !next.tabId) {view.clearNormalView();return;}
    if (next.workspaceId && next.tabId && (next.workspaceId !== view.workspaceId || next.tabId !== view.tabId)) view.setView(next.workspaceId, next.tabId);
    if (next.focusedPaneId === focused) return;
    if (dialogOpen) {
      if (view.openDialog !== null) view.retargetPreDialogFocus(next.focusedPaneId);
      if (view.graphDialogOpen) view.retargetPreGraphFocus(next.focusedPaneId);
      if (view.askOpen) view.retargetPreAskFocus(next.focusedPaneId); // 質問のフォーム（20261002-sodactl-ask）も同じ
      if (view.extensionApprovalOpen) view.retargetPreExtensionApprovalFocus(next.focusedPaneId); // 拡張の承認のダイアログ（20261007-ext-host）も同じ
    } else view.focusPane(next.focusedPaneId);
  }

  private applyEventToSession(e: ServerEvent): void {
    const session = useSessionStore(this.opts.pinia);
    switch (e.event) {
      case "machine.pairing": {
        const view=useViewStore(this.opts.pinia),old=this.pairingToasts.get(e.data.id);
        if(old!==undefined) { view.dismissToast(old);this.pairingToasts.delete(e.data.id); }
        if(!e.data.closed) this.pairingToasts.set(e.data.id,view.toast(e.data.message,{kind:"sticky"}));
        return;
      }
      case "notification.test":
        useViewStore(this.opts.pinia).toast(e.data.message);
        return;
      case "notification.changed": this.opts.onNotificationState?.(e.data); return;
      case "workspace.created":
      case "workspace.updated":
        session.workspaceUpserted(e.data.workspace);
        return;
      case "workspace.closed":
        session.workspaceClosed(e.data.workspaceId);
        return;
      case "workspace.order_changed":
        session.workspacesReordered(e.data.workspaceIds);
        return;
      case "sidebar.layout_changed":
        session.layoutChanged(e.data.layout);
        return;
      case "group.created":
      case "group.updated":
        session.groupUpserted(e.data.group);
        return;
      case "group.deleted":
        session.groupDeleted(e.data.groupId);
        return;
      case "tab.created":
      case "tab.updated":
        session.tabUpserted(e.data.tab);
        return;
      case "layout.updated":
        session.tabUpserted(e.data.tab);
        return;
      case "tab.closed":
        session.tabClosed(e.data.tabId);
        return;
      case "pane.created":
      case "pane.updated":
        session.paneUpserted(e.data.pane);
        return;
      case "pane.closed":
        session.paneClosed(e.data.paneId);
        this.opts.onPaneClosed?.(e.data.paneId);
        return;
      case "pane.agent_status_changed": {
        // **前の値はここでしか取れない**（`session` は履歴を持たない）。更新する前に読む。
        // サーバは `pane.agent_status_changed` を `pane.updated` より**先に** publish するので
        // （`packages/server/src/session/SessionService.ts:361-366`）、この時点の値は「変わる前」。
        const prev = session.panes.get(e.data.paneId)?.agent ?? null;
        session.paneAgentStatusChanged(e.data.paneId, e.data.agent);
        this.opts.onAgentChanged?.(e.data.paneId, prev, e.data.agent);
        return;
      }
      case "pane.size_changed":
        session.paneSizeChanged(e.data.paneId, e.data.cols, e.data.rows);
        return;
      case "pane.attach_changed":
        session.paneAttachChanged(e.data.paneId, e.data.clientId);
        this.opts.onPaneAttachChanged?.(e.data.paneId, e.data.clientId);
        return;
      case "session.focus_changed":
        session.sessionFocusChanged(e.data.focus);
        return;
      case "pane.exited":
        this.opts.onPaneExited?.(e.data.paneId, e.data.exitCode);
        return;
      case "client.error":
        this.opts.onClientError?.(e.data.code, e.data.message);
        return;
      case "agent_integration.changed":
        this.opts.onAgentIntegrationChanged?.(e.data);
        return;
      case "machine.changed":
        this.opts.onMachinesChanged?.(e.data.machines);
        return;
      // 独自コマンド（20260927-custom-command-keys）。
      case "command.updated":
        useCommandsStore(this.opts.pinia).setCatalog(e.data);
        return;
      case "command.popup_closed":
        useCommandsStore(this.opts.pinia).notePopupClosed(e.data.popupId, e.data.exitCode);
        return;
      case "prefs.changed":
        this.opts.onPrefsChanged?.(e.data);
        return;
      case "graph.changed":
      case "graph.fired":
        this.opts.onGraphEvent?.(e);
        return;
      case "ask.opened":
      case "ask.closed":
        this.opts.onAskEvent?.(e);
        return;
      case "extension.changed":
        this.opts.onExtensionChanged?.();
        return;
      // エージェントの fork の進み具合（20261009-agent-fork）。古いサーバは送らない（応答だけで終われる）。
      case "agent.fork_progress":
        useAgentForkStore(this.opts.pinia).apply(e.data);
        return;
      case "display.updated":
      case "display.removed":
      case "display.message":
        this.opts.onDisplayEvent?.(e);
        return;
      case "agent.usage_changed":
        this.opts.onUsageChanged?.(e.data);
        return;
    }
  }

  onAuthRequired(): void {
    this.opts.onAuthRequired();
  }

  onConnectionState(s: ConnectionState): void {
    this.opts.onConnectionState(s);
  }

  onOriginRejectSuspected(suspected: boolean): void {
    this.opts.onOriginRejectSuspected?.(suspected);
  }
}
