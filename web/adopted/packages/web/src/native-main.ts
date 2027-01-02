import {rootGraphPhase} from '../../../../candidate/native-root-graph-phase';
import {focusSelectedTarget} from '../../../../candidate/native-switch-focus';
import {BUILTIN_VIEWS} from '@sodashitsu/protocol';
import { nativeViewPlacements } from '../../../../candidate/native-app-placements';
import { DisplayFocus,displayFocusKey } from '../../../../src/display-focus';
import { notificationZoomFor } from '../../../../candidate/native-notification-open';
import { notificationZoomRetainsFocus, openNativeNotification } from '../../../../candidate/native-notification-open';
import { NativeSubagents } from '../../../../candidate/native-subagents';
import { SummarySettingsSchema } from '@sodashitsu/protocol';
import {focusAssistantPanelView} from "./store/assistantPanelView.js";
import { assistantPanelTarget, ordinaryAssistantUrl } from "./actions/assistantPanelLink.js";
import { assistantPanelGuard } from "./actions/assistantPanelGuard.js";
import { useViewerTabsStore } from "./store/viewerTabs.js";
import { UsageInsightsPortKey, LocalClientFactoryKey, NativeMachinesKey } from "./injection.js";
import { Client as NativeClient } from '../../../../src/client';
import { createNativeMachines } from '../../../../candidate/native-machines';
import { NativeMachineSwitch } from '../../../../candidate/native-machine-switch';
import { createNativePreviewPort, type NativePreviewPort } from '../../../../candidate/native-preview-port';
import { createNativeDesktopPort, type NativeDesktopPort } from '../../../../candidate/native-desktop-port';
import {createNativeCdpPort,type NativeCdpPort} from '../../../../candidate/native-cdp-port';
import { nativeConnection } from '../../../../candidate/native-connection';
import { projectSession } from '../../../../candidate/native-projection';
import { MachineClient } from '../../../../src/machine-client';
import { coversProtection, type WorkspaceProtection } from '../../../../src/machine-leave';
import { loadStatuslineSettings, TERMINAL_PALETTES, type SharedPrefs } from "@sodashitsu/protocol";
import type { ITerminalOptions } from "../../../../src/direct-terminal.js";
// xterm.js の必須の CSS（canvas の重ね方・入力用 textarea の隠し方）。無いと描画用の canvas が端末の下へ
// 押し出され、端末の中身が一切見えない（親の統合 test で発見。D96）。
// 境目（サイドバーの幅・pane の間・spaces と agents）の見た目。動きは composables/useResizeDrag.ts（20261004-ui-interaction-polish）。
import "./styles/resizeHandle.css";
import "./styles/displayDrag.css";
import "./styles/uiStyle.css";
import "./styles/assistantTheme.css";
import "./styles/buttonTheme.css";
import "./styles/terminalAppearance.css";
import "./styles/terminalFonts.css";
import { loadTerminalFonts } from "./term/terminalFonts.js";
import { createPinia } from "pinia";
import { createApp, nextTick, ref, watch, watchEffect } from "vue";
import App from "./App.vue";
import { ActionDispatcher } from "./actions/ActionDispatcher.js";
import { installKeepFocusRelease } from "./display/displayOps.js";
import { installEngageGuard } from "./display/engageGuard.js";
import {
  ActionDispatcherKey,
  AskControllerKey,
  ConnectionKey, NativeCompositionKey, NativePreviewKey, NativeDesktopKey, NativeCdpKey,
  ExtensionControllerKey,
  DisplayControllerKey,
  DisplayHostKey,
  type DisplayHost,
  DeviceKindKey,
  FileTransferKey,
  GraphTerminalControllerKey,
  KeyInputControllerKey,
  TerminalHostKey,
  MachineSwitcherKey,
  NotificationControllerKey,
  TerminalRegistryKey,
  ViewSyncKey,
} from "./injection.js";
import { focusPaneIfShown, workPaneForDisplay } from "./actions/paneFocus.js";
import { MachineSwitcher } from "./actions/MachineSwitcher.js";
import { isAllowedOnNonBaseScreen } from "./keys/graphScreenKeys.js";
import { isAllowedInTerminalWindow } from "./keys/graphTerminalKeys.js";
import { mobileViewportQuery, trackMediaQuery } from "./mobile/detect.js";
import { LOCAL_MACHINE_ID } from "@sodashitsu/client-core";
import { useMachinesStore } from "./store/machines.js";
import { useGraphStore } from "./store/graph.js";
import {
  acceptsMainGraphEvent,
  createGraphPort,
} from "./store/graphRouting.js";
import { KeyInputController } from "./keys/KeyInputController.js";
import { KeyboardLockController } from "./keys/KeyboardLockController.js";
import { KeyRouter } from "@sodashitsu/client-core";
import { CopyMode } from "@sodashitsu/client-core";
import { NavigateMode } from "@sodashitsu/client-core";
import { ResizeMode } from "@sodashitsu/client-core";
import { setOptionComposes } from "@sodashitsu/client-core";
import { isCoarsePointer } from "./mobile/detect.js";
import { clientErrorMessage } from "@sodashitsu/client-core";
import { DesktopNotifier } from "./notify/DesktopNotifier.js";
import { NotificationController } from "./notify/NotificationController.js";
import { ToneSound } from "./notify/ToneSound.js";
import { NativeComposition } from "../../../../candidate/native-composition";
import { deliverGraphLimit } from "../../../../candidate/native-graph-limit";
import { InputGate } from "@sodashitsu/client-core";
import { NativeFileInput, NativeImageInput } from "../../../../candidate/native-file-input";
import { NativeKeyboardInput } from "../../../../candidate/native-keyboard-input";
import "../../../../candidate/native-images.css";
import { nativeClipboardStart } from "../../../../src/clipboard-image";
import { droppedFileMessage } from "../../../../src/dropped-file";
import { AskController } from "./ask/AskController.js";
import { ExtensionController } from "./extensions/ExtensionController.js";
import { useExtensionsStore } from "./store/extensions.js";
import { useAskStore } from "./store/ask.js";
import { DisplayController } from "./display/DisplayController.js";
import { guardRelayRun } from "./display/prefixRelay.js";
import { scriptEnabledNoticeFor } from "./display/displayLabel.js";
import { useDisplayStore } from "./store/display.js";
import { isFileDrag } from "./term/FileTransfer.js";
import type { ConnectionPort, TerminalSinkPort } from "@sodashitsu/client-core";
import { documentTitle } from "./serverSession/documentTitle.js";
import { StoreAdapter } from "./store/StoreAdapter.js";
import { useCommandsStore } from "./store/commands.js";
import { useUsageStore } from "./store/usage.js";
import { NativeUsage } from "../../../../candidate/native-usage";
import { useNotificationsStore } from "./store/notifications.js";
import { sweepMarkSeen, useSeenStore } from "./store/seen.js";
import { useSessionStore } from "./store/session.js";
import { useChildConversationStore } from "./store/childConversation.js";
import { useWorkspaceToolsStore } from "./store/workspaceTools.js";
import { useOnboardingStore } from "./store/onboarding.js";
import { useSettingsStore } from "./store/settings.js";
import { useViewStore, onPrefsWritten, replaceSharedPrefs } from "./store/view.js";
import { applyPrefsToStores } from "./store/prefsApply.js";
import { WebPreferencesController } from "../../../../candidate/web-preferences";
import { useAgentIntegrationsStore } from "./store/agentIntegrations.js";
import { isMacPlatform, MouseBridge } from "./term/MouseBridge.js";
import { RendererPool } from "./term/RendererPool.js";
import { TerminalRegistry } from "./term/TerminalRegistry.js";
import { TerminalHost } from "./term/terminalHost.js";
import { GraphTerminalController } from "./graphTerminal/GraphTerminalController.js";
import { useGraphTerminalsStore } from "./store/graphTerminals.js";
import { effectiveScrollback } from "./term/scrollback.js";
import { toXtermTheme } from "./term/theme.js";
import { ThemeController } from "./theme/ThemeController.js";
import { ViewSync } from "./term/ViewSync.js";

/**
 * composition root（T26。architecture.md「Web の主要な型と port」）。net/term/keys/store/actions の部品を
 * 組み立てる。**循環する port は、片方を先に実体化できないので「後から埋める」**（`KeyInputController.bind`
 * は既存の仕組み、`TerminalSinkPort` は `Connection` を先に作るために薄いフォワーダを用意する。下記参照）。
 * `kind`（`desktop`/`mobile`）は `isCoarsePointer()` で 1 回だけ判定する（04-mobile T8。design「モバイル」
 * の判定——1 列レイアウトへの切り替え（`isMobileViewport()`）とは別軸。`App.vue` 側で行う）。
 */

export async function mountNativeApp(): Promise<void> {
const DESKTOP_TERMINAL_CAPACITY = 24; // D28・D60（LRU の容量）
const DESKTOP_WEBGL_CAPACITY = 12; // D60（表示中の WebGL の上限）
const MOBILE_TERMINAL_CAPACITY = 2; // D28（モバイルの LRU＝表示中＋直前）
const MOBILE_WEBGL_CAPACITY = 2; // D60（モバイルの WebGL 上限。design.md の「4」は D28 改訂前の取り残し）

const kind = isCoarsePointer() ? "mobile" : "desktop";
const terminalCapacity = kind === "mobile" ? MOBILE_TERMINAL_CAPACITY : DESKTOP_TERMINAL_CAPACITY;
const webglCapacity = kind === "mobile" ? MOBILE_WEBGL_CAPACITY : DESKTOP_WEBGL_CAPACITY;

const pinia = createPinia();
const session = useSessionStore(pinia);
const view = useViewStore(pinia);
const childConversation = useChildConversationStore(pinia);
const seen = useSeenStore(pinia);
const settings = useSettingsStore(pinia);
let lastScriptNoticeAt = -Infinity;
// 保存した SSH のマシン（20260927-multi-host-machines）。モバイルの 1 列の画面では使わない（手元のマシンだけ。今までどおり）。
// 1 列かは窓の幅で変わる（`App.vue` と同じ media query）ので、変化を購読する。
const machines = useMachinesStore(pinia);
const nativeMachines = createNativeMachines();
let rootMachineMonitor: NativeClient | null = null;
let rootWebPreferences: WebPreferencesController | null = null;
let rootGraphPort: ReturnType<typeof nativeConnection> | null = null;
let rootAuthGeneration=0, rootEnding=false;
let rootHandoff:Promise<void>=Promise.resolve();
const routeBox:{current?:NativeMachineSwitch}={};
const previewPortBox:{current?:NativePreviewPort}={};
const desktopPortBox:{current?:NativeDesktopPort}={};
const cdpPortBox:{current?:NativeCdpPort}={};
function endMachineLogin(): void {
  if(rootEnding)return;
  rootEnding=true;rootAuthGeneration++;
  previewPortBox.current?.refresh(true);desktopPortBox.current?.refresh(true);cdpPortBox.current?.refresh(true);
  machineSwitcherBox.current?.invalidate();routeBox.current?.clear();
  viewerTabs.bindCatalog(undefined);rootWebPreferences?.close();rootWebPreferences=null;
  const monitor=rootMachineMonitor;rootMachineMonitor=null;rootGraphPort?.stopGraph();rootGraphPort=null;monitor?.dispose();
  nativeMachines.resetLogin();machines.clearNative();
  rootHandoff=(async()=>{
    await machineSwitcherBox.current?.settled();
    const token=connection.retireMachineTarget();connection.port.retireRealm();
    machines.select(LOCAL_MACHINE_ID);view.setMachineScope(LOCAL_MACHINE_ID);
    seen.setScope(LOCAL_MACHINE_ID);useNotificationsStore(pinia).setHistoryScope(LOCAL_MACHINE_ID);
    view.forgetStoredView();notifications.resetForMachineSwitch();storeAdapter.resetBaseline();session.clear();
    view.resetForMachineSwitch();keys.setMode('terminal');imagePaster.resetForMachineSwitch();
    askController.resetForMachineSwitch();fileTransfer.resetForMachineSwitch();extensionController.resetForMachineSwitch();
    graphTerminal.resetForMachineSwitch();displayController.resetForMachineSwitch();delete terminalOptions.windowsPty;
    try {await nextTick();} finally {
      registry.disposeAll();connection.client.installTarget(token,{kind:'local'});
      connection.activateWorkspaceRealm({kind:'local'});
    }
  })();
}
function startMachineMonitor(): void {
  if (rootMachineMonitor) return;
  const monitor = new NativeClient({
    machines: packet => {
      if(rootMachineMonitor!==monitor)return;
      machines.observeNative(packet);
      if(packet.kind==='catalog'){nativeMachines.observe(packet.catalog);routeBox.current?.observe(packet.catalog);previewPortBox.current?.refresh();desktopPortBox.current?.refresh();cdpPortBox.current?.refresh();}
    },
    machinesReset: () => {if(rootMachineMonitor===monitor){machines.observeNative({event:'machines_changed',kind:'catalog',catalog:null});nativeMachines.observe(null);routeBox.current?.observe(null);previewPortBox.current?.refresh();desktopPortBox.current?.refresh();cdpPortBox.current?.refresh();}},
    phase: phase => {
      if(rootMachineMonitor!==monitor)return;
      if(machines.selectedId!==LOCAL_MACHINE_ID)previewPortBox.current?.refresh(true);
      desktopPortBox.current?.refresh(true);cdpPortBox.current?.refresh(true);
      if(phase==='ready'&&machines.selectedId===LOCAL_MACHINE_ID)void desktopPortBox.current?.getSettings().catch(()=>{});
      if(phase!=='ready'){rootWebPreferences?.close();machines.setSummaryConnected(LOCAL_MACHINE_ID,false);machines.observeNative({event:'machines_changed',kind:'catalog',catalog:null});nativeMachines.observe(null);routeBox.current?.observe(null);}
      if(phase==='ready')rootWebPreferences?.open();
      rootGraphPhase(phase==='ready',machines.selectedId!==LOCAL_MACHINE_ID,document.visibilityState==='visible',view.graphVisible,rootGraphPort,()=>graph.retire(),()=>{void graph.load();});
      if(phase==='auth_required'){endMachineLogin();view.onAuthRequired();}
    },
    state: document => {if(rootMachineMonitor===monitor)machines.applySummarySnapshot(LOCAL_MACHINE_ID,projectSession(document,{host:null,serverVersion:null,scrollbackLines:null,statuses:monitor.statuses,frames:new Map()}));},
    webPreferencesChanged:()=>{if(rootMachineMonitor===monitor)rootWebPreferences?.changed();},
    status: () => {}, render: async () => false, notice: () => {},
  });
  rootMachineMonitor=monitor;
  rootWebPreferences=new WebPreferencesController(monitor,(values,preview)=>{
    if(rootMachineMonitor!==monitor)return;
    const {viewerTabs:_viewerTabs,...shared}=values;
    const confirmed=replaceSharedPrefs(shared);
    themeController.writeBoot();
    if(!preview)applyPrefsToStores(pinia,confirmed);
  },message=>{if(rootMachineMonitor===monitor)view.toast(message);});
  viewerTabs.bindCatalog(rootWebPreferences.viewerCatalog);
  rootGraphPort=nativeConnection(monitor,{active:()=>null,frame:()=>undefined,onGraphEvent:event=>graph.applyEvent(event),onGraphCatalog:value=>{if(machines.selectedId!==LOCAL_MACHINE_ID)graph.setRemoteCatalog(value);},onGraphGap:()=>{if(graph.runsLoaded)void graph.loadHistory();}});
  monitor.setMachineOverview(true);void monitor.start();
}
const assistantPinnedMachine = (() => {
  try {
    const target = assistantPanelTarget(window.location.hash);
    return target && target.assistantMachine !== "local" ? target.assistantMachine : undefined;
  } catch {
    return undefined;
  }
})();
const assistantView = new URLSearchParams(location.search).get("assistantView");
const assistantReplyTarget=(()=>{try{return assistantView==="reply"?assistantPanelTarget(location.hash):null;}catch{return null;}})();
const updateAssistantPanel = assistantPanelGuard({
  ...(assistantView === "main" ? {ready: (target: NonNullable<ReturnType<typeof assistantPanelTarget>>) => {
    if (target.assistantAsk) useAskStore(pinia).prefer(target.assistantAsk);
    history.replaceState(null, "", ordinaryAssistantUrl(location.href));
  }} : {}),
  focusedPane: () => view.focusedPaneId,
  hash:()=>location.hash,
  machine: () => machines.selectedId,
  switchMachine: (id) => machineSwitcherBox.current?.switchTo(id),
  model: () => ({ panes: session.panes, tabs: session.tabs, workspaces: session.workspaces }),
  connected: () => view.connectionState === "open",
  focus: (pane, tab) => {
    view.setScreen("base");
    if(assistantReplyTarget)focusAssistantPanelView(assistantReplyTarget,session,view);
    else {view.setView(tab.workspaceId, tab.id);view.focusPane(pane.id);}
    queueMicrotask(() => {
      if (view.focusedPaneId === pane.id) registryBox.current?.focus(pane.id);
    });
  },
});
watchEffect(updateAssistantPanel, { flush: "sync" });
const mobileViewport = trackMediaQuery(mobileViewportQuery());
// 初回の案内を出すかは、接続より前（同じ読み込みの中で痕跡が書かれる前）に 1 回だけ決める（20260926-settings-onboarding の D4）。
useOnboardingStore(pinia);

const httpOrigin = ""; // 同一オリジン配信（vite dev は /api・/ws を proxy する。vite.config.ts）

// `Connection` は `sink: TerminalSinkPort` を要求するが、`TerminalRegistry` は `conn: ConnectionPort` を
// 要求する——どちらを先に作っても他方が無い。`TerminalSinkPort` は 3 メソッドだけなので、こちらを
// 薄いフォワーダにして `Connection` を先に作る。フォワーダは「後で埋める箱」（`registryBox`）を介して
// 本物の `TerminalRegistry` へ委譲する（箱自体は作った時点で確定するので `registry` を素の `let` にせず
// 済む——呼び出しは実際に pane を購読した後＝配線が終わった後にしか起きない）。
const registryBox: { current?: TerminalRegistry } = {};
/** グラフの上の端末の窓（20261008-graph-first の PR2a）。`registry` の後に作るので、既存の箱と同じ流儀で繋ぐ。 */
const graphTerminalBox: { current?: GraphTerminalController } = {};
/** マシンの切り替え（20260927-multi-host-machines）。`Connection.onOpened` の配線より後に作るので、既存の箱と同じ流儀で繋ぐ。 */
const machineSwitcherBox: { current?: MachineSwitcher } = {};
/** 通知（20260920-agent-notifications）。`StoreAdapter` より後に作るので、既存の箱と同じ流儀で繋ぐ。 */
const notificationsBox: { current?: NotificationController } = {};
const sinkProxy: TerminalSinkPort = {
  onOutput: (paneId, chunk) => registryBox.current?.onOutput(paneId, chunk),
  onSnapshot: (paneId, cols, rows, text) =>
    registryBox.current?.onSnapshot(paneId, cols, rows, text),
  onSizeChanged: (paneId, cols, rows) => registryBox.current?.onSizeChanged(paneId, cols, rows),
};

const storeAdapter = new StoreAdapter({
  pinia,
  ...(assistantReplyTarget?{assistantTarget:assistantReplyTarget}:{}),
  onAuthRequired: () => { endMachineLogin(); view.onAuthRequired(); },
  onConnectionState: (s) => view.onConnectionState(s),
  onPaneExited: (_paneId, exitCode) => view.toast(`pane を閉じました（終了コード ${exitCode}）`),
  // サーバの英語の固定文（`message`）は出さず、code から日本語の文言を引く（D107）。
  onClientError: (code) => view.toast(clientErrorMessage(code)),
  // ほかのマシンを選んでいる間の「開く前に閉じた」は、マシンが繋がっていない（503）ことが多く、Origin の拒否の手がかりにならない。
  onOriginRejectSuspected: (suspected) =>
    view.setOriginRejectSuspected(suspected && machines.selectedId === LOCAL_MACHINE_ID),
  // 通知（20260920-agent-notifications）。**`notifications` はこの後で作る**ので、遅延で参照する。

  // 窓の pane の直結を、別のクライアントが奪った（20261008-graph-first の X7）。窓は W2 の表示に替わる。
  onPaneAttachChanged: (paneId, clientId) =>
    graphTerminalBox.current?.onAttachChanged(paneId, clientId),
  onSnapshotApplied: () => { queueMicrotask(updateAssistantPanel); },
  onAgentIntegrationChanged: (status) => useAgentIntegrationsStore(pinia).setStatus(status),
  // 利用状況の差分（20261010-agent-usage PR3）。ダッシュボードが見えている間（`agent.usage_watch` で頼んだ間）だけ届く。
  onUsageChanged: (data) => useUsageStore(pinia).applyChanged(data),
  // 画面の接続がローカルを向いているときだけ、手元の `soda serve` の一覧（リモートを向いていればそのマシンの登録簿なので捨てる）。

  // 共有の設定（20260927-cli-mode）。`prefsSync` はこの後で作るので、遅延で参照する。
  onPrefsChanged: (data) => {
    // 「スクリプトが動く表示」が無効 → 有効に変わったら、つながっている画面に知らせる。自分の画面で変えたときは、手元の値がもう真なので出ない。
    const notice = scriptEnabledNoticeFor(data, settings.displayScriptEnabled === true);
    // 有効 ⇄ 無効の繰り返しで連発しない（1 分に 1 回まで）。
    if (notice !== null && Date.now() - lastScriptNoticeAt >= 60_000) {
      lastScriptNoticeAt = Date.now();
      view.toast(notice);
    }
  },
  // 連携のグラフ（20260927-agent-graph）は手元の `soda serve` のもの。画面の接続が別のマシンを向いている間の（そのマシンの）グラフは捨てる。
  onGraphEvent: (e) => {
    if (acceptsMainGraphEvent(machines.selectedId)) graph.applyEvent(e);
  },
  // 拡張（20261007-ext-host）。`extensionController` はこの後で作るので、遅延で参照する。
  onExtensionChanged: () => extensionController.onChanged(),
  // 表示の面（20261007-soda-extensions）。`displayController` はこの後で作るので、遅延で参照する。

});

let movementSelectionRevision = 0;
watch(() => [view.workspaceId, view.tabId, view.focusedPaneId], () => { movementSelectionRevision++; }, { flush: 'sync' });
const connection = new NativeComposition(storeAdapter, () => view.focusedPaneId,
  () => ({ workspaceId: view.workspaceId, tabId: view.tabId, paneId: view.focusedPaneId }), () => movementSelectionRevision, () => machines.selectedId === LOCAL_MACHINE_ID);
const conn: ConnectionPort = connection.port;
connection.setBeforeRootLogin(async()=>{await rootHandoff;routeBox.current?.reset();rootEnding=false;});
connection.setRemoteAuthExpired(()=>queueMicrotask(()=>routeBox.current?.scopeExpired()));
connection.onOpened(startMachineMonitor);
connection.onOpened(() => connection.activateWorkspaceRealm(connection.workspaceRealm()));
let summaryRevision: string | null = null;
let summaryReady = false;
let summaryVersion = 0;
let summaryWriting = false;
let summaryUncertain: { value: import('../../../../src/agent-summary').SavedSummarySettings | null; draft: import('@sodashitsu/protocol').SummarySettings | null } | undefined;
let summaryDraft: import('@sodashitsu/protocol').SummarySettings | null | undefined;
function applyNativeSummary(snapshot: import('../../../../src/agent-summary').SummarySettingsSnapshot) {
  summaryRevision = snapshot.revision; summaryReady = true; summaryVersion++;
  notificationsBox.current?.summarySettings(snapshot.revision, snapshot.settings?.notification_summary === true);
  if (summaryWriting) return;
  if (summaryUncertain && JSON.stringify(snapshot.settings) === JSON.stringify(summaryUncertain.value)) {
    if (JSON.stringify(summaryDraft) === JSON.stringify(summaryUncertain.draft)) summaryDraft = undefined;
    summaryUncertain = undefined;
  }
  if (summaryDraft !== undefined) return;
  const s = snapshot.settings;
  if (!s) { settings.applySummarySettings(null); return; }
  const decoded = SummarySettingsSchema.safeParse({kind:s.kind,model:s.model,effort:s.effort,notificationSummary:s.notification_summary,autoUpdate:s.auto_update,sessionId:''});
  if (!decoded.success) { summaryReady = false; view.toast('要約設定を確認できません。'); return; }
  settings.applySummarySettings(decoded.data);
}
async function readNativeSummary() {
  const current = connection.client.localManagementConnection(); const version = summaryVersion;
  try { const snapshot = await connection.client.readSummarySettings(current); if (current() && version === summaryVersion) applyNativeSummary(snapshot); } catch { if (current()) summaryReady = false; }
}
connection.onOpened(() => { summaryReady = false; if(machines.selectedId===LOCAL_MACHINE_ID)void readNativeSummary(); });
connection.onClosed(() => { summaryReady = false; summaryVersion++; summaryWriting = false; notificationsBox.current?.summarySettings(undefined, false); });
connection.onSummarySettingsChanged(applyNativeSummary);
async function writeNativeSummary() {
  if (summaryWriting || summaryDraft === undefined) return;
  if (!summaryReady) { view.toast('要約設定を読み込めません。再接続して確認してください。'); return; }
  const value = summaryDraft; summaryDraft = undefined;
  const current = connection.client.localManagementConnection(), revision = summaryRevision, version = summaryVersion;
  summaryWriting = true;
  const saved = value ? {kind:value.kind,model:value.model,effort:value.effort ?? '',notification_summary:value.notificationSummary !== false,auto_update:value.autoUpdate === true} : null;
  let sent = false;
  try {
    const snapshot = await connection.client.saveSummarySettings(revision, saved, current, () => { sent = true; summaryUncertain = {value:saved,draft:value}; if (summaryDraft === undefined) summaryDraft = value; });
    if (!current()) return;
    summaryWriting = false;
    if (summaryUncertain?.draft === value) summaryUncertain = undefined;
    if (summaryDraft === value) summaryDraft = undefined;
    if (summaryVersion === version || summaryRevision === snapshot.revision) applyNativeSummary(snapshot);
    else { if (summaryDraft === undefined) summaryDraft = value; view.toast('要約設定が別の画面で更新されました。入力を確認してから保存し直してください。'); await readNativeSummary(); return; }
    if (summaryDraft !== undefined) await writeNativeSummary();
  } catch {
    if (!current()) return;
    summaryWriting = false; if (summaryDraft === undefined) summaryDraft = value;
    if (sent) summaryUncertain = {value:saved,draft:value};
    view.toast('要約設定を保存できません。入力と現在の設定を確認してください。'); await readNativeSummary();
  }
}
settings.bindSummaryWriter(value => { summaryDraft = value; void writeNativeSummary(); });

watch(() => [view.workspaceId, view.tabId, view.connectionState], () => connection.syncReportedPanes(), { flush: 'post' });
document.addEventListener('visibilitychange', () => { connection.syncReportedPanes(); connection.refreshAgentDisplay(); });

onPrefsWritten(patch => {
  if(rootWebPreferences)rootWebPreferences.write(patch);
  else view.toast('共有設定を保存できません。接続を確認してください');
});
connection.onCustomCommandsChanged(catalog => useCommandsStore(pinia).setCatalog(catalog));
connection.onCustomPopupClosed((launch, exit) => useCommandsStore(pinia).notePopupClosed(launch, exit ?? undefined));
session.setNativeSizePermission(tabId => {
  if (view.connectionState !== 'open') return false;
  const selected = view.focusedPaneId, pane = selected ? session.panes.get(selected) : undefined;
  if (selected && pane?.tabId === tabId) return !session.isAttachedElsewhere(selected);
  return view.tabId === tabId;
});

/**
 * 連携のグラフの口（20260927-agent-graph の design「別のマシンを見ている間も、グラフは手元のサーバのもの」）。画面の接続がローカルを向いていればそれ、
 * 別のマシンを向いていれば、独立したルート接続のグラフを使う。
 */
const graph = useGraphStore(pinia);
graph.useNativeLimitAuthority();
connection.onGraphLimit((owner,notice)=>{
  void deliverGraphLimit(connection.client,owner,notice,()=>machines.selectedId===LOCAL_MACHINE_ID && view.connectionState==='open',
    ()=>graph.graph?.links.find(link=>link.id===notice.link), (id,limit,endpoints)=>graph.notifyNativeLimit(id,limit,endpoints));
});
graph.bind(
  createGraphPort({
    selectedId: () => machines.selectedId,
    main: conn,
    localSummary: () => rootGraphPort ?? undefined,
  }),
);
// 接続のたびに取り直す（切れている間の変化を取りこぼさない）。上限の知らせ（AC11）のため、画面を開いていなくても持つ。
connection.onGraphEvent(event => { if (acceptsMainGraphEvent(machines.selectedId)) graph.applyEvent(event); });
connection.onGraphCatalog(value=>{if(acceptsMainGraphEvent(machines.selectedId))graph.setRemoteCatalog(value);});
connection.onGraphGap(() => { if (graph.runsLoaded && acceptsMainGraphEvent(machines.selectedId)) void graph.loadHistory(); });
const graphDocumentVisible=ref(document.visibilityState==='visible');
document.addEventListener('visibilitychange',()=>{graphDocumentVisible.value=document.visibilityState==='visible';});
watch(() => [view.graphVisible,view.connectionState,machines.selectedId,graphDocumentVisible.value],()=>{
  connection.port.stopGraph();rootGraphPort?.stopGraph();
  graph.retire();
  if(view.graphVisible && view.connectionState==='open' && machines.selectedId===LOCAL_MACHINE_ID && graphDocumentVisible.value) {
    connection.port.startGraph();void graph.load();
  } else if(view.graphVisible && machines.selectedId!==LOCAL_MACHINE_ID && graphDocumentVisible.value) {rootGraphPort?.startGraph();void graph.load();}
},{immediate:true});
// 端末への入力は全てこの関所を通す（xterm.js の `onData`・`KeyInputController` の直接の送信）。分割・新しい tab・
// 新しい workspace の応答を待つ間の入力を溜め、新しい pane へ流す（D99）。
const inputGate = new InputGate(conn);

// キーの割り当て（20260921-keybinding-customization）：prefix と割り当ては**設定（`settings.keymap`）から解決した表**で、設定画面で変えると即時に差し替える（AC8）。
// macOS の Option は文字を別の文字に化かすので、macOS のときだけ `code` で元へ戻す（D6b。ほかの環境で入力を書き換えない）。
setOptionComposes(isMacPlatform());
// navigate モードの6操作（20260923-navigate-mode-keys）も同じ流儀——初期表を直接渡し、設定画面で
// 変えると `settings.navigateKeymap` の watch で即時に差し替える（design「main.ts の配線」）。
const navigateMode = new NavigateMode(settings.navigateKeymap);
const router = new KeyRouter(
  settings.keymap,
  {
    now: () => Date.now(),
    setTimeout: (fn, ms) => window.setTimeout(fn, ms),
    clearTimeout: (h) => window.clearTimeout(h as number),
  },
  { navigate: navigateMode, copy: new CopyMode(), resize: new ResizeMode() },
);
watch(
  () => settings.keymap,
  (keymap) => router.setKeymap(keymap),
);
watch(
  () => settings.navigateKeymap,
  (keymap) => navigateMode.setKeymap(keymap),
);
const keys = new KeyInputController(router, inputGate);

const renderers = new RendererPool({ capacity: webglCapacity });

// `ActionDispatcher` は `registry`/`keys` の両方を要求するので、この 2 つより後にしか作れない。だが
// `TerminalRegistry.createMouseBridge` は `ActionDispatcher`（`UiPort`）を要求する——同じ「箱」の手で
// 後から埋める（呼ばれるのは pane を acquire した後＝配線完了後なので安全）。
const actionDispatcherBox: { current?: ActionDispatcher } = {};

/** `host.windowsBuild` が分かってから埋める（`client.hello` の応答は非同期）。`TerminalRegistry.create()` は
 *  pane を作るたびにこのオブジェクトを読むので、後から書き換えれば以後の pane に反映される。 */
const terminalOptions: Partial<ITerminalOptions> = {};

/**
 * pane の scrollback の行数。**このブラウザの設定 → 端末の種類 → サーバの上限**の順で決める
 * （`term/scrollback.ts` の `effectiveScrollback`。20260921-herdr-settings-gaps の D5）。「自動」（既定）は以前と同じで、
 * デスクトップは `limits.scrollbackLines`（既定 5,000・上限 10,000）、モバイルは 1,000（design「WebSocket の通信」）。
 * 数を選んだときはサーバの上限で押さえる。
 *
 * **読むのは `TerminalRegistry` が端末を作るとき**で、`pane.subscribe` で SNAPSHOT に求める行数（`ViewSync`）は、
 * その端末を作ったときの値を使う（D6。途中で設定を変えても xterm の容量と求める行数を食い違わせない。
 * 以前の xterm.js は既定の 1,000 行で、それを超える分を捨てていた——D107）。
 */
const getScrollbackLines = (): number =>
  effectiveScrollback(settings.scrollback, kind, session.limits?.scrollbackLines ?? 0);

// 接続先の質問をネイティブの一覧・定義・媒体・回答 API から取得する。
const askController = new AskController({
  port: connection.client,
  store: useAskStore(pinia),
  toast: (message) => view.toast(message),
  active: () => machines.selectedId === LOCAL_MACHINE_ID,
});
connection.onQuestionsChanged(() => askController.onChanged());

// 拡張（20261007-ext-host）。接続のたびに `extension.list` で一覧を取り、`extension.changed` で取り直す。
const extensionController = new ExtensionController({
  client: connection.client,
  active: () => machines.selectedId === LOCAL_MACHINE_ID,
  store: useExtensionsStore(pinia),
  toast: (message) => view.toast(message),
});

watch(() => view.authRequiredCount, () => {extensionController.resetForSession();displayController.resetForSession();connection.apps.reset();connection.resetWorkspaceEditors();useWorkspaceToolsStore(pinia).reset();}, { flush: 'sync' });

// 表示の面（20261007-soda-extensions）。接続のたびに `display.subscribe` して名乗り、全 pane の面の見出しを受け取る（下の `onOpened`）。
const displayController = new DisplayController({
  composition: connection,
  active: () => machines.selectedId === LOCAL_MACHINE_ID && view.connectionState === 'open',
  store: useDisplayStore(pinia),
  toast: (message) => view.toast(message),
});

useDisplayStore(pinia).setViewPlacements((info,tabId,instanceId)=>{
  void connection.apps.revision.value;
  if(connection.apps.perspectiveChanging)return [];
  if(!info.metadata){
    const w=connection.client.state?.snapshot.workspaces.find(w=>w.id===view.workspaceId),tab=w?.tabs.find(t=>t.id===tabId),binding=tab?.views.find(v=>v.id===instanceId);
    const def=BUILTIN_VIEWS.find(v=>v.id===binding?.view_id);
    return connection.apps.catalog.catalog?.workspace_id===w?.id && w?.project_dir && binding?.extension_key==='builtin:workspace' && binding.target==='tab' && binding.pane_id===info.paneId && binding.id===info.id && def ? def.placements : [];
  }
  return nativeViewPlacements(connection.apps.catalog.catalog,connection.client.state,info.metadata,tabId,instanceId);
});
useDisplayStore(pinia).setViewMover(async move=>{
  const workspace=view.workspaceId,tabId=view.tabId,tab=connection.client.state?.snapshot.workspaces.find(w=>w.id===workspace)?.tabs.find(t=>t.id===tabId);
  const binding=tab?.views.find(v=>v.id===move.viewInstanceId),catalog=connection.apps.catalog.catalog;
  if(binding?.extension_key==='builtin:workspace'){
    const def=BUILTIN_VIEWS.find(v=>v.id===binding.view_id),project=connection.client.state?.snapshot.workspaces.find(w=>w.id===workspace)?.project_dir;
    if(!workspace||tabId!==move.tabId||!catalog||catalog.workspace_id!==workspace||!project||binding.target!=='tab'||!def||!(def.placements as readonly string[]).includes(move.placement))throw Error('stale');
    const stamp=JSON.stringify(binding),connectionId=connection.client.connectionId,selectedPane=view.focusedPaneId,screen=view.screen;
    const current=()=>machines.selectedId===LOCAL_MACHINE_ID&&view.workspaceId===workspace&&view.tabId===tabId&&connection.client.connectionId===connectionId&&connection.client.state?.snapshot.workspaces.find(w=>w.id===workspace)?.project_dir===project&&JSON.stringify(connection.client.state?.snapshot.workspaces.find(w=>w.id===workspace)?.tabs.find(t=>t.id===tabId)?.views.find(v=>v.id===binding.id))===stamp;
    const id=connection.apps.submit({kind:'move_builtin_view',instance_id:binding.id,placement:move.placement},current);
    await connection.apps.wait(id,()=>connectionId!==null&&connection.client.connectionId===connectionId);
    await connection.client.refreshState(()=>connectionId!==null&&connection.client.connectionId===connectionId);
    const actual=connection.client.state?.snapshot.workspaces.find(w=>w.id===workspace)?.tabs.find(t=>t.id===tabId)?.views.find(v=>v.id===binding.id);
    if(!actual||actual.placement!==move.placement||view.workspaceId!==workspace||view.tabId!==tabId||view.focusedPaneId!==selectedPane||view.screen!==screen||view.modalOpen)throw Error('not current');return;
  }
  const candidate=catalog?.candidates.find(c=>c.selection.extension_key===binding?.extension_key);
  const decl=candidate?.views.find(v=>v.declaration.id===binding?.view_id);
  if(!workspace||tabId!==move.tabId||!binding||!catalog||catalog.workspace_id!==workspace||!candidate||!decl?.available||!decl.declaration.placements.includes(move.placement))throw Error('stale');
  const stamp=JSON.stringify(binding),connectionId=connection.client.connectionId,selectedPane=view.focusedPaneId,screen=view.screen;
  const current=()=>machines.selectedId===LOCAL_MACHINE_ID && view.workspaceId===workspace && view.tabId===tabId && connection.client.connectionId===connectionId && JSON.stringify(connection.client.state?.snapshot.workspaces.find(w=>w.id===workspace)?.tabs.find(t=>t.id===tabId)?.views.find(v=>v.id===binding.id))===stamp;
  const id=connection.apps.submit({kind:'move_view',instance_id:binding.id,placement:move.placement,selection:candidate.selection},current);
  await connection.apps.wait(id,()=>connectionId!==null&&connection.client.connectionId===connectionId);
  await connection.client.refreshState(()=>connectionId!==null&&connection.client.connectionId===connectionId);
  const actual=connection.client.state?.snapshot.workspaces.find(w=>w.id===workspace)?.tabs.find(t=>t.id===tabId)?.views.find(v=>v.id===binding.id);
  if(!actual || actual.placement!==move.placement || view.workspaceId!==workspace || view.tabId!==tabId || view.focusedPaneId!==selectedPane || view.screen!==screen || view.modalOpen)throw Error('not current');
});
connection.onAppsChanged(()=>displayController.sync());
const syncDisplayPanes=()=>{
  const tab=view.tabId ? session.tabs.get(view.tabId) : undefined;
  const zoom=tab ? notificationZoomFor(tab,connection.notificationZoom.value,connection.client.connectionId) : null;
  const visible=tab && !tab.nativeView && view.screen==='base' && !document.hidden;
  const app=visible && tab.nativeApp?.perspective==='app';
  const panes=visible && !app ? [...session.panes.values()].filter(p=>p.tabId===tab.id && (!p.virtual || !tab.nativeApp) && (!zoom || p.id===zoom)).map(p=>p.id) : [];
  if(visible && tab.nativeApp)panes.push(tab.nativeApp.paneId);
  if(visible)for(const binding of tab.views ?? [])if(binding.paneId===tab.nativeApp?.paneId || (!app && panes.includes(binding.paneId)))panes.push(binding.paneId);
  displayController.setPanes(panes);
};
watch(()=>[view.tabId,view.screen,view.connectionState,machines.selectedId,connection.notificationZoom.value,
  [...session.tabs.values()].map(t=>[t.id,t.zoomedPaneId,t.nativeView,t.nativeApp,t.views]),[...session.panes.values()].map(p=>[p.id,p.tabId,p.virtual])],syncDisplayPanes,{deep:true,immediate:true});
document.addEventListener('visibilitychange',syncDisplayPanes);

const terminalPerspective=()=>view.graphVisible || (view.tabId ? session.tabs.get(view.tabId)?.nativeApp?.perspective !== 'app' : true);
const syncAppDemand=()=>{
 const dialog=view.dialogContext;
 const closeTarget=dialog?.kind==='confirmClose'?dialog.targets[0]:undefined;
 const closeTab=closeTarget?.type==='tab'?session.tabs.get(closeTarget.id):closeTarget?.type==='pane'?session.tabs.get(session.panes.get(closeTarget.id)?.tabId ?? ''):undefined;
 const workspace=dialog?.kind==='newTab'||dialog?.kind==='addPjApp'||dialog?.kind==='projectFolder'?dialog.workspaceId:closeTab?.workspaceId ?? view.workspaceId;
 const tab=view.tabId ? session.tabs.get(view.tabId) : undefined;
 const hasApp=!!tab && [...session.panes.values()].some(p=>p.tabId===tab.id && p.virtual);
 const needed=dialog?.kind==='newTab'||dialog?.kind==='addPjApp'||dialog?.kind==='projectFolder'||dialog?.kind==='addView'||dialog?.kind==='confirmClose' && !!closeTab && (!!closeTab.nativeApp || !!closeTab.views?.length)||!!tab?.nativeApp||!!tab?.views?.length||hasApp;
 connection.apps.view(workspace,needed && machines.selectedId===LOCAL_MACHINE_ID && view.connectionState==='open' && !document.hidden);
 displayController.sync();
};
watch(()=>[view.dialogContext,view.workspaceId,view.tabId,view.connectionState,machines.selectedId,
 [...session.tabs.values()].map(t=>[t.id,t.nativeApp,t.views])],syncAppDemand,{deep:true,immediate:true});
document.addEventListener('visibilitychange',syncAppDemand);

// クリップボードの画像の貼り付け（20260927-clipboard-image-paste。herdr の remote_image_paste）。入力は関所を通し、送っている間のキーを溜める。
// `registry` は下で作る（呼ばれるのは pane を acquire した後）。
const imagePaster = new NativeImageInput(connection.client, () => registry, inputGate, pane => connection.painted(pane),
  pane => machines.selectedId === LOCAL_MACHINE_ID && view.connectionState === 'open' && terminalPerspective() && !view.modalOpen && view.focusedPaneId === pane);
connection.onNotice(code => {
  const message = droppedFileMessage(code) ?? ({ clipboard_image_limit:'画像は16 MiBまで貼り付けられます。',clipboard_image_invalid:'画像の形式を確認してください。',clipboard_image_busy:'別の画像を貼り付けています。',clipboard_image_failed:'画像の保存を確認できませんでした。',input_discarded:'入力先が変わったため未送信の入力を破棄しました。' } as Record<string,string>)[code];
  if (message) view.toast(message);
});
document.addEventListener(nativeClipboardStart, event => imagePaster.nativePaste(event));
const keyboardInputBox:{current?:NativeKeyboardInput}={};
document.addEventListener('focusout', event => { if ((event.target as HTMLElement | null)?.classList.contains('xterm-helper-textarea')) { imagePaster.resetForMachineSwitch();keyboardInputBox.current?.reset(); } });

// 端末のファイルのリンクとドロップ。ブラウザ版はローカルのファイルに触れないので、サーバ越しに開く・受け取る・送る（`term/FileTransfer.ts`）。
// `machines` は下で作る（呼ばれるのはクリック・ドロップのとき）。
const fileTransfer: NativeFileInput = new NativeFileInput(connection.client, (): TerminalRegistry => registry, inputGate, pane => connection.painted(pane),
  pane => machines.selectedId === LOCAL_MACHINE_ID && view.connectionState === 'open' && terminalPerspective() && !view.modalOpen && view.focusedPaneId === pane,
  () => settings.fileLocality, () => viewSync.refresh(), message => view.toast(message));
connection.onViewSettled(() => fileTransfer.viewSettled());
watch(() => [view.focusedPaneId, view.workspaceId, view.tabId, view.modalOpen, view.connectionState, machines.selectedId], () => {
  imagePaster.resetForMachineSwitch();fileTransfer.resetForMachineSwitch();keyboardInputBox.current?.reset();
}, { flush:'sync' });

const registry: TerminalRegistry = new TerminalRegistry({
  componentInput: (paneId, data) => conn.sendInput(paneId, data),
  capacity: terminalCapacity,
  conn: inputGate,
  renderers,
  keys,
  createMouseBridge: (term, paneId) =>
    new MouseBridge({
      term,
      paneId,
      ui: actionDispatcherBox.current!,
      getRightClickTarget: () => session.panes.get(paneId)?.rightClick ?? "herdr",
      files: {
        resolve: (id, paths) => fileTransfer.resolve(id, paths),
        open: (file) => fileTransfer.open(file),
        openUri: (id, uri) => fileTransfer.openUri(id, uri),
      },
    }),
  hasSizeAuthority: (paneId) => {
    // 窓に直結している pane は、直結の所有者もその pane の大きさの権限者（フォーカスの報告を送ってよい。20261008-graph-first の B5）。
    if (graphTerminalBox.current?.ownsAttachment(paneId)) return true;
    const pane = session.panes.get(paneId);
    return pane ? session.hasSizeAuthority(pane.tabId) : false;
  },
  terminalOptions,
  getInitialSize: (paneId) => {
    const pane = session.panes.get(paneId);
    return pane && pane.cols !== null && pane.cols > 0 && pane.rows !== null && pane.rows > 0 ? { cols: pane.cols, rows: pane.rows } : undefined;
  },
  getScrollbackLines,
  // 作る端末は、いま使っているテーマの配色（20260921-theme-settings）。開いている端末は ThemeController が入れ替える。
  getTheme: () => toXtermTheme(TERMINAL_PALETTES[settings.effectiveTheme]),
  onImagePaste: (paneId, blob) => imagePaster.pasteBlob(paneId, blob),
  onTerminalData: (pane, data, pointer, paste) => pointer || data === '\x1b[I' || data === '\x1b[O' ? false : keyboardInputBox.current?.text(pane,data,paste) ?? false,
  onTerminalMouse: (pane,term,bridge,event) => keyboardInputBox.current?.mouse(pane,term,bridge,event),
  onHidden: pane => connection.hideTerminal(pane),
  createImageAddon: () => null,
});
registryBox.current = registry;
keyboardInputBox.current = new NativeKeyboardInput(connection.client, () => registry, pane => connection.painted(pane),
  pane => view.connectionState === 'open' && terminalPerspective() && !document.hidden && !view.modalOpen && view.focusedPaneId === pane && machines.selectedId === LOCAL_MACHINE_ID && (!view.graphVisible || graphTerminalBox.current?.ownsAttachment(pane) === true));
keys.setTerminalPassHandler((event,term,pane) => keyboardInputBox.current?.key(event,term,pane) ?? null);
keys.setTerminalActionGuard((paneId, term) => {
  const epoch = connection.client.appGeneration, connectionId = connection.client.connectionId;
  const machine = machines.selectedId, revision = movementSelectionRevision;
  return () => !!connectionId && connection.client.appGeneration === epoch && connection.client.connectionId === connectionId &&
    machines.selectedId === machine && movementSelectionRevision === revision && view.connectionState === 'open' && view.focusedPaneId === paneId &&
    session.panes.has(paneId) && registry.get(paneId)?.term === term;
});
connection.bindRegistry(registry, limit => effectiveScrollback(settings.scrollback, kind, limit));

/**
 * 端末の要素の置き場所（基本画面の `TerminalPane` か、グラフの上の窓か。20261008-graph-first の X4）と、窓の進行。
 * 窓は、基本画面に載っていない pane（別の tab）でも、`terminalHost` 越しに購読する（`ViewSync` は基本画面に出ている pane だけ購読する）。
 */
const terminalHost = new TerminalHost({ registry, conn: inputGate, getScrollbackLines });
const graphTerminals = useGraphTerminalsStore(pinia);
const graphTerminal = new GraphTerminalController({
  conn: inputGate,
  host: terminalHost,
  registry,
  store: graphTerminals,
  session,
  view,
  native: {
    update: (panes, active) => view.graphVisible && machines.selectedId === LOCAL_MACHINE_ID
      ? connection.port.setGraphView(true, panes, active)
      : connection.port.setGraphView(false, [], null),
    paint: (pane, current) => connection.port.paintGraphPane(pane, current),
    resize: (pane, run, size, current) => connection.port.resizeGraphPane(pane, run, size, current),
    visible: () => view.graphVisible && graphDocumentVisible.value && view.connectionState === 'open' && machines.selectedId === LOCAL_MACHINE_ID,
  },
});
graphTerminalBox.current = graphTerminal;
watch(() => [view.workspaceId, view.tabId, view.sidebarCollapsed, view.graphVisible, view.dashboardVisible, view.connectionState, machines.selectedId,
  [...session.panes.values()].map(p => [p.id,p.tabId,p.status]), graphTerminals.windows.map(w => [w.paneId,w.status])], () => {
  const local=machines.selectedId===LOCAL_MACHINE_ID && view.connectionState==='open';
  const broad=local && (!view.sidebarCollapsed || view.graphVisible || view.dashboardVisible);
  const allPanes=local ? [...session.panes.values()].map(p=>p.id) : [];
  const visible=local ? [...session.panes.values()].filter(p=>p.tabId===view.tabId).map(p=>p.id) : [];
  const panes=local && broad ? (allPanes.length<=64 ? allPanes : [...visible,...[...session.panes.values()].filter(p=>p.tabId!==view.tabId).map(p=>p.id)]) : visible;
  if(local) for(const window of graphTerminals.windows)if(!panes.includes(window.paneId))panes.push(window.paneId);
  connection.setAgentDisplayDemand(panes);
  for(let i=0;i<3;i++)connection.setConversationDemand(`graph-terminal-${i}`,local&&view.graphVisible?graphTerminals.windows[i]?.paneId ?? null:null);
}, {deep:true,immediate:true});


/**
 * テーマ（20260921-theme-settings の design D5）。**ここで当てる**——`app.mount` より前、接続より前。`public/theme-boot.js` が控えから
 * 先に当てた値も、ここで設定から当て直す。サーバへの `client.theme` は接続が無ければ捨て、新しい接続ごとに送り直す（下の `onOpened`）。
 */
const themeController = new ThemeController({
  settings,
  root: document.documentElement,
  media:
    typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-color-scheme: dark)")
      : null,
  setTerminalTheme: (palette) => { registry.setTheme(toXtermTheme(palette)); connection.setTerminalPalette(palette); },
  sendTheme: (name) => connection.sendTheme(name),
  storage: (() => {
    try {
      return window.localStorage; // 取得そのものが投げる環境がある（サンドボックスの iframe 等）
    } catch {
      return null;
    }
  })(),
});
themeController.start();

/**
 * 全画面のとき、ブラウザ予約キーの一部を Keyboard Lock で受け取れるようにする
 * （20260922-keybinding-usability。design「US4」）。`navigator.keyboard` の無い環境
 * （Firefox・Safari 等）では feature-detect で null にし、無害に何もしない（AC14）。
 */
const keyboardLockController = new KeyboardLockController({
  settings,
  doc: document,
  keyboard:
    (
      navigator as Navigator & {
        keyboard?: { lock(codes?: string[]): Promise<void>; unlock(): void };
      }
    ).keyboard ?? null,
});
keyboardLockController.start();

const viewSync = new ViewSync({ conn, registry, getScrollbackLines });
connection.onFirstPaint(() => viewSync.refresh());
watch(() => [view.focusedPaneId,view.tabId,view.tabId ? session.tabs.get(view.tabId)?.nativeApp?.perspective : null], () => viewSync.refresh(), { flush: 'post' });
// 新しい接続の `client.hello` が通るたび（初回・自動の再接続・503 等からの再試行・再ログイン・「再接続」ボタン）に、表示と
// 購読を張り直す（D107）。サーバは接続ごとに新しい clientId を振り、前の接続の購読・表示・fit を引き継がない。
connection.onOpened(() => viewSync.onConnectionOpened());
// 利用状況の配信（20261010-agent-usage PR3・PR4）。ダッシュボードか pane の利用状況の窓が見えていて、タブが前面で、接続が開いている間だけ、サーバへ頼む（見ている、の数え方は 1 つ）。
const usageStore=useUsageStore(pinia);
const nativeUsage=new NativeUsage({client:connection.client,resolve:pane=>connection.conversationTarget(pane),
  demand:(key,pane)=>connection.setConversationDemand(key,pane),replace:(pane,value,reading)=>usageStore.replaceNativePane(pane,value,reading),fail:pane=>usageStore.failNativePane(pane),
  readAccounts:current=>connection.client.readUsageAccounts(current),replaceAccounts:snapshot=>usageStore.replaceNativeAccounts(snapshot),failAccounts:()=>usageStore.failNativeAccounts()});
connection.onReportedSessionChanged(pane=>nativeUsage.invalidate(pane));
const syncNativeUsage=()=>{
  const active=document.visibilityState==='visible' && view.connectionState==='open' && machines.selectedId===LOCAL_MACHINE_ID;
  const sidebar=!view.mobileViewport&&!view.sidebarCollapsed&&!view.sectionsCollapsed.agents;
  const statusline=view.screen==='base' && loadStatuslineSettings(settings.statuslineSettings).enabled;
  const info=view.paneInfoPaneId ?? (view.dialogContext?.kind==='paneInfo'?view.dialogContext.paneId:null);
  const ids=[...session.panes.values()].filter(p=>!p.virtual&&((view.dashboardVisible||sidebar)&&!!p.agent || statusline&&p.tabId===view.tabId&&!!p.agent || p.id===info)).map(p=>p.id);
  const statuslineAccounts=statusline&&[...session.panes.values()].some(p=>!p.virtual&&p.tabId===view.tabId&&!!p.agent);
  nativeUsage.setDemand(ids,active,view.dashboardVisible||!!info||statuslineAccounts);
  if(!active && machines.selectedId!==LOCAL_MACHINE_ID){usageStore.clear();usageStore.markUnsupported();}
};
connection.onOpened(syncNativeUsage);
connection.onClosed(()=>{nativeUsage.close();usageStore.clear();});
watch(()=>[view.dashboardVisible,view.paneInfoPaneId,view.dialogContext,view.mobileViewport,view.sidebarCollapsed,view.sectionsCollapsed.agents,view.screen,view.tabId,view.connectionState,machines.selectedId,settings.statuslineSettings.enabled,[...session.panes.values()].map(p=>[p.id,p.tabId,p.agent?.instanceId])],syncNativeUsage,{deep:true,immediate:true});
document.addEventListener('visibilitychange',syncNativeUsage);
// Active child snapshots share the parent report watch and are read serially while visible.
const nativeSubagents = new NativeSubagents({ client: connection.client, resolve: pane => connection.subagentTarget(pane),
  demand: (key,pane) => connection.setConversationDemand(key,pane), replace: (pane,instance,value) => connection.replaceSubagents(pane,instance,value) });
connection.onReportedSessionChanged(pane => nativeSubagents.invalidate(pane));
const syncNativeSubagents = () => {
  const active = document.visibilityState === 'visible' && view.connectionState === 'open' && machines.selectedId === LOCAL_MACHINE_ID;
  const dialog = view.dialogContext?.kind === 'subagents' ? view.dialogContext.paneId : null;
  const info = view.paneInfoPaneId ?? (view.dialogContext?.kind === 'paneInfo' ? view.dialogContext.paneId : null);
  const sidebar = !view.mobileViewport && !view.sidebarCollapsed && !view.sectionsCollapsed.agents;
  const broad = sidebar || view.dashboardVisible || view.graphVisible;
  const ids = [dialog, info, childConversation.target?.paneId, ...(broad ? [...session.panes.values()].filter(p => !p.virtual && ['claude','codex','copilot','agy','muse','grok','cursor'].includes(p.agent?.kind ?? '')).map(p => p.id) : [])].filter((id): id is string => !!id);
  nativeSubagents.setDemand(ids, active);
};
connection.onOpened(syncNativeSubagents);
connection.onClosed(() => nativeSubagents.close());
watch(() => [view.dashboardVisible,view.graphVisible,view.paneInfoPaneId,view.dialogContext,view.mobileViewport,view.sidebarCollapsed,view.sectionsCollapsed.agents,view.connectionState,machines.selectedId,childConversation.target?.paneId,[...session.panes.values()].map(p=>[p.id,p.agent?.instanceId,p.agent?.kind])],syncNativeSubagents,{deep:true,immediate:true});
document.addEventListener('visibilitychange',syncNativeSubagents);
// 窓が出ていれば、購読と直結をし直す（サーバは接続ごとに新しい clientId を振り、前の接続の直結を外す。20261008-graph-first の X4・X7）。`viewSync` の後（端末を「未購読」に戻してから）。
connection.onClosed(() => graphTerminal.onDisconnected());
// サーバは接続ごとに新しい clientId を振り、前の接続のテーマを持たない（色の問い合わせの答えに使う。20260921-theme-settings の design D6）。
// 起動の直後の `start()` は接続より前で送れないので、接続の直後に今のテーマを届ける経路はここだけ（接続中の変化は `apply` が送る）。
connection.onOpened(() => themeController.resend());
// 質問を出せる画面として名乗り、待っている質問を受け取る（接続ごと。再読み込み・再接続・マシンの切り替えの出し直し）。
connection.onOpened(() => {if(machines.selectedId===LOCAL_MACHINE_ID) askController.onOpened();});
connection.onOpened(() => {if(machines.selectedId===LOCAL_MACHINE_ID) displayController.onOpened();});
connection.onOpened(() => {if(machines.selectedId===LOCAL_MACHINE_ID) extensionController.onOpened();});
connection.onClosed(() => askController.onClosed());
connection.onClosed(() => displayController.onClosed());
connection.onClosed(() => extensionController.onClosed());
// この接続から見たサーバ（同じマシンか・ファイルを開く手段があるか）は接続ごとに聞き直す（マシンを切り替えた後の接続も同じ）。
connection.onOpened(() => {if(machines.selectedId===LOCAL_MACHINE_ID) fileTransfer.onOpened();});
// 名前付き session の数（サイドバーの session の入口。20260926-named-session-ui）。`actionDispatcher` は下で作るので、呼ぶ時点で読む。
connection.onOpened(() => {if(machines.selectedId===LOCAL_MACHINE_ID) void actionDispatcherBox.current?.refreshServerSessions();});
// 保存した SSH のマシン（20260927-multi-host-machines）: 切り替えの直後の `workspace.focus`、ローカルを向いているときのマシンの一覧。
connection.onOpened(() => machineSwitcherBox.current?.onOpened());
// 独自コマンドの一覧（20260927-custom-command-keys。サーバ全体の設定）。接続ごとに取り直す（切れている間の読み直しを取りこぼさない）。
connection.onOpened(() => {if(machines.selectedId===LOCAL_MACHINE_ID) void actionDispatcherBox.current?.refreshCommands();});
// 閉じてから次の hello が通るまでは、`client.view`・`pane.subscribe` を送らない（D107）。
connection.onClosed(() => viewSync.onConnectionClosed());
// 通知（20260920-agent-notifications）。`registry`（表示中の pane を引く）より後、
// `ActionDispatcher`（`prefix+o` の行き先に使う）より前にしか置けない。
let noticeMove = 0, noticeUserInput = 0, noticeModalGeneration = 0;
for (const name of ['pointerdown', 'keydown'] as const) window.addEventListener(name, event => { if (event.isTrusted) noticeUserInput++; }, { capture: true });
watch([() => view.openDialog, () => view.graphDialogOpen, () => view.askOpen, () => view.extensionApprovalOpen], () => { noticeModalGeneration++; }, { flush: 'sync' });
watch([() => view.workspaceId, () => view.tabId, () => view.focusedPaneId,
  () => { const zoom = connection.notificationZoom.value; return zoom ? session.tabs.get(zoom.tab)?.zoomedPaneId : null; }], () => {
  const zoom = connection.notificationZoom.value;
  if (!zoom) return;
  if (zoom.connection !== connection.client.connectionId || view.workspaceId !== zoom.workspace || view.tabId !== zoom.tab ||
      !notificationZoomRetainsFocus(zoom, view.focusedPaneId, view.modalOpen) ||
      (session.tabs.get(zoom.tab)?.zoomedPaneId ?? null) !== zoom.shared || session.panes.get(zoom.pane)?.tabId !== zoom.tab) {
    connection.notificationZoom.value = null;
  }
}, { flush: 'sync' });
// closeDialog clears the modal before synchronously restoring its remembered focus.
watch(() => view.modalOpen, () => {
  const zoom = connection.notificationZoom.value;
  if (zoom && !notificationZoomRetainsFocus(zoom, view.focusedPaneId, view.modalOpen)) connection.notificationZoom.value = null;
}, { flush: 'post' });
const notifications = new NotificationController({
  client: connection.client,
  openTarget: async (notice, routeCurrent, fromDesktop) => {
    const move = ++noticeMove, machine = machines.selectedId;
    const connCurrent = machine === LOCAL_MACHINE_ID ? connection.client.localManagementConnection() : connection.client.summaryConnection();
    const selected = { workspace: view.workspaceId, tab: view.tabId, pane: view.focusedPaneId, screen: view.screen };
    const selection = movementSelectionRevision, modal = noticeModalGeneration, input = noticeUserInput;
    const previousZoom = connection.notificationZoom.value;
    const modalFocus = {
      dialog: view.openDialog !== null ? { pane: view.preDialogFocusPaneId } : null,
      graph: view.graphDialogOpen ? { pane: view.preGraphFocusPaneId } : null,
      ask: view.askOpen ? { pane: view.preAskFocusPaneId } : null,
      extension: view.extensionApprovalOpen ? { pane: view.preExtensionApprovalFocusPaneId } : null,
    };
    const visible = document.visibilityState;
    const targetPane = session.panes.get(notice.pane_id), targetTab = targetPane && session.tabs.get(targetPane.tabId);
    if (!targetPane || !targetTab || targetTab.workspaceId !== notice.workspace_id) return false;
    const targetTabId = targetTab.id;
    let transition = false, committed: {selection:number; modal:number; workspace:string|null; tab:string|null; pane:string|null; screen:typeof view.screen} | null = null;
    const topology = () => session.panes.get(notice.pane_id)?.tabId === targetTabId && session.tabs.get(targetTabId)?.workspaceId === notice.workspace_id &&
      connection.client.state?.snapshot.workspaces.some(w => w.id === notice.workspace_id && w.tabs.some(t => t.id === targetTabId && t.panes.some(p => p.id === notice.pane_id && p.content.kind === 'terminal'))) === true;
    const common = () => move === noticeMove && connCurrent() && routeCurrent() && machines.selectedId === machine &&
      document.visibilityState === visible && noticeUserInput === input && topology();
    const before = () => movementSelectionRevision === selection && noticeModalGeneration === modal && view.workspaceId === selected.workspace &&
      view.tabId === selected.tab && view.focusedPaneId === selected.pane && view.screen === selected.screen;
    const after = () => !!committed && movementSelectionRevision === committed.selection && noticeModalGeneration === committed.modal &&
      view.workspaceId === committed.workspace && view.tabId === committed.tab && view.focusedPaneId === committed.pane && view.screen === committed.screen;
    const current = () => common() && (transition || (committed ? after() : before()));
    return openNativeNotification(connection.client, notice, {
      current,
      render: (snapshot, valid) => connection.paintTerminal(snapshot, valid),
      commit: () => {
        if (!current()) return false;
        transition = true;
        try {
          view.setView(notice.workspace_id, targetTabId);
          if (view.modalOpen) {
            if (view.openDialog !== null) view.retargetPreDialogFocus(notice.pane_id);
            if (view.graphDialogOpen) view.retargetPreGraphFocus(notice.pane_id);
            if (view.askOpen) view.retargetPreAskFocus(notice.pane_id);
            if (view.extensionApprovalOpen) view.retargetPreExtensionApprovalFocus(notice.pane_id);
          } else {
            view.focusPane(notice.pane_id);
            if (view.screen !== 'base') view.setScreen('base');
          }
          const sharedZoom = session.tabs.get(targetTabId)?.zoomedPaneId ?? null;
          connection.notificationZoom.value = sharedZoom && sharedZoom !== notice.pane_id && connection.client.connectionId ?
            {connection:connection.client.connectionId, workspace:notice.workspace_id, tab:targetTabId, pane:notice.pane_id, originalPane:selected.pane, shared:sharedZoom} : null;
          committed = {selection: movementSelectionRevision, modal: noticeModalGeneration, workspace:view.workspaceId, tab:view.tabId, pane:view.focusedPaneId, screen:view.screen};
        } finally { transition = false; }
        return current() && view.workspaceId === notice.workspace_id && view.tabId === targetTabId;
      },
      committed: current,
      painted: () => connection.client.canResize(notice.pane_id, notice.run_id) && connection.painted(notice.pane_id)?.header.run_id === notice.run_id,
      finish: () => { if (!current()) return; if (fromDesktop) window.focus(); if (!view.modalOpen && view.focusedPaneId === notice.pane_id) registry.focus(notice.pane_id); },
      rollbackAllowed: () => move === noticeMove && connCurrent() && machines.selectedId === machine && noticeUserInput === input && after(),
      rollback: () => {
        transition = true;
        try {
          if (selected.workspace && selected.tab) view.setView(selected.workspace, selected.tab);
          view.focusPane(selected.pane); view.setScreen(selected.screen);
          // rollbackAllowed verified that the captured modal generation still owns the view.
          if (modalFocus.dialog) view.retargetPreDialogFocus(modalFocus.dialog.pane);
          if (modalFocus.graph) view.retargetPreGraphFocus(modalFocus.graph.pane);
          if (modalFocus.ask) view.retargetPreAskFocus(modalFocus.ask.pane);
          if (modalFocus.extension) view.retargetPreExtensionApprovalFocus(modalFocus.extension.pane);
          connection.notificationZoom.value = previousZoom;
        }
        finally { transition = false; }
      },
    });
  },
  pinia, desktop: new DesktopNotifier(), sound: new ToneSound(),
  isPaneVisible: (paneId) => registry.isVisible(paneId),
});
connection.onNotificationPacket(packet => notifications.onPacket(packet));
connection.onPaneStatus((pane, status) => notifications.paneStatus(pane, status));
connection.onConversationSourceChanged(id => notifications.sourceChanged(id));
connection.onOpened(() => { notifications.onOpened(machines.selectedId !== LOCAL_MACHINE_ID); });
connection.onClosed(() => { connection.notificationZoom.value = null; notifications.onClosed(); });
// 利用者がトーストを消したのを拾う唯一の観測点（`sticky` は自動消去に掛からない）。
watch(
  () => view.toasts.map((t) => t.id),
  () => notifications.syncToasts(),
);
// 案内は「見ていないタブに出して消費される」のを避けるため、フォーカスが戻ってから出す。
window.addEventListener("focus", () => notifications.showHintIfDue());

// 自動再生の解除（AC13）。**制限はページの読み込みごとに掛かり直す**ので、設定を「入」にした操作だけでは
// 読み込み直した後に鳴らない。**最初の操作で解除しておく**（`capture` で受けるのは、端末や
// ダイアログが握って止めても届かせるため。`passive` で既定の動作には触らない）。
//
// **`pointerup` を外さない**——HTML 仕様が「操作」と数えるのは `pointerdown` では
// `pointerType === "mouse"` のときだけで、**タッチとペンは `pointerup` でしか活性化しない**。
// `pointerdown` だけにすると、携帯の最初のタップで `AudioContext` を `suspended` のまま作ってしまい、
// **結線を足す前より悪くなる**（タップ 1 回 → 放置 → 最初の知らせ、が鳴らなくなる。タスク点検 T24 の指摘）。
// モバイルは OS 通知を出せない（research F79）ので、音が唯一の経路になる。
for (const type of ["pointerdown", "pointerup", "keydown"] as const) {
  window.addEventListener(type, () => notifications.noteUserGesture(), {
    capture: true,
    passive: true,
  });
}

notificationsBox.current = notifications;
// 履歴の 7 日の期限は、ページを開いたままでも落とす（掃除の契機は出来事の変化だけでは足りない）。
setInterval(() => useNotificationsStore(pinia).pruneExpiredHistory(), 30_000);

const viewerTabs = useViewerTabsStore(pinia);

const actionDispatcher = new ActionDispatcher({
  conn,
  pinia,
  registry,
  keys,
  input: inputGate,
  notifications,
  imagePaste: imagePaster,
  extensionReload: () => void extensionController.reload(true),
});
actionDispatcherBox.current = actionDispatcher;

/** サイドバーの workspace の選択と同じ（同じマシンのとき。`Sidebar.vue` の `focusWorkspace`）。 */
function focusWorkspaceHere(workspaceId: string): void {
  const ws = session.workspaces.get(workspaceId);
  if (!ws) return;
  view.selectWorkspace(workspaceId);
  void conn.request("workspace.focus", { workspaceId }).catch(() => undefined);
}

const route = new NativeMachineSwitch(new MachineClient(),LOCAL_MACHINE_ID,
  () => { void connection.client.start().catch(error=>connection.client.report(error)); },
  () => { void machineSwitcherBox.current?.switchTo(LOCAL_MACHINE_ID,undefined,{force:true}); },
  message => view.toast(message));
routeBox.current=route;
const previewPort=createNativePreviewPort(connection.client,ref(0),(viewId,targetCurrent)=>{
  const local=machines.selectedId===LOCAL_MACHINE_ID;
  const helper=local?connection.client:rootMachineMonitor,helperId=helper?.connectionId;
  if(!helper||!helperId||helper.phase!=='ready')return;
  const remote=local?undefined:route.capturePreviewRemote();
  if(!local&&!remote)return;
  const current=()=>!rootEnding && targetCurrent() && helper.connectionId===helperId && helper.phase==='ready' &&
    (local?machines.selectedId===LOCAL_MACHINE_ID:rootMachineMonitor===helper&&!!remote?.current());
  if(!current())return;
  return {connection:helper.previewConnection(helper.filesGeneration),current,
    ...(remote?{remote:{machine_id:remote.machine_id,scope_id:remote.scope_id,connection_id:remote.connection_id,view_id:viewId}}:{})};
});
const desktopPort=createNativeDesktopPort({selected:()=>machines.selectedId,remote:()=>route.captureDesktopRemote(),root:()=>{
  const monitor=rootMachineMonitor,id=monitor?.connectionId,target=connection.client.connectionId,auth=rootAuthGeneration;
  if(!monitor||!id||!target||monitor.phase!=='ready'||rootEnding)return;
  return {client:monitor,current:()=>!rootEnding&&auth===rootAuthGeneration&&rootMachineMonitor===monitor&&monitor.phase==='ready'&&monitor.connectionId===id&&connection.client.connectionId===target};
}});
const cdpPort=createNativeCdpPort({selected:()=>machines.selectedId,remote:()=>route.captureCdpRemote(),root:()=>{
  const monitor=rootMachineMonitor,id=monitor?.connectionId,target=connection.client.connectionId,auth=rootAuthGeneration;
  if(!monitor||!id||!target||monitor.phase!=='ready'||rootEnding)return;
  return {current:()=>!rootEnding&&auth===rootAuthGeneration&&rootMachineMonitor===monitor&&monitor.phase==='ready'&&monitor.connectionId===id&&connection.client.connectionId===target};
}});
cdpPortBox.current=cdpPort;
connection.onOpened(()=>cdpPort.refresh(true));connection.onClosed(()=>cdpPort.refresh(true));
desktopPortBox.current=desktopPort;
connection.onOpened(()=>{desktopPort.refresh(true);if(machines.selectedId===LOCAL_MACHINE_ID)void desktopPort.getSettings().catch(()=>{});});
connection.onClosed(()=>desktopPort.refresh(true));
previewPortBox.current=previewPort;
connection.onOpened(()=>previewPort.refresh(true));
connection.onClosed(()=>previewPort.refresh(true));
connection.observeWorkspace(()=>previewPort.refresh());
connection.onPaneStatus(()=>previewPort.refresh());
const approvals=new WeakMap<object,WorkspaceProtection>();
const origins=new WeakMap<object,{id:string;auth:number}>();
const machineSwitcher = new MachineSwitcher({
  selectedId:()=>machines.selectedId,
  readyHere:id=>route.ready(id) && connection.client.phase==='ready',
  isSelectable:id=>id===LOCAL_MACHINE_ID ? !!rootMachineMonitor && rootMachineMonitor.phase==='ready' : machines.isSelectable(id),
  prepare:async(id,signal,current)=>{
    const origin=machines.selectedId,auth=rootAuthGeneration;
    const target=await route.prepare(id,signal,current);
    origins.set(target,{id:origin,auth});return target;
  },
  valid:(id,target)=>{
    const origin=origins.get(target),approved=approvals.get(target);
    return !rootEnding && !!origin && (origin.id===machines.selectedId||id===machines.selectedId) && origin.auth===rootAuthGeneration && route.valid(id,target)
      && (!approved || coversProtection(approved,connection.workspaceProtection()));
  },
  approve:async(_id,target,current)=>{
    const protection=connection.workspaceProtection();
    if(!protection.canSwitch){view.toast('実行中の操作を確認してから切り替えてください。');return false;}
    if((protection.draft||protection.operations.length||useWorkspaceToolsStore(pinia).hasDrafts()) &&
       !window.confirm('未保存の入力や処理中の操作を保持したまま接続先を切り替えますか？'))return false;
    if(!current())return false;approvals.set(target,protection);return true;
  },
  report:()=>view.toast('接続先を確認できません。更新してからやり直してください。'),
  selectMachine:id=>machines.select(id),setViewScope:id=>view.setMachineScope(id),
  setSeenScope:id=>{seen.setScope(id);useNotificationsStore(pinia).setHistoryScope(id);},
  rememberView:(workspaceId,tabId)=>view.rememberView(workspaceId,tabId),forgetStoredView:()=>view.forgetStoredView(),focusWorkspaceHere,
  resetNotifications:()=>notifications.resetForMachineSwitch(),resetBaseline:()=>storeAdapter.resetBaseline(),clearSession:()=>session.clear(),
  resetView:()=>{
    view.resetForMachineSwitch();keys.setMode('terminal');imagePaster.resetForMachineSwitch();askController.resetForMachineSwitch();
    fileTransfer.resetForMachineSwitch();extensionController.resetForMachineSwitch();graphTerminal.resetForMachineSwitch();
    connection.apps.close();displayController.resetForMachineSwitch();delete terminalOptions.windowsPty;
  },
  retire:()=>{cdpPort.refresh(true);desktopPort.refresh(true);previewPort.refresh(true);const token=connection.retireMachineTarget();connection.port.retireRealm();return token;},
  nextTick:()=>nextTick(),disposeTerminals:()=>registry.disposeAll(),
  install:(token,target)=>{
    connection.client.installTarget(token,target.kind==='local'?{kind:'local'}:{kind:'machine',transport:target.transport});
    route.installed(target);
    connection.activateWorkspaceRealm(target.kind==='local'?{kind:'local'}:{kind:'machine',scopeId:target.scope.scope_id});
  },
  start:()=>{void connection.client.start().catch(error=>connection.client.report(error));},
  focusOnReady:(target,current)=>{
    const doc=connection.client.state, workspace=doc?.snapshot.workspaces.find(w=>w.id===target.workspaceId);
    const tab=workspace?.tabs.find(t=>t.id===(target.tabId??workspace.active_tab_id));
    const pane=tab?.panes.find(p=>p.id===(target.paneId??tab.focused_pane_id));
    if(!workspace||!tab||!pane||!current())return;
    focusSelectedTarget(current,()=>{view.setView(workspace.id,tab.id);view.focusPane(pane.id);},
      ()=>connection.client.edit({op:'focus_pane',pane_id:pane.id}),
      ()=>connection.client.refreshState(current),error=>connection.client.report(error));
  },
});
machineSwitcherBox.current = machineSwitcher;
watch(mobileViewport, mobile=>{
  view.setMobileViewport(mobile);
  if(mobile && !assistantPinnedMachine && machines.selectedId!==LOCAL_MACHINE_ID)void machineSwitcher.switchTo(LOCAL_MACHINE_ID,undefined,{force:true});
},{immediate:true});
// デスクトップのグラフの画面が出ている間は、グラフの面の外にフォーカスがあるときの prefix の 2 打目を、グラフの画面で意味のあるものだけに絞る（見えない基本画面を変えない。D52）。
keys.setDomKeyFilter((decision) => assistantView === "reply"
  ? decision.kind !== "action" || (["copy", "exitMode", "pasteImage"].includes(decision.action.type) || decision.action.type === "enterMode" && decision.action.mode === "copy")
  : view.screen === "base" || isAllowedOnNonBaseScreen(decision));
// グラフの上の端末の窓にフォーカスがある間（端末の道）は、見えない基本画面の構成を変える操作と、選んでいる pane を動かす操作を食う（X2）。`prefix+a` は「グラフの面へ戻る」に読み替える（X1）。
keys.setTerminalKeyFilter((paneId, decision) => {
  if (assistantView === "reply") return decision.kind !== "action" || (["copy", "exitMode", "pasteImage"].includes(decision.action.type) || decision.action.type === "enterMode" && decision.action.mode === "copy");
  if (!terminalHost.heldByWindow(paneId)) return true;
  graphTerminal.ensureSelected(paneId); // 窓で打った操作は、窓に見えている pane に効く
  if (decision.kind === "action" && decision.action.type === "openGraph") {
    graphTerminal.focusGraphSurface();
    return false;
  }
  return isAllowedInTerminalWindow(decision);
});
keys.bind({
  action: actionDispatcher,
  focus: actionDispatcher,
  mode: {
    onModeChange: (m, target) => {
      view.numberTarget = target ?? "tab";
      view.onModeChange(m);
    },
  },
  imagePaste: imagePaster,
});

// Windows のホストなら ConPTY 向けのオプションを足す（design「エージェントの argv[0]」隣接。H-cfg 相当）。
watch(
  () => session.host,
  (host) => {
    if (host?.os === "windows")
      terminalOptions.windowsPty = { backend: "conpty", buildNumber: host.windowsBuild ?? 0 };
    // マシンを切り替えて Windows でないホストになったら外す（ホストはマシンごと。20260927-multi-host-machines）。
    else if (host) delete terminalOptions.windowsPty;
  },
);

// 端末の窓の閉じる道（20261008-graph-first の W11・X10。どの道でも `graphTerminal.close`／`closeAll` を通して、**どの窓の**直結も残さない）。
// ・基本画面へ切り替わった（キー・×・［基本画面で開く］・モバイルの幅になった）: 描き直しの後（`post`）に、要素を基本画面へ戻してから、その端末にフォーカスを置く。留めた窓は、グラフの画面へ戻ったとき開き直す。
// ・グラフの画面へ戻った・開いた: 留めた窓を開き直す（選ばない・フォーカスを動かさない）。
watch(
  () => view.screen,
  (screen) => {
    if (screen !== "graph") graphTerminal.closeAll("base");
    else void graphTerminal.reopenPinned();
  },
  { flush: "post" },
);
// ・pane が閉じた（別のマシンの画面に替わって pane の一覧が空になった場合も）。グラフの画面が見えていれば、フォーカスはグラフの面へ。
watch(
  () => graphTerminals.windows.filter((w) => !session.panes.has(w.paneId)).map((w) => w.paneId),
  (gone) => {
    for (const id of gone) graphTerminal.close(id, view.screen === "graph" ? "node" : "base");
  },
  { flush: "post" },
);

// Graph windows and the base view share one native subscription owner.
watch([() => view.graphVisible, () => view.connectionState, () => machines.selectedId, () => graphDocumentVisible.value],
  ([graphOpen, , machine]) => {
    if (graphOpen && machine === LOCAL_MACHINE_ID) {
      void graphTerminal.visibilityChanged().catch(() => {});
    } else {
      if (!graphOpen) graphTerminal.closeAll("base");
      void connection.port.setGraphView(false, [], null).catch(() => {});
    }
  }, { immediate: true, flush: 'post' });

// 接続が `open` でない間は端末への入力を止める（D95。打った文字を表示もせずに捨てない。止めていることは
// `ReconnectOverlay` が示す）。
watch(
  () => view.connectionState,
  (state) => registry.setInputEnabled(state === "open"),
  { immediate: true },
);

// ダイアログの開閉と `KeyRouter` のモードを同期する（design の状態遷移図「prefix --> dialog」「dialog -->
// terminal」）。ダイアログ自身が Esc/Enter 等の全キーを処理するので、KeyRouter 側はここでは何も横取りしない
// （`KeyRouter.handle` は mode:"dialog" のとき常に consume を返すのみ）。
// 連携のグラフ画面（20260927-agent-graph）もダイアログの 1 枠とは別の状態で同じく扱う（`view.modalOpen`。research-web §1.5）。
watch(
  () => view.keysCaptured,
  (captured) => keys.setMode(captured ? "dialog" : "terminal"),
);

// 端末以外（サイドバー・tab バー等）にフォーカスがあるときの keydown（design「フォーカスの抜け道」）。
// **xterm.js の内部 textarea にフォーカスがある間は何もしない**——`attachCustomKeyEventHandler` は
// `preventDefault()` はしても `stopPropagation()` はしないため、この window レベルの listener にも
// 同じ keydown が届いてしまう（実機の Chromium で確認済み。二重処理すると例えば「端末フォーカス中に
// Ctrl+B を押す」が「prefix に入る→直後に \x02 が送られて抜ける」という壊れた動きになる）。
// ダイアログが開いている間も同様にここでは何もしない（ダイアログ自身が処理する。上の watch 参照）。
window.addEventListener("keydown", (ev) => {
  if (view.keysCaptured) return;
  if (document.activeElement?.classList.contains("xterm-helper-textarea")) return;
  const passThrough = keys.handleDomKey(ev);
  if (!passThrough) ev.preventDefault();
});

// 既読の送出（design「エラー処理 / 異常系」隣接、D56 の訂正 6）。pane ごとに「実際に表示
// されているか」×「ウィンドウにフォーカスがあるか」を見てから既読を進める
// （20260925-seen-semantics-fix。design「設計方針」）。`registry.isVisible` は Vue の
// reactive ではないため、`nextTick()` の後に読む（`TerminalRegistry.ts` の契約どおり）。
function markVisibleAgentsSeen(): void {
  void nextTick(() => {
    sweepMarkSeen(
      session.panes.values(),
      (paneId) => registry.isVisible(paneId),
      document.hasFocus(),
      seen.markSeen,
    );
  });
}
watch(
  () =>
    [...session.panes.values()].map(
      (p) => `${p.id}:${p.agent?.state ?? ""}:${p.agent?.completionSeq ?? -1}`,
    ),
  () => {
    markVisibleAgentsSeen();
    notifications.observeAgentDisplay(session.panes.values());
  },
  { deep: true },
);
window.addEventListener("focus", markVisibleAgentsSeen);
const syncWebSizeIfChangedElsewhere = (): void => {
  if (document.hidden) return;
  if (
    viewSync.hasSizeMismatch((paneId) => {
      const frame = connection.painted(paneId);
      return frame ? { cols: frame.header.cols, rows: frame.header.rows } : undefined;
    })
  ) {
    viewSync.refresh();
  }
};
window.addEventListener("focus", syncWebSizeIfChangedElsewhere);
document.addEventListener("visibilitychange", syncWebSizeIfChangedElsewhere);
window.addEventListener("pointerdown", syncWebSizeIfChangedElsewhere, { capture: true, passive: true });
window.addEventListener("keydown", syncWebSizeIfChangedElsewhere, { capture: true, passive: true });

// ブラウザのタブのタイトル（H14／AC4）：`{hostname}: {workspace}`。どちらか欠けていれば既定の製品名 "Sodashitsu"。
// 名前付き session はその名前を添える（20260926-named-session-ui の AC3。`documentTitle`）。
watch(
  () =>
    [
      session.host?.hostname,
      session.host?.sessionName,
      view.workspaceId ? session.workspaces.get(view.workspaceId)?.label : null,
      useNotificationsStore(pinia).queueLength + useNotificationsStore(pinia).historyCount,
    ] as const,
  ([hostname, sessionName, workspaceLabel, count]) => {
    document.title =
      (count > 0 ? "🔔 " : "") + documentTitle(hostname ?? undefined, sessionName, workspaceLabel);
  },
);

// ファイルを pane の外（サイドバー・tab バー等）へ落としても、ブラウザにそのファイルを開かせない（この画面から離れてしまう）。
// pane の上のドロップは `TerminalPane` が先に受けて止めている（`defaultPrevented`）。
window.addEventListener("dragover", (ev) => {
  if (ev.defaultPrevented || !isFileDrag(ev.dataTransfer)) return;
  ev.preventDefault();
  if (ev.dataTransfer) ev.dataTransfer.dropEffect = "none";
});
window.addEventListener("drop", (ev) => {
  if (!ev.defaultPrevented && isFileDrag(ev.dataTransfer)) ev.preventDefault();
});

const app = createApp(App);
app.use(pinia);
app.provide(ConnectionKey, conn);
app.provide(LocalClientFactoryKey, (onOpened: () => void) => {
  let active = false;
  return {
    start: () => {
      if (active) return;
      active = true;
      queueMicrotask(() => {
        if (active) onOpened();
      });
    },
    stop: () => {
      active = false;
    },
    request: (m: Parameters<typeof conn.request>[0], p: Parameters<typeof conn.request>[1]) =>
      conn.request(m, p),
    close: () => {
      active = false;
    },
  } as unknown as import("@sodashitsu/client-core").MachineSummaryClient;
});
app.provide(NativeCompositionKey, connection);
app.provide(NativePreviewKey,previewPort);
app.provide(NativeDesktopKey,desktopPort);
app.provide(NativeCdpKey,cdpPort);
app.provide(NativeMachinesKey, nativeMachines);
app.provide(UsageInsightsPortKey,(machineId,params,current)=>{
 if(machineId!==LOCAL_MACHINE_ID || machines.selectedId!==LOCAL_MACHINE_ID)
   return Promise.reject(new Error("machine unsupported"));
 const owner=connection.client.localManagementConnection();
 return connection.client.readUsageInsights(params,()=>owner() && machines.selectedId===LOCAL_MACHINE_ID && (current?.() ?? true));
});
app.provide(ActionDispatcherKey, actionDispatcher);
app.provide(MachineSwitcherKey, machineSwitcher);
app.provide(TerminalRegistryKey, registry);
app.provide(TerminalHostKey, terminalHost);
app.provide(GraphTerminalControllerKey, graphTerminal);
app.provide(AskControllerKey, askController);
app.provide(ExtensionControllerKey, extensionController);
app.provide(DisplayControllerKey, displayController);
app.provide(displayFocusKey, new DisplayFocus(document));
const displayHost: DisplayHost = {
  focusTerminal: (paneId) => {
    const id = workPaneForDisplay(session.panes, session.tabs, paneId);
    if (!id) return;
    const tab = session.tabs.get(session.panes.get(id)!.tabId);
    if (tab?.id !== view.tabId) return;
    const focus = () => {
      if (session.panes.get(id)?.tabId === view.tabId) {
        view.focusPane(id);
        registry.focus(id);
      }
    };
    if (tab.nativeApp && tab.nativeApp.perspective !== "terminal") {
      const expectedTabId = tab.id;
      try {
        connection.apps.submit(
          { kind: "set_perspective", tab_id: expectedTabId, perspective: "terminal" },
          () => view.tabId === expectedTabId,
          () => {
            void nextTick().then(focus);
          },
        );
      } catch {
        // Ignore busy/stale_connection during perspective switch.
      }
    } else if (tab.plugin && tab.perspective !== "terminal") {
      void conn
        .request("tab.set_perspective", { tabId: tab.id, perspective: "terminal" })
        .then(() => nextTick())
        .then(focus)
        .catch(() => undefined);
    } else focus();
  },
  focusedPaneId: () => view.focusedPaneId ?? null,
  focusSelectedTerminal: () => {
    const id = view.focusedPaneId;
    if (id) registry.focus(id);
  },
  injectPrefix: () => keys.injectPrefix(),
  prefixKey: () => {
    const k = router.prefixKeyInput();
    return { key: k.key, ctrl: k.ctrl, alt: k.alt, shift: k.shift, meta: k.meta };
  },
  relayKeymap: () => settings.keymap,
  runRelayedAction: guardRelayRun(
    () => view.keysCaptured || view.modalOpen,
    (action) => actionDispatcher.run(action),
  ),
};
app.provide(DisplayHostKey, displayHost);
actionDispatcher.setDisplayHost(displayHost);
actionDispatcher.setNativeApps(connection.apps);
actionDispatcher.setDisplayDismiss(pane=>displayController.dismiss({paneId:pane}));
// 押してもフォーカスを取らない部品・覆いを押したとき、操作中の枠から端末へフォーカスを移す（`DisplayFrame` の『枠の外を押した』より先に走る。モバイルでは働かない）。
installKeepFocusRelease(displayHost, () => useDisplayStore(pinia).sheetAvailable);
// ［操作する］は、押す直前の 500ms に箱が動いた・現れた・別の部品の下から出てきたときは、押しを受けない（外側から止める。守りのファイルは変えない）。強調して、もう一度押してもらう。
installEngageGuard({
  onBlocked: (id) => {
    const d = useDisplayStore(pinia);
    if (id) d.nudgeEngage(id, 1500);
    view.toast(
      "画面の配置が動いたので、［操作する］を受けませんでした。もう一度押してください（続くときは、その表示を［×］で閉じられます）",
    );
  },
  isMobileSheet: () => useDisplayStore(pinia).sheetAvailable,
});
app.provide(FileTransferKey, fileTransfer);
app.provide(ViewSyncKey, viewSync);
app.provide(DeviceKindKey, kind);
app.provide(KeyInputControllerKey, keys);
app.provide(NotificationControllerKey, notifications);
await loadTerminalFonts(() => registry.refreshFonts());
app.mount("#app");

conn.connect();
}
