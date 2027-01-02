import {setNativeProject} from '../../../../../candidate/native-project-setting';
import {useSessionStore} from "../store/session.js";
import { useViewerTabsStore } from "../store/viewerTabs.js";
import type { AgentIntegrationInstallResult, AgentIntegrationKind, ItemTarget, NewCwd, PaneMoveBlock, WorkspaceGroup } from "@sodashitsu/protocol";
import type { Pinia } from "pinia";
import { markRaw, nextTick, watch } from "vue";
import { preserveClosePreparation } from "./closePreparation.js";
import { openDisplayMenu, pickFocusTarget, withDisplayChange } from "../display/displayOps.js";
import { focusFrame } from "../display/frameRegistry.js";
import type { DisplayHost } from "../injection.js";
import { useDisplayStore } from "../store/display.js";
import type { KeyInputController, ActionPort, FocusPort } from "../keys/KeyInputController.js";
import type { Action, CopyCommand, Dir } from "@sodashitsu/client-core";
import type { InputHold } from "@sodashitsu/client-core";
import type { ConnectionPort, WorktreeRemovePreparation } from "@sodashitsu/client-core";
import { useNormalSessionStore } from "../store/normalSession.js";
import { useNormalMachinesStore } from "../store/normalMachines.js";
import { LOCAL_MACHINE_ID, groupIdOfNavigateKey, paneMoveBlock, paneMoveBlockMessage, isRepresentative, isUngroupedNavigateKey, navigateKeyOfRow, repoMembers } from "@sodashitsu/client-core";
import { useAgentIntegrationsStore } from "../store/agentIntegrations.js";
function creationFailure(error: unknown, label: string): string {
  const code = error && typeof error === "object" && "code" in error ? error.code : undefined;
  return code === "committed_state_unavailable"
    ? `${label}は作成されましたが、現在の状態を確認できません。接続先を確認してください`
    : code === "outcome_unknown"
      ? `${label}の作成結果を確認できません。再実行前に接続先を確認してください`
      : `${label}を作成できませんでした`;
}
function operationFailure(error: unknown, label: string): string {
  const code = error && typeof error === "object" && "code" in error ? error.code : undefined;
  if (code === "previous_verified") return "前の操作結果を確認しました。改めて操作してください";
  if (code === "protected") return "保護された対象が含まれるため、この操作はできません";
  if (code === "different_worktree") return "異なる作業環境には移動できません";
  if (code === "worktree_unavailable") return "作業環境を確認できないため、移動できません";
  if (code === "target_changed") return "画面または対象が変わりました。確認してからやり直してください";
  if (code === "close_pane_unavailable") return "この pane は現在の表示状態では閉じられません。対象を表示し、必要なら拡大してからやり直してください";
  return code === "outcome_unknown" || code === "movement_outcome_unknown" || code === "committed_state_unavailable"
    ? `${label}の結果を確認できません。再実行前に状態を確認してください`
    : `${label}できませんでした。状態を確認してください`;
}
import { useCommandsStore } from "../store/commands.js";
import { useSeenStore, displayStateFor } from "../store/seen.js";
import { orderedAgentPaneIds, type AgentOrderEntry } from "@sodashitsu/client-core";
import { currentNavigableRows, currentVisibleWorkspaceIds, itemGroupIdOf } from "../store/sidebarTree.js";
import {
  buildNewCwd,
  loadNewCwdPath,
  loadNewCwdPolicy,
  loadPaneAgentNameVisible,
  loadPaneBorders,
  loadPaneFrameThickness,
  loadPaneGaps,
  loadPaneOuterBorders,
  loadDisplayBandEdge,
  loadDisplayPanelDock,
  loadDisplayPanelInitial,
  loadShellCwdTracking,
  loadStatusSymbols,
  loadTabBarAlways,
  loadUiStyle,
  useSettingsStore,
} from "../store/settings.js";
import { loadAgentSort, loadSidebarCollapsed, loadSidebarSectionRatio, loadSidebarSectionsCollapsed, loadSidebarWidth, loadWorkspaceSort, readPrefs, useViewStore } from "../store/view.js";
import { loadScrollbackPref } from "../term/scrollback.js";
import { loadTabBarPosition, loadTabBarRightEntries, loadTabBarRightSeparator } from "@sodashitsu/client-core";
import { loadSidebarRows } from "@sodashitsu/client-core";
import { loadThemePrefs } from "@sodashitsu/client-core";
import { clientErrorMessage, errorCodeOf } from "@sodashitsu/client-core";
import { depthFirstPaneIds, neighborPaneId } from "@sodashitsu/client-core";
import type { MenuAt, MenuTarget, UiPort } from "../term/MouseBridge.js";
import { readClipboard, writeClipboard } from "../term/clipboard.js";
import type { TerminalRegistry } from "../term/TerminalRegistry.js";

export interface ActionDispatcherOptions {
  conn: ConnectionPort;
  pinia: Pinia;
  registry: TerminalRegistry;
  keys: KeyInputController;
  /** 新しい pane へ焦点を移す操作の応答を待つ間の入力を溜める関所（D99。`net/InputGate`）。省略時は溜めない。 */
  input?: { holdInput(sourcePaneId: string | null): InputHold };
  /**
   * 通知（20260920-agent-notifications）。`prefix+o` の行き先。**必須**——省略可にすると
   * **結線を落としたときに `prefix+o` が完全に無反応**になる（「キーを押したのに無反応を作らない」）。
   * 必須なら落とした時点で型で落ちる。
   */
  notifications: { focusNext(): void };
  /** クリップボードの画像の貼り付け（20260927-clipboard-image-paste。`term/ImagePaster`）。省略時はメニューの「貼り付け」はテキストだけ（今までの経路）。 */
  imagePaste?: { pasteClipboard(paneId: string): void };
  /** 設定を読み直す（`reloadConfig`）のとき、拡張の設定も読み直す（20261007-ext-host。古いサーバ〔`not_found`〕は黙って無視。省略時は何もしない）。 */
  extensionReload?: () => void;
}

/**
 * `Action` の実行（architecture.md「actions/ActionDispatcher」）。T17：構造の操作／T18：モード・ダイアログ・
 * その他（このファイル）。`ActionPort`・`FocusPort`・`UiPort` を実装する。
 */
export class ActionDispatcher implements ActionPort, FocusPort, UiPort {
  private closePreparationSequence = 0;
  private movementPreparationSequence = 0;
  private movementSelectionRevision = 0;
  private readonly conn: ConnectionPort;
  private readonly rawSession:ReturnType<typeof useSessionStore>;
  private readonly session: ReturnType<typeof useNormalSessionStore>;
  private readonly agentIntegrations: ReturnType<typeof useAgentIntegrationsStore>;
  private readonly seen: ReturnType<typeof useSeenStore>;
  private readonly view: ReturnType<typeof useViewStore>;
  private readonly displays: ReturnType<typeof useDisplayStore>;
  /** 保存した SSH のマシン（20260927-multi-host-machines）。ローカル以外を選んでいる間は session の一覧を使わない。 */
  private readonly viewerTabs: ReturnType<typeof useViewerTabsStore>;
  private readonly machines: ReturnType<typeof useNormalMachinesStore>;
  private readonly settings: ReturnType<typeof useSettingsStore>;
  private readonly commands: ReturnType<typeof useCommandsStore>;
  private readonly registry: TerminalRegistry;
  private readonly keys: KeyInputController;
  private readonly input: ActionDispatcherOptions["input"];
  private readonly notifications: ActionDispatcherOptions["notifications"];
  private readonly imagePaste: ActionDispatcherOptions["imagePaste"];
  private readonly extensionReload: ActionDispatcherOptions["extensionReload"];

  constructor(opts: ActionDispatcherOptions) {
    this.conn = opts.conn;
    this.input = opts.input;
    this.notifications = opts.notifications;
    this.imagePaste = opts.imagePaste;
    this.extensionReload = opts.extensionReload;
    this.rawSession = useSessionStore(opts.pinia);
    this.session = useNormalSessionStore(opts.pinia);
    this.agentIntegrations = useAgentIntegrationsStore(opts.pinia);
    this.seen = useSeenStore(opts.pinia);
    this.view = useViewStore(opts.pinia);
    watch(() => [this.view.workspaceId, this.view.tabId, this.view.focusedPaneId], () => { if (!this.view.repairingView) this.movementSelectionRevision++; }, { flush: "sync" });
    this.displays = useDisplayStore(opts.pinia);
    this.machines = useNormalMachinesStore(opts.pinia);
    this.viewerTabs = useViewerTabsStore(opts.pinia);
    this.settings = useSettingsStore(opts.pinia);
    this.commands = useCommandsStore(opts.pinia);
    this.registry = opts.registry;
    this.keys = opts.keys;
  }

  focusedPaneId(): string | null {
    return this.view.focusedPaneId;
  }

  // --- UiPort --------------------------------------------------------------

  openContextMenu(target: MenuTarget, at: MenuAt): void {
    this.view.openContextMenu(target, at);
  }

  toast(message: string): void {
    this.view.toast(message);
  }

  run(action: Action): void {
    if (this.viewerTabs.active && ["split", "focusDir", "swap", "cyclePane", "closePane", "zoom", "runCommand", "pasteImage", "resizeBy", "copy", "renamePane", "showUsage", "showSubagents", "displayMenu", "focusDisplay"].includes(action.type)) {
      this.view.toast("作業タブを選択してから操作してください。"); return;
    }
    switch (action.type) {
      case "split":
        this.split(action.dir);
        return;
      case "focusDir":
        this.focusDir(action.dir);
        return;
      case "swap":
        this.swap(action.dir);
        return;
      case "cyclePane":
        this.cyclePane(action.delta);
        return;
      case "closePane":
        this.closePane();
        return;
      case "zoom":
        this.zoom();
        return;
      case "newTab":
        this.newTab();
        return;
      case "tabDelta":
        this.tabDelta(action.delta);
        return;
      case "selectNumbers": this.keys.selectNumbers(action.target); return;
      case "paneIndex":
        this.paneIndex(action.index);
        return;
      case "tabIndex":
        this.tabIndex(action.index);
        return;
      case "closeTab":
        this.closeTab();
        return;
      case "newWorkspace":
        this.newWorkspace();
        return;
      case "closeWorkspace":
        this.closeWorkspace();
        return;
      case "enterMode":
        if (action.mode === "navigate") this.view.setNavigateSelection(this.view.workspaceId);
        if (action.mode === "copy") {
          const paneId = this.view.focusedPaneId;
          // copy モードに入るたび、カーソルを端末の現在の末尾位置へ合わせ直す（D94。CopyTarget は
          // pane の acquire 時に一度だけ作られ、位置を自分では追跡し続けないため）。
          if (paneId) {
            const entry = this.registry.get(paneId);
            entry?.copy.resetCursor();
            if (entry) this.showCopyModeBanner(entry);
          }
        }
        return; // モードの実際の遷移は KeyRouter 自身が行う（ModeSink 経由で view.mode に反映済み）
      case "exitMode":
        this.hideCopyModeBanner();
        this.keys.setMode("terminal");
        return;
      case "help":
        this.view.openDialogWithContext({ kind: "help" });
        return;
      case "goto":
        this.view.openDialogWithContext({ kind: "goto" });
        return;
      case "toggleSidebar":
        this.view.toggleSidebar();
        return;
      case "toggleSidebarSection":
        // サイドバーを畳んでいる間も状態は変わる（見た目には出ない）。フォーカスは動かさない（20261004-ui-interaction-polish）。
        this.view.toggleSectionCollapsed(action.section);
        return;
      case "newWorktree": {
        // メニューは `workspace.git`（5 秒周期）を見るが、キーは見ない——作った直後でも始められるように。
        // git でなければサーバが `not_a_git_repository` を返し、下の toast に理由が出る（decisions.md D3）。
        const workspaceId = this.view.workspaceId;
        if (workspaceId) this.newWorktree(workspaceId);
        return;
      }
      case "detach":
        void this.conn.request("client.detach", {}).catch(() => undefined); // 後始末は Connection 自身が行う（D58）
        return;
      // 20260920-agent-notifications。**`switch` に `default` も網羅性の検査も無い**ので、
      // 足し忘れてもキーが黙って何もしないだけで型では落ちない。
      case "settings":
        this.view.openDialogWithContext({ kind: "settings" });
        return;
      case "nextNotification":
        this.notifications.focusNext();
        return;
      // 20261005-notify-bell。応答せずに閉じた知らせの一覧（画面のベルのボタンからも開ける）。
      case "openNotificationHistory":
        this.view.openDialogWithContext({ kind: "notificationHistory" });
        return;
      case "editScrollback":
        this.editScrollback();
        return;
      case "reloadConfig":
        this.reloadConfig();
        return;
      case "runCommand":
        this.runCommand(action.commandId);
        return;
      case "navigate":
        this.navigate(action.op, action.dir);
        return;
      case "resizeBy":
        this.resizeBy(action.dir, action.amount);
        return;
      case "copy":
        this.copy(action.cmd);
        return;
      case "renamePane":
        this.beginRenamePane();
        return;
      case "renameTab":
        this.beginRenameTab();
        return;
      case "renameWorkspace":
        this.beginRenameWorkspace();
        return;
      // 20260923-missing-keybinding-actions。
      case "workspaceDelta":
        this.workspaceDelta(action.delta);
        return;
      case "lastPane":
        this.lastPane();
        return;
      case "moveTab":
        this.moveTab(action.direction);
        return;
      // 20260923-workspace-grouping。
      case "moveWorkspace":
        this.moveWorkspace(action.direction);
        return;
      case "agentDelta":
        this.agentDelta(action.delta);
        return;
      case "focusAgentIndex":
        this.focusAgentIndex(action.index);
        return;
      // 20260927-cli-mode（herdr にあって Web に無かった操作。design D-7）。
      case "workspaceIndex":
        this.workspaceIndex(action.index);
        return;
      case "openWorktree": {
        const workspaceId = this.view.workspaceId;
        if (!workspaceId) return;
        // herdr と同じく、linked worktree の workspace からは始めない（一覧は repo の本体から開く。herdr の
        // 「New and open worktree actions start from the repo parent workspace.」）。
        if (this.session.workspaces.get(workspaceId)?.git?.isLinkedWorktree === true) {
          this.view.toast("worktree を開く操作は、repo の本体の workspace から始めてください。");
          return;
        }
        this.openWorktree(workspaceId);
        return;
      }
      case "removeWorktree":
        this.removeCurrentWorktree();
        return;
      case "swapWithFocused":
        this.swapWithFocused(action.paneId);
        return;
      case "stopServer":
        this.view.openDialogWithContext({ kind: "confirmStopServer", ...this.stopTarget() });
        return;
      // 20260927-agent-graph。グラフはダイアログの 1 枠とは別の状態。デスクトップでは基本画面とグラフの画面の入れ替え（サイドバーにフォーカスがあるときも同じ。20261008-graph-first）、
      // 1 列の画面では重ねるダイアログを開く（閉じるのはダイアログ自身。Esc・閉じるボタン・同じキー）。
      // 基本画面以外（グラフ・ダッシュボード）では、同じキーで基本画面へ戻す（ダッシュボードに入るキーは、今回は足さない。20261010-agent-usage PR3）。
      case "openGraph":
        if (this.view.screen === "graph") this.view.closeGraph();
        else if (this.view.screen !== "base") this.view.setScreen("base");
        else this.view.openGraph();
        return;
      case "displayMenu":
        this.displayMenu();
        return;
      case "focusDisplay":
        void this.focusDisplay();
        return;
      // 20261010-agent-usage PR4。フォーカスしている pane の、そのセッションの利用状況の窓（もう一度で閉じる）。エージェントが居ないときは何もしない。
      case "showUsage": {
        const paneId = this.view.focusedPaneId;
        if (!paneId || !this.session.panes.get(paneId)?.agent) return;
        this.view.togglePaneInfo(paneId);
        return;
      }
      // Active count does not include completed history; keep the existing entry available for an agent with zero current children.
      case "showSubagents": {
        const paneId=this.view.focusedPaneId;if(paneId)this.showSubagentsOf(paneId);return;
      }
    }
  }

  showSubagentsOf(paneId:string):void{
    if(!this.session.panes.get(paneId)?.agent)return;
    this.view.openDialogWithContext({kind:"subagents",machineId:this.machines.selectedId,paneId});
  }

  /** pane の右クリックのメニュー・グラフのノードのメニューの「利用状況…」（20261010-agent-usage PR4）。エージェントの居る pane だけ。 */
  showPaneInfo(paneId: string): void {
    if (!this.session.panes.get(paneId)?.agent) return;
    this.view.openPaneInfo(paneId);
  }

  private nativeApps: import('../../../../../candidate/native-apps').NativeApps | null = null;
  setNativeApps(owner:import('../../../../../candidate/native-apps').NativeApps):void { this.nativeApps=owner; }
  confirmNativeApp(label:string,selection:import('../../../../../src/apps').AppSelection,revision:number):void {
    const ctx=this.view.dialogContext,owner=this.nativeApps;
    if((ctx?.kind!=='newTab' && ctx?.kind!=='addPjApp')||!owner)return;
    const workspace=ctx.workspaceId,selected={workspace:this.view.workspaceId,tab:this.view.tabId,pane:this.view.focusedPaneId,screen:this.view.screen};
    const unchanged=()=>this.machines.selectedId===LOCAL_MACHINE_ID && this.view.workspaceId===selected.workspace && this.view.tabId===selected.tab && this.view.focusedPaneId===selected.pane && this.view.screen===selected.screen;
    const physical=owner.client.connectionId;
    const after=()=>unchanged() && !this.view.modalOpen && physical!==null && owner.client.connectionId===physical;
    const before=()=>unchanged() && owner.catalog.catalog?.workspace_id===workspace && owner.catalog.catalog.source_revision===revision;
    try {
      owner.submit({kind:'create',workspace_id:workspace,label:label.trim(),selection},before,(document,outcome)=>{
        if(!('tab_id' in outcome))return;
        const tab=document.snapshot.workspaces.find(w=>w.id===workspace)?.tabs.find(t=>t.id===outcome.tab_id);
        const app=tab?.panes.find(p=>p.id===outcome.pane_id);
        if(!tab || !app || app.content.kind!=='app' || app.content.binding.id!==outcome.instance_id || app.content.binding.extension_key!==selection.extension_key || tab.app_perspective!=='app')return;
        const worker=tab.panes.find(p=>p.id===tab.focused_pane_id && p.content.kind==='terminal');
        if(!worker || !after())return;
        this.view.setView(workspace,tab.id);this.view.focusPane(worker.id);
      },after);
      if(this.view.dialogContext===ctx)this.view.closeDialog();
    } catch {this.view.toast('アプリを作成できませんでした。候補を確認し直してください');}
  }

  confirmNativeBuiltin(label:string,revision:number):void {
    const ctx=this.view.dialogContext,owner=this.nativeApps;
    if(ctx?.kind!=='newTab'||!owner)return;
    const workspace=ctx.workspaceId,project=this.session.workspaces.get(workspace)?.projectDir;
    if(!project)return;
    const selected={workspace:this.view.workspaceId,tab:this.view.tabId,pane:this.view.focusedPaneId,screen:this.view.screen},physical=owner.client.connectionId;
    const unchanged=()=>this.machines.selectedId===LOCAL_MACHINE_ID && this.view.workspaceId===selected.workspace && this.view.tabId===selected.tab && this.view.focusedPaneId===selected.pane && this.view.screen===selected.screen && this.session.workspaces.get(workspace)?.projectDir===project;
    const after=()=>unchanged()&&!this.view.modalOpen&&physical!==null&&owner.client.connectionId===physical;
    const before=()=>unchanged()&&owner.catalog.catalog?.workspace_id===workspace&&owner.catalog.catalog.source_revision===revision;
    try {
      owner.submit({kind:'create_builtin',workspace_id:workspace,label:label.trim()},before,(document,outcome)=>{
        if(!('tab_id' in outcome))return;
        const tab=document.snapshot.workspaces.find(w=>w.id===workspace)?.tabs.find(t=>t.id===outcome.tab_id),pane=tab?.panes.find(p=>p.id===outcome.pane_id);
        if(!tab||!pane||pane.content.kind!=='app'||pane.content.binding.id!==outcome.instance_id||pane.content.binding.extension_key!=='builtin:workspace'||tab.app_perspective!=='app')return;
        const worker=tab.panes.find(p=>p.id===tab.focused_pane_id&&p.content.kind==='terminal');if(!worker||!after())return;
        this.view.setView(workspace,tab.id);this.view.focusPane(worker.id);
      },after);
      if(this.view.dialogContext===ctx)this.view.closeDialog();
    } catch {this.view.toast('開発タブを作成できませんでした');}
  }

  /** T23（`NameDialog`）が新規 tab の名前を確定したときに呼ぶ。 */
  confirmNewTab(label: string, plugin?: import("@sodashitsu/protocol").PluginTab, nativeView?: import("@sodashitsu/protocol").NativeTabView): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "newTab") return;
    this.view.closeDialog();
    const trimmed = label.trim();
    if (nativeView) {
      void this.viewerTabs.create({ kind: nativeView, label: trimmed || nativeView,
        machineId: this.machines.selectedId, workspaceId: ctx.workspaceId })
        .catch(() => this.view.toast("閲覧タブを作成できません。操作元の接続を確認してください。"));
      return;
    }
    const hold = nativeView ? undefined : this.input?.holdInput(this.view.focusedPaneId); // D99：応答までに打った文字は新しい pane へ
    // 元の pane は焦点の pane が**作る先の workspace にあるときだけ**（無ければ載せない → その workspace の場所。design D7）。
    // **ダイアログを閉じた後に読む**——開いている間に焦点の pane が閉じられたら、閉じたときに戻す先へ差し替わっている（D97）。
    const newCwd = this.newCwdFor(this.focusedPaneIn(ctx.workspaceId), ctx.workspaceId);
    this.conn
      .request("tab.create", { workspaceId: ctx.workspaceId, ...(trimmed ? { label: trimmed } : {}), ...(plugin ? { plugin } : { newCwd }), ...(nativeView ? { nativeView } : {}) })
      .then((result) => {
        if (nativeView && result.tab.nativeView !== nativeView) this.view.toast("接続先のSodashitsuを更新してください。このサーバーは選択したタブの種類に未対応です");
        this.view.setView(ctx.workspaceId, result.tab.id);
        this.view.focusPane(result.pane.id);
        this.releaseHold(hold, result.pane.id);
        this.noteCwdFallback(result);
        if (result.labelOutcomeUnknown) this.view.toast("タブは作成されました。名前の変更結果を確認してください");
      })
      .catch((error: unknown) => {
        hold?.cancel();
        this.view.toast(creationFailure(error, "タブ"));
      });
  }

  // --- session の一覧と切り替え（20260926-named-session-ui。herdr の `session attach`）----------------

  /** 名前付き session の数を取り直す（hello のたび。サイドバーの入口の表示条件）。失敗は黙って前の値のまま。 */
  refreshServerSessions(): Promise<void> {
    // リモートのマシンを選んでいる間は、そのマシンの session の一覧を読まない（手元のブラウザのホスト名でそのポートを開けない）。
    if (this.machines.selectedId !== LOCAL_MACHINE_ID) {
      this.session.setNamedSessionCount(0);
      return Promise.resolve();
    }
    return this.conn
      .request("server.sessions", {})
      .then((r) => this.session.setNamedSessionCount(r.sessions.filter((e) => !e.default).length))
      .catch(() => undefined);
  }

  /** 独自コマンドの一覧を取り直す（20260927-custom-command-keys。接続ごとに `main.ts` が呼ぶ）。 */
  refreshCommands(): Promise<void> {
    return this.conn
      .request("command.list", {})
      .then((r) => this.commands.setCatalog(r))
      .catch(() => undefined);
  }

  /**
   * 独自コマンドを走らせる（20260927-custom-command-keys。herdr の `[[keys.command]]`）。送るのは id と、このブラウザでフォーカス中の pane だけ
   * （コマンドの文字列はサーバの `commands.json` にある）。一覧に無い id（読み直しで消えた）・焦点の無いときは何もしない。
   * - `shell`：裏で走らせ、「走らせました」を知らせる。
   * - `pane`：scrollback の編集と同じく、応答の pane へ焦点を移す（入力は応答まで溜める）。
   * - `popup`：浮いた端末の部品（`CommandPopup.vue`）を開く。大きさは部品が画面から決めて `command.run` を送る。
   */
  private runCommand(commandId: string): void {
    const def = this.commands.catalog.find((c) => c.id === commandId);
    const paneId = this.view.focusedPaneId;
    if (!def || !paneId) return;
    const label = def.description ?? def.id;
    if (def.type === "popup") {
      this.view.openDialogWithContext({
        kind: "commandPopup",
        commandId,
        paneId,
        title: label,
        ...(def.width !== undefined ? { width: def.width } : {}),
        ...(def.height !== undefined ? { height: def.height } : {}),
      });
      return;
    }
    if (def.type === "shell") {
      this.conn
        .request("command.run", { commandId, paneId })
        .then(() => this.view.toast(`「${label}」を走らせました。`))
        .catch((err: unknown) => this.view.toast(commandErrorMessage(err)));
      return;
    }
    const current = this.worktreeViewGuard();
    const hold = this.input?.holdInput(paneId);
    this.conn
      .request("command.run", { commandId, paneId })
      .then((r) => {
        if (!current()) { hold?.cancel(); return; }
        const pane = r.type === "pane" ? r.pane : null;
        // コマンドがすぐ終わると、応答の前に pane が閉じている（焦点は pane.closed の後継で元の pane に戻っている）
        if (pane && this.session.panes.has(pane.id)) this.view.focusPane(pane.id);
        this.releaseHold(hold, pane?.id ?? paneId);
      })
      .catch((err: unknown) => {
        hold?.cancel();
        this.view.toast(commandErrorMessage(err));
      });
  }

  /** 一覧のダイアログを開く。**先にサーバへ聞く**（開く時点の一覧）。 */
  openSessionSwitcher(): void {
    if (this.machines.selectedId !== LOCAL_MACHINE_ID) {
      this.view.toast("ほかのマシンを選んでいる間は session を切り替えられません（ローカルに戻ってから）");
      return;
    }
    this.conn
      .request("server.sessions", {})
      .then((r) => {
        this.session.setNamedSessionCount(r.sessions.filter((e) => !e.default).length);
        this.view.openDialogWithContext({ kind: "sessionSwitch", sessions: r.sessions });
      })
      .catch(() => this.view.toast("session の一覧を取れませんでした"));
  }

  /**
   * 別の session の画面を新しいタブで開き、ダイアログを閉じる。別の session は別のオリジンなので、開いた先はその session の Cookie が
   * 無ければログイン画面になる。`noopener,noreferrer`：開いた先から元のページ（`window.opener`）を操作させず、URL も渡さない。
   */
  openServerSession(url: string): void {
    window.open(url, "_blank", "noopener,noreferrer");
    this.view.closeDialog();
  }

  // --- worktree（20260920-git-worktree-actions）-------------------------------

  private worktreeViewGuard(): () => boolean {
    const workspace = this.view.workspaceId, tab = this.view.tabId, dialog = this.view.dialogContext;
    const machine = this.machines.selectedId, client = this.session.clientId, revision = this.movementSelectionRevision;
    return () => this.view.workspaceId === workspace && this.view.tabId === tab && this.view.dialogContext === dialog &&
      this.machines.selectedId === machine && this.session.clientId === client && this.movementSelectionRevision === revision;
  }

  /** 作成のダイアログを開く。**先にサーバへ聞く**——パスのプレビューに根とリポジトリ名が要るため。 */
  newWorktree(workspaceId: string): void {
    const current = this.worktreeViewGuard();
    this.conn
      .request("worktree.list", { workspaceId })
      .then((info) => { if (current() && this.session.workspaces.has(workspaceId)) this.view.openDialogWithContext({ kind: "worktreeCreate", workspaceId, info }); })
      .catch((err: unknown) => { if (current()) this.view.toast(worktreeErrorMessage(err)); });
  }

  /** 一覧のダイアログを開く。**空なら開かずに知らせる**（選ぶものが無いダイアログを見せない）。 */
  openWorktree(workspaceId: string): void {
    const current = this.worktreeViewGuard();
    this.conn
      .request("worktree.list", { workspaceId })
      .then((info) => {
        if (!current() || !this.session.workspaces.has(workspaceId)) return;
        if (info.entries.length === 0) {
          this.view.toast("この repo にはまだ worktree がありません。");
          return;
        }
        this.view.openDialogWithContext({ kind: "worktreeOpen", workspaceId, entries: info.entries });
      })
      .catch((err: unknown) => { if (current()) this.view.toast(worktreeErrorMessage(err)); });
  }

  /** 作って、その場所を cwd に workspace を開く（`confirmNewTab` と同じ形）。 */
  confirmWorktreeCreate(branch: string): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "worktreeCreate") return;
    const trimmed = branch.trim();
    if (!trimmed) return; // 空では確定しない（ボタンも disabled）
    this.view.closeDialog();
    const current = this.worktreeViewGuard();
    const hold = this.input?.holdInput(this.view.focusedPaneId); // D99
    this.conn
      .request("worktree.create", { workspaceId: ctx.workspaceId, branch: trimmed })
      .then((created) => {
        if (!current()) { hold?.cancel(); this.view.toast(`worktree は ${created.path} に作成されました。一覧から開いてください`); return; }
        this.openWorkspaceAt(created.path, trimmed, hold, current);
      })
      .catch((err: unknown) => {
        hold?.cancel();
        this.view.toast(worktreeErrorMessage(err));
      });
  }

  /** 選んだ worktree を開く。**既に開いていればそこへ移るだけ**（同じ場所の workspace を 2 つ作らない）。 */
  confirmWorktreeOpen(path: string): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "worktreeOpen") return;
    this.view.closeDialog();
    const existing = [...this.session.workspaces.values()].find((w) => w.cwd === path);
    if (existing) {
      this.view.selectWorkspace(existing.id);
      void this.conn.request("workspace.focus", { workspaceId: existing.id }).catch(() => undefined);
      return;
    }
    // 一覧で選んだ項目のブランチ名（detached なら git が返すとおり branch は null なので、パスの末尾で代える）。
    const label = ctx.entries.find((e) => e.path === path)?.branch ?? path.split("/").pop() ?? path;
    this.openWorkspaceAt(path, label, this.input?.holdInput(this.view.focusedPaneId), this.worktreeViewGuard());
  }

  /**
   * worktree 一覧の行から削除を実行する（20260924-worktree-remove）。確認を経る
   * （design「クライアント側」・AC-I1・AC-I2）。現在開いている workspace の cwd と一致すれば、
   * 確認の文言でそれが伝わる（AC4）。
   */
  removeWorktree(sourceWorkspaceId: string, path: string): void {
    this.prepareWorktreeRemove(sourceWorkspaceId, path, false);
  }

  private prepareWorktreeRemove(sourceWorkspaceId: string, path: string, closeOnCancel: boolean): void {
    if (!this.conn.prepareWorktreeRemove) { this.view.toast("worktree の削除は現在利用できません。"); return; }
    const current = this.worktreeViewGuard();
    void this.conn.prepareWorktreeRemove(sourceWorkspaceId, path).then(preparation => {
      if (!current()) return;
      this.view.openDialogWithContext({ kind: "confirmWorktreeRemove", sourceWorkspaceId, path,
        openWorkspaceId: preparation.openWorkspaceId, preparation: markRaw(preparation),
        ...(closeOnCancel ? { closeOnCancel: true as const } : {}) });
    }).catch((err: unknown) => { if (current()) this.view.toast(worktreeErrorMessage(err)); });
  }

  confirmWorktreeRemove(): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "confirmWorktreeRemove") return;
    if (!ctx.preparation) { this.view.toast("削除対象を確認できません。もう一度操作してください。"); return; }
    this.view.closeDialog();
    this.sendWorktreeRemove(ctx.preparation, false, ctx.closeOnCancel === true);
  }

  confirmWorktreeRemoveForce(): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "confirmWorktreeRemoveForce") return;
    if (!ctx.preparation) { this.view.toast("削除対象を確認できません。もう一度操作してください。"); return; }
    this.view.closeDialog();
    this.sendWorktreeRemove(ctx.preparation, true, ctx.closeOnCancel === true);
  }

  private sendWorktreeRemove(preparation: WorktreeRemovePreparation, force: boolean, closeOnCancel: boolean): void {
    if (!this.conn.commitWorktreeRemove) { this.view.toast("worktree の削除は現在利用できません。"); return; }
    const current = this.worktreeViewGuard();
    void this.conn.commitWorktreeRemove(preparation, force).then(() => {
      if (!current() || preparation.workspaceId === preparation.openWorkspaceId) return;
      this.openWorktree(preparation.workspaceId);
    }).catch((err: unknown) => {
      const code = errorCodeOf(err);
      if (!force && (code === "worktree_dirty" || code === "worktree_locked")) {
        if (current()) this.view.openDialogWithContext({
          kind: "confirmWorktreeRemoveForce", sourceWorkspaceId: preparation.workspaceId,
          path: preparation.path, openWorkspaceId: preparation.openWorkspaceId,
          preparation: markRaw(preparation), reason: code === "worktree_locked" ? "locked" : "dirty",
          ...(closeOnCancel ? { closeOnCancel: true as const } : {}),
        });
        else this.view.toast(worktreeErrorMessage(err));
        return;
      }
      this.view.toast(worktreeErrorMessage(err));
      if (current() && !closeOnCancel && code !== "worktree_remove_outcome_unknown" &&
          code !== "worktree_removed_close_unknown" && code !== "worktree_removed_state_unavailable") this.openWorktree(preparation.workspaceId);
    });
  }

  /**
   * その場所を cwd に workspace を作って表示を移す（作成と一覧の共通の後半）。
   * **label にブランチ名を渡す**（review ラウンド1）。渡さなければサーバが worktree の根のフォルダ名を自動の名前にする
   * （20260921-workspace-auto-label。以前は一律に `"1"` で、worktree を 2 つ作ると `1` が並んだ）が、ダイアログで選んだブランチ名のほうが
   * 情報が多い（`feature/x` の `/` はフォルダ名では消える）ので渡す——herdr（名前を渡さない）との違い（`docs/herdr-parity.md` の H01b ④）。
   * 2 行目のブランチ表示は `ahead > 0 || behind > 0` のときだけなので、**上流の無い新しい worktree は構造上そこに出ない**。
   */
  private openWorkspaceAt(cwd: string, label: string, hold: InputHold | undefined, current: () => boolean): void {
    // **場所を明示する経路なので `newCwd` を載せない**——方針に関わらず worktree の場所で開く（AC11・design D5）。
    this.conn
      .request("workspace.create", { cwd, label })
      .then((result) => {
        if (!current()) { hold?.cancel(); this.view.toast("workspace は作成されました。一覧から開いてください"); return; }
        this.view.setView(result.workspace.id, result.tab.id);
        this.view.focusPane(result.pane.id);
        this.releaseHold(hold, result.pane.id);
        if (result.labelOutcomeUnknown) this.view.toast("workspace は作成されました。名前の変更結果を確認してください");
      })
      .catch((err: unknown) => {
        hold?.cancel();
        const code = err && typeof err === "object" && "code" in err ? err.code : undefined;
        this.view.toast(code === "committed_state_unavailable" || code === "outcome_unknown"
          ? `${creationFailure(err, "workspace")} worktree は残っています。一覧から確認してください。`
          : `workspace を開けませんでした。worktree は ${cwd} に残っています。一覧から確認してください。`);
      });
  }

  // --- 手動グループ（20260923-workspace-grouping。herdr に前例が無い独自拡張）------------------

  /** 「新しいグループを作る…」（`ContextMenu`）。名前を確定したら、右クリック元の workspace を追加する。 */
  createGroupForWorkspace(workspaceId: string): void {
    this.view.openDialogWithContext({ kind: "createGroup", workspaceId });
  }

  /**
   * `NameDialog` が確定したときに呼ぶ。`layout` を持つサーバには `group.create` に `workspaceId` を添えて 1 回で送る
   * （項目丸ごと入る）。`layout` の無い古いサーバは `workspaceId` を黙って落とすので、今までの 2 段（`group.create` →
   * 作成したグループへ項目の workspace 全部を追加）を残す（design「古いサーバ・古い画面」）。
   * **2段階の失敗を区別する**（タスク点検の指摘）：`group.create` 自体が失敗すればグループは
   * 存在しないので「作成できませんでした」。それが成功した後の追加だけが失敗した場合は
   * グループ自体は残っている（空のグループとしてサイドバーに出る）ので、
   * 「作成できませんでした」と伝えると実際の状態と食い違う——別の文言にする（ロールバック＝
   * 作ったグループを削除する、まではしない。空のグループは無害で design のエラー処理どおり）。
   */
  confirmCreateGroup(label: string): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "createGroup") return;
    this.view.closeDialog();
    const trimmed = label.trim();
    if (!trimmed) return; // 空では確定しない（ボタンも disabled）
    void this.conn.request("group.create", { label: trimmed, workspaceId: ctx.workspaceId }).catch(error => this.view.toast(operationFailure(error, "グループの作成")));
  }

  renameGroupById(groupId: string): void {
    const group = this.session.groups.get(groupId);
    if (!group) return;
    this.view.openDialogWithContext({ kind: "renameGroup", groupId, currentLabel: group.label });
  }

  confirmRenameGroup(label: string): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "renameGroup") return;
    this.view.closeDialog();
    const trimmed = label.trim();
    if (!trimmed) return;
    void this.conn.request("group.rename", { groupId: ctx.groupId, label: trimmed, expectedLabel: ctx.currentLabel }).catch(error => this.view.toast(operationFailure(error, "グループ名の変更")));
  }

  /** グループを削除する（メンバーの workspace 自体は消えない）。herdr に前例が無いため確認は design どおり無し。 */
  deleteGroupById(groupId: string): void {
    void this.conn.request("group.delete", { groupId }).catch(error => this.view.toast(operationFailure(error, "グループの削除")));
  }

  /**
   * 折りたたみの切り替え（サーバに永続化。`WorkspaceGroup.collapsed`。AC6）。**値をサーバに
   * 反転させる**（`pane.zoom` の `mode: "toggle"` と同じ考え方。タスク点検の指摘：クライアントが
   * 今の値を読んで反転して送る形だと、応答前に連続で呼ばれたとき〔すばやい2回クリック〕両方が
   * 同じ古い値から同じ結果を送ってしまい、2回目が効かなくなる）。
   */
  toggleGroupCollapsed(groupId: string): void {
    void this.conn.request("group.toggle_collapsed", { groupId }).catch(error => this.view.toast(operationFailure(error, "グループの折りたたみ")));
  }

  /** グループの選択肢（レイアウトの順。一番上の `g:` の並び、レイアウトに無いものは末尾）。 */
  private groupsInLayoutOrder(): WorkspaceGroup[] {
    const groups = this.session.groups;
    const ordered: WorkspaceGroup[] = [];
    for (const ref of this.session.effectiveLayout.top) {
      const group = ref.startsWith("g:") ? groups.get(ref.slice(2)) : undefined;
      if (group && !ordered.includes(group)) ordered.push(group);
    }
    for (const group of groups.values()) if (!ordered.includes(group)) ordered.push(group);
    return ordered;
  }

  /**
   * 「グループへ追加…」「別のグループへ移す…」。選択肢はレイアウトの順。移すときは今のグループを除く。
   * **選べるグループが無ければ開かずに知らせる**（`openWorktree` と同じ形）。
   */
  openGroupPicker(workspaceId: string): void {
    const current = itemGroupIdOf(this.session, workspaceId);
    const groups = this.groupsInLayoutOrder().filter((g) => g.id !== current);
    if (groups.length === 0) {
      this.view.toast("まだグループがありません。");
      return;
    }
    this.view.openDialogWithContext({ kind: "addToGroup", workspaceId, groups, ...(current !== null ? { moving: true as const } : {}) });
  }

  confirmAddToGroup(groupId: string): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "addToGroup") return;
    this.view.closeDialog();
    const failed = (error: unknown): void => {
      this.view.toast(operationFailure(error, "グループへの追加"));
    };
    void this.conn.request("group.add_member", { groupId, workspaceId: ctx.workspaceId }).catch(failed);
  }

  /**
   * 項目（workspace・worktree グループはひとかたまり）を、別のグループへ入れる・「グループなし」へ出す（`groupId` が null）。
   * グラフの画面（20261008-graph-first PR4 T15b）から呼ぶ。サイドバーの「グループへ追加…」「グループから外す」と同じ方式で、結果を返す
   * （失敗したときは、トーストを出して false）。
   */
  async moveItemToGroup(workspaceId: string, groupId: string | null): Promise<boolean> {
    try {
      if (groupId === null) await this.conn.request("group.remove_member", { workspaceId });
      else await this.conn.request("group.add_member", { groupId, workspaceId });
      return true;
    } catch (error) {
      this.view.toast(operationFailure(error, groupId === null ? "グループからの移動" : "グループへの追加"));
      return false;
    }
  }

  // --- エージェントの fork（20261009-agent-fork PR2）--------------------------------------------------

  /** pane の「会話を fork…」。確定の前の画面（`AgentForkDialog`）を開く。 */
  openAgentFork(paneId: string): void {
    this.view.openDialogWithContext({ kind: "agentFork", paneId });
  }

  /** 「グループから外す」（項目がグループに入っているときだけ `ContextMenu` が出す）。古いサーバは項目の workspace 全部に順に送る。 */
  removeWorkspaceFromGroup(workspaceId: string): void {
    void this.conn.request("group.remove_member", { workspaceId }).catch(error => this.view.toast(operationFailure(error, "グループからの移動")));
  }

  /**
   * グループの見出しの「上へ移動」「下へ移動」（`item.move_by`。一番上の項目として 1 つ動かす）。
   * 名前順のときは一番上の並べ替えを受け付けず知らせる（design「並びと名前順」）。端では動かない（`moved: false`・何も知らせない）。
   */
  moveGroupBy(groupId: string, direction: "previous" | "next"): void {
    if (this.view.workspaceSort === "name") {
      this.view.toast("名前順では並べ替えできません");
      return;
    }
    void this.conn.request("item.move_by", { item: { kind: "group", groupId }, direction }).catch(error => this.view.toast(operationFailure(error, "グループの移動")));
  }

  /** 「グループなし」の見出しの「上へ移動」「下へ移動」（`item.move_by`。グループと同じ決まり）。 */
  moveUngroupedBy(direction: "previous" | "next"): void {
    if (this.view.workspaceSort === "name") {
      this.view.toast("名前順では並べ替えできません");
      return;
    }
    void this.conn.request("item.move_by", { item: { kind: "ungrouped" }, direction }).catch(error => this.view.toast(operationFailure(error, "「グループなし」の移動")));
  }

  // --- 公式フック連携（20260923-agent-session-resume）-------------------------

  /** 設定画面の「エージェント連携」節を開いたときに呼ぶ（`client.hello` のスナップショットには含まれない）。 */
  private agentIntegrationRevision = 0;
  async refreshAgentIntegrationStatus(): Promise<void> {
    const revision = ++this.agentIntegrationRevision;
    try {
      const status = await this.conn.request("agent_integration.status", {});
      if (revision === this.agentIntegrationRevision) this.agentIntegrations.setStatus(status);
    } catch (error) {
      if (revision !== this.agentIntegrationRevision) return;
      this.agentIntegrations.status = null;
      this.view.toast(operationFailure(error, "エージェント連携の取得"));
    }
  }

  /** 導入・解除の結果（`agent_integration.changed` で最新状態が自動的に届く。ここで store は更新しない）。 */
  async installAgentIntegration(kind: AgentIntegrationKind): Promise<AgentIntegrationInstallResult> {
    ++this.agentIntegrationRevision;
    try { return await this.conn.request("agent_integration.install", { kind }); }
    finally { await this.refreshAgentIntegrationStatus(); }
  }

  async uninstallAgentIntegration(kind: AgentIntegrationKind): Promise<AgentIntegrationInstallResult> {
    ++this.agentIntegrationRevision;
    try { return await this.conn.request("agent_integration.uninstall", { kind }); }
    finally { await this.refreshAgentIntegrationStatus(); }
  }

  /** Claude Code のステータスラインの包み（20261010-agent-usage の PR2。フックの導入とは別。押したときだけ書き換える）。 */
  async installStatusLineWrap(kind?: "claude" | "agy" | "copilot"): Promise<AgentIntegrationInstallResult> {
    ++this.agentIntegrationRevision;
    try { return await this.conn.request("agent_integration.statusline_install", kind ? { kind } : {}); }
    finally { await this.refreshAgentIntegrationStatus(); }
  }

  async uninstallStatusLineWrap(kind?: "claude" | "agy" | "copilot"): Promise<AgentIntegrationInstallResult> {
    ++this.agentIntegrationRevision;
    try { return await this.conn.request("agent_integration.statusline_uninstall", kind ? { kind } : {}); }
    finally { await this.refreshAgentIntegrationStatus(); }
  }

  async setAgentIntegrationAutoResume(enabled: boolean): Promise<void> {
    await this.conn.request("agent_integration.set_auto_resume", { enabled });
  }

  /**
   * 新しく開く場所（20260921-new-terminal-cwd）。方針はこのブラウザの設定から、その時点の値で作る——設定を変えても
   * 既に開いている pane には何も送らない（AC10）。「引き継ぐ」の元の pane は呼ぶ側が決める（design D7）。
   */
  private newCwdFor(sourcePaneId: string | null, workspaceId?: string | null): NewCwd {
    if (this.settings.newCwdPreferProjectDir) {
      const wsId =
        workspaceId ??
        (sourcePaneId
          ? this.session.tabs.get(this.session.panes.get(sourcePaneId)?.tabId ?? "")?.workspaceId
          : null);
      const projectDir = wsId ? this.session.workspaces.get(wsId)?.projectDir?.trim() : "";
      if (projectDir) {
        return { policy: "path", path: projectDir };
      }
    }
    return buildNewCwd(this.settings.newCwdPolicy, this.settings.newCwdPath, sourcePaneId);
  }

  /** 焦点の pane が `workspaceId` の中にあればその id、無ければ null。 */
  private focusedPaneIn(workspaceId: string): string | null {
    const paneId = this.view.focusedPaneId;
    const pane = paneId ? this.session.panes.get(paneId) : undefined;
    const tab = pane ? this.session.tabs.get(pane.tabId) : undefined;
    return tab?.workspaceId === workspaceId ? paneId : null;
  }

  /**
   * 選んだ方針の場所が使えず、代わりの場所で開いたことを知らせる（AC9）。**知らせるかどうかはサーバが決める**
   * （「引き継ぐ」では立たない。design D9）ので、ここで方針を見直さない。
   */
  private noteCwdFallback(result: { cwdFallback?: true }): void {
    if (result.cwdFallback) {
      this.view.toast("新しく開く場所が使えないため、代わりの場所で開きました（設定の「端末」で確かめてください）");
    }
  }

  /**
   * 溜めた入力を新しい pane へ流す（D99）。ただし新しい pane が入力を受けられないときは元の pane へ戻す：
   * もう閉じている（シェルが起動確認の猶予中に終わった等。サーバは応答の前に閉じる）、または zoom 中の別の pane に
   * 隠れて表示されていない（DOM の焦点が元の pane に残るので、以後の入力と行き先が分かれてしまう）。後者は、サーバの
   * 処理順では通常起きない（分割を確定するときに zoom を解除し（D100）、応答はその直後に返す）——順序の前提が崩れたときの保険。
   */
  private releaseHold(hold: InputHold | undefined, newPaneId: string): void {
    if (!hold) return;
    const pane = this.session.panes.get(newPaneId);
    const tab = pane ? this.session.tabs.get(pane.tabId) : undefined;
    const hiddenByZoom = !!tab?.zoomedPaneId && tab.zoomedPaneId !== newPaneId;
    if (pane && !hiddenByZoom) hold.release(newPaneId);
    else hold.cancel();
  }

  /**
   * T24（`ConfirmDialog`）が閉じる確認を確定したときに呼ぶ。`closeLinkedWorktrees`
   * （20260923-workspace-grouping。herdr の `close_group` 相当）は「束ねた worktree も
   * 一緒に閉じる」チェックボックスの状態。**`ConfirmDialog.vue` はこのチェックボックスを
   * workspace 対象が1件のときだけ出す**ので、ここでも workspace 対象が1件のときだけ適用する
   * （タスク点検の指摘：`targets` の型は複数件を許容するので、将来 workspace 対象が複数になる
   * 呼び出し元が増えても、意図しない workspace の worktree まで一緒に閉じてしまわないように
   * 防御する）。
   */
  confirmClose(closeLinkedWorktrees = false): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "confirmClose") return;
    if (!ctx.preparation || !this.conn.commitClose) { this.view.toast("閉じる対象を確認できません。もう一度操作してください"); return; }
    this.view.closeDialog();
    void this.conn.commitClose(ctx.preparation, closeLinkedWorktrees).catch(error => this.view.toast(operationFailure(error, "閉じる操作")));
  }

  private prepareClose(kind: "pane" | "tab" | "workspace", id: string): void {
    if (!this.conn.prepareClose) { this.view.toast("閉じる操作には対応していません"); return; }
    const sequence = ++this.closePreparationSequence, previousDialog = this.view.dialogContext;
    void this.conn.prepareClose(kind, id).then(preparation => {
      if (sequence !== this.closePreparationSequence || this.view.dialogContext !== previousDialog) return;
      this.view.openDialogWithContext({ kind: "confirmClose", targets: [{ type: kind, id }], preparation: preserveClosePreparation(preparation) });
    }).catch(error => this.view.toast(operationFailure(error, "閉じる対象の確認")));
  }

  private split(dir: "right" | "down"): void {
    const paneId = this.view.focusedPaneId;
    if (paneId) this.splitPane(paneId, dir);
  }

  /** T22（`ContextMenu`）から任意の pane を対象に呼ぶ（フォーカス中とは限らない）。 */
  splitPane(paneId: string, dir: "right" | "down"): void {
    const hold = this.input?.holdInput(this.view.focusedPaneId); // D99：応答までに打った文字は新しい pane へ
    const paneWsId = this.session.tabs.get(this.session.panes.get(paneId)?.tabId ?? "")?.workspaceId;
    // 「引き継ぐ」の元は分割する pane そのもの（`paneId`）なので、元の pane は載せない（design D7）。
    this.conn
      .request("pane.split", { paneId, direction: dir, newCwd: this.newCwdFor(null, paneWsId) })
      .then((r) => {
        this.view.focusPane(r.pane.id); // AC-I4：新しい pane へフォーカスを移す
        this.releaseHold(hold, r.pane.id);
        this.noteCwdFallback(r);
      })
      .catch((error: unknown) => {
        hold?.cancel();
        this.view.toast(creationFailure(error, "pane"));
      });
  }

  /** 20260926-edit-scrollback。開いたエディタの pane（サーバが拡大表示にする）へ焦点を移す。入力の関所は分割と同じ（D99）。 */
  private editScrollback(): void {
    const paneId = this.view.focusedPaneId;
    if (!paneId) return;
    const hold = this.input?.holdInput(paneId);
    this.conn
      .request("pane.edit_scrollback", { paneId })
      .then((r) => {
        // エディタがすぐ終わると、応答の前に pane が閉じている（焦点は pane.closed の後継で元の pane に戻っている）
        if (this.session.panes.has(r.pane.id)) this.view.focusPane(r.pane.id);
        this.releaseHold(hold, r.pane.id);
      })
      .catch(() => {
        hold?.cancel();
        this.view.toast("スクロールバックをエディタで開けませんでした");
      });
  }

  /**
   * 移動先はクライアントで求め、焦点を即座に移してからサーバへ知らせる（`cyclePane` と同じ形。D97）。
   * 以前は `pane.focus_direction` の応答を待ってから移していたため、その往復の間に打った文字が移動前の
   * 焦点（端末以外の要素なら捨てられ、端末なら移動前の pane）へ届いていた。
   */
  private focusDir(dir: Dir): void {
    const paneId = this.view.focusedPaneId;
    const tab = this.view.tabId ? this.session.tabs.get(this.view.tabId) : undefined;
    if (!paneId || !tab) return;
    const next = neighborPaneId(tab.layout, paneId, dir);
    if (!next) return; // その方向に pane が無い
    this.view.focusPane(next);
    void this.conn.request("pane.focus", { paneId: next }).catch(() => undefined);
  }

  private swap(dir: Dir): void {
    const paneId = this.view.focusedPaneId;
    if (!paneId) return;
    void this.conn.request("pane.swap", { paneId, direction: dir }).catch(error => this.view.toast(operationFailure(error, "pane の入れ替え")));
  }

  /**
   * 焦点の pane と入れ替える（herdr の pane のメニューの「Swap with focused pane」。20260927-cli-mode の design D-7）。`paneId` はメニューを開いた pane。
   * 入れ替えた後も焦点は元の pane のまま（herdr と同じく `pane.focus` を送り直す）。キーから使うとき（`paneId` 無し）は、直前に焦点のあった pane と入れ替える。
   * 同じ tab の pane どうしでなければ何もしない（`pane.swap_with` が `ok: false` を返す）。
   */
  swapWithFocused(paneId?: string): void {
    const focused = this.view.focusedPaneId;
    const selectionRevision = this.movementSelectionRevision;
    const other = paneId ?? this.view.lastFocusedPaneId;
    if (!focused || !other || other === focused) return;
    if (this.session.panes.get(other)?.tabId !== this.session.panes.get(focused)?.tabId) return;
    void this.conn
      .request("pane.swap_with", { paneId: focused, otherPaneId: other })
      .then((r) => {
        if (r.ok && this.movementSelectionRevision === selectionRevision && this.view.focusedPaneId === focused) void this.conn.request("pane.focus", { paneId: focused }).catch(() => undefined);
      })
      .catch(error => this.view.toast(operationFailure(error, "pane の入れ替え")));
  }

  /**
   * 名前ラベルのドラッグを、別の pane の縁へドロップしての分割（20260924-pane-dnd-split-move。
   * `PaneFrame.vue` から直接呼ぶ）。`swapPanesByDrag`（20260923-pane-name-dnd-swap。ドロップ先を
   * 問わず入れ替え）はこの work で縁/中央のゾーン方式に置き換わったため削除した
   * （`pane.swap_with` RPC 自体・`SessionModel`/`SessionService` 側は変更していない。decisions.md
   * D4）。サーバの `layout.updated` で各クライアントの表示が揃うので、応答は待たない
   * （`pane.swap` と同じ形）。
   */
  movePaneToEdge(paneId: string, targetPaneId: string, edge: "top" | "bottom" | "left" | "right"): void {
    void this.conn.request("pane.move_to_edge", { paneId, targetPaneId, edge }).catch(error => this.view.toast(operationFailure(error, "pane の配置変更")));
  }

  /**
   * 名前ラベルのドラッグを、別の pane の中央へドロップしての分割解除（20260924-pane-dnd-split-move。
   * `PaneFrame.vue` から直接呼ぶ）。**`targetPaneId` が busy なら、`closePaneById`/`closeTabById`
   * と同じ D23 の安全策で確認ダイアログを挟む**（review 指摘 must：中央ドロップはプロセスを実際に
   * 終了させる破壊的操作だが、確認なしに即座に実行していた）。
   */
  replacePaneWithDrag(paneId: string, targetPaneId: string): void {
    if (!this.conn.prepareMovement) { this.view.toast("pane の配置変更には対応していません"); return; }
    const sequence = ++this.movementPreparationSequence, previousDialog = this.view.dialogContext;
    void this.conn.prepareMovement({ kind: "replace", source: paneId, peer: targetPaneId }).then(preparation => {
      if (sequence !== this.movementPreparationSequence || this.view.dialogContext !== previousDialog) {
        this.conn.cancelMovement?.(preparation); return;
      }
      this.view.openDialogWithContext({ kind: "confirmReplacePane", paneId, targetPaneId, preparation: markRaw(preparation) });
    }).catch(error => this.view.toast(operationFailure(error, "pane の置き換え")));
  }

  /** `ConfirmDialog`（`kind: "confirmReplacePane"`）が確定したときに呼ぶ。 */
  confirmReplacePane(): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "confirmReplacePane") return;
    if (!ctx.preparation || !this.conn.commitMovement) { this.view.toast("対象を確認できません。もう一度操作してください"); return; }
    this.view.closeDialog();
    void this.conn.commitMovement(ctx.preparation).catch(error => this.view.toast(operationFailure(error, "pane の置き換え")));
  }

  cancelReplacePane(): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind === "confirmReplacePane" && ctx.preparation) this.conn.cancelMovement?.(ctx.preparation);
  }

  /**
   * 名前ラベルのドラッグを、tab バーの既存の tab へドロップしての移動（20260924-pane-move-cross-tab。
   * `PaneFrame.vue` から直接呼ぶ）。プロセスは終了しないので busy 確認は不要（design R4）。
   * **RPC の成否を待ってから view を移動先へ切り替える**——`ok: false`（自分自身の tab・
   * 存在しない tab 等）のときに表示だけ移してしまうと、実際には何も動いていない tab を見せる
   * ことになる（design「エラー処理」の「失敗時は何もしない」と揃える。AC8・AC-I4）。
   * **応答を待つ間にユーザーが別の tab/workspace へ既に移っていたら、view は追わない**
   * （review round1 の should 指摘）——移動自体は成立させるが、応答到着時に無関係な画面から
   * 強制的に移動先へ視点を引き戻さない。
   */
  movePaneToTab(
    paneId: string,
    targetTabId: string,
    /** `follow: false`（グラフの画面から。20261008-graph-first PR4）: 移した後に、見ている workspace・tab を移動先へ切り替えない。 */
    opts: { follow?: boolean } = {},
  ): Promise<{ ok: boolean; reason?: PaneMoveBlock } | null> {
    const originWorkspaceId = this.view.workspaceId;
    const originTabId = this.view.tabId;
    let selectionRevision = this.movementSelectionRevision;
    const initialPane = this.view.focusedPaneId;
    queueMicrotask(() => {
      if (initialPane !== paneId && this.view.focusedPaneId === paneId && this.view.workspaceId === originWorkspaceId && this.view.tabId === originTabId && this.movementSelectionRevision === selectionRevision + 1) selectionRevision++;
    });
    return this.conn
      .request("pane.move_to_tab", { paneId, targetTabId })
      .then((r) => {
        if (!r.ok) {
          // サーバが断った（別の worktree の workspace。20261008-web-tab-dnd）。理由の無い ok:false は今までどおり黙る。
          if (r.reason) this.view.toast(paneMoveBlockMessage(r.reason));
          return r;
        }
        if (opts.follow === false) return r;
        if (this.movementSelectionRevision !== selectionRevision) return r;
        const targetTab = this.session.tabs.get(targetTabId);
        // 移動先 tab がまだ同期されていなければ何もしない（`movePaneToNewTab` の `!r.tab` と対称。
        // 表示を切り替えないのに focus だけ動くと、キー入力の宛先が画面と食い違う）。
        if (!targetTab) return r;
        this.view.setView(targetTab.workspaceId, targetTabId);
        this.view.focusPane(paneId);
        this.registry.focus(paneId);
        return r;
      })
      .catch(error => { this.view.toast(operationFailure(error, "pane の移動")); return null; });
  }

  /**
   * 名前ラベルのドラッグを、サイドバーの workspace 行へドロップしての移動
   * （20260924-pane-move-cross-tab。`PaneFrame.vue` から直接呼ぶ）。新しい tab の id は応答が
   * 返るまで分からないため、`movePaneToTab` と同じく応答を待ってから view を切り替える
   * （応答を待つ間に view が動いていたら追わないことも含めて同じ。review round1 の should 指摘）。
   */
  movePaneToNewTab(paneId: string, targetWorkspaceId: string): void {
    // 別の worktree の workspace へは送らずに知らせる（20261008-web-tab-dnd）。移動元・移動先がストアに無ければ確認を飛ばして送る
    // （古いサーバの workspace〔worktreeKey 無し〕は lenient で断らず、サーバに任せる）。
    const pane = this.session.panes.get(paneId);
    const sourceTab = pane ? this.session.tabs.get(pane.tabId) : undefined;
    const source = sourceTab ? this.session.workspaces.get(sourceTab.workspaceId) : undefined;
    const target = this.session.workspaces.get(targetWorkspaceId);
    if (source && target && source.git !== undefined && target.git !== undefined) {
      const block = paneMoveBlock(source, target);
      if (block) {
        this.view.toast(paneMoveBlockMessage(block));
        return;
      }
    }
    const originWorkspaceId = this.view.workspaceId;
    const originTabId = this.view.tabId;
    let selectionRevision = this.movementSelectionRevision;
    const initialPane = this.view.focusedPaneId;
    queueMicrotask(() => {
      if (initialPane !== paneId && this.view.focusedPaneId === paneId && this.view.workspaceId === originWorkspaceId && this.view.tabId === originTabId && this.movementSelectionRevision === selectionRevision + 1) selectionRevision++;
    });
    void this.conn
      .request("pane.move_to_new_tab", { paneId, targetWorkspaceId })
      .then((r) => {
        if (!r.ok) {
          if (r.reason) this.view.toast(paneMoveBlockMessage(r.reason));
          return;
        }
        if (!r.tab) return;
        if (this.movementSelectionRevision !== selectionRevision) return;
        this.view.setView(targetWorkspaceId, r.tab.id);
        this.view.focusPane(paneId);
        this.registry.focus(paneId);
      })
      .catch(error => this.view.toast(operationFailure(error, "pane の移動")));
  }

  private cyclePane(delta: 1 | -1): void {
    const tab = this.view.tabId ? this.session.tabs.get(this.view.tabId) : undefined;
    if (!tab) return;
    const ids = depthFirstPaneIds(tab.layout);
    if (ids.length === 0) return;
    const current = this.view.focusedPaneId ? ids.indexOf(this.view.focusedPaneId) : -1;
    const next = ids[(current === -1 ? 0 : current + delta + ids.length) % ids.length];
    if (!next) return;
    this.view.focusPane(next);
    void this.conn.request("pane.focus", { paneId: next }).catch(() => undefined);
  }

  private zoom(): void {
    const paneId = this.view.focusedPaneId;
    if (paneId) this.zoomPane(paneId);
  }

  zoomPane(paneId: string): void {
    void this.conn.request("pane.zoom", { paneId, mode: "toggle" }).catch(() => undefined);
  }

  /** herdr の `prompt_new_tab_name`（既定 true）：空欄で開く（design「ダイアログ」）。 */
  private newTab(): void {
    const workspaceId = this.view.workspaceId;
    if (workspaceId) this.newTabInWorkspace(workspaceId);
  }

  newTabInWorkspace(workspaceId: string): void {
    this.view.openDialogWithContext({ kind: "newTab", workspaceId });
  }

  private tabDelta(delta: 1 | -1): void {
    const ws = this.view.workspaceId ? this.session.workspaces.get(this.view.workspaceId) : undefined;
    if (!ws) return;
    const ids = [...ws.tabIds, ...this.viewerTabs.visible.map(t => t.id)];
    if (!ids.length) return;
    const current = this.viewerTabs.active?.id ?? this.view.tabId;
    const index = ids.indexOf(current ?? ""), next = ids[(Math.max(0,index) + delta + ids.length) % ids.length];
    if (!next) return;
    if (ws.tabIds.includes(next)) this.switchToTab(ws.id,next);
    else this.viewerTabs.select(next);
  }

  private paneIndex(index: number): void {
    const tab = this.view.tabId ? this.session.tabs.get(this.view.tabId) : undefined;
    if(!tab)return;
    const ids=depthFirstPaneIds(tab.layout).filter(id=>{const pane=this.session.panes.get(id);return pane && !pane.virtual;});
    const id=ids[index-1];
    if(!id)return;
    if(tab.zoomedPaneId && tab.zoomedPaneId!==id) {
      void this.conn.request("pane.zoom",{paneId:id,mode:"off"}).then(()=>this.focusPaneAcrossViews(id)).catch(()=>undefined);
    } else this.focusPaneAcrossViews(id);
  }

  private tabIndex(index: number): void {
    const workspaceId = this.view.workspaceId;
    if (!workspaceId) return;
    const ws = this.session.workspaces.get(workspaceId);
    const tabId = ws?.tabIds[index - 1];
    if (tabId) this.switchToTab(workspaceId, tabId);
  }

  private switchToTab(workspaceId: string, tabId: string): void {
    this.viewerTabs.select(null);
    this.view.setView(workspaceId, tabId);
    const tab = this.session.tabs.get(tabId);
    if (tab) this.view.focusPane(this.view.preferredPane(tab.id));
    void this.conn.request("tab.focus", { tabId }).catch(() => undefined);
  }

  /** closePane/closeTab は対象に busy な pane を含むときだけ確認する（D23。workspace は常に確認）。 */
  private closePane(): void {
    const paneId = this.view.focusedPaneId;
    if (paneId) this.closePaneById(paneId);
  }

  /** 表示の面の枠が、アプリの端末へフォーカスを戻すための窓口（`main.ts` が組み立てる）。無ければ（単体テスト）フォーカスは動かさない。 */
  private displayHost: DisplayHost | undefined;
  private displayDismiss: ((pane:string)=>void) | undefined;
  setDisplayDismiss(fn:(pane:string)=>void):void { this.displayDismiss=fn; }
  setDisplayHost(host: DisplayHost | undefined): void {
    this.displayHost = host;
  }

  /**
   * `focus_display`（`prefix+i`）: フォーカス中の pane の面の枠へフォーカスを移す。行き先は、① 開いているパネル（最後に操作した面 → 無ければ出た順。ドック・浮いた窓を問わない）
   * → ② たたんだパネル（開いてから）→ ③ 出ている帯 → ④ たたんだ帯（開いてから）。自動でたたまれた面（pane が狭くて出せない）は飛ばす。面が無ければトースト。
   * たたんだ面を開くのは利用者の操作なので、記憶に「開く」を書く（`withDisplayChange`）。開いた直後は枠がまだ載っていないので、載るのを（数回）待つ。
   * **モバイル（重ね表示）では今の動きのまま**（記憶を見ない・書かない）。
   */
  async focusDisplay(): Promise<void> {
    const paneId = this.view.focusedPaneId;
    const store = this.displays;
    if (!paneId) {
      this.view.toast("この pane に表示はありません");
      return;
    }
    if (store.sheetAvailable) {
      const legacy = store.activePanelOf(paneId) ?? store.bandsOf(paneId)[0] ?? null;
      if (!legacy) {
        this.view.toast("この pane に表示はありません");
        return;
      }
      for (let i = 0; i < 5; i++) {
        if (focusFrame(legacy.id)) return;
        await nextTick();
      }
      if (legacy.kind === "panel") {
        store.sheetRequest++;
        return;
      }
      this.view.toast("表示を出せません（pane が狭い、または読み込み中です）");
      return;
    }
    const pick = pickFocusTarget(
      store.all.filter((d) => d.paneId === paneId),
      (d) => store.effectiveOf(d).collapsed,
      new Set(store.layoutByPane.get(paneId)?.auto ?? []),
      store.lastFace.get(paneId) ?? null,
    );
    if (!pick) {
      this.view.toast(store.all.some((d) => d.paneId === paneId) ? "表示を出せません（pane が狭い、または読み込み中です）" : "この pane に表示はありません");
      return;
    }
    if (pick.open) {
      await withDisplayChange(pick.info, () => store.setFaceCollapsed(pick.info, false), () => null, this.displayHost);
    }
    for (let i = 0; i < 10; i++) {
      if (focusFrame(pick.info.id)) return;
      await nextTick();
    }
    this.view.toast("表示を出せません（pane が狭い、または読み込み中です）");
  }

  /** `display_menu`（`prefix+shift+i`）: フォーカス中の pane の、表示の面の一覧のメニューを開く。モバイルでは重ね表示を開く。 */
  displayMenu(): void {
    const paneId = this.view.focusedPaneId;
    if (!paneId) return;
    if (this.displays.sheetAvailable) {
      this.displays.sheetRequest++;
      return;
    }
    if (!this.displays.hasAny(paneId)) {
      this.view.toast("この pane に表示はありません");
      return;
    }
    const body = document.querySelector(`[data-pane-id="${paneId}"]`);
    const r = body?.getBoundingClientRect();
    openDisplayMenu((t, at) => this.view.openContextMenu(t, at), { kind: "displays", paneId }, r ? { x: Math.round(r.left) + 8, y: Math.round(r.top) + 8 } : { x: 8, y: 8 }, this.displayHost, paneId);
  }

  /** 右クリックのメニュー「表示をすべて閉じる」: その pane の表示の面（パネル・帯）を全部閉じる（20261007-soda-extensions）。 */
  dismissDisplays(paneId: string): void {
    this.displayDismiss?.(paneId);
  }

  /** T22（`ContextMenu`）から任意の pane を対象に呼ぶ（フォーカス中とは限らない）。 */
  closePaneById(paneId: string): void {
    this.prepareClose("pane", paneId);
  }

  /**
   * pane の枠の［閉じる］ボタン（モダンの様式。20261008-ui-style PR4 の AC21）。**busy でなくても必ず確認する**（誤って押すおそれがあるため）。
   * 確認のダイアログは `closePaneById` と同じもの（`confirmClose`）。キー（`prefix+x`）の経路〔`closePane`〕は変えない。
   */
  closePaneWithConfirm(paneId: string): void {
    this.prepareClose("pane", paneId);
  }

  private closeTab(): void {
    if (this.viewerTabs.active) { void this.viewerTabs.remove(this.viewerTabs.active.id).catch(() => this.view.toast("閲覧タブを閉じられません")); return; }
    const tabId = this.view.tabId;
    if (tabId) this.closeTabById(tabId);
  }

  /** T22 から任意の tab を対象に呼ぶ（表示中の tab とは限らない）。 */
  closeTabById(tabId: string): void {
    if (this.viewerTabs.tabs.some(t => t.id === tabId)) { void this.viewerTabs.remove(tabId).catch(() => this.view.toast("閲覧タブを閉じられません")); return; }
    this.prepareClose("tab", tabId);
  }

  /**
   * herdr は worktree グループ経由でも busy 以外の追加確認をする（D56 の訂正 2 の時点では、
   * 本製品はグルーピングが対象外だった）。**20260923-workspace-grouping で対応**——
   * `ConfirmDialog.vue` が「束ねた worktree も一緒に閉じる」チェックボックスを、対象が
   * worktree グループの本体のときだけ追加で出す（`confirmClose` の `closeLinkedWorktrees`）。
   */
  private closeWorkspace(): void {
    const workspaceId = this.view.workspaceId;
    if (workspaceId) this.closeWorkspaceById(workspaceId);
  }

  /** T22 から任意の workspace を対象に呼ぶ。 */
  closeWorkspaceById(workspaceId: string): void {
    this.prepareClose("workspace", workspaceId);
  }

  /** herdr の `prompt_new_workspace_name`（既定 false）：名前を尋ねずすぐ作る（design「ダイアログ」）。 */
  private newWorkspace(onCreated?: (workspaceId: string) => void): void {
    const focusedId = this.view.focusedPaneId;
    const liveSourcePaneId = focusedId && this.session.panes.has(focusedId) ? focusedId : null;
    const hold = this.input?.holdInput(liveSourcePaneId); // D99：応答までに打った文字は新しい pane へ
    // 「引き継ぐ」の元は**このブラウザの焦点の pane**（サーバはクライアントごとの焦点を知らない。design D7）。
    this.conn
      .request("workspace.create", { newCwd: this.newCwdFor(liveSourcePaneId) })
      .then((r) => {
        this.view.setView(r.workspace.id, r.tab.id);
        this.view.focusPane(r.pane.id);
        this.releaseHold(hold, r.pane.id);
        this.noteCwdFallback(r);
        onCreated?.(r.workspace.id);
      })
      .catch((error: unknown) => {
        hold?.cancel();
        this.view.toast(creationFailure(error, "workspace"));
      });
  }

  /**
   * グラフの「＋ workspace」（20261008-graph-first PR3）: 基本画面の「新しい workspace」と同じ作り方で、**作った workspace の id を受け取る**
   * （グラフが、その workspace だけを表示中のグループへ入れる。ほかの接続が同じ時間に作ったものは、推測で動かさない）。
   */
  newWorkspaceThen(onCreated: (workspaceId: string) => void): void {
    this.newWorkspace(onCreated);
  }

  // --- T18: navigate・resize・copy・名前の変更・その他 ----------------------

  private navigate(op: "up" | "down" | "paneDir" | "activate" | "cancel" | "openMenu" | "toggleCollapse", dir?: Dir): void {
    switch (op) {
      case "up":
      case "down": {
        // Sidebar.vue の描画（`sidebarTree`）と同じ並び・同じ可視範囲を辿る。選べるのは行（グループの見出しを含む。
        // 畳んだグループ・空のグループにも届く。20261004-group-worktree-items）。
        const keys = currentNavigableRows(this.session, this.view).map(navigateKeyOfRow);
        if (keys.length === 0) return;
        const current = this.view.navigateSelection ? keys.indexOf(this.view.navigateSelection) : -1;
        const delta = op === "up" ? -1 : 1;
        const next = keys[(current === -1 ? 0 : current + delta + keys.length) % keys.length];
        if (next) this.view.setNavigateSelection(next);
        return;
      }
      case "paneDir":
        if (dir) this.focusDir(dir);
        return;
      case "activate":
        this.activateNavigateSelection();
        return;
      case "cancel":
        this.view.setNavigateSelection(null);
        return;
      case "openMenu":
        // DOM には触れない（design「設計方針」）——実際に位置を計算して開くのは Sidebar.vue の役目
        // （20260925-sidebar-keyboard-menu）。
        if (this.view.navigateSelection) this.view.requestNavigateMenu();
        return;
      case "toggleCollapse":
        this.toggleCollapseOfSelection();
        return;
    }
  }

  /**
   * `navigate_toggle_collapse`。選んでいる行が「グループなし」の見出しなら共有の設定 `ungroupedCollapsed` を、グループの見出しならそのグループ（サーバ）を、worktree グループの
   * 先頭・子（代表の行）ならその worktree グループ（共有の設定 `collapsedAutoGroups`）を畳む・広げる。通常の行（代表でない行も）は何もしない。
   */
  private toggleCollapseOfSelection(): void {
    const key = this.view.navigateSelection;
    if (!key) return;
    // 「グループなし」の見出しの畳みは共有の設定（`ungroupedCollapsed`）。見出しが出ていない（グループが無くなった）なら選択を外す。
    if (isUngroupedNavigateKey(key)) {
      if (!currentNavigableRows(this.session, this.view).some((r) => r.kind === "ungrouped")) this.view.setNavigateSelection(null);
      else this.view.toggleUngroupedCollapsed();
      return;
    }
    const groupId = groupIdOfNavigateKey(key);
    if (groupId !== null) {
      // 別の画面で消されたグループが選択に残っていたら、何も送らず選択を外す。
      if (!this.session.groups.has(groupId)) this.view.setNavigateSelection(null);
      else this.toggleGroupCollapsed(groupId);
      return;
    }
    const ws = this.session.workspaces.get(key);
    const all = [...this.session.workspaces.values()];
    // 代表でない通常の行（同じフォルダの 2 つ目）は worktree の印が付かないので何もしない（追補 A）。
    if (!ws || !isRepresentative(ws, all)) return;
    const repoKey = ws.git?.repoKey ?? null;
    if (repoKey === null || repoMembers(all, repoKey).length < 2) return;
    this.view.toggleAutoGroupCollapsed(repoKey);
  }

  private activateNavigateSelection(): void {
    const workspaceId = this.view.navigateSelection;
    this.view.setNavigateSelection(null);
    // グループの見出しを選んでいるときの Enter は、選択をやめるだけ（畳むのは `navigate_toggle_collapse`）。
    if (!workspaceId || groupIdOfNavigateKey(workspaceId) !== null || isUngroupedNavigateKey(workspaceId)) return;
    this.focusWorkspaceById(workspaceId);
  }

  /**
   * 共有 private ヘルパー（20260923-missing-keybinding-actions。design「振る舞いの詳細」）。
   * `activateNavigateSelection` から抽出。`previous_workspace`/`next_workspace`（`workspaceDelta`）とも共有する。
   */
  private focusWorkspaceById(workspaceId: string): void {
    const ws = this.session.workspaces.get(workspaceId);
    if (ws) {
      this.view.selectWorkspace(ws.id);
    }
    void this.conn.request("workspace.focus", { workspaceId }).catch(() => undefined);
  }

  /**
   * 共有 private ヘルパー（20260923-missing-keybinding-actions）。`Sidebar.vue` の `focusPane` と同じ形
   * （`session.panes`→`tabId`→`session.tabs`→`workspaceId` を辿って `setView`→`focusPane`→request）。
   * `last_pane`/`previous_agent`/`next_agent`/`focus_agent` の4箇所で共有する。
   */
  private focusPaneAcrossViews(paneId: string): void {
    const pane = this.session.panes.get(paneId);
    if (!pane) return;
    const tab = this.session.tabs.get(pane.tabId);
    if (!tab) return;
    this.view.setView(tab.workspaceId, tab.id);
    this.view.focusPane(paneId);
    void this.conn.request("pane.focus", { paneId }).catch(() => undefined);
  }

  private resizeBy(dir: Dir, amount: number): void {
    const paneId = this.view.focusedPaneId;
    if (!paneId) return;
    void this.conn.request("pane.resize", { paneId, direction: dir, amount }).catch(() => undefined);
  }

  // --- 20260923-missing-keybinding-actions（herdr にあって本製品に操作自体が無かったもの） -------------

  private workspaceDelta(delta: 1 | -1): void {
    // Sidebar.vue の描画（`sidebarTree`）と同じ並び・同じ可視範囲を辿る（上の `navigate`
    // 「up」「down」と同じ理由。20260923-workspace-grouping レビューの指摘）。
    const ids = currentVisibleWorkspaceIds(this.session, this.view);
    if (ids.length <= 1) return; // AC4
    const current = this.view.workspaceId ? ids.indexOf(this.view.workspaceId) : -1;
    const next = ids[(current === -1 ? 0 : current + delta + ids.length) % ids.length];
    if (next) this.focusWorkspaceById(next);
  }

  /** `switch_workspace`（1〜9。20260927-cli-mode）。サイドバーの並び（`workspaceDelta` と同じ可視範囲）の N 番目へ。無ければ何もしない。 */
  private workspaceIndex(index: number): void {
    const ids = currentVisibleWorkspaceIds(this.session, this.view);
    const target = ids[index - 1];
    if (target) this.focusWorkspaceById(target);
  }

  /**
   * `remove_worktree`（20260927-cli-mode。herdr と同じく今の workspace が linked worktree のときだけ）。一覧（`worktree.list`）から、今の workspace の場所と
   * **同じ場所**の worktree を引き（一覧の行からの削除と同じく完全一致。サーバは完全一致の workspace だけを閉じる）、一覧を経ずに削除の確認を開く（取り消したら閉じる）。
   * 削除の流れ（dirty・ロックの `--force` の確認）は一覧の行からの削除と同じ。
   */
  private removeCurrentWorktree(): void {
    const workspaceId = this.view.workspaceId;
    const ws = workspaceId ? this.session.workspaces.get(workspaceId) : undefined;
    if (!ws) return;
    if (ws.git?.isLinkedWorktree !== true) {
      this.view.toast("この workspace は worktree のチェックアウトではありません（削除は worktree を開いた workspace で行います）。");
      return;
    }
    this.prepareWorktreeRemove(ws.id, ws.cwd, true);
  }

  /**
   * `stop_server` で止まるサーバ（02 の review）。画面の接続が保存したマシンを向いていれば（`/ws?machine=`）、止まるのはそのマシンの `soda serve`
   * （herdr に無い操作なので本製品の選択。リモートでも止められるままにし、確認で名前を言う）。ローカルはホスト名（無ければ「このマシン」）。
   */
  private stopTarget(): { target: string; remote: boolean } {
    const id = this.machines.selectedId;
    if (id !== LOCAL_MACHINE_ID) return { target: this.machines.statusOf(id)?.label ?? id, remote: true };
    return { target: this.session.host?.hostname ?? "このマシン", remote: false };
  }

  /** `ConfirmDialog`（`kind: "confirmStopServer"`）が確定したときに呼ぶ（`stop_server`。20260927-cli-mode）。 */
  confirmStopServer(): void {
    if (this.view.dialogContext?.kind !== "confirmStopServer") return;
    this.view.closeDialog();
    this.conn
      .request("server.stop", {})
      .then(() => this.view.toast("サーバを止めています…"))
      .catch((err: unknown) => {
        const code = errorCodeOf(err);
        this.view.toast(code ? clientErrorMessage(code) : "サーバを止められませんでした。");
      });
  }

  private lastPane(): void {
    const target = this.view.lastFocusedPaneId;
    if (target === null || target === this.view.focusedPaneId) return; // AC2 のガード
    if (!this.session.panes.has(target)) return; // 直前の pane が既に閉じている（AC2）
    this.focusPaneAcrossViews(target);
  }

  private moveTab(direction: "previous" | "next"): void {
    const viewer = this.viewerTabs.active;
    if (viewer) {
      const index = this.viewerTabs.visible.findIndex(t => t.id === viewer.id);
      const target = this.viewerTabs.visible[index + (direction === "previous" ? -1 : 1)];
      if (target) void this.viewerTabs.move(viewer.id,target.id).catch(() => this.view.toast("閲覧タブを移動できません"));
      return;
    }
    const tab = this.view.tabId ? this.session.tabs.get(this.view.tabId) : undefined;
    if (!tab) return;
    // `tabIds` を先読みで並べ替えない（`tabDelta` と違い対象を求めるのに他の tab の情報が要らない。
    // `workspace.updated` が折り返ってから並びが反映される。design「振る舞いの詳細」）。
    void this.conn.request("tab.move", { tabId: tab.id, direction }).catch(() => undefined);
  }

  /**
   * `move_workspace_previous`/`move_workspace_next`（`moveTab` と同じ形）。対象は現在 focus 中の workspace の**項目**
   * （20261004-group-worktree-items。リポジトリなら worktree グループ丸ごと。同じ入れ物の中で 1 つ動く）。
   */
  private moveWorkspace(direction: "previous" | "next"): void {
    const workspaceId = this.view.workspaceId;
    // `moveTab` と同じく実在を確かめてから送る（タスク点検の指摘：閉じた直後の stale な id で
    // 空振りの要求を送らない。サーバ側では無視されるだけだが、意図を読める形にそろえる）。
    if (!workspaceId || !this.session.workspaces.has(workspaceId)) return;
    // 名前順のときの一番上は並べ替えを受け付けない（見た目が名前で決まる。グループの中は並べ替えられる）。
    if (this.view.workspaceSort === "name" && itemGroupIdOf(this.session, workspaceId) === null) {
      this.view.toast("名前順では並べ替えできません");
      return;
    }
    // `layout` を持つサーバは項目単位（子ならその worktree グループ全体。端では動かない）。無いサーバは今までの `workspace.move`。
    void this.conn.request("item.move_by", { item: { kind: "workspace", workspaceId }, direction }).catch(error => this.view.toast(operationFailure(error, "workspace の移動")));
  }

  /**
   * サイドバーの行のドラッグの確定（20261004-group-worktree-items。design「画面」のドラッグ）。動かすのは項目
   * （`item`。子を掴めばその worktree グループ）で、`before` の項目の前へ（null は入れ物の末尾。決め方は client-core の `dropBefore`）。入れ物が同じか・名前順の一番上かは
   * 呼び出し側（`Sidebar.vue`）が見て、ここへ来るのは受け付けてよい移動だけ。`layout` を持たない古いサーバには
   * 今までの `workspace.move_to`（項目の workspace の ID の集まりと、落とし先の項目の先頭の workspace。D22 のまま）を送る。
   */
  moveItemByDrag(item: ItemTarget, before: ItemTarget | null, _legacy: { workspaceIds: string[]; beforeWorkspaceId: string | null }): void {
    void this.conn.request("item.move", { item, before }).catch(error => this.view.toast(operationFailure(error, "移動")));
  }

  /** `previous_agent`/`next_agent`/`focus_agent` が共有する対象の組み立て（design「振る舞いの詳細」）。 */
  private agentOrderEntries(): AgentOrderEntry[] {
    return [...this.session.panes.values()]
      .filter((p) => !!p.agent)
      .map((p) => {
        const agent = p.agent!;
        return { paneId: p.id, state: displayStateFor(agent, this.seen.getSeenSeq(agent.instanceId, agent.serverSeenSeq)), since: agent.since };
      });
  }

  private agentDelta(delta: 1 | -1): void {
    const ids = orderedAgentPaneIds(this.agentOrderEntries(), this.view.agentSort);
    if (ids.length === 0) return; // AC7a
    const current = ids.indexOf(this.view.focusedPaneId ?? "");
    const next = current === -1 ? (delta === 1 ? ids[0] : ids[ids.length - 1]) : ids[(current + delta + ids.length) % ids.length];
    if (next) this.focusPaneAcrossViews(next);
  }

  private focusAgentIndex(index: number): void {
    const ids = orderedAgentPaneIds(this.agentOrderEntries(), this.view.agentSort);
    const target = ids[index];
    if (target === undefined) return; // AC7b
    this.focusPaneAcrossViews(target);
  }

  /** `CopyTarget.apply()` の結果を見て、実際に抜けるかを決める（D63。`Esc` の `clearOrExit` はここで判断する）。 */
  private copy(cmd: CopyCommand): void {
    const paneId = this.view.focusedPaneId;
    if (!paneId) return;
    const entry = this.registry.get(paneId);
    if (!entry) return;
    const result = entry.copy.apply(cmd);
    if (cmd.op === "searchStart") {
      this.openCopySearchOverlay(entry);
    }
    if (result.copiedText !== undefined) {
      void writeClipboard(result.copiedText).then((ok) => this.view.toast(ok ? "コピーしました" : "コピーできませんでした"));
    }
    if (result.exited) {
      this.hideCopyModeBanner();
      this.keys.setMode("terminal");
    }
  }

  private showCopyModeBanner(entry: NonNullable<ReturnType<TerminalRegistry["get"]>>): void {
    this.hideCopyModeBanner();
    const host = entry.term.element?.parentElement ?? document.body;
    const banner = document.createElement("div");
    banner.className = "soda-copy-mode-banner";
    Object.assign(banner.style, {
      position: "absolute",
      top: "8px",
      left: "12px",
      zIndex: "55",
      display: "flex",
      alignItems: "center",
      gap: "8px",
      padding: "4px 10px",
      borderRadius: "6px",
      background: "var(--surface, #1e3047)",
      border: "1px solid var(--accent, #f5c451)",
      color: "var(--fg, #edf3fa)",
      fontSize: "11px",
      boxShadow: "0 4px 14px rgba(0,0,0,0.4)",
    });
    const tag = document.createElement("strong");
    tag.textContent = "COPY MODE";
    tag.style.color = "var(--accent, #f5c451)";
    const hint = document.createElement("span");
    hint.textContent = "hjkl/矢印:移動 · v/Space:選択 · /:検索 · y/Enter:コピー · Esc/q:終了";
    hint.style.opacity = "0.88";
    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.textContent = "終了";
    Object.assign(closeBtn.style, {
      padding: "1px 7px",
      fontSize: "11px",
      borderRadius: "4px",
      border: "1px solid var(--border, #869bb4)",
      background: "var(--bg, #172438)",
      color: "var(--fg, #edf3fa)",
      cursor: "pointer",
    });
    closeBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      this.copy({ op: "exit" });
      entry.term.focus();
    });
    banner.addEventListener("mousedown", (e) => e.stopPropagation());
    banner.append(tag, hint, closeBtn);
    if (getComputedStyle(host).position === "static") host.style.position = "relative";
    host.append(banner);
  }

  private hideCopyModeBanner(): void {
    document.querySelectorAll(".soda-copy-mode-banner").forEach((el) => el.remove());
  }

  private openCopySearchOverlay(entry: NonNullable<ReturnType<TerminalRegistry["get"]>>): void {
    const host = entry.term.element?.parentElement ?? document.body;
    const existing = host.querySelector<HTMLElement>(".soda-copy-search-overlay");
    if (existing) {
      const inp = existing.querySelector<HTMLInputElement>("input");
      inp?.focus();
      inp?.select();
      return;
    }
    const bar = document.createElement("div");
    bar.className = "soda-copy-search-overlay";
    Object.assign(bar.style, {
      position: "absolute",
      top: "8px",
      right: "16px",
      zIndex: "60",
      display: "flex",
      alignItems: "center",
      gap: "6px",
      padding: "5px 8px",
      borderRadius: "6px",
      background: "var(--surface, #1e3047)",
      border: "1px solid var(--accent, #f5c451)",
      color: "var(--fg, #edf3fa)",
      fontSize: "12px",
      boxShadow: "0 4px 14px rgba(0,0,0,0.45)",
    });
    const input = document.createElement("input");
    input.type = "search";
    input.placeholder = "端末内を検索... (Enter:次 / Shift+Enter:前 / Esc:閉)";
    Object.assign(input.style, {
      width: "240px",
      padding: "3px 6px",
      fontSize: "12px",
      borderRadius: "4px",
      border: "1px solid var(--border, #869bb4)",
      background: "var(--bg, #172438)",
      color: "var(--fg, #edf3fa)",
      outline: "none",
    });
    const mkBtn = (label: string, onClick: () => void) => {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = label;
      Object.assign(b.style, {
        padding: "2px 7px",
        fontSize: "11px",
        borderRadius: "4px",
        border: "1px solid var(--border, #869bb4)",
        background: "var(--bg, #172438)",
        color: "var(--fg, #edf3fa)",
        cursor: "pointer",
      });
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        onClick();
      });
      return b;
    };
    const close = () => {
      bar.remove();
      if (this.view.mode !== "copy") {
        this.keys.setMode("terminal");
      }
      entry.term.focus();
    };
    input.addEventListener("input", () => {
      entry.copy.apply({ op: "searchInput", text: input.value });
    });
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Escape") {
        e.preventDefault();
        close();
      } else if (e.key === "Enter") {
        e.preventDefault();
        entry.copy.apply({ op: "searchNext", reverse: e.shiftKey });
      }
    });
    bar.addEventListener("mousedown", (e) => e.stopPropagation());
    bar.append(
      input,
      mkBtn("前へ", () => entry.copy.apply({ op: "searchNext", reverse: true })),
      mkBtn("次へ", () => entry.copy.apply({ op: "searchNext", reverse: false })),
      mkBtn("×", close),
    );
    if (getComputedStyle(host).position === "static") host.style.position = "relative";
    host.append(bar);
    input.focus();
  }

  private beginRenamePane(): void {
    const paneId = this.view.focusedPaneId;
    if (paneId) this.renamePaneById(paneId);
  }

  /** T22 から任意の pane を対象に呼ぶ。 */
  renamePaneById(paneId: string): void {
    const pane = this.session.panes.get(paneId);
    this.view.openDialogWithContext({ kind: "renamePane", paneId, currentLabel: pane?.label ?? "" });
  }

  private beginRenameTab(): void {
    const tabId = this.viewerTabs.active?.id ?? this.view.tabId;
    if (tabId) this.renameTabById(tabId);
  }

  /** T22 から任意の tab を対象に呼ぶ。 */
  renameTabById(tabId: string): void {
    const viewer = this.viewerTabs.tabs.find(t => t.id === tabId);
    if (viewer) { this.view.openDialogWithContext({ kind: "renameTab", tabId, currentLabel: viewer.label }); return; }
    const tab = this.session.tabs.get(tabId);
    if (!tab) return;
    this.view.openDialogWithContext({ kind: "renameTab", tabId, currentLabel: tab.label });
  }

  private beginRenameWorkspace(): void {
    const workspaceId = this.view.workspaceId;
    if (workspaceId) this.renameWorkspaceById(workspaceId);
  }

  /** T22 から任意の workspace を対象に呼ぶ。 */
  renameWorkspaceById(workspaceId: string): void {
    const ws = this.session.workspaces.get(workspaceId);
    if (!ws) return;
    this.view.openDialogWithContext({ kind: "renameWorkspace", workspaceId, currentLabel: ws.label, currentAutoLabel: ws.autoLabel, expectedGroupId: ws.groupId });
  }

  /** T23（`NameDialog`）が名前の変更を確定したときに呼ぶ。`pane.rename` は空欄を「名前の消去」として送れる。 */
  confirmRenamePane(label: string): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "renamePane") return;
    this.view.closeDialog();
    const trimmed = label.trim();
    void this.conn.request("pane.rename", { paneId: ctx.paneId, label: trimmed || null }).catch(error => this.view.toast(operationFailure(error, "pane 名の変更")));
  }

  /** `tab.rename` は空欄を受け付けない（サーバの検証）ので、空なら何もせず閉じるだけ。 */
  confirmRenameTab(label: string): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "renameTab") return;
    this.view.closeDialog();
    const trimmed = label.trim();
    if (!trimmed) return;
    if (this.viewerTabs.tabs.some(t => t.id === ctx.tabId)) { void this.viewerTabs.rename(ctx.tabId, trimmed).catch(() => this.view.toast("名前を変更できませんでした")); return; }
    void this.conn.request("tab.rename", { tabId: ctx.tabId, label: trimmed }).catch(error => this.view.toast(operationFailure(error, "タブ名の変更")));
  }

  /**
   * 空（空白だけ）なら `label: null`＝自動の名前に戻す。**自動の名前のまま変えずに確定したら送らない**——ダイアログは今の名前を全選択で開くので、
   * Enter だけで自動の名前が付けた名前として固定され、以後追従しなくなるのを防ぐ（20260921-workspace-auto-label の design D7。新しい tab の D75 と同じ考え）。
   * 自動かどうかは開いた時点の値で見る（開いている間にほかのブラウザで変わっても、変えずに確定したことに変わりはない）。
   */
  setProjectFolder(workspaceId: string): void {
    const ws = this.session.workspaces.get(workspaceId);
    if (ws) this.view.openDialogWithContext({ kind: "projectFolder", workspaceId, currentPath: ws.projectDir ?? "" });
  }

  private projectRequest:object|null=null;
  confirmProjectFolder(path: string): void {
    const ctx=this.view.dialogContext,owner=this.nativeApps;
    if(ctx?.kind!=='projectFolder'||!owner||this.projectRequest)return;
    const workspace=ctx.workspaceId,project=path.trim()||null,old=ctx.currentPath||null;
    const captured=owner.client.state,target=captured?.snapshot.workspaces.find(w=>w.id===workspace);
    if(!target||target.project_dir!==old){this.view.toast('PJフォルダが変更されました。読み直してください');return;}
    if(project===old){this.view.closeDialog();return;}
    const token={};this.projectRequest=token;
    const before=()=>this.projectRequest===token&&this.view.dialogContext===ctx&&this.machines.selectedId===LOCAL_MACHINE_ID&&owner.client.state===captured&&owner.client.state?.snapshot.workspaces.find(w=>w.id===workspace)?.project_dir===old;
    void setNativeProject(owner,workspace,project,before).then(()=>{
      if(this.projectRequest===token&&this.view.dialogContext===ctx)this.view.closeDialog();
    }).catch(error=>{
      if(this.projectRequest!==token||this.view.dialogContext!==ctx)return;
      const code=typeof error==='object'&&error!==null&&'code' in error?String(error.code):'';
      this.view.toast(code==='outcome_unknown'||code==='committed_state_unavailable'?'PJフォルダの変更結果を確認できません。自動で再送しません':'PJフォルダを設定できません。サーバ側に存在する絶対パスを指定してください');
    }).finally(()=>{if(this.projectRequest===token)this.projectRequest=null;});
  }

  confirmRenameWorkspace(label: string): void {
    const ctx = this.view.dialogContext;
    if (ctx?.kind !== "renameWorkspace") return;
    this.view.closeDialog();
    const trimmed = label.trim();
    if (trimmed && ctx.currentAutoLabel && trimmed === ctx.currentLabel.trim()) return;
    void this.conn
      .request("workspace.rename", { workspaceId: ctx.workspaceId, label: trimmed || null, expectedLabel: ctx.currentLabel, expectedGroupId: ctx.expectedGroupId })
      .catch(error => this.view.toast(operationFailure(error, "workspace 名の変更")));
  }

  // --- メニュー専用の操作（`KeyRouter` を経由しない。D56 の訂正 10） --------

  /** メニューの「貼り付け」（design「マウス操作」）。`Ctrl+Shift+V` と同じ経路（`term.paste`）を使う。 */
  pasteFromMenu(): void {
    const paneId = this.view.focusedPaneId;
    if (paneId) this.pasteIntoPane(paneId);
  }

  /** T22 から、右クリックした pane（フォーカス中とは限らない）を対象に呼ぶ。 */
  pasteIntoPane(paneId: string): void {
    const entry = this.registry.get(paneId);
    if (!entry) return;
    if (this.imagePaste) {
      this.imagePaste.pasteClipboard(paneId); // テキストが無く画像があれば画像も（20260927-clipboard-image-paste）
      return;
    }
    void readClipboard().then((text) => {
      if (text) entry.term.paste(text);
    });
  }

  /** 「名前の消去」（名前があるときだけ出す判断は `ContextMenu`＝T22 の側）。 */
  clearPaneName(paneId: string): void {
    void this.conn.request("pane.rename", { paneId, label: null }).catch(() => undefined);
  }

  /** 右クリックの宛先の切替（herdr の同名の方式）。 */
  setRightClickTarget(paneId: string, target: "herdr" | "pane"): void {
    void this.conn.request("pane.input.set", { paneId, rightClick: target }).catch(() => undefined);
  }

  /**
   * 設定を読み直す（herdr の `reload_config` 相当。20260922-appearance-settings-rest。AC13〜AC15）。
   * `localStorage`（`soda.prefs.v1`）から、`settings`・`view` 各ストアの `soda.prefs.v1` 由来の値を
   * 読み直して反映する。**`settings`/`view` 以外のストア（`session`・通知の設定・`soda.seen.v1`）には
   * 触れない**（design decisions D4）。workspace・tab・pane の構成・フォーカスも変えない（AC15）。
   */
  private reloadConfig(): void {
    const raw = readPrefs();
    // `settings.ts` 側は raw 値を渡す形（`loadStatusSymbols(raw["statusSymbols"])` 等）。
    this.settings.statusSymbols = loadStatusSymbols(raw["statusSymbols"]);
    this.settings.scrollback = loadScrollbackPref(raw["scrollback"]);
    this.settings.newCwdPolicy = loadNewCwdPolicy(raw["newCwdPolicy"]);
    this.settings.newCwdPreferProjectDir = raw["newCwdPreferProjectDir"] === true;
    this.settings.newCwdPath = loadNewCwdPath(raw["newCwdPath"]);
    this.settings.shellCwdTracking = loadShellCwdTracking(raw["shellCwdTracking"]); // 20260928-windows-pane-cwd
    this.settings.displayPanelInitial = loadDisplayPanelInitial(raw["displayPanelInitial"]); // 20261008-display-layout
    this.settings.displayPanelDock = loadDisplayPanelDock(raw["displayPanelDock"]);
    this.settings.displayBandEdge = loadDisplayBandEdge(raw["displayBandEdge"]);
    const themePrefs = loadThemePrefs(raw);
    this.settings.theme = themePrefs.theme;
    this.settings.themeAuto = themePrefs.auto;
    this.settings.themeLight = themePrefs.light;
    this.settings.themeDark = themePrefs.dark;
    this.settings.paneFrameThickness = loadPaneFrameThickness(raw["paneFrameThickness"]);
    this.settings.viewTitleVisible = raw["viewTitleVisible"] !== false;
    this.settings.workViewButtonVisible = raw["workViewButtonVisible"] !== false;
    this.settings.connectionViewButtonVisible = raw["connectionViewButtonVisible"] !== false;
    this.settings.paneAgentNameVisible = loadPaneAgentNameVisible(raw["paneAgentNameVisible"]);
    // 20260922-tabbar-pane-appearance（PR #12 から取り込み）分。
    this.settings.tabBarPosition = loadTabBarPosition(raw["tabBarPosition"]);
    this.settings.tabBarAlways = loadTabBarAlways(raw["tabBarAlways"]); // 20261008-ui-style AC24
    this.settings.tabBarRight = loadTabBarRightEntries(raw["tabBarRight"]);
    this.settings.tabBarRightSeparator = loadTabBarRightSeparator(raw["tabBarRightSeparator"]);
    this.settings.paneOuterBorders = loadPaneOuterBorders(raw["paneOuterBorders"]);
    // 20260926-pane-frame-auto-mode 分。
    this.settings.paneBorders = loadPaneBorders(raw["paneBorders"]);
    this.settings.paneGaps = loadPaneGaps(raw["paneGaps"]);
    this.settings.uiStyle = loadUiStyle(raw["uiStyle"]); // 20261008-ui-style
    // 20260927-sidebar-row-tokens 分。
    this.settings.sidebarRows = loadSidebarRows(raw["sidebarRows"]);
    // `view.ts` 側も同じ raw を渡す（`loadSidebarWidth`/`loadSidebarCollapsed`/`loadWorkspaceSort`
    // は元から raw 引数型。`loadAgentSort` は本来 `readPrefs()` を自分で呼ぶ自己完結型〔decisions
    // D7〕だが、ここで省略すると `readPrefs()`（＝ `localStorage` の読み出し）が実質2回になるため、
    // T7 の taskcheck 指摘で `raw` を渡せるようにした〔`loadAgentSort` 自体の定義参照〕）。
    this.view.sidebarWidth = loadSidebarWidth(raw["sidebarWidth"]);
    this.view.sidebarCollapsed = loadSidebarCollapsed(raw["sidebarCollapsed"]);
    // 20261004-ui-interaction-polish 分（サイドバーの区画の比と折りたたみ。同じく端末ごとの項目）。
    this.view.sidebarSectionRatio = loadSidebarSectionRatio(raw["sidebarSectionRatio"]);
    this.view.sectionsCollapsed = loadSidebarSectionsCollapsed(raw["sidebarSectionsCollapsed"]);
    this.view.agentSort = loadAgentSort(raw);
    this.view.workspaceSort = loadWorkspaceSort(raw["workspaceSort"]);
    this.view.toast("設定を読み直しました。");
    // 独自コマンド（20260927-custom-command-keys）：サーバに commands.json を読み直させる（結果は command.updated で全ブラウザへも配られる）。
    this.conn
      .request("command.reload", {})
      .then((r) => {
        this.commands.setCatalog(r);
        if (r.problem !== null) this.view.toast(`独自コマンドの設定を読めませんでした：${r.problem}`);
      })
      .catch(() => this.view.toast("独自コマンドの設定を読み直せませんでした。"));
    // 拡張（20261007-ext-host）：サーバに extensions.json を読み直させる（トーストは出さない。結果は節「拡張」の一覧に出る）。
    this.extensionReload?.();
  }
}

/** 独自コマンドの失敗の文言（code から引く。サーバの生の message は使わない。20260927-custom-command-keys）。 */
function commandErrorMessage(err: unknown): string {
  const code = errorCodeOf(err);
  return code ? clientErrorMessage(code) : "独自コマンドを走らせられませんでした。";
}

/**
 * worktree の失敗を利用者の言葉にする。**サーバの生の message は使わない**（D107・decisions.md D2）——
 * `code` を取り出して日本語の表から引く。取り出せなければ汎用の文言に落ちる。
 */
function worktreeErrorMessage(err: unknown): string {
  const code = errorCodeOf(err);
  if (code === "worktree_outcome_unknown" || code === "outcome_unknown") return "worktree の作成結果を確認できません。checkout が残っている可能性があります。一覧を確認してから操作してください。";
  if (code === "worktree_remove_outcome_unknown") return "worktree の削除結果を確認できません。再実行する前に一覧とファイルを確認してください。";
  if (code === "worktree_removed_close_unknown") return "worktree は削除されましたが、workspace を閉じた結果を確認できません。状態を確認してください。";
  if (code === "worktree_removed_state_unavailable") return "worktree は削除されましたが、現在の状態を確認できません。接続先を確認してください。";
  if (code === "worktree_remove_unavailable") return "worktree の削除は現在利用できません。";
  return code ? clientErrorMessage(code) : "worktree の操作に失敗しました。";
}
