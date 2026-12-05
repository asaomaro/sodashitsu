<script setup lang="ts">
import { computed,provide,nextTick,onBeforeUnmount,onMounted,ref,shallowReactive,shallowRef,watch } from 'vue';
import { Client, type Environment, type Phase, type PreviewConnection, type PreviewController, type PreviewViewerTarget, OperationError } from '../client';
import type { MachineCapability, MachinePacket } from '../machine-model';
import type { PendingOperation, WorkspaceProtection } from '../machine-leave';
import { fileTerminal } from '../files';
import { paneCaption, ProtocolError, type Document,type PaneStatus,type UUID,type Layout } from '../protocol';
import type { WorkspaceEdit } from '../workspace';
import LoginView from './LoginView.vue';
import PaneView from './PaneView.vue';
import type { ClipboardImageInput } from '../clipboard-image';
import { droppedFileMessage, type DroppedFileInput } from '../dropped-file';
import PaneLayout from './PaneLayout.vue';
import ScheduleManager from './ScheduleManager.vue';
import PastSessions from './PastSessions.vue';
import type { HistoryChild, HistorySession } from '../agent-history';
import { ResizeScheduler } from '../resize';
import WorkspaceTabs from './WorkspaceTabs.vue';
import ExtensionManager from './ExtensionManager.vue';
import RegistrationEditor from './RegistrationEditor.vue';
import DisplaySettings from './DisplaySettings.vue';
import AppManager from './AppManager.vue';
import WorkspaceFiles from './WorkspaceFiles.vue';
import WorkspaceGit from './WorkspaceGit.vue';
import WorkInspection from './WorkInspection.vue';
import {WorkClient} from '../work-client';
import AgentObservation from './AgentObservation.vue';
import LocalGraph from './LocalGraph.vue';
import { GraphPaneOperations, type GraphPaneAddResult, type GraphPaneOperation } from '../graph-pane-operation';
import type { PaneAdd } from '../graph-pane';
import GraphLimitNotices from './GraphLimitNotices.vue';
import type { GraphLimitNotice, GraphLimitNoticeRow } from '../graph-limit-notice';
import type { GraphLinkConnection } from './GraphLinksPanel.vue';
import type { GraphArrangement, GraphLocation, GraphWorkspace } from '../agent-graph';
import type { GraphForkOrigins } from '../graph-fork-origins';
import { sameMovementOrigin, type GraphMovement } from '../graph-placement';
import ConversationSummary from './ConversationSummary.vue';
import SessionTools from './SessionTools.vue';
import AgentForkDialog from './AgentForkDialog.vue';
import PaneTransferDialog from './PaneTransferDialog.vue';
import PaneArrangementDialog from './PaneArrangementDialog.vue';
import { begun as arrangementBegun, prepared as arrangementPrepared, applied as arrangementApplied, verified as arrangementVerified, type Peer as ArrangementPeer, type Witness as ArrangementWitness, type Plan as ArrangementPlan, type Intent as ArrangementIntent } from '../pane-arrangement';
import { PaneTransferOperation } from '../pane-transfer-operation';
import { capture as transferCapture, begun as transferBegun, prepared as transferPrepared, applied as transferApplied, verified as transferVerified, equal as transferEqual, type Screen as TransferScreen, type Target as TransferTarget, type Source as TransferSource, type Plan as TransferPlan } from '../pane-transfer';
import { worktreeBranch, type ForkLaunch, type ForkOperation, type ForkPane, type ForkPreview,
  type ForkWorktreePreview } from '../agent-fork';
import { forkNoticeMessage, forkProgressMessage, forkUnavailable, forkUnknown, forkWorktreeUnavailable, type ForkNoticeView } from '../fork-messages';
import type { SummaryPane } from '../agent-summary';
import {AgentClient} from '../agent-client';
import {FileClient} from '../file-client';
import {FileOperations} from '../file-operations';
import AppViewHost from './AppViewHost.vue';
import {AppClient} from '../app-client';
import {AppOperations,type AppOperationView} from '../app-operations';
import {appOperationSettled,placements,type AppCatalog} from '../apps';
import {viewFace} from '../app-views';
import { DisplayFocus,displayFocusKey } from '../display-focus';
import { exactJSONSupported } from '../display-frame/protocol';
import { DisplayClient, type DisplayView } from '../display-client';
import { LayoutPreferenceStore, layoutStorageKey } from '../display-layout-preferences';
import type { DisplayOperationView } from '../display-operations';
import PaneQuestions from './PaneQuestions.vue';
import WorkspaceNotifications from './WorkspaceNotifications.vue';
import NotificationToasts from './NotificationToasts.vue';
import TerminalPane from './TerminalPane.vue';
import { NotificationHistory, type HistoryRow } from '../notification-history';
import { NotificationSummaries } from '../notification-summary';
import {
  browserNotifications, defaultNotificationSettings, NotificationDelivery,
  type DesktopPermission, type NotificationSettings,
} from '../notification-delivery';
import { emptyNotificationView, NotificationScreen, sameNotice, type Notice, type NotificationView } from '../notifications';
import PreviewViewer from './PreviewViewer.vue';
import { QuestionScreen, type QuestionView } from '../question-screen';
import type { PendingQuestion, QuestionSubmission } from '../pane-questions';

const props = defineProps<{
  environment?: Environment;
  capabilities?: readonly MachineCapability[];
  controlsBlocked?: boolean;
  workspace?: UUID | null;
  previewOperator?: (view: UUID) => PreviewController | undefined;
  previewMachine?: UUID;
  localForkNoticeResult?: ForkNoticeView;
  graphLimitNotices: readonly GraphLimitNoticeRow[];
}>();
const emit = defineEmits<{
  phase: [phase: Phase];
  graphLimit: [connection: UUID, notice: GraphLimitNotice];
  graphLimitRetired: [connection: UUID];
  localForkNoticeRetired: [result: ForkNoticeView];
  dismissLocalForkNotice: [];
  machines: [packet: MachinePacket];
  machinesReset: [];
  machinesUnavailable: [];
  logout: [];
  reconnect: [];
  chooseMachine: [];
  navigateWorkspace: [workspace: UUID, pane: UUID];
}>();
const remote = props.environment !== undefined;
const observationClock = remote ? () => Math.floor(performance.now()) : Date.now;
const filesSupported = !remote || props.capabilities?.includes('files-read-v1') === true;
const gitSupported = computed(() => !remote || props.capabilities?.includes('git-read-v1') === true);
const workSupported = !remote || props.capabilities?.includes('work-read-v1') === true;
const agentsSupported = !remote || props.capabilities?.includes('agent-observe-v1') === true;
const questionsSupported = !remote || props.capabilities?.includes('pane-questions-v1') === true;
const displayProblem=ref<string|null>(null);
const displayRows=shallowRef<readonly DisplayView[]>([]),displayOperations=shallowRef<readonly DisplayOperationView[]>([]);
const appRevision=ref(0),appCatalog=shallowRef<AppCatalog|null>(null),appRecords=shallowRef<readonly AppOperationView[]>([]),appOpen=ref(false),appManager=ref<InstanceType<typeof AppManager>>();
const pageVisible=ref(document.visibilityState==='visible');
const windowFocusRevision = ref(0);
function windowFocused() { windowFocusRevision.value++; delivery.screenChanged(); refreshNotificationPermission(); }
const retiring = ref(false);
const extensionOpen=ref(false),registrationOpen=ref(false),displaySettingsOpen=ref(false);
const filesOpen=ref(false),filesRevision=ref(0);
const workOpen=ref(false),workRevision=ref(0),agentRevision=ref(0);
const agentOpen=computed(()=>{void agentRevision.value;return agents?.visible??false;});
interface SummaryOwner { pane: SummaryPane; connection: () => boolean }
const summaryOwner = shallowRef<SummaryOwner>();
const toolsOwner = shallowRef<(SummaryOwner & {mode:'notes'|'todos'; opener:HTMLElement|null})>();
const toolsView = ref<InstanceType<typeof SessionTools>>();
const summaryView = ref<InstanceType<typeof ConversationSummary>>(), summaryOpener = ref<HTMLButtonElement>();
interface ForkOwner { pane: ForkPane; label: string; connection: () => boolean; selection: number }
interface ForkRead { pending: boolean; timer?: ReturnType<typeof setTimeout> }
interface ForkAttempt {
  owner: ForkOwner;
  sent: boolean;
  active: boolean;
  firstNotice: boolean;
  deadline: number;
  expiry?: ReturnType<typeof setTimeout>;
  readiness: ForkRead;
  notification?: ForkRead;
  plannedPath?: string;
  createdPath?: string;
}
type ForkMode = 'same' | 'worktree';
interface ForkPath { value: string; kind: 'planned' | 'created' }
interface ForkView { stage: string; message: string; error?: boolean; child?: ForkPane; path?: ForkPath }
interface ForkNavigation {
  owner: ForkOwner;
  child: ForkPane;
  previous: UUID | null;
  cancel: () => void;
  cancelled: Promise<void>;
  request: number;
  provisional: boolean;
}
const transferOpen=ref(false), transferRecord=shallowRef<TransferRecord>();
const transferOperation=new PaneTransferOperation<TransferRecord>(value=>{transferRecord.value=value;});
const transferOpener=ref<HTMLButtonElement>(), transferDialog=ref<InstanceType<typeof PaneTransferDialog>>();
const arrangementOpen=ref(false), arrangementRecord=shallowRef<ArrangementRecord>();
const arrangementOperation=new PaneTransferOperation<ArrangementRecord>(value=>{arrangementRecord.value=value;});
const arrangementOpener=ref<HTMLButtonElement>(), arrangementDialog=ref<InstanceType<typeof PaneArrangementDialog>>();
const forkOwner = shallowRef<ForkOwner>(), forkAttempt = shallowRef<ForkAttempt>();
const forkPreview = shallowRef<ForkPreview>(), forkDisplay = shallowRef<ForkView>();
const forkMode = ref<ForkMode>('same'), forkBranch = ref('');
const forkFirstNotice = ref(false), forkNoticeDisplay = shallowRef<ForkNoticeView>();
const forkNoticeLabel = computed(() => {
  const result = forkNoticeDisplay.value;
  return result && { status: result.status, message: forkNoticeMessage(result) };
});
const forkWorktreePreview = shallowRef<ForkWorktreePreview>();
let forkPreviewRevision = 0, forkPreviewTimer: ReturnType<typeof setTimeout> | undefined;
const checkedWorktree = computed(() => forkWorktreePreview.value?.status === 'available' ? forkWorktreePreview.value : undefined);
const forkCanChooseWorktree = computed(() => forkMode.value === 'worktree'
  || (forkPreview.value?.status === 'available'));
const forkCanStart = computed(() => {
  if (forkAttempt.value) return false;
  if (forkMode.value === 'same') return forkPreview.value?.status === 'available';
  const checkout = checkedWorktree.value?.checkout;
  return !!checkout && !checkout.branch_exists && !checkout.target_occupied;
});
const forkOpener = ref<HTMLButtonElement>(), forkDialog = ref<InstanceType<typeof AgentForkDialog>>();
const forkNavigation = shallowRef<ForkNavigation>();
// A saved server focus may name the fork child before the browser checks it.
// Keep it out of automatic selection until the user makes an explicit choice.
let unconfirmedForkChild: UUID | undefined;
const forkRetirementNotice = ref('');
const questionView = shallowRef<QuestionView>({ rows: [], selected: null, form: null, busy: false, feedback: null });
const notificationOpen = ref(false);
const notificationView = shallowRef<NotificationView>(emptyNotificationView);
const notificationToasts = shallowRef<readonly Notice[]>([]);
const notificationOpener = ref<HTMLButtonElement>();
const notificationHistoryRows = shallowRef<readonly HistoryRow[]>([]);
const paintedNotificationRuns = shallowReactive(new Map<UUID, UUID>());
const notificationHistory = new NotificationHistory(rows => { notificationHistoryRows.value = rows; },
  (() => { try { return localStorage; } catch { return null; } })());
const notificationProvisional = shallowRef<Notice | null>(null);
const notificationStage = ref<InstanceType<typeof TerminalPane>>();
let notificationMove = 0;
const notificationCommitting = ref<number | null>(null);
const notificationSettingsKey = 'sodashitsu:notification-delivery';
const notificationSettings = shallowRef(readNotificationSettings());
const desktopNotifications = browserNotifications(window, props.previewMachine);
const desktopPermission = ref(desktopNotifications.permission());
const permissionPending = ref(false);
let permissionRequest = 0;
let openingToast: UUID | null = null;
let notificationPageHidden = false;
const scheduleOpen = ref(false), scheduleOpener = ref<HTMLButtonElement>();
function closeSchedule() { scheduleOpen.value = false; void nextTick(() => scheduleOpener.value?.focus()); }
const historyOpen = ref(false), historyOpener = ref<HTMLButtonElement>();
const historyNavigation = ref(false);
let historyGeneration = 0;
let historyProjectRevision = 0;
let historyProject: { workspace: UUID; path: string | null } | null = null;
function closeHistory(restore = true) {
  historyGeneration++;
  historyOpen.value = false;
  if (restore) void nextTick(() => { if (usable(historyOpener.value ?? null)) historyOpener.value?.focus(); });
}
const graphOpen = ref(false), graphLoading = ref(false), graphChecking = ref(false), graphError = ref('');
const graphMoving = ref(false), graphRecovering = ref(false), graphRevisionHint = ref(-1);
const graphDraftActive = ref(false), graphReadbackPending = ref(false), graphRevisionUnavailable = ref(false);
const graphPassiveLoading = ref(false);
const graphPlacement = shallowRef<GraphArrangement>();
const graphFallback = shallowRef<readonly GraphWorkspace[]>();
const graphRows = computed(() => graphPlacement.value?.workspaces ?? graphFallback.value ?? []);
const graphForkQuery = shallowRef<{ minimum: number }>();
const graphForkOrigins = shallowRef<GraphForkOrigins>();
const graphForkOriginsUnavailable = ref(false);
let activeGraphForkRead: symbol | undefined;
let graphRevision = -1;
let graphObservedRevision = -1;
let graphFallbackRevision: number | undefined;
let stopGraphRevisionWatch: (() => void) | undefined;
const graphOpener = ref<HTMLButtonElement>(), graphDialog = ref<InstanceType<typeof LocalGraph>>();
let graphGeneration = 0;
const gitOwner=shallowRef<{workspace:UUID;project:string|null;pane:UUID;run:UUID|null;kind:PaneStatus['status']|null;connection:()=>boolean}|null>(null);
const gitOpener=ref<HTMLButtonElement>();
const otherDialogOpen = computed(() => !!gitOwner.value || notificationOpen.value || extensionOpen.value || registrationOpen.value || displaySettingsOpen.value
  || transferOpen.value || arrangementOpen.value || appOpen.value || filesOpen.value || workOpen.value || agentOpen.value || graphOpen.value || scheduleOpen.value || historyOpen.value || !!forkOwner.value || !!toolsOwner.value);
const questionDialogOpen = computed(() => questionView.value.selected !== null);
const localDialogOpen = computed(() => otherDialogOpen.value || questionDialogOpen.value);
const managementOpen = computed(() => props.controlsBlocked || localDialogOpen.value);
type Modal='create'|'delete'|'stop'|'add_tab'|'split_right'|'split_down'|'rename_tab'|'rename_pane'|'close_tab'|'close_pane';
interface Target {workspace:UUID;tab:UUID;pane:UUID;name:string;count:number;paneIds:UUID[];lastTab:boolean;appRevision:number|null;appEpoch:number}
const phase=ref<Phase>('connecting'),state=shallowRef<Document|null>(null),selected=ref<UUID|null>(null),notice=ref(''),pending=ref(false),loginBusy=ref(false);
let initialWorkspace = props.workspace ?? null;
const workspaceUnavailable = ref(false);
const views=shallowReactive(new Map<UUID,InstanceType<typeof PaneView>>()),titles=shallowReactive(new Map<UUID,string>());
const terminal=computed(()=>selected.value?views.get(selected.value):undefined),status=computed(()=>selected.value?statuses.get(selected.value)??null:null),title=computed(()=>selected.value?titles.get(selected.value)??'':'');
const statuses=shallowReactive(new Map<UUID,PaneStatus>());
const retainedRuns = shallowReactive(new Map<UUID, UUID>());
const createButton=ref<HTMLButtonElement>(),dialog=ref<HTMLDialogElement>(),cwdInput=ref<HTMLInputElement>(),nameInput=ref<HTMLInputElement>(),cancelButton=ref<HTMLButtonElement>();
const modal=ref<Modal|null>(null),target=ref<Target|null>(null),cwd=ref(''),shell=ref('/bin/sh'),label=ref('');
let opener:HTMLElement|null=null,selectionRevision=0,selectionRequest=0,focusRevision=0,closedFocusRevision=0;
const messages:Record<string,string>={view_changed:'表示するペインが変わりました。入力先を確認し、端末を選んでから入力してください。',target_changed:'対象の端末が変わりました。更新された内容を確認し、もう一度確定してください。',invalid_input:'入力を確認してください。パス・名前・指定内容が有効ではありません。',not_found:'操作対象がなくなりました。一覧を確認してください。',clipboard_unavailable:'クリップボードへの書き込みが許可されていません。ブラウザの権限を確認してください。',clipboard_image_limit:'画像は16 MiBまで貼り付けられます。',clipboard_image_invalid:'画像の形式を確認してください。',clipboard_image_busy:'別の画像を貼り付けています。',clipboard_image_failed:'画像の保存を確認できませんでした。保存先のパスは入力していません。',unauthorized:'認証が失効しました。ログインし直してください。',forbidden:'接続元が許可されていません。',busy:'処理が混み合っています。入力は再送していません。',conflict:'実行状態が変わりました。対象を選び直してください。',outcome_unknown:'操作結果を確認できませんでした。一覧や出力を確認してください。自動では再送していません。',input_discarded:'接続・選択が変わったため未送信の入力を破棄しました。',input_limit:'入力が上限を超えています。分けて貼り付けてください。',protocol_error:'画面の更新を検証できませんでした。再接続してください。',not_running:'この端末は現在入力を受け付けていません。',unavailable:'接続できませんでした。',observation_limit:'端末の表示量が上限に達しました。'};
function show(code:string){notice.value=messages[code]??droppedFileMessage(code)??`操作を完了できませんでした（${code}）。`;}
let notificationSettingsEpoch = 0;
let reconnectFocus:{pane:UUID;revision:number}|null=null,requestedView='';
const client: Client = new Client({
  inlineImages: true,
  summarySourceChanged: subscription => { summaryView.value?.sourceChanged(subscription); toolsView.value?.sourceChanged(subscription); notificationSummaries.sourceChanged(subscription); },
  summarySettingsChanged: snapshot => { summaryView.value?.settingsChanged(snapshot); delivery.cancelDesktop(); notificationSettingsEpoch++; notificationSummaries.setRevision(snapshot.revision, snapshot.settings?.notification_summary === true); syncNotificationSummaries(); },
  notifications: packet => notifications.receive(packet),
  ...(questionsSupported ? { questionsChanged: () => questions?.changed() } : {}),
  ...(remote ? {} : {
    graphLimit: (connection, notice) => { if (!retiring.value) emit('graphLimit', connection, notice); },
    graphLimitRetired: connection => emit('graphLimitRetired', connection),
    displays: packet => displays?.receive(packet) ?? false,
    displayReset: () => displays?.reset(),
    machines: packet => emit('machines', packet),
    machinesReset: () => emit('machinesReset'),
    machinesUnavailable: () => emit('machinesUnavailable'),
  }),
  phase: value => {
    if (value !== 'ready') {
      notificationSettingsEpoch++; notificationSummaries.setRevision(undefined);
      paintedNotificationRuns.clear();
      if (historyOpen.value) closeHistory(false);
    }
    phase.value = value;
    if (value === 'auth_required') { transferOperation.clear(); transferOpen.value = false; arrangementOperation.clear(); arrangementOpen.value = false; }
    if (value === 'ready' && !remote) {
      const connection = client.localManagementConnection(), epoch = notificationSettingsEpoch;
      void client.readSummarySettings(connection).then(snapshot => { if (connection() && epoch === notificationSettingsEpoch) { notificationSummaries.setRevision(snapshot.revision, snapshot.settings?.notification_summary === true); syncNotificationSummaries(); } }).catch(() => {});
    }
    if (value === 'ready') questions?.start();
    else questions?.reset();
    syncFiles();
    syncWork();
    syncAgent();
    emit('phase', value);
  },
  state: value => {
    const oldProject = state.value?.snapshot.workspaces.find(w => w.id === current.value?.workspace.id)?.project_dir;
    const newProject = value.snapshot.workspaces.find(w => w.id === current.value?.workspace.id)?.project_dir;
    if (oldProject !== newProject) { delivery.cancelDesktop(); notificationSummaries.reset(); }
    if (historyProject) {
      const workspace = value.snapshot.workspaces.find(row => row.id === historyProject!.workspace);
      if (!workspace || workspace.project_dir !== historyProject.path) {
        historyProjectRevision++;
        historyProject = workspace ? { workspace: workspace.id, path: workspace.project_dir } : null;
      }
    }
    if (remote && retainedRuns.size) {
      const panes = new Set(value.snapshot.workspaces.flatMap(workspace => workspace.tabs.flatMap(tab =>
        tab.panes.filter(pane => pane.content.kind === 'terminal').map(pane => pane.id))));
      for (const pane of retainedRuns.keys()) {
        if (!panes.has(pane)) { retainedRuns.delete(pane); titles.delete(pane); }
      }
    }
    files?.observe(value.snapshot.workspaces);
    work?.observe(value.snapshot.workspaces);
    syncAgent(value);
    state.value = value;
    syncNotificationSummaries();
    syncFiles();
    syncWork();
    apps?.refresh();
  },
  status: (pane, value) => {
    notificationSummaries.observeStatus(pane, value);
    if (value) {
      statuses.set(pane, value);
      if (remote && value.run_id) retainedRuns.set(pane, value.run_id);
      else { retainedRuns.delete(pane); if (!value.run_id) titles.delete(pane); }
    } else {
      statuses.delete(pane);
      if (!remote) titles.delete(pane);
    }
    syncAgent();
  },
  notice: show,
  render: async (snapshot, current) => {
    const pane = snapshot.header.pane_id;
    await nextTick();
    const view = views.get(pane);
    const owns = () => current() && views.get(pane) === view;
    if (!view || !owns()) return false;
    titles.set(pane, snapshot.header.metadata.title);
    const painted = await view.apply(snapshot, owns);
    if (painted && owns() && view.ready) paintedNotificationRuns.set(pane, snapshot.header.run_id);
    return painted && owns();
  },
}, props.environment);
client.enableGraphLimitNotices();
const delivery = new NotificationDelivery(desktopNotifications, () => ({
  foreground: document.visibilityState === 'visible' && document.hasFocus(),
  visiblePanes: terminalVisible.value,
}), notificationLabel, openDeliveredPane, showToasts,
  row => notificationHistory.add(row, notificationLabel(row)),
  row => { void notifications.decide(row, 'deferred'); },
  row => remote ? { status: 'disabled' } : { status: notificationSummaries.status(row), headline: notificationSummaries.get(row) });
delivery.configure(notificationSettings.value);
const notifications = new NotificationScreen(client, value => {
  notificationView.value = value;
  if (!notificationPageHidden) delivery.update(value);
  notificationHistory.reconcile(value);
  syncNotificationSummaries();
});
const notificationSummaryRevision = ref(0);
const notificationSummaries = new NotificationSummaries(client, () => { notificationSummaryRevision.value++; delivery.summaryChanged(); });
function syncNotificationSummaries(): void {
  const view = notificationView.value;
  const rows = notificationOpen.value ? [...delivery.candidates(), ...notificationToasts.value, ...view.waiting, ...view.deferred] : [...delivery.candidates(), ...notificationToasts.value];
  notificationSummaries.update(rows.filter((row, index) => rows.findIndex(item => sameNotice(item, row)) === index), !remote && view.phase === 'ready' && ready.value);
}
watch(notificationOpen, () => syncNotificationSummaries());
function notificationHeadline(row: Notice): string | undefined {
  void notificationSummaryRevision.value; return notificationSummaries.get(row);
}
const questions = questionsSupported ? new QuestionScreen(client, view => { questionView.value = view; }) : null;
const loadQuestionMedia = (item: PendingQuestion, id: number, signal: AbortSignal) =>
  questions!.loadMedia(item, id, signal);
function chooseQuestion(id: UUID): void { questions?.open(id); }
function answerQuestion(answers?: QuestionSubmission): void {
  if (questionView.value.form) void questions?.respond(questionView.value.form, answers);
}
function showQuestions(): void {
  const id = questionView.value.rows[0]?.id;
  if (id && canOpenQuestions.value) chooseQuestion(id);
}
const layoutPreferences = remote ? null : new LayoutPreferenceStore();
const layoutRevision=ref(0);
const stopLayout=layoutPreferences?.subscribe(()=>layoutRevision.value++);
function layoutStorage(event:StorageEvent){if(layoutPreferences&&(event.key===layoutStorageKey||event.key===null))layoutPreferences.receive(event.key===null?null:event.newValue);}
if(layoutPreferences)window.addEventListener('storage',layoutStorage);
onBeforeUnmount(()=>{stopLayout?.();window.removeEventListener('storage',layoutStorage);});
const displayFocus = remote ? null : new DisplayFocus(document);
if (displayFocus) provide(displayFocusKey, displayFocus);
const displays:DisplayClient|null=remote?null:new DisplayClient(client,()=>{
 if(displays){displayProblem.value=displays.problem;displayRows.value=displays.views;displayOperations.value=displays.operations.views;}
});
const apps:AppClient|null=remote?null:new AppClient(client,()=>{appRevision.value++;appCatalog.value=apps?.catalog??null;});
const appOps:AppOperations|null=remote?null:new AppOperations(client,()=>{appRecords.value=appOps?.views??[];});
const fileOps=filesSupported?new FileOperations(client,()=>{filesRevision.value++;},remote):null;
const files:FileClient|null=fileOps?new FileClient(client,()=>{
 if(files){fileOps.sync(files.available?files.scope:null,files.generation);filesRevision.value++;}
}):null;
function syncFiles(){if(!files||!fileOps)return;const workspace=state.value?.snapshot.workspaces.find(w=>w.tabs.some(t=>t.panes.some(p=>p.id===selected.value)))??null;files.view(workspace,filesOpen.value&&pageVisible.value);fileOps.sync(files.available?files.scope:null,files.generation);filesRevision.value++;}
watch(()=>[selected.value,filesOpen.value,pageVisible.value],syncFiles,{flush:'sync'});
const work=workSupported?new WorkClient(client,()=>{workRevision.value++;},observationClock,remote):null;
// Logical modal visibility is independent of a browser tab being backgrounded:
// returning to a tab is not an explicit new inspect request.
function syncWork(){if(!work)return;const workspace=state.value?.snapshot.workspaces.find(w=>w.tabs.some(t=>t.panes.some(p=>p.id===selected.value)))??null;work.view(workspace,workOpen.value);workRevision.value++;}
watch(()=>[selected.value,workOpen.value],syncWork,{flush:'sync'});
const agents=agentsSupported?new AgentClient(client,()=>{agentRevision.value++;},observationClock,remote):null;
// Use each raw publication, before Vue can coalesce a project/status ABA.
function syncAgent(document:Document|null=state.value){
 if(!agents)return;
 const workspace=document?.snapshot.workspaces.find(w=>w.tabs.some(t=>t.panes.some(p=>p.id===selected.value)));
 const pane=workspace?.tabs.flatMap(t=>t.panes).find(p=>p.id===selected.value),status=pane?statuses.get(pane.id):null;
 agents.update(workspace&&pane?.content.kind==='terminal'?{workspace:workspace.id,pane:pane.id,run:status?.run_id??null,project:workspace.project_dir,running:status?status.status==='running':null}:null,pageVisible.value);
}
watch(()=>[selected.value,pageVisible.value],()=>syncAgent(),{flush:'sync'});
watch(()=>extensionOpen.value||registrationOpen.value||displaySettingsOpen.value||appOpen.value||filesOpen.value||workOpen.value||modal.value!==null,open=>{if(open)agents?.close();},{flush:'sync'});
function openAgent(){if(!agents||!ready.value||pending.value||modal.value||managementOpen.value||current.value?.pane.content.kind!=='terminal')return;try{syncAgent();agents.open();}catch(error){client.report(error);}}

function beforeUnload(event:BeforeUnloadEvent){if(fileOps?.document?.dirty){event.preventDefault();event.returnValue='';}}
const resizeQueue=new ResizeScheduler((pane,run,...size)=>client.resize(pane,run,...size),(error,pane,run)=>{client.report(error);notice.value=`端末 ${pane.slice(0,8)}（実行 ${run.slice(0,8)}）のサイズ変更: ${notice.value}`;});
const workspaces=computed(()=>state.value?.snapshot.workspaces??[]);
const items=computed(()=>workspaces.value.flatMap(w=>w.tabs.flatMap(t=>t.panes.map(p=>({workspace:w,tab:t,pane:p})))));
const liveGraphForkOrigins = computed(() => {
  const origins = graphForkOrigins.value?.origins;
  if (!origins?.length) return [];
  const terminals = new Set(items.value.filter(item => item.pane.content.kind === 'terminal').map(item => item.pane.id));
  return origins.filter(origin => terminals.has(origin.source_pane_id) && terminals.has(origin.child_pane_id));
});
const current=computed(()=>items.value.find(item=>item.pane.id===selected.value));
const ready=computed(()=>phase.value==='ready' && !retiring.value);
function gitBindingValid(o:NonNullable<typeof gitOwner.value>){return gitSupported.value&&ready.value&&o.connection()&&current.value?.workspace.id===o.workspace&&current.value.workspace.project_dir===o.project&&selected.value===o.pane&&(status.value?.run_id??null)===o.run&&(status.value?.status??null)===o.kind;}
function gitValid(){return !!gitOwner.value&&gitBindingValid(gitOwner.value);}
function openGit(){const c=current.value;if(!gitSupported.value||!c||!ready.value||pending.value||modal.value||managementOpen.value)return;gitOwner.value={workspace:c.workspace.id,project:c.workspace.project_dir,pane:c.pane.id,run:status.value?.run_id??null,kind:status.value?.status??null,connection:remote?client.summaryConnection():client.localManagementConnection()};}
function verifyGit(current:()=>boolean,cancelled:Promise<void>){const o=gitOwner.value;return o?client.currentPaneStatus(o.pane,o.run,o.kind,()=>current()&&gitOwner.value===o&&gitBindingValid(o),cancelled,o.connection):Promise.resolve(false);}
function closeGit(){const o=gitOwner.value,focus=document.activeElement;gitOwner.value=null;void nextTick().then(async()=>{const revision=focusRevision;const current=()=>revision===focusRevision&&!gitOwner.value&&(document.activeElement===document.body||document.activeElement===focus);if(!current())return;let same=false;try{if(o&&gitBindingValid(o))same=await client.currentPaneStatus(o.pane,o.run,o.kind,()=>current()&&gitBindingValid(o),undefined,o.connection);}catch{/* A failed confirmation cannot restore an old terminal. */}if(!current())return;if(o&&same&&gitBindingValid(o)&&o.kind==='running'&&terminal.value?.ready)terminal.value.focus();else if(usable(gitOpener.value??null))gitOpener.value!.focus();else focusUI();});}

const canResumeHistory = computed(() => !remote && ready.value && current.value?.pane.content.kind === 'terminal' &&
  status.value?.status === 'running' && !!status.value.run_id);
async function resumeHistory(row: HistorySession, rowCurrent: () => boolean): Promise<void> {
  const item = current.value, run = status.value?.run_id;
  if (!item || !run || !canResumeHistory.value || historyNavigation.value || !historyOpen.value || !rowCurrent()) throw new OperationError('stale_connection');
  const source = { workspace_id: item.workspace.id, pane_id: item.pane.id, run_id: run };
  const connection = client.localManagementConnection(), selection = selectionRevision, initialRequest = selectionRequest;
  const owner = historyGeneration, previous = selected.value, project = item.workspace.project_dir;
  historyProject = { workspace: item.workspace.id, path: project };
  const projectRevision = historyProjectRevision;
  let child: HistoryChild | undefined, internal = false, sent = false, selectedChild = false;
  historyNavigation.value = true;
  const valid = () => {
    const origin = items.value.find(value => value.workspace.id === source.workspace_id && value.pane.id === source.pane_id && value.pane.content.kind === 'terminal');
    const sourceStatus = statuses.get(source.pane_id);
    return historyOpen.value && historyGeneration === owner && rowCurrent() && connection() && ready.value &&
      selectionRevision === selection + (internal ? 1 : 0) && selectionRequest === initialRequest + (internal ? 1 : 0) &&
      (selected.value === previous || internal && selected.value === child?.pane_id) && !!origin &&
      origin.workspace.project_dir === project && historyProjectRevision === projectRevision &&
      (!sourceStatus || sourceStatus.status === 'running' && sourceStatus.run_id === source.run_id);
  };
  const childPresent = () => !!child && items.value.some(value => value.workspace.id === child!.workspace_id && value.tab.id === child!.tab_id && value.pane.id === child!.pane_id && value.pane.content.kind === 'terminal');
  try {
    child = await client.agentResume(source, row, valid, valid, () => { sent = true; });
    const deadline = performance.now() + 5000;
    while (valid() && !childPresent() && performance.now() < deadline) {
      await client.refreshState(valid);
      if (!childPresent()) await new Promise(resolve => setTimeout(resolve, 100));
    }
    if (!valid() || !child || !childPresent()) throw new OperationError('stale_connection');
    const target = { workspace_id: child.workspace_id, pane_id: child.pane_id, run_id: child.run_id };
    if (!await client.currentForkChild(source, valid) || !await client.currentForkChild(target, valid)) throw new OperationError('stale_connection');
    unconfirmedForkChild = child.pane_id;
    internal = true;
    const confirm = () => child ? client.currentForkChild(target, valid).catch(() => false) : Promise.resolve(false);
    const chosen = await choose(child.pane_id, false, true, false, valid, () => { selectedChild = true; }, confirm);
    if (!chosen || !valid() || status.value?.run_id !== child.run_id || status.value.status !== 'running' || !await client.currentForkChild(source, valid) || !await confirm() || !valid()) throw new OperationError('stale_connection');
    closeHistory(false);
    await nextTick();
    const closeFocus = focusRevision, focusTarget = document.activeElement;
    const finalValid = () => {
      const origin = items.value.find(value => value.workspace.id === source.workspace_id && value.pane.id === source.pane_id && value.pane.content.kind === 'terminal');
      return !!child && connection() && ready.value && historyGeneration === owner + 1 && selectionRevision === selection + 1 &&
        selectionRequest === initialRequest + 1 && selected.value === child.pane_id && childPresent() && !!origin &&
        origin.workspace.project_dir === project && historyProjectRevision === projectRevision &&
        status.value?.status === 'running' && status.value.run_id === child.run_id;
    };
    if (!finalValid() || !await client.currentForkChild(source, finalValid) || !await client.currentForkChild(target, finalValid) || !finalValid()) {
      notice.value = '再開先の端末を確認できませんでした。';
      throw new OperationError('stale_connection');
    }
    unconfirmedForkChild = undefined;
    if (focusRevision === closeFocus && document.activeElement === focusTarget &&
      (focusTarget === historyOpener.value || focusTarget === document.body) && !managementOpen.value) terminal.value?.focus();
  } catch (error) {
    if (sent && error instanceof OperationError && error.code === 'outcome_unknown') {
      notice.value = '再開の結果を確認できませんでした。端末の構成を確認してください。';
      if (ready.value) void client.refreshState().catch(() => {});
    }
    throw error;
  } finally {
    if (selectedChild && child && selected.value === child.pane_id && unconfirmedForkChild === child.pane_id && selectionRevision === selection + 1 && selectionRequest === initialRequest + 1) {
      selected.value = previous;
      if (previous) void client.view(terminalVisible.value, terminalVisible.value.includes(previous) ? previous : null);
    }
    if (child && unconfirmedForkChild === child.pane_id) unconfirmedForkChild = undefined;
    historyProject = null;
    historyNavigation.value = false;
  }
}
function canSummarize(): boolean {
  return agentsSupported && ready.value && current.value?.pane.content.kind === 'terminal' &&
    status.value?.status === 'running' && !!status.value.run_id;
}
function openSummary(): void {
  const item = current.value, run = status.value?.run_id;
  if (!item || !run || !canSummarize() || pending.value || modal.value || managementOpen.value || summaryOwner.value) return;
  summaryOwner.value = {
    pane: { workspace_id: item.workspace.id, pane_id: item.pane.id, run_id: run },
    connection: client.summaryConnection(),
  };
}
function currentSummary(owner: SummaryOwner): boolean {
  return summaryOwner.value === owner && owner.connection() && canSummarize() &&
    owner.pane.workspace_id === current.value?.workspace.id &&
    owner.pane.pane_id === selected.value && owner.pane.run_id === status.value?.run_id;
}
async function closeSummary(explicit = true): Promise<void> {
  const owner = summaryOwner.value;
  if (!owner) return;
  const active = document.activeElement, restoreFocus = explicit || summaryView.value?.ownsFocus();
  summaryOwner.value = undefined;
  await nextTick();
  if (!restoreFocus || !ready.value || (document.activeElement !== active && document.activeElement !== document.body)) return;
  if (owner.pane.pane_id === selected.value && usable(summaryOpener.value ?? null)) {
    summaryOpener.value?.focus();
    return;
  }
  const selectedPane = selected.value && document.getElementById(`layout-${selected.value}`);
  const paneControl = selectedPane ? selectedPane.querySelector<HTMLButtonElement>('.pane-heading button') : null;
  if (usable(paneControl)) paneControl.focus();
  else focusUI();
}
watch(() => !!summaryOwner.value && !currentSummary(summaryOwner.value), expired => {
  if (expired) void closeSummary(false);
}, { flush: 'sync' });

function openTools(mode:'notes'|'todos', event:MouseEvent): void {
  const item=current.value, run=status.value?.run_id;
  if(remote||!item||!run||!canSummarize()||pending.value||modal.value||managementOpen.value||summaryOwner.value)return;
  toolsOwner.value={pane:{workspace_id:item.workspace.id,pane_id:item.pane.id,run_id:run},connection:client.localManagementConnection(),mode,opener:event.currentTarget as HTMLElement};
}
function currentTools(owner:SummaryOwner): boolean {
  return toolsOwner.value===owner && owner.connection() && ready.value && owner.pane.workspace_id===current.value?.workspace.id && owner.pane.pane_id===selected.value && status.value?.status==='running' && owner.pane.run_id===status.value.run_id;
}
function reconnectTools(): boolean {
  const owner=toolsOwner.value;
  if(!owner || remote || !ready.value || owner.pane.workspace_id!==current.value?.workspace.id || owner.pane.pane_id!==selected.value || status.value?.status!=='running' || owner.pane.run_id!==status.value.run_id)return false;
  const connection=client.localManagementConnection();
  if(!connection())return false;
  toolsOwner.value={...owner,connection};
  return true;
}
async function closeTools(): Promise<void> {
  const owner=toolsOwner.value; if(!owner)return; toolsOwner.value=undefined; await nextTick();
  if(owner.pane.pane_id===selected.value && usable(owner.opener)) owner.opener?.focus();
  else {const pane=selected.value && document.getElementById(`layout-${selected.value}`);const control=pane ? pane.querySelector<HTMLButtonElement>('.pane-heading button'):null;if(usable(control))control.focus();else focusUI();}
}

function currentForkSource(owner: ForkOwner): boolean {
  return forkOwner.value === owner && ready.value && owner.connection() &&
    owner.selection === selectionRevision && owner.pane.workspace_id === current.value?.workspace.id &&
    owner.pane.pane_id === selected.value && status.value?.status === 'running' &&
    owner.pane.run_id === status.value.run_id;
}

function canOpenFork(): boolean {
  return !remote && ready.value && !pending.value && !modal.value && !managementOpen.value && !summaryOwner.value &&
    !forkNavigation.value &&
    (!!forkAttempt.value || current.value?.pane.content.kind === 'terminal' && status.value?.status === 'running' && !!status.value.run_id);
}

async function openFork(): Promise<void> {
  if (!canOpenFork()) return;
  if (forkAttempt.value) {
    forkOwner.value = forkAttempt.value.owner;
    return;
  }
  const item = current.value, run = status.value?.run_id;
  if (!item || !run) return;
  const owner = {
    pane: { workspace_id: item.workspace.id, pane_id: item.pane.id, run_id: run },
    label: item.pane.label ?? item.pane.id.slice(0, 8),
    connection: client.localManagementConnection(),
    selection: selectionRevision,
  };
  forkMode.value = 'same';
  forkBranch.value = '';
  forkFirstNotice.value = false;
  forkNoticeDisplay.value = undefined;
  forkDisplay.value = { stage: 'preview', message: '現在の会話を確認しています。' };
  forkOwner.value = owner;
  await loadForkPreview(owner, 'same');
}

function invalidateForkPreview(): number {
  clearTimeout(forkPreviewTimer);
  forkPreview.value = undefined;
  forkWorktreePreview.value = undefined;
  return ++forkPreviewRevision;
}

function changeForkMode(mode: ForkMode): void {
  const owner = forkOwner.value;
  if (!owner || !currentForkSource(owner) || forkAttempt.value || forkMode.value === mode) return;
  if (mode === 'worktree' && !forkCanChooseWorktree.value) return;
  forkMode.value = mode;
  void loadForkPreview(owner, mode, mode === 'worktree' ? forkBranch.value.trim() || undefined : undefined);
}

function editForkBranch(branch: string): void {
  const owner = forkOwner.value;
  if (!owner || !currentForkSource(owner) || forkAttempt.value || forkMode.value !== 'worktree') return;
  forkBranch.value = branch;
  const revision = invalidateForkPreview();
  const explicit = branch.trim();
  if (!explicit) {
    forkDisplay.value = { stage: 'branch_required', message: '新しいブランチ名を入力してください。' };
    return;
  }
  forkDisplay.value = { stage: 'worktree_preview', message: 'ブランチと作成先を確認しています。' };
  forkPreviewTimer = setTimeout(() => {
    if (revision === forkPreviewRevision) void loadForkPreview(owner, 'worktree', explicit);
  }, 250);
}

function selectForkFirstNotice(selected: boolean): void {
  const owner = forkOwner.value;
  if (owner && currentForkSource(owner) && !forkAttempt.value && forkMode.value === 'worktree') {
    forkFirstNotice.value = selected;
  }
}

async function loadForkPreview(owner: ForkOwner, mode: ForkMode, branch?: string): Promise<void> {
  const revision = invalidateForkPreview();
  const valid = () => revision === forkPreviewRevision && currentForkSource(owner) && forkMode.value === mode;
  if (!valid()) return;
  if (mode === 'worktree') {
    forkDisplay.value = { stage: 'worktree_preview', message: 'ブランチと作成先を確認しています。' };
    if (branch !== undefined) {
      try { worktreeBranch(branch); } catch {
        forkDisplay.value = { stage: 'worktree_unavailable', message: forkWorktreeUnavailable.invalid_branch, error: true };
        return;
      }
    }
    try {
      const preview = await client.previewForkWorktree(owner.pane, branch, valid);
      if (!valid()) return;
      if (preview.status === 'available' && branch === undefined) {
        forkBranch.value = preview.suggested_branch;
        await loadForkPreview(owner, mode, preview.suggested_branch);
        return;
      }
      forkWorktreePreview.value = preview;
      const checkout = preview.status === 'available' ? preview.checkout : null;
      const issue = preview.status === 'unavailable' ? preview.reason
        : checkout?.branch_exists ? 'branch_exists' : checkout?.target_occupied ? 'target_occupied' : undefined;
      forkDisplay.value = issue
        ? { stage: 'worktree_unavailable', message: forkWorktreeUnavailable[issue], error: true }
        : { stage: 'worktree_available', message: '新しいブランチと作業ディレクトリを作成します。' };
    } catch {
      if (valid()) forkDisplay.value = { stage: 'preview_failed', message: 'worktreeの作成先を確認できませんでした。', error: true };
    }
    return;
  }
  forkDisplay.value = { stage: 'preview', message: '現在の会話を確認しています。' };
  try {
    const preview = await client.previewFork(owner.pane, valid);
    if (!valid()) return;
    forkPreview.value = preview;
    forkDisplay.value = preview.status === 'available'
      ? { stage: 'available', message: `${preview.engine === 'claude' ? 'Claude Code' : 'Codex'} の会話の続きを別のペインで開きます。` }
      : { stage: 'unavailable', message: forkUnavailable[preview.reason] };
  } catch {
    if (valid()) forkDisplay.value = { stage: 'preview_failed', message: '現在の会話を確認できませんでした。', error: true };
  }
}

function releaseFork(attempt: ForkAttempt): void {
  clearTimeout(attempt.expiry);
  clearTimeout(attempt.readiness.timer);
  clearTimeout(attempt.notification?.timer);
  attempt.active = false;
  if (forkAttempt.value === attempt) forkAttempt.value = undefined;
}

function cancelForkNavigation(navigation: ForkNavigation): void {
  navigation.cancel();
  if (forkNavigation.value !== navigation) return;
  forkNavigation.value = undefined;
  // The initial terminal subscription can discover a different run from
  // the preceding read. Restore only this still-unconfirmed selection.
  if (navigation.provisional && selected.value === navigation.child.pane_id &&
      unconfirmedForkChild === selected.value) {
    selected.value = automaticForkFallback(navigation.previous)?.pane.id ?? null;
  }
}

function automaticForkFallback(previous: UUID | null) {
  const allowed = items.value.filter(item =>
    (item.tab.zoomed_pane_id ?? item.pane.id) !== unconfirmedForkChild);
  return allowed.find(item => item.pane.id === previous) ?? allowed[0];
}

async function closeFork(restoreFocus = true, keepNavigation = false): Promise<void> {
  const owner = forkOwner.value, attempt = forkAttempt.value;
  if (!owner) return;
  const active = document.activeElement;
  const hadFocus = forkDialog.value?.ownsFocus();
  if (!keepNavigation && forkNavigation.value?.owner === owner) cancelForkNavigation(forkNavigation.value);
  if (attempt && (!attempt.sent || !attempt.active)) releaseFork(attempt);
  invalidateForkPreview();
  forkOwner.value = undefined;
  await nextTick();
  if (!restoreFocus || !hadFocus || !ready.value || forkOwner.value) return;
  if (document.activeElement !== active && document.activeElement !== document.body &&
      document.activeElement !== forkOpener.value) return;
  if (usable(forkOpener.value ?? null)) forkOpener.value?.focus();
  else focusUI();
}

function currentForkAttempt(attempt: ForkAttempt): boolean {
  return forkAttempt.value === attempt && !retiring.value && ready.value && attempt.owner.connection();
}

function attemptForkPath(attempt: ForkAttempt): ForkPath | undefined {
  if (attempt.createdPath) return { value: attempt.createdPath, kind: 'created' };
  if (attempt.plannedPath) return { value: attempt.plannedPath, kind: 'planned' };
}

function noteForkPath(message: string, path?: ForkPath): string {
  return path ? `${message} ${path.kind === 'created' ? '作成先' : '予定パス'} ${path.value}` : message;
}

function finishFork(attempt: ForkAttempt, result: ForkView): void {
  if (!currentForkAttempt(attempt)) return;
  clearTimeout(attempt.readiness.timer);
  attempt.readiness.pending = false;
  if (!result.path && attempt.createdPath) result.path = attemptForkPath(attempt);
  forkDisplay.value = result;
  settleFork(attempt);
}

function finishForkNotice(attempt: ForkAttempt, read: ForkRead, result: ForkNoticeView): void {
  clearTimeout(read.timer);
  read.pending = false;
  forkNoticeDisplay.value = result;
  settleFork(attempt);
}

function settleFork(attempt: ForkAttempt): void {
  if (attempt.readiness.pending || attempt.notification?.pending) return;
  clearTimeout(attempt.expiry);
  attempt.active = false;
  const result = forkDisplay.value;
  if (!forkOwner.value) {
    if (result) {
      const message = result.child ? `${result.message} ペイン ${result.child.pane_id.slice(0, 8)}` : result.message;
      notice.value = noteForkPath(message, result.path) + forkNoticeSuffix(attempt);
    }
    releaseFork(attempt);
  }
}

function forkNoticeSuffix(attempt: ForkAttempt): string {
  return attempt.firstNotice && forkNoticeLabel.value ? ` ${forkNoticeLabel.value.message}` : '';
}

function dismissWorkspaceNotice(): void {
  notice.value = '';
  forkRetirementNotice.value = '';
  if (props.localForkNoticeResult) emit('dismissLocalForkNotice');
}

function pollFork<T>(attempt: ForkAttempt, read: ForkRead, load: (current: () => boolean) => Promise<T>,
  apply: (value: T) => void, unavailable: () => void): void {
  const current = () => currentForkAttempt(attempt) && read.pending;
  const inTime = () => current() && performance.now() < attempt.deadline;
  if (!inTime()) return;
  const again = () => {
    if (read.pending) read.timer = setTimeout(() => pollFork(attempt, read, load, apply, unavailable), 1000);
  };
  void load(inTime).then(value => {
    if (!current()) return;
    if (!inTime()) { unavailable(); return; }
    apply(value);
    again();
  }).catch(error => {
    if (!current()) return;
    if (inTime() && error instanceof OperationError && (error.code === 'busy' || error.code === 'capacity')) again();
    else unavailable();
  });
}

function readForkOperation(attempt: ForkAttempt, operation: ForkOperation): void {
  const readiness = attempt.readiness, notification = attempt.notification;
  const readinessUnavailable = () => finishFork(attempt, {
    stage: 'status_unavailable', message: '分岐先の準備状況を確認できませんでした。', child: operation.child, error: true,
  });
  const noticeUnavailable = () => {
    if (notification) finishForkNotice(attempt, notification, { status: 'unavailable' });
  };
  attempt.expiry = setTimeout(() => {
    if (!currentForkAttempt(attempt)) return;
    if (readiness.pending) readinessUnavailable();
    if (notification?.pending) noticeUnavailable();
  }, Math.ceil(Math.max(0, attempt.deadline - performance.now())));
  pollFork(attempt, readiness, current => client.forkStatus(operation, current), progress => {
    const result = {
      stage: progress.status, message: forkProgressMessage(progress), child: operation.child,
      error: progress.status === 'failed', path: attempt.createdPath ? attemptForkPath(attempt) : undefined,
    };
    if (progress.status === 'ready' || progress.status === 'failed') finishFork(attempt, result);
    else forkDisplay.value = result;
  }, readinessUnavailable);
  if (notification) {
    pollFork(attempt, notification, current => client.forkNoticeStatus(operation, current), result => {
      if (result.status === 'waiting') forkNoticeDisplay.value = result;
      else finishForkNotice(attempt, notification, result);
    }, noticeUnavailable);
  }
}

function reportForkLaunch(attempt: ForkAttempt, reply: ForkLaunch): void {
  switch (reply.status) {
    case 'launched':
      attempt.deadline = performance.now() + (attempt.firstNotice ? 660_000 : 160_000);
      attempt.readiness.pending = true;
      if (attempt.firstNotice) attempt.notification = { pending: true };
      if (attempt.createdPath) forkNoticeDisplay.value = { status: attempt.firstNotice ? 'waiting' : 'off' };
      forkDisplay.value = {
        stage: 'detecting', message: forkProgressMessage({status: 'detecting'}), child: reply.child,
        path: attempt.createdPath ? attemptForkPath(attempt) : undefined,
      };
      readForkOperation(attempt, reply);
      break;
    case 'unavailable':
      finishFork(attempt, { stage: reply.status, message: forkUnavailable[reply.reason], error: true });
      break;
    default:
      finishFork(attempt, {
        stage: reply.status, child: reply.child ?? undefined, error: true,
        message: reply.status === 'outcome_unknown' ? forkUnknown : reply.status === 'shell_not_ready'
          ? '分岐先のシェルが期限内に準備できませんでした。' : '分岐は起動前に取り消されました。',
      });
  }
}

async function confirmFork(): Promise<void> {
  const owner = forkOwner.value, mode = forkMode.value, revision = forkPreviewRevision;
  const preview = forkPreview.value, worktree = checkedWorktree.value;
  if (!owner || !currentForkSource(owner) || !forkCanStart.value) return;
  const checkout = mode === 'worktree' ? worktree?.checkout : undefined;
  if (mode === 'worktree' ? !checkout : preview?.status !== 'available') return;
  const attempt: ForkAttempt = { owner, sent: false, active: true, deadline: 0, plannedPath: checkout?.target_path,
    firstNotice: !!checkout && forkFirstNotice.value, readiness: { pending: false } };
  forkAttempt.value = attempt;
  forkDisplay.value = { stage: 'sending', message: '分岐を開始しています。', path: attemptForkPath(attempt) };
  const current = () => currentForkAttempt(attempt);
  const beforeSend = () => currentForkSource(owner) && revision === forkPreviewRevision;
  const sent = () => { attempt.sent = true; };
  try {
    if (checkout && worktree) {
      const reply = await client.startForkWorktree(owner.pane, worktree.preview_id, checkout, beforeSend, current, sent, attempt.firstNotice);
      if (!current()) return;
      if (reply.status === 'checkout_created') {
        attempt.createdPath = reply.worktree_path;
        reportForkLaunch(attempt, reply.fork);
      } else if (reply.status === 'checkout_unconfirmed' || reply.status === 'checkout_not_started') {
        finishFork(attempt, { stage: reply.status, error: true, path: { value: reply.worktree_path, kind: 'planned' },
          message: reply.status === 'checkout_unconfirmed' ? 'Gitによる作成結果を確認できませんでした。'
            : 'Gitは作成を開始していません。' });
      } else if ('reason' in reply) {
        finishFork(attempt, { stage: reply.status, error: true, message: forkWorktreeUnavailable[reply.reason] });
      }
    } else if (preview?.status === 'available') {
      const reply = await client.startFork(owner.pane, preview.preview_id, beforeSend, current, sent);
      if (current()) reportForkLaunch(attempt, reply);
    }
  } catch (error) {
    if (!current()) return;
    const code = error instanceof OperationError ? error.code : 'outcome_unknown';
    const uncertain = code === 'outcome_unknown';
    finishFork(attempt, {
      stage: uncertain ? 'outcome_unknown' : 'rejected', error: true,
      path: uncertain && attempt.sent ? attemptForkPath(attempt) : undefined,
      message: uncertain ? forkUnknown : code === 'agent_cancelled' ? '分岐は起動前に取り消されました。'
        : code === 'agent_changed' ? '確認した会話が変わりました。分岐する会話を確かめ直してください。'
        : code === 'capacity' || code === 'busy' ? '他の分岐が進行中か、操作が混み合っています。'
        : '分岐を開始できませんでした。現在の端末と接続を確認してください。',
    });
  }
}

function forkChildPresent(child: ForkPane): boolean {
  return items.value.some(item => item.workspace.id === child.workspace_id &&
    item.pane.id === child.pane_id && item.pane.content.kind === 'terminal');
}

async function openForkChild(): Promise<void> {
  const attempt = forkAttempt.value, child = forkDisplay.value?.child;
  if (!attempt || !child || forkNavigation.value || !forkChildPresent(child)) return;
  const owner = attempt.owner;
  let cancel!: () => void;
  const cancelled = new Promise<void>(resolve => { cancel = resolve; });
  const navigation: ForkNavigation = {
    owner, child, previous: selected.value, cancel, cancelled, request: selectionRequest, provisional: false,
  };
  const sameNavigation = () => forkNavigation.value === navigation && ready.value && owner.connection();
  const valid = () => {
    const status = statuses.get(child.pane_id);
    return sameNavigation() && forkChildPresent(child) &&
      (!status || status.run_id === child.run_id && status.status === 'running');
  };
  const before = navigation.request;
  const viewing = () => sameNavigation() && forkOwner.value === owner && forkAttempt.value === attempt;
  if (navigation.previous !== child.pane_id) unconfirmedForkChild = child.pane_id;
  forkNavigation.value = navigation;
  try {
    if (!await client.currentForkChild(child, () => viewing() && valid(), cancelled)) {
      if (viewing()) forkDisplay.value = { ...forkDisplay.value, stage: 'child_changed', message: '分岐先の実行が変わりました。', child, error: true };
      return;
    }
    await closeFork(false, true);
    if (selectionRequest !== before || managementOpen.value || !valid()) return;
    const request = navigation.request = before + 1;
    const focusBefore = focusRevision;
    const ownsChoice = () => selectionRequest === request && sameNavigation();
    const confirm = () => client.currentForkChild(child, () => valid() && ownsChoice(), cancelled).catch(() => false);
    const installed = () => { navigation.provisional = navigation.previous !== child.pane_id; };
    const chosen = await choose(child.pane_id, false, true, false, valid, installed, confirm);
    if (!ownsChoice()) return;
    if (chosen && valid() && status.value?.run_id === child.run_id) {
      unconfirmedForkChild = undefined;
      if (!managementOpen.value && focusRevision === focusBefore) terminal.value?.focus();
    } else {
      notice.value = noteForkPath('分岐先の実行が変わりました。', forkDisplay.value?.path);
      if (!managementOpen.value && focusRevision === focusBefore) focusUI();
    }
  } catch {
    if (viewing()) forkDisplay.value = { ...forkDisplay.value, stage: 'child_unavailable', message: '分岐先の端末を確認できませんでした。', child, error: true };
  } finally {
    cancelForkNavigation(navigation);
  }
}

watch(() => [ready.value, selected.value, status.value, current.value, forkOwner.value] as const, () => {
  const owner = forkOwner.value, attempt = forkAttempt.value;
  const navigation = forkNavigation.value;
  if (navigation && (!ready.value || !navigation.owner.connection())) cancelForkNavigation(navigation);
  if (attempt && !currentForkAttempt(attempt)) {
    if (attempt.sent && (attempt.active || !!forkDisplay.value?.path)) {
      const display = forkDisplay.value;
      const message = attempt.readiness.pending ? '接続が変わり、分岐先の準備状況を確認できませんでした。'
        : attempt.active && !display?.child ? forkUnknown : display?.message ?? forkUnknown;
      if (attempt.notification?.pending) forkNoticeDisplay.value = { status: 'unavailable' };
      forkRetirementNotice.value = noteForkPath(message, display?.path ?? attemptForkPath(attempt)) + forkNoticeSuffix(attempt);
    }
    releaseFork(attempt);
    void closeFork(false);
  } else if (owner && !attempt?.sent && !currentForkSource(owner)) {
    void closeFork();
  }
}, { flush: 'sync' });

watch([() => current.value?.workspace.id ?? null, ready], ([workspace, connected]) => {
  notificationHistory.select(props.previewMachine ?? 'local', workspace);
  notifications.select(workspace, client.appGeneration, connected);
}, { immediate: true, flush: 'sync' });

function notificationLabel(notice: Notice): string {
  const target = items.value.find(item => item.pane.id === notice.pane_id
    && item.workspace.id === notice.workspace_id);
  return target ? [target.workspace.label || target.workspace.cwd, target.tab.label,
    target.pane.label || paneCaption(target.pane)].filter(Boolean).join(' / ') : notice.pane_id.slice(0, 8);
}

function readNotificationSettings(fallback = defaultNotificationSettings): NotificationSettings {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(notificationSettingsKey) ?? 'null');
    if (saved && typeof saved === 'object' && 'toast' in saved && 'desktop' in saved &&
      typeof saved.toast === 'boolean' && typeof saved.desktop === 'boolean') {
      return { toast: saved.toast, desktop: saved.desktop };
    }
  } catch { /* The current page can still use the defaults. */ }
  return fallback;
}

function applyNotificationSettings(settings: NotificationSettings): void {
  notificationSettings.value = settings;
  delivery.configure(settings);
}

function notificationStorageChanged(event: StorageEvent): void {
  if (event.storageArea !== localStorage || (event.key !== null && event.key !== notificationSettingsKey)) return;
  applyNotificationSettings(readNotificationSettings());
}

function setNotificationSetting(route: keyof NotificationSettings, enabled: boolean): void {
  const settings = { ...readNotificationSettings(notificationSettings.value), [route]: enabled };
  applyNotificationSettings(settings);
  try { localStorage.setItem(notificationSettingsKey, JSON.stringify(settings)); }
  catch { /* The setting still applies to this page. */ }
}

function refreshNotificationPermission(): void {
  desktopPermission.value = delivery.refreshPermission();
}

async function requestNotificationPermission(): Promise<void> {
  if (permissionPending.value) return;
  const request = ++permissionRequest;
  permissionPending.value = true;
  const result = await desktopNotifications.requestPermission();
  if (request !== permissionRequest) return;
  permissionPending.value = false;
  refreshNotificationPermission();
  if (result === 'granted' && desktopPermission.value === 'granted') setNotificationSetting('desktop', true);
}

function showNotifications(): void {
  refreshNotificationPermission();
  notificationOpen.value = true;
}

function showToasts(toasts: readonly Notice[]): void {
  const focused = document.activeElement;
  const toast = focused?.closest<HTMLElement>('[data-notification-toast]')?.dataset.notificationToast;
  notificationToasts.value = toasts;
  syncNotificationSummaries();
  if (!toast || openingToast === toast || toasts.some(row => row.notice_id === toast)) return;
  void nextTick(() => {
    if (retiring.value || (document.activeElement !== focused && document.activeElement !== document.body)) return;
    const button = notificationOpener.value ?? null;
    if (usable(button)) button.focus();
  });
}

function openNotificationPane(notice: Notice): void {
  if (!ready.value || !notifications.canOpen(notice)) return;
  notificationOpen.value = false;
  void nextTick(() => openNotificationTarget(notice, false, () => true, () => true));
}

const deliveryBlocked = computed(() => !ready.value || pending.value || modal.value !== null ||
  managementOpen.value || !!summaryOwner.value);

async function openNotificationTarget(
  notice: Notice, fromDesktop: boolean, ownsRoute: () => boolean, commitRoute: () => boolean,
): Promise<void> {
  const move = ++notificationMove, selection = selectionRevision, request = selectionRequest;
  const previous = selected.value, previousZoom = notificationZoom.value, connection = remote ? client.summaryConnection() : client.localManagementConnection();
  let committing = false, completed = false;
  const current = () => move === notificationMove && connection() && (committing || ownsRoute()) && ready.value &&
    !deliveryBlocked.value && (committing
      ? (selected.value === previous || selected.value === notice.pane_id) && selectionRevision === selection + 1 && selectionRequest === request + 1
        || selected.value === previous && selectionRevision === selection && selectionRequest === request
      : selected.value === previous && selectionRevision === selection && selectionRequest === request) &&
    notifications.canOpen(notice) && [...notificationView.value.waiting, ...notificationView.value.deferred].some(row => sameNotice(row, notice));
  const target = items.value.find(row => row.workspace.id === notice.workspace_id && row.pane.id === notice.pane_id && row.pane.content.kind === 'terminal');
  if (!target || !current()) return;
  notificationProvisional.value = notice;
  await nextTick();
  let lease: Awaited<ReturnType<Client['prepareNotification']>> | undefined;
  try {
    lease = await client.prepareNotification(notice, current, async (snapshot, renderCurrent) => {
      const stage = notificationStage.value;
      if (!stage || !current() || snapshot.header.pane_id !== notice.pane_id || snapshot.header.run_id !== notice.run_id) return false;
      const owns = () => stage === notificationStage.value && current() && renderCurrent();
      return await stage.apply(snapshot, owns) && owns() && !!stage.ready;
    });
    if (!current() || !await client.confirmNotification(notice, current) || !current()) return;
    // The final decision, selection and view ownership change occur in one turn.
    committing = true;
    if (!lease.promote()) return;
    openingToast = notice.notice_id;
    const routeCommitted = commitRoute();
    openingToast = null;
    if (!routeCommitted) return;
    notificationCommitting.value = move;
    const focus = focusRevision;
    const expectedRequest = request + 1, expectedSelection = selection + 1;
    const committed = () => connection() && ready.value && selectionRequest === expectedRequest &&
      selectionRevision === expectedSelection && selected.value === notice.pane_id && notifications.canOpen(notice);
    const moved = await choose(notice.pane_id, false, true, false, current, undefined, undefined, true);
    if (!moved || !committed() || status.value?.status !== 'running' || status.value.run_id !== notice.run_id) return;
    completed = true;
    notificationHistory.remove(notice);
    if (fromDesktop) window.focus();
    if (notificationCommitting.value === move) notificationCommitting.value = null;
    await nextTick();
    if (committed()) {
      void notifications.decide(notice, 'resolved');
      if (!managementOpen.value && focusRevision === focus) terminal.value?.focus();
    }
  } catch { /* A stale or unavailable target does not move focus or input. */ }
  finally {
    lease?.release();
    if (committing && !completed && selected.value === notice.pane_id && selectionRevision === selection + 1 && selectionRequest === request + 1) {
      notificationZoom.value = previousZoom;
      selected.value = previous;
      void client.view(terminalVisible.value, previous && terminalVisible.value.includes(previous) ? previous : null).catch(() => {});
    }
    if (notificationCommitting.value === move) notificationCommitting.value = null;
    if (move === notificationMove) notificationProvisional.value = null;
  }
}

function openDeliveredPane(notice: Notice, fromDesktop: boolean, current: () => boolean, commit: () => boolean): Promise<void> {
  return openNotificationTarget(notice, fromDesktop, current, commit);
}

const canOpenQuestions = computed(() => ready.value && pageVisible.value && !otherDialogOpen.value &&
  !props.controlsBlocked && modal.value === null && !pending.value);
watch([() => questionView.value.rows, canOpenQuestions], () => {
  const id = questions?.suggestion;
  if (id && canOpenQuestions.value) chooseQuestion(id);
}, { flush: 'post' });
const notificationZoom = ref<{ tab: UUID; pane: UUID; shared: UUID } | null>(null);
const visibleZoom = computed(() => {
  const tab = current.value?.tab, override = notificationZoom.value;
  return tab && override?.tab === tab.id && tab.zoomed_pane_id === override.shared ? override.pane : tab?.zoomed_pane_id ?? null;
});
const visible=computed(()=>current.value?(visibleZoom.value?[visibleZoom.value]:layoutPanes(current.value.tab.layout)):[]);
const visibleKey=computed(()=>visible.value.join(','));
const terminalVisible=computed(()=>visible.value.filter(id=>paneOf(id)?.content.kind==='terminal'));
const terminalVisibleKey=computed(()=>terminalVisible.value.join(','));
watch(() => [terminalVisibleKey.value, pageVisible.value, windowFocusRevision.value, notificationHistoryRows.value, ...paintedNotificationRuns.entries(), ...[...statuses.values()].map(value => `${value.pane_id}/${value.run_id}/${value.status}`)] as const, () => {
  if (document.visibilityState !== 'visible' || !document.hasFocus() || !ready.value) return;
  for (const row of notificationHistoryRows.value) {
    const status = statuses.get(row.notice.pane_id);
    if (row.notice.kind === 'completed' && terminalVisible.value.includes(row.notice.pane_id) && status?.status === 'running' && status.run_id === row.notice.run_id && paintedNotificationRuns.get(row.notice.pane_id) === row.notice.run_id && views.get(row.notice.pane_id)?.ready) notificationHistory.remove(row.notice);
  }
}, { flush: 'post' });
const tabViews=computed(()=>remote ? [] : current.value?.tab.views.filter(v=>v.target==='tab')??[]);
const displayAnchors=computed(()=>[...new Set([...visible.value,...tabViews.value.map(v=>v.pane_id)])]);
const catalogVisible=computed(()=>appOpen.value||visible.value.some(id=>paneOf(id)?.content.kind==='app')||!!current.value?.tab.views.some(v=>v.target==='tab'||visible.value.includes(v.pane_id))||!!modal.value&&['close_tab','close_pane'].includes(modal.value)&&protectedTab(target.value?.tab??null));
if (displays) watch(()=>[displayAnchors.value.join(','),phase.value],()=>displays.view(displayAnchors.value,{panel:true,band:true,actions:true,script_html:exactJSONSupported(),collapse:true}),{immediate:true});
if (apps && appOps) {
 watch(()=>[current.value?.workspace.id??null,catalogVisible.value,pageVisible.value,phase.value] as const,([workspace,visible,page])=>apps.view(workspace,visible&&page),{immediate:true});
 watch(()=>[phase.value,client.appGeneration] as const,([phase])=>{if(phase==='auth_required'){apps.reset();appOps.reset();appCatalog.value=null;}else appOps.setConnected(phase==='ready');},{immediate:true});
}
function protectedTab(id:UUID|null){const tab=items.value.find(i=>i.tab.id===id)?.tab;return !!tab&&(tab.views.length>0||tab.panes.some(p=>p.content.kind==='app'));}
const closeNeedsAppOwner=computed(()=>remote&&protectedTab(current.value?.tab.id??null));
const protectedWorkspace=computed(()=>!!current.value?.workspace.tabs.some(t=>t.views.length||t.panes.some(p=>p.content.kind==='app')));
const pendingViewClose=shallowRef<{id:UUID;workspace:UUID;tab:UUID;epoch:number}|null>(null);let closeRequest=0;
function closeView(id:UUID){if(remote)return;const c=current.value;if(!c||!c.tab.views.some(v=>v.id===id))return;pendingViewClose.value={id,workspace:c.workspace.id,tab:c.tab.id,epoch:client.appGeneration};appOpen.value=true;}
watch(()=>[pendingViewClose.value,appRevision.value,appOpen.value,current.value?.workspace.id,current.value?.tab.id,phase.value],async()=>{
 const request=pendingViewClose.value;
 if(!request)return;
 if(!appOpen.value||phase.value!=='ready'||request.epoch!==client.appGeneration||request.workspace!==current.value?.workspace.id||request.tab!==current.value?.tab.id){pendingViewClose.value=null;closeRequest++;return;}
 const catalog=apps?.catalog;if(!catalog)return;
 pendingViewClose.value=null;const token=++closeRequest;
 if(!catalog.instances.some(i=>i.instance_id===request.id&&i.kind==='view')){notice.value='ビューがなくなりました。現在の一覧を確認してください。';return;}
 await nextTick();if(token===closeRequest&&appOpen.value&&request.epoch===client.appGeneration&&request.workspace===current.value?.workspace.id&&request.tab===current.value?.tab.id)appManager.value?.requestChange({kind:'remove_view',instance_id:request.id});
});
function guardedTarget(t:Target){return protectedTab(t.tab);}
watch(appCatalog,catalog=>{const t=target.value;if(t&&catalog&&catalog.workspace_id===t.workspace&&t.appRevision===null&&modal.value&&['close_pane','close_tab'].includes(modal.value))target.value={...t,appRevision:catalog.source_revision,appEpoch:client.appGeneration};});
function layoutPanes(node:Layout):UUID[]{return node.kind==='pane'?[node.pane_id]:[...layoutPanes(node.first),...layoutPanes(node.second)];}
const displayLayout=computed<Layout|null>(()=>current.value?(visibleZoom.value?{kind:'pane',pane_id:visibleZoom.value}:current.value.tab.layout):null);
function paneOf(id:UUID){return current.value?.tab.panes.find(pane=>pane.id===id);}
function registerView(id:UUID,view:unknown){if(view)views.set(id,view as InstanceType<typeof PaneView>);else { views.delete(id); paintedNotificationRuns.delete(id); }}
watch(()=>[visibleKey.value,phase.value,client.appGeneration,...[...statuses].map(([pane,status])=>pane+'/'+status.run_id+'/'+status.status)].join('|'),()=>{
 const owners=new Map<UUID,UUID>();if(ready.value)for(const pane of terminalVisible.value){const status=statuses.get(pane);if(status?.run_id&&status.status==='running')owners.set(pane,status.run_id);}resizeQueue.view(owners,client.appGeneration);
});
const running=computed(()=>ready.value&&current.value?.pane.content.kind==='terminal'&&status.value?.status==='running');
interface PreviewOwner { connection: PreviewConnection; target: PreviewViewerTarget }
const previews = shallowReactive(new Map<UUID, PreviewOwner>());
const previewOpener = ref<HTMLButtonElement>();
const canOpenPreview = computed(() => running.value && !!status.value?.run_id && typeof crypto.randomUUID === 'function');
function openPreview(): void {
  const item = current.value, run = status.value?.run_id;
  if (!canOpenPreview.value || !item || !run || previews.has(item.pane.id)) return;
  try {
    previews.set(item.pane.id, {
      connection: client.previewConnection(client.appGeneration),
      target: { workspace_id: item.workspace.id, pane_id: item.pane.id, run_id: run, view_id: crypto.randomUUID() },
    });
  } catch (error) { client.report(error); }
}
function currentPreview(owner: PreviewOwner): boolean {
  const { pane_id: pane, workspace_id: workspace, run_id: run } = owner.target;
  const known = statuses.get(pane);
  return ready.value && owner.connection.epoch === client.appGeneration && owner.connection.binding === props.environment?.binding?.()
    && previews.get(pane) === owner && items.value.some(item => item.pane.id === pane && item.workspace.id === workspace && item.pane.content.kind === 'terminal')
    && (!known || (known.run_id === run && known.status === 'running'));
}
function previewController(owner: PreviewOwner, view: UUID): PreviewController | undefined {
  if (!currentPreview(owner)) return;
  if (remote) return props.previewOperator?.(view);
  return { connection: owner.connection, current: () => currentPreview(owner) };
}
async function closePreview(owner: PreviewOwner): Promise<void> {
  previews.delete(owner.target.pane_id);
  await nextTick();
  if (selected.value === owner.target.pane_id && usable(previewOpener.value ?? null)) previewOpener.value?.focus();
  else focusUI();
}
watch(() => [...previews.values()].filter(owner => !currentPreview(owner)), invalid => {
  for (const owner of invalid) previews.delete(owner.target.pane_id);
}, { flush: 'sync' });
const tabIndex=computed(()=>current.value?.workspace.tabs.findIndex(t=>t.id===current.value?.tab.id)??-1);
const phaseLabel=computed(()=>({auth_required:'ログインが必要です',connecting:'接続中',ready:'接続済み',reconnecting:'再接続中',protocol_error:'更新エラー',offline:'未接続'})[phase.value]);
const statusLabel=computed(()=>current.value?.pane.content.kind==='app'?'アプリ':({not_running:'停止中',running:'稼働中',exited:'終了',failed:'起動・入出力エラー'})[status.value?.status??'not_running']);
const launching=computed(()=>modal.value==='create'||modal.value==='add_tab'||modal.value==='split_right'||modal.value==='split_down');
const renaming=computed(()=>modal.value==='rename_tab'||modal.value==='rename_pane');
const modalTitle=computed(()=>({create:'ワークスペースを作成',delete:'ワークスペースを削除しますか？',stop:'端末を停止しますか？',add_tab:'タブを追加',split_right:'右に端末を分割',split_down:'下に端末を分割',rename_tab:'タブ名を変更',rename_pane:'ペイン名を変更',close_tab:'タブを閉じますか？',close_pane:'ペインを閉じますか？'})[modal.value??'create']);
function usable(element:HTMLElement|null):element is HTMLElement{return !!element?.isConnected&&!!element.getClientRects().length&&!element.matches(':disabled');}
function focusUI(){
 const tab=document.querySelector<HTMLElement>('[role=tab][aria-selected=true]');
 if(usable(createButton.value??null))createButton.value!.focus();else if(usable(tab))tab.focus();else document.querySelector<HTMLElement>('.app-shell button:not(:disabled),.app-shell select:not(:disabled)')?.focus();
}
function restoreOpener(){if(usable(opener))opener.focus();else focusUI();}
async function choose(pane:UUID|null,focusTerminal=true,user=true,recover=true,scope?:()=>boolean, beforeReady?:()=>void, confirmSelection?:()=>Promise<boolean>, localNotificationZoom=false):Promise<boolean>{
 const previous=selected.value;if(user)selectionRevision++;const request=++selectionRequest,focusBefore=focusRevision;
 const navigation=forkNavigation.value;
 if(navigation&&navigation.request!==request)cancelForkNavigation(navigation);
 const epoch=client.appGeneration,binding=props.environment?.binding?.();
 const currentRequest = () => request === selectionRequest && epoch === client.appGeneration && binding === props.environment?.binding?.();
 const currentScope = () => currentRequest() && (scope?.() ?? true);
 try{
  if (scope && !currentScope()) return false;
  if(pane&&!items.value.some(item=>item.pane.id===pane)){
   if(scope)return false;
   await client.refreshState();
  }
  if(request!==selectionRequest || scope && !currentScope())return false;
  let item=items.value.find(item=>item.pane.id===pane);
  if(!user&&unconfirmedForkChild&&item&&(item.tab.zoomed_pane_id??item.pane.id)===unconfirmedForkChild){
   item=automaticForkFallback(null);
   pane=item?.pane.id??null;
  }
  if(pane&&!item)throw new OperationError('not_found');
  if (item && user) workspaceUnavailable.value = false;
  if(item?.tab.zoomed_pane_id&&item.tab.zoomed_pane_id!==pane&&!localNotificationZoom){
   if(!user){pane=item.tab.zoomed_pane_id;item=items.value.find(item=>item.pane.id===pane);}
   else{
    if (scope && !currentScope()) return false;
    await client.edit({op:'zoom_pane',pane_id:item.tab.zoomed_pane_id,enabled:false});
    if (scope && !currentScope()) return false;
    await client.refreshState(scope ? currentScope : undefined);
    if(request!==selectionRequest)return false;
   }
  }
  if (confirmSelection && !await confirmSelection()) return false;
  if (scope && !currentScope()) return false;
  if (user && !confirmSelection) unconfirmedForkChild = undefined;
  notificationZoom.value = localNotificationZoom && item?.tab.zoomed_pane_id && pane && item.tab.zoomed_pane_id !== pane
    ? { tab: item.tab.id, pane, shared: item.tab.zoomed_pane_id } : null;
  selected.value=pane;
  requestedView=terminalVisibleKey.value+'/'+(pane??'');
  const shown=client.view(terminalVisible.value,pane&&terminalVisible.value.includes(pane)?pane:null);
  if(currentScope())beforeReady?.();
  await shown;await nextTick();
  const accepted=ready.value&&currentScope();
  if(accepted&&focusTerminal&&!managementOpen.value&&focusBefore===focusRevision)terminal.value?.focus();
  return accepted;
 }catch(error){
  if (scope && !currentScope()) return false;
  if(error instanceof OperationError&&error.code==='not_found'&&request===selectionRequest){
   const candidates=items.value.filter(item=>item.pane.id!==pane),next=recover?(candidates.find(item=>item.pane.id===previous)??candidates[0])?.pane.id??null:null;
   if (recover || !candidates.some(item => item.pane.id === previous)) await choose(next,focusTerminal,false,false);
  }
  client.report(error);
  return false;
 }
}
function activate(pane:UUID,focus:boolean){if(pane!==selected.value||focus)void choose(pane,focus);}
function chooseListedPane(pane: UUID): boolean {
  const target = items.value.find(item => item.pane.id === pane);
  if (!target || managementOpen.value || !ready.value || pending.value) return false;
  if (target.workspace.id === current.value?.workspace.id) {
    void choose(pane);
    return true;
  }
  emit('navigateWorkspace', target.workspace.id, pane);
  return false;
}
function chooseMobilePane(event: Event): void {
  const input = event.target as HTMLSelectElement;
  if (!chooseListedPane(input.value)) input.value = selected.value ?? '';
}
function chooseTab(id:UUID){const tab=current.value?.workspace.tabs.find(t=>t.id===id);if(tab)void choose(tab.zoomed_pane_id??tab.focused_pane_id,false);}
watch(()=>visibleKey.value+';'+terminalVisibleKey.value+'/'+(selected.value??''),()=>{
 // A removed local selection temporarily has no tab. Let items repair it
 // before publishing a view; otherwise surviving panes are needlessly drained.
 if(selected.value&&!current.value&&items.value.length)return;
 if(selected.value&&current.value&&!visible.value.includes(selected.value)){
  show('view_changed');void choose(visible.value[0]??null,false,false);return;
 }
 const key=terminalVisibleKey.value+'/'+(selected.value??'');if(key===requestedView)return;requestedView=key;
 void client.view(terminalVisible.value,selected.value&&terminalVisible.value.includes(selected.value)?selected.value:null).catch(error=>client.report(error));
});
watch(items,(values,before)=>{
 if (initialWorkspace && state.value) {
  const requested = workspacePane(initialWorkspace);
  initialWorkspace = null;
  workspaceUnavailable.value = !requested;
  if (requested) void choose(requested, false, false, false);
  return;
 }
 if (workspaceUnavailable.value) return;
 if(selected.value&&values.some(i=>i.pane.id===selected.value))return;
 const removed=before?.find(item=>item.pane.id===selected.value),active=document.activeElement;
 const guardedRemoval=!!removed&&(removed.tab.views.length>0||removed.tab.panes.some(pane=>pane.content.kind==='app'));
 const preserveFocus=guardedRemoval&&active instanceof HTMLElement&&active!==document.body&&!active.closest(`[data-pane-id="${removed!.pane.id}"]`);
 const focus=state.value?.snapshot.focus?.pane_id;
 const next=values.find(i=>i.pane.id===focus)?.pane.id??values[0]?.pane.id??null;
 void choose(next,!preserveFocus,false).then(()=>{if(!next&&!preserveFocus)focusUI();});
});
function rememberTerminalFocus(): void {
 if(selected.value&&(document.activeElement as HTMLElement)?.closest('.terminal-host'))reconnectFocus={pane:selected.value,revision:focusRevision};
}
watch(phase,value=>{
 if(value==='auth_required'){workOpen.value=false;filesOpen.value=false;appOpen.value=false;extensionOpen.value=false;registrationOpen.value=false;displaySettingsOpen.value=false;reconnectFocus=null;if(modal.value)closeModal(false);}
 if(value==='reconnecting')rememberTerminalFocus();
 if(value==='ready'&&reconnectFocus){const intent=reconnectFocus;reconnectFocus=null;if(selected.value===intent.pane&&focusRevision===intent.revision)void choose(intent.pane,true,false);}
});
function reconnect(){
 if (remote) { emit('reconnect'); return; }
 if(selected.value)reconnectFocus={pane:selected.value,revision:focusRevision};
 void client.start();
}
async function login(token:string){loginBusy.value=true;notice.value='';try{await client.login(token);}catch(error){client.report(error);}finally{loginBusy.value=false;}}
async function logout(){
 if (remote) { emit('logout'); return; }
 try{await client.logout();}catch(error){client.report(error);}
}
function openModal(kind:Modal,paneId:UUID|null=null){
 const c=paneId?items.value.find(i=>i.pane.id===paneId):current.value;
 if(!ready.value||pending.value||managementOpen.value||kind!=='create'&&!c)return;
 if(remote&&(kind==='close_tab'||kind==='close_pane')&&protectedTab(c?.tab.id??null))return;
 if(kind==='delete'&&c?.workspace.tabs.some(t=>t.views.length||t.panes.some(p=>p.content.kind==='app'))){notice.value='アプリと追加ビューを先に閉じてから削除してください。';return;}
 opener=document.activeElement as HTMLElement;notice.value='';modal.value=kind;
 target.value=c?{workspace:c.workspace.id,tab:c.tab.id,pane:c.pane.id,name:kind.includes('tab')?(c.tab.label||`タブ ${tabIndex.value+1}`):(paneCaption(c.pane)),count:c.tab.panes.length,paneIds:c.tab.panes.map(p=>p.id),lastTab:c.workspace.tabs.length===1,appRevision:appCatalog.value?.workspace_id===c.workspace.id?appCatalog.value.source_revision:null,appEpoch:client.appGeneration}:null;
 cwd.value=kind==='create'?'':c?(c.pane.content.kind==='terminal'?c.pane.content.cwd:c.workspace.cwd):'';shell.value=kind==='create'?'/bin/sh':c?.pane.content.kind==='terminal'?c.pane.content.shell:'/bin/sh';label.value=kind==='rename_tab'?c?.tab.label??'':c?.pane.label??'';
 void nextTick().then(()=>{dialog.value?.showModal();if(launching.value)cwdInput.value?.focus();else if(renaming.value){nameInput.value?.focus();nameInput.value?.select();}else cancelButton.value?.focus();});
}
function closeModal(restore=true){dialog.value?.close();modal.value=null;cwd.value='';shell.value='/bin/sh';label.value='';if(restore)restoreOpener();closedFocusRevision=focusRevision;}
function dialogClosed(event:Event){if(event.target===dialog.value&&!dialog.value?.open)modal.value=null;}
function currentTarget(t:Target,kind:Modal):boolean{
 if(kind==='delete')return workspaces.value.some(w=>w.id===t.workspace);
 if(kind==='add_tab')return workspaces.value.some(w=>w.id===t.workspace);
 if(kind==='close_tab'||kind==='rename_tab')return items.value.some(i=>i.tab.id===t.tab);
 return items.value.some(i=>i.pane.id===t.pane);
}
function updateCloseTarget(t:Target):boolean {
 const workspace=workspaces.value.find(w=>w.id===t.workspace),tab=workspace?.tabs.find(tab=>tab.id===t.tab);
 if(!workspace||!tab)return false;
 const ids=tab.panes.map(p=>p.id),same=ids.length===t.paneIds.length&&ids.every(id=>t.paneIds.includes(id));
 if(!same&&target.value?.tab===t.tab)target.value={...t,count:ids.length,paneIds:ids,lastTab:workspace.tabs.length===1};
 return same;
}
async function confirm(){
 if(!modal.value||pending.value||!ready.value)return;
 const kind=modal.value,t=target.value,revision=selectionRevision,initialFocus=focusRevision,submittedFrom=document.activeElement as HTMLElement;
 const epoch=client.appGeneration,binding=props.environment?.binding?.();
 const currentBinding=()=>!remote||epoch===client.appGeneration&&binding===props.environment?.binding?.();
 const createCwd=cwd.value,createShell=shell.value,name=label.value;let focusResult:UUID|null=null,focusResultRevision=0,completed=false;
 pending.value=true;notice.value='';
 try{
  if(kind!=='create'&&(!t||!currentTarget(t,kind)))throw new OperationError('not_found');
  if(kind==='close_tab'&&!updateCloseTarget(t!))throw new OperationError('target_changed');
  let pane:UUID|null=null;
  if((kind==='close_tab'||kind==='close_pane')&&t&&guardedTarget(t)){
   if(!apps||!appOps)throw new OperationError('unsupported');
   const catalog=apps.catalog;if(!catalog||catalog.workspace_id!==t.workspace||t.appRevision!==catalog.source_revision||t.appEpoch!==client.appGeneration){if(catalog)target.value={...t,appRevision:catalog.source_revision,appEpoch:client.appGeneration};throw new OperationError('target_changed');}
   appOps.submit(crypto.randomUUID(),{kind:'config',expected_revision:catalog.source_revision,change:kind==='close_tab'?{kind:'close_tab',tab_id:t.tab}:{kind:'close_pane',pane_id:t.pane}});notice.value='閉じる操作を一度送信しました。アプリ/ビューで結果を確認できます。';
  }
  else if(kind==='create'){pane=(await client.create(createCwd,createShell)).pane_id;}
  else if(kind==='delete'){await client.remove(t!.workspace);}
  else if(kind==='stop'){if(selected.value!==t!.pane)throw new OperationError('conflict');await client.stopPane(t!.pane);}
  else {
   let edit:WorkspaceEdit;
   switch(kind){
    case 'add_tab':edit={op:'add_tab',workspace_id:t!.workspace,cwd:createCwd,shell:createShell};break;
    case 'split_right':case 'split_down':edit={op:'split_pane',pane_id:t!.pane,direction:kind==='split_right'?'right':'down',ratio:0.5,cwd:createCwd,shell:createShell};break;
    case 'rename_tab':edit={op:'rename_tab',tab_id:t!.tab,label:name};break;
    case 'rename_pane':edit={op:'rename_pane',pane_id:t!.pane,label:name===''?null:name};break;
    case 'close_tab':edit={op:'close_tab',tab_id:t!.tab,expected_pane_ids:[...t!.paneIds]};break;
    case 'close_pane':edit={op:'close_pane',pane_id:t!.pane};break;
   }
   const result=await client.edit(edit);if('pane_id' in result)pane=result.pane_id;
  }
  if(!currentBinding())throw new OperationError('outcome_unknown');
  completed=true;const wasOpen=modal.value===kind;
  if(wasOpen)closeModal(false);
  if(pane&&revision===selectionRevision&&ready.value&&(wasOpen||focusRevision===closedFocusRevision)){focusResultRevision=focusRevision;if(selected.value!==pane)await choose(pane,true,false);focusResult=pane;}
  else if(!wasOpen)notice.value='操作が完了しました。一覧を更新しました。';
 }catch(error){
  if(currentBinding()&&kind==='close_tab'&&t&&error instanceof OperationError&&error.code==='conflict'){
   try{await client.refreshState();updateCloseTarget(t);show('target_changed');}catch(refreshError){client.report(refreshError);}
  }else client.report(error);
 }
 finally{
  pending.value=false;await nextTick();
  if(currentBinding()&&modal.value===kind&&dialog.value?.open&&!dialog.value.contains(document.activeElement)){
   if(usable(submittedFrom)&&dialog.value.contains(submittedFrom))submittedFrom.focus();
   else (launching.value?cwdInput.value:renaming.value?nameInput.value:cancelButton.value)?.focus();
  }
  if(currentBinding()&&modal.value===null){
   if(focusResult&&selected.value===focusResult&&revision===selectionRevision&&focusRevision===focusResultRevision)terminal.value?.focus();
   else if(completed&&(kind==='close_tab'||kind==='close_pane'||kind==='delete')&&revision===selectionRevision&&ready.value&&focusRevision===closedFocusRevision){if(selected.value)terminal.value?.focus();else focusUI();}
   else if(revision===selectionRevision&&(focusRevision===initialFocus||focusRevision===closedFocusRevision))restoreOpener();
   else if(!selected.value&&document.activeElement===document.body)focusUI();
  }
 }
}
async function moveTab(delta:number){
 const c=current.value;if(!c||!ready.value||pending.value)return;
 const index=tabIndex.value;if(index+delta<0||index+delta>=c.workspace.tabs.length)return;
 const focused=document.activeElement as HTMLElement,revision=selectionRevision,focusBefore=focusRevision;
 const anchor=delta<0?c.workspace.tabs[index-1]!.id:c.workspace.tabs[index+2]?.id??null;
 let moved=false;pending.value=true;notice.value='';try{await client.edit({op:'move_tab',tab_id:c.tab.id,before_id:anchor});moved=true;}catch(error){client.report(error);}finally{pending.value=false;await nextTick();if(revision===selectionRevision&&focusBefore===focusRevision){if(moved)document.getElementById(`tab-${c.tab.id}`)?.focus();else if(usable(focused))focused.focus();}}
}
async function start(){
 if(!selected.value||pending.value||current.value?.pane.content.kind!=='terminal')return;
 const pane=selected.value,revision=selectionRevision,focusBefore=focusRevision,epoch=client.appGeneration;
 pending.value=true;
 try{await client.startPane(pane);}catch(error){client.report(error);}finally{
  pending.value=false;await nextTick();
  if(pane===selected.value&&revision===selectionRevision&&focusBefore===focusRevision&&ready.value&&(!remote||epoch===client.appGeneration))terminal.value?.focus();
 }
}
function inputBlocked(){return managementOpen.value||modal.value||pending.value||!!forkNavigation.value||historyNavigation.value||notificationCommitting.value!==null||
 selected.value===unconfirmedForkChild||!!arrangementRecord.value && ['sending','unknown','checking','restoring'].includes(arrangementRecord.value.stage) && selected.value===arrangementRecord.value.projection.selected_pane_id||!ready.value||retiring.value;}
function input(pane:UUID,bytes:Uint8Array,guard?:()=>boolean){if(inputBlocked())return;try{client.input(pane,bytes,guard);}catch(error){client.report(error);}}
function clipboardImage(pane:UUID,request:ClipboardImageInput){
  if(inputBlocked())return;
  try{client.inputClipboardImage(pane,request);}catch(error){client.report(error);}
}
function fileOwner(pane:UUID,run:UUID){
  const owner=client.droppedFileOwner(pane,run), revision=selectionRevision;
  return owner ? ()=>owner()&&revision===selectionRevision&&!inputBlocked() : null;
}
function droppedFile(pane:UUID,request:DroppedFileInput){
  if((remote && !props.capabilities?.includes('dropped-file-upload-v1'))||inputBlocked()||request.scope.aborted)return;
  const admit=(selected?:Promise<boolean>)=>{
    try{client.inputDroppedFile(pane,{...request,selected});}catch(error){client.report(error);}
  };
  if(selected.value===pane){
    views.get(pane)?.focus();
    admit();
    return;
  }
  const generation=client.appGeneration, focusAtDrop=focusRevision;
  // Selection may take time to reconcile. Only its own final autofocus can
  // transfer the drop's focus ownership to the newly selected terminal.
  const current=()=>!inputBlocked()&&!request.scope.aborted&&client.appGeneration===generation
    && focusRevision===focusAtDrop&&terminalVisible.value.includes(pane)&&statuses.get(pane)?.run_id===request.run;
  let settle!:(chosen:boolean)=>void;
  const chosen=new Promise<boolean>(resolve=>{settle=resolve;});
  void choose(pane,true,true,false,current,()=>admit(chosen)).then(settle);
}
async function resizeSplit(split:UUID,ratio:number){if(pending.value||!ready.value)return;pending.value=true;try{await client.edit({op:'resize_split',split_id:split,ratio});}catch(error){client.report(error);}finally{pending.value=false;}}
async function zoom(){notificationZoom.value=null;const c=current.value;if(!c||pending.value||!ready.value)return;const pane=c.pane.id,revision=selectionRevision,focusBefore=focusRevision,trigger=document.activeElement as HTMLElement;pending.value=true;try{await client.edit({op:'zoom_pane',pane_id:pane,enabled:c.tab.zoomed_pane_id===null});}catch(error){client.report(error);}finally{pending.value=false;await nextTick();if(pane===selected.value&&revision===selectionRevision&&focusBefore===focusRevision&&ready.value&&usable(trigger))trigger.focus();}}
const focusChanged=()=>{focusRevision++;};
const visibilityChanged = () => {
  pageVisible.value = document.visibilityState === 'visible';
  delivery.screenChanged();
  if (pageVisible.value) refreshNotificationPermission();
};
function hideNotificationPage(): void {
  notificationPageHidden = true;
  delivery.update(emptyNotificationView);
}
function showNotificationPage(): void {
  if (!notificationPageHidden) return;
  notificationPageHidden = false;
  delivery.update(notificationView.value);
  refreshNotificationPermission();
}
let retirement: Promise<void> | null = null;
function retire(): Promise<void> {
  if (retirement) return retirement;
  paneOperations.clear();
  const attempt = forkAttempt.value;
  if (attempt?.notification) {
    const result = attempt.notification.pending ? { status: 'unavailable' } as const : forkNoticeDisplay.value;
    if (result) emit('localForkNoticeRetired', result);
  }
  if (attempt) releaseFork(attempt);
  retiring.value = true;
  invalidateForkPreview();
  window.removeEventListener('beforeunload', beforeUnload);
  window.removeEventListener('focus', windowFocused);
  window.removeEventListener('storage', notificationStorageChanged);
  window.removeEventListener('pagehide', hideNotificationPage);
  window.removeEventListener('pageshow', showNotificationPage);
  permissionRequest++;
  hideNotificationPage();
  document.removeEventListener('visibilitychange', visibilityChanged);
  document.removeEventListener('focusin', focusChanged);
  resizeQueue.dispose();
  displayFocus?.dispose();
  client.dispose();
  views.clear();
  retainedRuns.clear();
  retirement = Promise.allSettled([
    agents?.dispose(), work?.dispose(), files?.dispose(), fileOps?.dispose(), apps?.dispose(),
    appOps?.dispose(), appManager.value?.dispose(), displays?.dispose(),
  ]).then(() => {});
  return retirement;
}
function resume(): void {
  if (!retiring.value) void client.start();
}
function suspend(): void {
  if (!remote || retiring.value) return;
  rememberTerminalFocus();
  client.dispose();
}
function setMachineOverview(enabled: boolean): void {
  if (!retiring.value) client.setMachineOverview(enabled);
}
function retryMachineOverview(): void {
  if (!remote && !retiring.value) client.retryMachineOverview();
}
function canLeave(): boolean {
  return !retiring.value && !pending.value && modal.value === null && !localDialogOpen.value && !fileOps?.busy;
}
function protection(): WorkspaceProtection {
  const operations: PendingOperation[] = [];
  const file = fileOps?.result;
  if (file && (file.phase === 'sent' || file.phase === 'unknown' ||
    file.phase === 'known' && file.receipt && (!fileTerminal(file.receipt.state) || file.receipt.state === 'unknown'))) {
    operations.push({ kind: 'file', id: file.document_id });
  }
  for (const value of appRecords.value) {
    if (value.sending || value.uncertain || value.attempted && value.record && !appOperationSettled(value.record)) {
      operations.push({ kind: 'app', id: value.id });
    }
  }
  for (const value of displayOperations.value) {
    if (value.needsTracking) operations.push({ kind: 'display', id: value.id });
  }
  return { canSwitch: canLeave(), draft: fileOps?.document?.dirty ?? false, operations };
}
function workspaceChoices() {
  return workspaces.value.map(workspace => {
    const label = workspace.label || workspace.cwd;
    return {
      workspace_id: workspace.id, label: [...label].slice(0, 128).join(''),
      label_truncated: [...label].length > 128,
      tab_count: workspace.tabs.length, pane_count: workspace.tabs.reduce((total, tab) => total + tab.panes.length, 0),
    };
  });
}
function workspacePane(id: UUID): UUID | null {
  const workspace = workspaces.value.find(item => item.id === id);
  const tab = workspace?.tabs.find(item => item.id === workspace.active_tab_id);
  return tab?.zoomed_pane_id ?? tab?.focused_pane_id ?? null;
}
async function selectWorkspace(id: UUID, discard: boolean, explicitPane: UUID | null = null, focus = false, scope?: () => boolean): Promise<boolean> {
  const pane = explicitPane ?? workspacePane(id);
  if (!pane || !ready.value || scope && !scope()) return false;
  if (explicitPane && !items.value.some(item => item.workspace.id === id && item.pane.id === explicitPane)) return false;
  if (current.value?.workspace.id === id && (!explicitPane || current.value.pane.id === explicitPane)) return true;
  workspaceUnavailable.value = false;
  const previous = selected.value, request = selectionRequest + 1;
  const accepted = await choose(pane, focus, explicitPane !== null, false, scope);
  const selectedWorkspace = accepted && current.value?.workspace.id === id;
  if (selectedWorkspace && discard) fileOps?.clearDocument();
  if (!selectedWorkspace && (!scope || scope()) && !retiring.value && request === selectionRequest && selected.value === pane &&
    (previous === null || items.value.some(item => item.pane.id === previous))) {
    void choose(previous, false, false, false);
  }
  return selectedWorkspace;
}
function graphScope(epoch: number): boolean {
  return !remote && ready.value && !retiring.value && client.appGeneration === epoch;
}
const paneOperation=shallowRef<GraphPaneOperation|null>(null);
let paneRefreshed:string|null=null;
const paneOperations=new GraphPaneOperations({
  add:(request,current,attempted)=>client.graphPaneAdd(request,current,attempted),
  receipt:(request,current)=>client.graphPaneReceipt(request,current),
  continue:(request,attempt,current,attempted)=>client.graphPaneContinue(request,attempt,current,attempted),
},()=>{
  const op=paneOperations.value;
  paneOperation.value=op?{...op}:null;
  const location=op?.receipt?.location;
  const refreshKey=location ? `${location.pane_id}:${op?.receipt?.phase}:${op?.receipt?.name_result?.status ?? ''}` : null;
  if(refreshKey && refreshKey!==paneRefreshed && graphOpen.value){paneRefreshed=refreshKey;void refreshGraph();}
});
watch(phase,value=>{if(value==='auth_required'){paneOperations.clear();paneRefreshed=null;}}, {flush:'sync'});
function paneOptions(workspace:UUID,tab:UUID,current:()=>boolean) {
  return client.graphPaneOptions(workspace,tab,()=>graphOpen.value&&current());
}
function addGraphPane(request:PaneAdd,current:()=>boolean):Promise<GraphPaneAddResult> {
  return paneOperations.add(request,()=>graphOpen.value&&current());
}
function refreshGraphPane(current:()=>boolean):Promise<void> {
  return paneOperations.refresh(()=>graphOpen.value&&current());
}
function continueGraphPane(current:()=>boolean):Promise<void> {
  return paneOperations.continue(()=>graphOpen.value&&current());
}
function graphCurrent(epoch: number, generation: number): boolean {
  return graphScope(epoch) && graphOpen.value && generation === graphGeneration;
}
function queueGraphForkOrigins(revision: number, force = false): void {
  const known = Math.max(graphForkQuery.value?.minimum ?? -1, graphForkOrigins.value?.revision ?? -1);
  if (!force && revision <= known) return;
  graphForkQuery.value = { minimum: Math.max(0, revision, known) };
}
async function refreshGraphForkOrigins(): Promise<void> {
  const query = graphForkQuery.value;
  const epoch = client.appGeneration;
  const current = () => graphOpen.value && graphForkQuery.value === query && graphScope(epoch);
  if (activeGraphForkRead || !query || !current()) return;
  const read = Symbol();
  activeGraphForkRead = read;
  try {
    const result = await client.localGraphForkOrigins(current);
    if (!current()) return;
    graphForkOriginsUnavailable.value = result.revision < query.minimum;
    if (!graphForkOriginsUnavailable.value) graphForkOrigins.value = result;
  } catch (error) {
    if (!graphAuthLost(error, current) && current()) graphForkOriginsUnavailable.value = true;
  } finally {
    if (activeGraphForkRead === read) {
      activeGraphForkRead = undefined;
      if (graphForkQuery.value !== query) void refreshGraphForkOrigins();
    }
  }
}
watch(graphForkQuery, () => { void refreshGraphForkOrigins(); });
function adoptGraphArrangement(placement: GraphArrangement): boolean {
  if (placement.revision < graphRevision) return false;
  graphRevision = placement.revision;
  queueGraphForkOrigins(placement.revision);
  graphFallbackRevision = undefined;
  graphFallback.value = undefined;
  graphPlacement.value = placement;
  return true;
}
function readGraphArrangement(current: () => boolean): Promise<GraphArrangement> {
  graphReadbackPending.value = false;
  return client.localGraphArrangement(current);
}

async function refreshGraph(minimum?: number): Promise<void> {
  const epoch = client.appGeneration;
  if (!graphOpen.value || !graphScope(epoch) || graphMoving.value) return;
  const generation = ++graphGeneration;
  const current = () => graphCurrent(epoch, generation);
  graphChecking.value = false;
  graphPassiveLoading.value = minimum !== undefined &&
    (graphPlacement.value !== undefined || graphFallback.value !== undefined);
  graphLoading.value = true;
  graphError.value = '';
  if (minimum === undefined) graphFallback.value = undefined;
  try {
    const placement = await readGraphArrangement(current);
    if (current() && (placement.revision < (minimum ?? 0) || !adoptGraphArrangement(placement))) {
      graphError.value = '古い配置を破棄しました。更新してください。';
    }
  } catch (error) {
    if (!current() || graphAuthLost(error, current)) return;
    if (minimum !== undefined && graphPlacement.value) {
      graphError.value = '確定した配置を確認できませんでした。更新してください。';
      return;
    }
    const fallbackMessage = '位置を読み込めませんでした。現在のペインを一覧表示します。';
    if (minimum !== undefined && graphFallback.value !== undefined) {
      graphError.value = fallbackMessage;
      return;
    }
    graphFallbackRevision = Math.max(0, graphRevision, graphObservedRevision);
    graphRevisionHint.value = -1;
    graphReadbackPending.value = false;
    try {
      const rows = await client.graphLocal(current);
      if (current()) {
        graphPlacement.value = undefined;
        graphFallback.value = rows;
        graphError.value = fallbackMessage;
      }
    } catch (fallback) {
      if (graphAuthLost(fallback, current)) return;
      if (current()) {
        graphPlacement.value = undefined;
        graphError.value = '連携グラフを読み込めませんでした。';
      }
    }
  } finally {
    if (current()) {
      graphPassiveLoading.value = false;
      graphLoading.value = false;
    }
  }
}
function graphSettingsRevision(revision: number, source?: 'event' | 'watch'): void {
  graphObservedRevision = Math.max(graphObservedRevision, revision);
  queueGraphForkOrigins(revision);
  if (graphFallbackRevision !== undefined) {
    if (revision <= graphFallbackRevision || (!source && graphFallback.value !== undefined)) return;
    graphFallbackRevision = revision;
    if (!source || (source === 'watch' && graphFallback.value === undefined)) return;
  }
  if (revision > graphRevision) graphRevisionHint.value = Math.max(graphRevisionHint.value, revision);
}
watch([graphMoving, graphLoading, graphChecking, graphDraftActive, graphRevisionHint, graphReadbackPending], () => {
  if (!graphOpen.value || graphMoving.value || graphLoading.value || graphChecking.value || graphDraftActive.value
    || (graphPlacement.value === undefined && graphFallback.value === undefined)) return;
  if (!graphReadbackPending.value && graphRevisionHint.value <= graphRevision) return;
  const minimum = Math.max(graphRevision, graphRevisionHint.value);
  graphRevisionHint.value = -1;
  void refreshGraph(minimum);
});

function graphAuthLost(error: unknown, current: () => boolean): boolean {
  if (current() && error instanceof OperationError && error.code === 'authentication_required') {
    closeGraph(false);
    return true;
  }
  return false;
}

async function moveGraph(intent: GraphMovement): Promise<void> {
  const placement = graphPlacement.value;
  if (!placement || graphLoading.value || graphChecking.value || graphMoving.value
      || intent.base_revision !== placement.revision || !sameMovementOrigin(intent, placement)) return;
  const epoch = client.appGeneration, generation = ++graphGeneration;
  const current = () => graphCurrent(epoch, generation);
  if (!current()) return;

  graphMoving.value = true;
  graphError.value = '';
  const reread = async (): Promise<GraphArrangement | undefined> => {
    graphRecovering.value = true;
    try {
      const latest = await readGraphArrangement(current);
      if (current() && adoptGraphArrangement(latest)) return latest;
    } catch (error) {
      graphAuthLost(error, current);
    } finally {
      if (current()) graphRecovering.value = false;
    }
  };
  const recoverUnknown = async (): Promise<void> => {
    const latest = await reread();
    if (current()) graphError.value = latest
      ? '保存結果が不明のため、現在の配置を読み直しました。'
      : '保存結果を確認できませんでした。更新してください。';
  };

  try {
    let revision = intent.base_revision;
    for (let attempt = 0; attempt < 2 && current(); attempt++) {
      try {
        const committed = await client.localGraphArrangement(current, {
          base_revision: revision, moves: intent.moves,
          worktree_key: intent.scope?.kind === 'worktree' ? intent.scope.key : undefined,
        });
        if (current() && (committed.revision !== revision + 1 || !adoptGraphArrangement(committed))) {
          await recoverUnknown();
        }
        return;
      } catch (error) {
        if (!current() || graphAuthLost(error, current)) return;
        const code = error instanceof OperationError ? error.code : null;
        if (code === 'revision_conflict') {
          const latest = await reread();
          if (!current()) return;
          if (latest && attempt === 0 && latest.revision > revision && sameMovementOrigin(intent, latest)) {
            revision = latest.revision;
            continue;
          }
          graphError.value = latest
            ? '別の画面で配置が変更されました。現在の位置を確認してください。'
            : '現在の配置を読み込めませんでした。更新してください。';
          return;
        }
        if (code === 'outcome_unknown' || error instanceof ProtocolError) {
          await recoverUnknown();
          return;
        }
        graphError.value = code === 'frame_overlap'
          ? '囲いを重ねずに移せる位置がありません。'
          : '配置を保存できませんでした。更新してください。';
        return;
      }
    }
  } finally {
    if (current()) graphMoving.value = false;
  }
}

function graphLinkConnection(): GraphLinkConnection {
  const epoch = client.appGeneration;
  const live = (current: () => boolean) => () => graphScope(epoch) && graphOpen.value && current();
  const withAuthority = async <T>(current: () => boolean, request: (check: () => boolean) => Promise<T>): Promise<T> => {
    const check = live(current);
    try {
      return await request(check);
    } catch (error) {
      graphAuthLost(error, check);
      throw error;
    }
  };
  return {
    request: (current, patch, sent) => withAuthority(current, check => client.graphLinkSettings(check, patch, sent)),
    terminals: current => withAuthority(current, check => client.graphLocal(check)),
    history: (link, current) => withAuthority(current, check => client.graphLinkHistory(link, check)),
    watch: (current, deliver) => {
      const check = live(current);
      return client.watchGraphRuns(check, update => {
        if (update.kind === 'authentication_required') {
          if (check()) closeGraph(false);
        } else deliver(update);
      });
    },
  };
}
function openGraph(): void {
  if (!graphScope(client.appGeneration) || pending.value || modal.value !== null || managementOpen.value) return;
  client.discardInput();
  graphOpen.value = true;
  void refreshGraph();
  watchGraphRevision();
  queueGraphForkOrigins(0);
}

function watchGraphRevision(): void {
  const epoch = client.appGeneration;
  const current = () => graphScope(epoch) && graphOpen.value;
  stopGraphRevisionWatch?.();
  stopGraphRevisionWatch = client.watchGraphRevision(current, (update, source) => {
    if (!current()) return;
    if (update.kind === 'authentication_required') {
      closeGraph(false);
      return;
    }
    graphRevisionUnavailable.value = update.kind === 'unavailable';
    if (update.kind === 'readback_required') {
      const revision = graphForkOrigins.value?.revision ?? 0;
      graphForkOrigins.value = undefined;
      queueGraphForkOrigins(revision, true);
    }
    // A live event can invalidate the placement while the fallback list loads.
    // The watch acknowledgement only reports the initial state during that window.
    if (update.kind === 'readback_required' &&
      (source === 'event' || graphFallbackRevision === undefined || graphFallback.value !== undefined)) {
      graphReadbackPending.value = true;
    }
    if (update.kind === 'current') graphSettingsRevision(update.revision, source ?? 'watch');
  });
}

function refreshGraphManually(): void {
  void refreshGraph();
  queueGraphForkOrigins(graphObservedRevision, true);
  if (graphRevisionUnavailable.value) watchGraphRevision();
}
function closeGraph(returnFocus = true): void {
  if (!graphOpen.value) return;
  const generation = ++graphGeneration, epoch = client.appGeneration;
  client.discardInput();
  graphOpen.value = false;
  stopGraphRevisionWatch?.();
  stopGraphRevisionWatch = undefined;
  graphChecking.value = false;
  graphLoading.value = false;
  graphPassiveLoading.value = false;
  graphMoving.value = false;
  graphRecovering.value = false;
  graphDraftActive.value = false;
  graphReadbackPending.value = false;
  graphRevisionUnavailable.value = false;
  graphRevisionHint.value = -1;
  graphPlacement.value = undefined;
  graphFallback.value = undefined;
  graphForkQuery.value = undefined;
  activeGraphForkRead = undefined;
  graphForkOrigins.value = undefined;
  graphForkOriginsUnavailable.value = false;
  graphRevision = -1;
  graphObservedRevision = -1;
  graphFallbackRevision = undefined;
  graphError.value = '';
  if (returnFocus) void nextTick(() => {
    const button = graphOpener.value ?? null;
    if (generation !== graphGeneration || graphOpen.value || !graphScope(epoch)) return;
    if (usable(button)) button.focus();
    else focusUI();
  });
}
function hasGraphLocation(target: GraphLocation): boolean {
  return items.value.some(item => item.workspace.id === target.workspace_id &&
    item.tab.id === target.tab_id && item.pane.id === target.pane_id);
}
async function selectGraphPane(target: GraphLocation): Promise<void> {
  const passive = graphPassiveLoading.value;
  if (!graphOpen.value || graphChecking.value || (graphLoading.value && !passive) || graphMoving.value) return;
  const epoch = client.appGeneration, generation = passive ? graphGeneration : ++graphGeneration;
  const current = () => graphCurrent(epoch, generation);
  if (!current()) return;
  graphChecking.value = true;
  graphError.value = '';
  try {
    await client.refreshState(current);
    if (!current()) return;
    if (!hasGraphLocation(target)) {
      graphError.value = 'ペインの所属が変わりました。更新してください。';
      graphDialog.value?.focusRefresh();
      return;
    }
    await client.refreshGraphPaneStatus(target.pane_id,()=>current() && hasGraphLocation(target));
    if (!current() || !hasGraphLocation(target)) return;
    closeGraph(false);
    const committed = graphGeneration;
    const sameSelection = () => graphScope(epoch) && graphGeneration === committed && hasGraphLocation(target);
    await nextTick();
    if (!sameSelection()) return;
    const focus = focusRevision;
    const selectedWorkspace = await selectWorkspace(target.workspace_id, false, target.pane_id, false, sameSelection);
    if (selectedWorkspace && sameSelection() && selected.value === target.pane_id && focus === focusRevision) {
      if (status.value?.status === 'running') terminal.value?.focus();
      else terminal.value?.focusHeading();
    }
  } catch (error) {
    if (graphAuthLost(error, current)) return;
    if (current()) {
      graphError.value = '移動先を確認できませんでした。更新してください。';
      graphDialog.value?.focusRefresh();
    }
  } finally {
    if (current()) graphChecking.value = false;
  }
}
watch([ready, retiring], () => {
  if (!graphScope(client.appGeneration)) closeGraph(false);
}, { flush: 'sync' });

interface TransferProjection {
  workspace_id:UUID; tab_id:UUID; selected_pane_id:UUID; layout:Layout; zoomed_pane_id:UUID|null;
  terminal_ids:UUID[]; visible_runs:{pane_id:UUID;run_id:UUID}[]; input:{pane_id:UUID;run_id:UUID}|null;
  saved_focus:TransferScreen['saved_focus'];
}
interface TransferRecord {
  stage:string; message:string; selected:string; targets:TransferTarget[]; sourceLabel:string;
  projection:TransferProjection; connection:ReturnType<Client['transferConnection']>; selection:number; request:number; focus:number;
  source?:TransferSource; plan?:TransferPlan; choice?:TransferTarget['choices'][number]; initialStatus:{run:UUID|null;kind:PaneStatus['status']};
}
function transferSet(record:TransferRecord, change:Partial<TransferRecord>){transferOperation.change(record,change);}
function transferProjection():TransferProjection | null {
 const c=current.value, doc=state.value;if(!c||!doc||c.pane.content.kind!=='terminal'||!selected.value||visibleZoom.value!==c.tab.zoomed_pane_id)return null;
 const ids=c.tab.panes.filter(p=>p.content.kind==='terminal').map(p=>p.id).sort();
 const runs:{pane_id:UUID;run_id:UUID}[]=[];
 for(const id of terminalVisible.value){const status=statuses.get(id);if(!status)return null;if(status.status==='running'){if(!status.run_id||paintedNotificationRuns.get(id)!==status.run_id||!views.get(id)?.ready)return null;runs.push({pane_id:id,run_id:status.run_id});}}
 runs.sort((a,b)=>a.pane_id<b.pane_id?-1:a.pane_id>b.pane_id?1:0);
 return {workspace_id:c.workspace.id,tab_id:c.tab.id,selected_pane_id:selected.value,layout:structuredClone(c.tab.layout),zoomed_pane_id:c.tab.zoomed_pane_id,terminal_ids:ids,visible_runs:runs,input:runs.find(r=>r.pane_id===selected.value)??null,saved_focus:doc.snapshot.focus?{...doc.snapshot.focus}:null};
}
function transferCurrent(r:TransferRecord):boolean{return transferRecord.value===r && transferOpen.value && r.connection.current() && ready.value && selectionRevision===r.selection && selectionRequest===r.request && transferEqual(transferProjection(),r.projection);}
watch(() => [phase.value,selected.value,state.value,selectionRevision,selectionRequest,visibleZoom.value,...[...statuses.values()].map(s=>`${s.pane_id}/${s.status}/${s.run_id}`),...paintedNotificationRuns.entries()].flat(), () => {
 const r=transferRecord.value;if(r && transferOpen.value && ['loading','choose','preparing','confirm'].includes(r.stage) && !transferCurrent(r))transferSet(r,{stage:'error',message:'画面または接続が変わりました。閉じてやり直してください。'});
}, {flush:'sync'});
function transferError(error:unknown):string {const code=error instanceof OperationError?error.code:'target_changed';return ({target_changed:'画面や対象が変わりました。更新してやり直してください。',unauthorized:'接続の認証が失効しました。',protected:'移動できない対象が含まれています。',different_worktree:'移動先の作業環境が異なります。',worktree_unavailable:'作業環境を確認できません。',busy:'処理が混み合っています。',limit:'移動先の上限に達しています。',invalid_input:'指定を確認できませんでした。'} as Record<string,string>)[code]??'操作を確認できませんでした。画面を更新してください。';}
function closeTransfer(){const focus=transferDialog.value?.ownsFocus();transferOpen.value=false;transferOperation.close();if(focus&&usable(transferOpener.value??null))nextTick(()=>transferOpener.value?.focus());}
async function openTransfer(){
 if(remote||!ready.value||pending.value||modal.value||managementOpen.value)return;
 const existing=transferRecord.value;if(existing && ['sending','unknown','checking','restoring','done','error'].includes(existing.stage)){transferOpen.value=true;return;}
 const projection=transferProjection(), initialStatus=status.value;if(!projection||!initialStatus){show('target_changed');return;}
 let connection:ReturnType<Client['transferConnection']>;try{connection=client.transferConnection();}catch{show('unavailable');return;}
 client.discardInput();const r:TransferRecord={stage:'loading',message:'現在の画面と移動先を確認しています。',selected:'',targets:[],sourceLabel:`${projection.workspace_id} / ${projection.tab_id} / ${projection.selected_pane_id}`,projection,connection,selection:selectionRevision,request:selectionRequest,focus:focusRevision,initialStatus:{run:initialStatus.run_id,kind:initialStatus.status}};
 if(!transferOperation.start(r))return;transferOpen.value=true;
 try {const raw=await client.transferHttp('screen',{workspace_id:projection.workspace_id,tab_id:projection.tab_id,selected_pane_id:projection.selected_pane_id},connection,()=>transferCurrent(r));
  const screen=transferCapture(raw,projection);const rawBegin=await client.transferHttp('move',{op:'begin',screen},connection,()=>transferCurrent(r));
  const result=transferBegun(rawBegin,screen,connection.id,state.value!);if(transferCurrent(r))transferSet(r,{stage:'choose',message:'移動先を選んでください。',source:result.source,targets:result.targets});
 }catch(error){if(transferCurrent(r))transferSet(r,{stage:'error',message:transferError(error)});}
}
function transferSelect(selected:string){const r=transferRecord.value;if(r?.stage==='choose')transferSet(r,{selected});}
async function prepareTransfer(){
 const r=transferRecord.value;if(!r||r.stage!=='choose'||!r.source||!transferCurrent(r))return;
 const [wi,ci]=r.selected.split(':').map(Number), choice=r.targets[wi!]?.choices[ci!];if(!choice||choice.disabled)return;
 transferSet(r,{stage:'preparing',message:'移動の影響を確認しています。',choice});const next=transferRecord.value!;
 try{const value=await client.transferHttp('move',{op:'prepare',source:next.source,destination:choice.destination,choice_digest:choice.digest},next.connection,()=>transferCurrent(next));
  const plan=transferPrepared(value,next.source!,choice,state.value!);if(transferCurrent(next))transferSet(next,{stage:'confirm',message:'移動先と閉じる範囲を確認してください。',plan});
 }catch(error){if(transferCurrent(next))transferSet(next,{stage:'error',message:transferError(error)});}
}
function backTransfer(){const r=transferRecord.value;if(r?.stage==='confirm')transferSet(r,{stage:'choose',plan:undefined,message:'移動先を選んでください。'});}
async function transferFinish(r:TransferRecord){
 const plan=r.plan!;const valid=()=>transferRecord.value===r && r.connection.current() && ready.value;
 try{await client.refreshState(valid);if(!valid()){if(transferRecord.value===r)transferSet(r,{stage:'done',message:'移動は確認済みですが、端末表示を確認できませんでした。'});return;}
  const tab=state.value?.snapshot.workspaces.find(w=>w.id===plan.after.screen.workspace_id)?.tabs.find(t=>t.id===plan.after.screen.tab_id);
  if(!tab?.panes.some(p=>p.id===r.projection.selected_pane_id))throw new Error();
  if(!await client.currentPaneStatus(r.projection.selected_pane_id,r.initialStatus.run,r.initialStatus.kind,valid,undefined,r.connection.current))throw new Error();
  if(transferOpen.value && selected.value===r.projection.selected_pane_id && selectionRevision===r.selection && selectionRequest===r.request){
   await nextTick();await client.refreshGraphPaneStatus(r.projection.selected_pane_id,valid);await nextTick();
   const status=statuses.get(r.projection.selected_pane_id), run=r.projection.input?.run_id;
   if(run && (status?.status!=='running'||status.run_id!==run||paintedNotificationRuns.get(r.projection.selected_pane_id)!==run||!views.get(r.projection.selected_pane_id)?.ready))throw new Error();
   if(valid()&&transferOpen.value&&selectionRevision===r.selection&&selectionRequest===r.request&&focusRevision===r.focus&&transferDialog.value?.ownsFocus()){transferOpen.value=false;await nextTick();if(run)terminal.value?.focus();else terminal.value?.focusHeading();}
  }
  if(valid())transferSet(r,{stage:'done',message:'移動を確認しました。'});
 }catch{if(transferRecord.value===r)transferSet(r,{stage:'done',message:'移動は確認済みですが、現在の端末表示を確認できませんでした。'});}
}
async function applyTransfer(){
 const r=transferRecord.value;if(!r||r.stage!=='confirm'||!r.plan||!transferCurrent(r))return;
 const sent=transferOperation.reserve(r,'confirm',{stage:'sending',message:'移動を送信しています。',focus:focusRevision});if(!sent)return;
 try{const value=await client.transferHttp('move',{op:'apply',plan:sent.plan},sent.connection,()=>transferRecord.value===sent,true);transferApplied(value,sent.plan!);if(transferRecord.value===sent){transferSet(sent,{stage:'restoring',message:'移動は完了しました。端末を確認しています。'});await transferFinish(transferRecord.value!);}
 }catch(error){if(transferRecord.value!==sent)return;const unknown=error instanceof ProtocolError || error instanceof OperationError && (error.code==='outcome_unknown'||error.code==='unavailable'||error.code==='stale_connection');transferSet(sent,{stage:unknown?'unknown':'error',message:unknown?'結果を確認できません。自動で再送しません。「結果を確認」を押してください。':transferError(error)});}
}
async function verifyTransfer(){
 const r=transferRecord.value;if(!r||r.stage!=='unknown'||!r.plan||!ready.value)return;
 let connection:ReturnType<Client['transferConnection']>;try{connection=client.transferConnection();}catch{return;}
 const checking=transferOperation.reserve(r,'unknown',{stage:'checking',message:'移動結果を照合しています。',connection});if(!checking)return;
 try{const value=await client.transferHttp('move',{op:'verify',expected:checking.plan!.after},connection,()=>transferRecord.value===checking);transferVerified(value);if(transferRecord.value===checking){transferSet(checking,{stage:'restoring',message:'移動を確認しました。端末を確認しています。'});await transferFinish(transferRecord.value!);}
 }catch{if(transferRecord.value!==checking)return;
  let location='現在の所属を取得できませんでした。';try{await client.refreshState(()=>transferRecord.value===checking&&connection.current());const found=state.value?.snapshot.workspaces.flatMap(w=>w.tabs.filter(t=>t.panes.some(p=>p.id===checking.projection.selected_pane_id)).map(t=>`${w.id} / ${t.id}`))??[];location=found.length?`現在の所属: ${found.join(', ')}`:'現在の状態に対象ペインはありません。';}catch{}
  if(transferRecord.value===checking)transferSet(checking,{stage:'unknown',message:`移動結果はまだ不明です。${location}`});}
}

interface ArrangementRecord {
 stage:string;message:string;selected:string;kind:'swap'|'move_edge'|'replace';edge:'left'|'right'|'up'|'down';
 projection:TransferProjection;connection:ReturnType<Client['transferConnection']>;selection:number;request:number;focus:number;
 initialStatus:{run:UUID|null;kind:PaneStatus['status']};verifying?:boolean;before?:ArrangementWitness;source?:ArrangementPeer;peers:ArrangementPeer[];plan?:ArrangementPlan;
}
function arrangementSet(r:ArrangementRecord,patch:Partial<ArrangementRecord>){arrangementOperation.change(r,patch);}
function arrangementCurrent(r:ArrangementRecord){return arrangementRecord.value===r&&arrangementOpen.value&&r.connection.current()&&ready.value&&selectionRevision===r.selection&&selectionRequest===r.request&&transferEqual(transferProjection(),r.projection);}
watch(()=>[phase.value,selected.value,state.value,selectionRevision,selectionRequest,visibleZoom.value,...[...statuses.values()].map(s=>`${s.pane_id}/${s.status}/${s.run_id}`),...paintedNotificationRuns.entries()].flat(),()=>{const r=arrangementRecord.value;if(r&&arrangementOpen.value&&['loading','choose','preparing','confirm'].includes(r.stage)&&!arrangementCurrent(r))arrangementSet(r,{stage:'error',message:'画面または接続が変わりました。閉じてやり直してください。'});},{flush:'sync'});
function closeArrangement(){const focus=arrangementDialog.value?.ownsFocus();arrangementOpen.value=false;arrangementOperation.close();if(focus&&usable(arrangementOpener.value??null))nextTick(()=>arrangementOpener.value?.focus());}
async function openArrangement(){
 if(remote||!ready.value||pending.value||modal.value||managementOpen.value)return;
 const old=arrangementRecord.value;if(old&&['sending','unknown','checking','restoring','done','error'].includes(old.stage)){arrangementOpen.value=true;return;}
 const projection=transferProjection(),initialStatus=status.value;if(!projection||!initialStatus){show('target_changed');return;}
 let connection:ReturnType<Client['transferConnection']>;try{connection=client.transferConnection();}catch{show('unavailable');return;}
 client.discardInput();const r:ArrangementRecord={stage:'loading',message:'現在の画面を確認しています。',selected:'',kind:'swap',edge:'left',peers:[],projection,connection,selection:selectionRevision,request:selectionRequest,focus:focusRevision,initialStatus:{run:initialStatus.run_id,kind:initialStatus.status}};
 if(!arrangementOperation.start(r))return;arrangementOpen.value=true;
 try{const raw=await client.transferHttp('screen',{workspace_id:projection.workspace_id,tab_id:projection.tab_id,selected_pane_id:projection.selected_pane_id},connection,()=>arrangementCurrent(r));
  const screen=transferCapture(raw,projection);const value=await client.transferHttp('arrange',{op:'begin',screen},connection,()=>arrangementCurrent(r));
  const order=layoutPanes(projection.layout).filter(id=>projection.terminal_ids.includes(id));const begun=arrangementBegun(value,screen,connection.id,order,projection.zoomed_pane_id);
  if(arrangementCurrent(r))arrangementSet(r,{stage:'choose',message:'操作と相手を選んでください。',...begun});
 }catch(error){if(arrangementCurrent(r))arrangementSet(r,{stage:'error',message:transferError(error)});}
}
function arrangementChoice(patch:Partial<ArrangementRecord>){const r=arrangementRecord.value;if(r?.stage==='choose')arrangementSet(r,patch);}
async function prepareArrangement(){
 const r=arrangementRecord.value;if(!r||r.stage!=='choose'||!r.before||!arrangementCurrent(r)||!r.peers.some(p=>p.pane_id===r.selected))return;
 const intent:ArrangementIntent=r.kind==='move_edge'?{kind:'move_edge',peer_id:r.selected,edge:r.edge}:{kind:r.kind,peer_id:r.selected};
 arrangementSet(r,{stage:'preparing',message:'配置の影響を確認しています。'});const next=arrangementRecord.value!;
 try{const value=await client.transferHttp('arrange',{op:'prepare',before:next.before,intent},next.connection,()=>arrangementCurrent(next));const plan=arrangementPrepared(value,next.before!,intent,next.peers);if(arrangementCurrent(next))arrangementSet(next,{stage:'confirm',message:'内容を確認して確定してください。',plan});}
 catch(error){if(arrangementCurrent(next))arrangementSet(next,{stage:'error',message:transferError(error)});}
}
function backArrangement(){const r=arrangementRecord.value;if(r?.stage==='confirm')arrangementSet(r,{stage:'choose',plan:undefined,message:'操作と相手を選んでください。'});}
async function finishArrangement(r:ArrangementRecord){
 const plan=r.plan!, valid=()=>arrangementRecord.value===r&&r.connection.current()&&ready.value&&selected.value===r.projection.selected_pane_id&&selectionRevision===r.selection&&selectionRequest===r.request;
 try{await client.refreshState(valid);if(!valid())throw new Error();
  if(selected.value!==r.projection.selected_pane_id||selectionRevision!==r.selection||selectionRequest!==r.request)throw new Error();
  await nextTick();await client.view(terminalVisible.value,selected.value);await nextTick();
  const deadline=performance.now()+5000;let projection=transferProjection();
  while(valid()&&!projection&&performance.now()<deadline){await new Promise(resolve=>setTimeout(resolve,25));projection=transferProjection();}
  if(!valid()||!projection||selectionRevision!==r.selection||selectionRequest!==r.request)throw new Error();
  const raw=await client.transferHttp('screen',{workspace_id:projection.workspace_id,tab_id:projection.tab_id,selected_pane_id:projection.selected_pane_id},r.connection,valid);
  if(!valid()||!transferEqual(transferProjection(),projection)||!transferEqual(transferCapture(raw,projection),plan.after.screen))throw new Error();
  if(!await client.currentPaneStatus(r.projection.selected_pane_id,r.initialStatus.run,r.initialStatus.kind,valid,undefined,r.connection.current)||!transferEqual(transferProjection(),projection))throw new Error();
  const view=views.get(r.projection.selected_pane_id), run=r.projection.input?.run_id;
  if(!view||run&&(statuses.get(r.projection.selected_pane_id)?.run_id!==run||paintedNotificationRuns.get(r.projection.selected_pane_id)!==run||!view.ready))throw new Error();
  if(valid()&&arrangementOpen.value&&selectionRevision===r.selection&&selectionRequest===r.request&&focusRevision===r.focus&&arrangementDialog.value?.ownsFocus()){arrangementDialog.value?.closeNative();const closedRevision=focusRevision, closedFocus=document.activeElement, closedInside=arrangementDialog.value?.ownsFocus()===true;arrangementOpen.value=false;await nextTick();if(valid()&&!arrangementOpen.value&&focusRevision===closedRevision&&(document.activeElement===closedFocus||closedInside&&closedFocus!==null&&!closedFocus.isConnected&&document.activeElement===document.body)&&views.get(r.projection.selected_pane_id)===view&&transferEqual(transferProjection(),projection)&&(!run||statuses.get(r.projection.selected_pane_id)?.status==='running'&&statuses.get(r.projection.selected_pane_id)?.run_id===run&&paintedNotificationRuns.get(r.projection.selected_pane_id)===run&&view.ready)){if(run)view.focus();else view.focusHeading();}}
  if(valid())arrangementSet(r,{stage:'done',message:'配置を確認しました。'});
 }catch{if(arrangementRecord.value===r)arrangementSet(r,{stage:'done',message:'配置は確認済みですが、現在の端末表示を確認できませんでした。画面を更新してください。'});}
}
async function applyArrangement(){const r=arrangementRecord.value;if(!r||r.stage!=='confirm'||!r.plan||!arrangementCurrent(r))return;const sent=arrangementOperation.reserve(r,'confirm',{stage:'sending',message:'配置を送信しています。',focus:focusRevision});if(!sent)return;
 try{const value=await client.transferHttp('arrange',{op:'apply',plan:sent.plan},sent.connection,()=>arrangementRecord.value===sent,true);arrangementApplied(value,sent.plan!);if(arrangementRecord.value===sent){arrangementSet(sent,{stage:'restoring',message:'配置を確認しています。'});await finishArrangement(arrangementRecord.value!);}}
 catch(error){if(arrangementRecord.value!==sent)return;const unknown=error instanceof ProtocolError||error instanceof OperationError&&['outcome_unknown','unavailable','stale_connection'].includes(error.code);arrangementSet(sent,{stage:unknown?'unknown':'error',message:unknown?'結果は不明です。自動で再送しません。「結果を確認」を押してください。':transferError(error)});}}
async function verifyArrangement(){const r=arrangementRecord.value;if(!r||r.stage!=='unknown'||!r.plan||!ready.value)return;let connection:ReturnType<Client['transferConnection']>;try{connection=client.transferConnection();}catch{return;}const checking=arrangementOperation.reserve(r,'unknown',{stage:'checking',message:'配置結果を照合しています。',connection,focus:focusRevision,verifying:true});if(!checking)return;
 try{const value=await client.transferHttp('arrange',{op:'verify',expected:checking.plan!.after},connection,()=>arrangementRecord.value===checking);arrangementVerified(value);if(arrangementRecord.value===checking){arrangementSet(checking,{stage:'restoring',message:'配置を確認しています。'});await finishArrangement(arrangementRecord.value!);}}
 catch{if(arrangementRecord.value!==checking)return;let location='現在の状態を取得できませんでした。';const valid=()=>arrangementRecord.value===checking&&connection.current();try{await client.refreshState(valid);const ids=[checking.projection.selected_pane_id,checking.plan!.intent.peer_id];const rows=await Promise.all(ids.map(async(id,index)=>{const found=state.value?.snapshot.workspaces.flatMap(w=>w.tabs.filter(t=>t.panes.some(p=>p.id===id)).map(t=>`${w.id} / ${t.id}`))??[];if(!found.length)return `${index?'相手':'元の端末'} ${id}: 見つかりません`;try{const status=await client.observeArrangementPaneStatus(id,valid);return `${index?'相手':'元の端末'} ${id}: ${found.join(', ')} / ${({not_running:'停止中',running:'稼働中',exited:'終了',failed:'起動・入出力エラー'})[status.status]}`;}catch{return `${index?'相手':'元の端末'} ${id}: ${found.join(', ')} / 状態を取得できませんでした`;}}));if(valid())location=rows.join('。');}catch{}if(arrangementRecord.value===checking)arrangementSet(checking,{stage:'unknown',message:`結果はまだ不明です。${connection.current()?location:'接続が変わりました。現在の接続で再確認してください。'}`});}}

function chooseMachineFromFiles(): void {
  filesOpen.value = false;
  emit('chooseMachine');
}
defineExpose({ protection, retire, resume, suspend, selectWorkspace, setMachineOverview, retryMachineOverview, workspaceChoices,
  activeWorkspace: () => current.value?.workspace.id ?? null,
  readyWorkspace: () => ready.value ? current.value?.workspace.id ?? null : null,
  reopenFiles: () => { if (!retiring.value && filesSupported) filesOpen.value = true; } });
onMounted(()=>{
  window.addEventListener('beforeunload',beforeUnload);
  window.addEventListener('focus', windowFocused);
  window.addEventListener('storage', notificationStorageChanged);
  window.addEventListener('pagehide', hideNotificationPage);
  window.addEventListener('pageshow', showNotificationPage);
  document.addEventListener('visibilitychange',visibilityChanged);
  document.addEventListener('focusin',focusChanged);
  resume();
});
onBeforeUnmount(() => { void retire(); });
</script>
<template>
  <LoginView v-if="!remote && phase==='auth_required'" :busy="loginBusy" :error="notice" @login="login" />
  <div v-else class="app-shell">
    <header class="app-header"><div class="brand"><span class="brand-mark" aria-hidden="true">舵</span><div><strong>Sodashitsu</strong><small>操舵室</small></div></div><span class="connection" :data-phase="phase" role="status">{{phaseLabel}}</span><button class="quiet" @click="reconnect" :disabled="phase==='connecting'">再接続</button><slot name="machines" :disabled="pending || modal!==null || localDialogOpen" /><button ref="notificationOpener" class="quiet" data-notification-opener :disabled="pending||modal!==null||managementOpen" @click="showNotifications">通知<span v-if="notificationView.waiting.length"> ({{notificationView.waiting.length}})</span></button><button v-if="questions && questionView.rows.length" class="quiet" data-question-opener :disabled="!canOpenQuestions || questionDialogOpen" @click="showQuestions">質問 ({{questionView.rows.length}})</button><button v-if="!remote" ref="historyOpener" class="quiet" data-history-opener :disabled="!ready||pending||modal!==null||managementOpen" @click="historyOpen=true">セッション履歴</button><button v-if="!remote" ref="scheduleOpener" class="quiet" data-schedule-opener :disabled="!ready||pending||modal!==null||managementOpen" @click="scheduleOpen=true">処理の予約</button><button v-if="!remote" ref="graphOpener" class="quiet" :disabled="!ready||pending||modal!==null||managementOpen" @click="openGraph">連携グラフ</button><button v-if="!remote" class="quiet" :disabled="!ready||pending||modal!==null||managementOpen" @click="extensionOpen=true">拡張機能</button><button v-if="!remote" class="quiet" :disabled="!ready||pending||modal!==null||managementOpen" @click="registrationOpen=true">拡張の登録</button><button v-if="!remote" class="quiet" :disabled="!ready||pending||modal!==null||managementOpen" @click="displaySettingsOpen=true">表示設定</button><button v-if="!remote" class="quiet" :disabled="!ready||pending||modal!==null||managementOpen" @click="appOpen=true">アプリ/ビュー</button><button v-if="agentsSupported" data-agent-opener :data-pane-id="selected" class="quiet" :disabled="!ready||current?.pane.content.kind!=='terminal'||pending||modal!==null||managementOpen" @click="openAgent">担当情報</button><button v-if="!remote" data-session-notes-opener class="quiet" :disabled="!canSummarize()||pending||modal!==null||managementOpen||!!summaryOwner" @click="openTools('notes',$event)">セッションのメモ</button><button v-if="!remote" data-session-todos-opener class="quiet" :disabled="!canSummarize()||pending||modal!==null||managementOpen||!!summaryOwner" @click="openTools('todos',$event)">エージェントの ToDo</button><button v-if="agentsSupported" ref="summaryOpener" data-summary-opener class="quiet" :disabled="!canSummarize()||pending||modal!==null||managementOpen||!!summaryOwner" @click="openSummary">会話の要約</button><button v-if="!remote" ref="forkOpener" type="button" class="quiet" data-fork-opener :disabled="!canOpenFork()" @click="openFork">{{forkAttempt?.active?'分岐の状況':'会話を分岐…'}}</button><button v-if="workSupported" data-work-opener :data-workspace-id="current?.workspace.id" class="quiet" :disabled="!ready||!current||pending||modal!==null||managementOpen" @click="workOpen=true">規約・スキル</button><button v-if="gitSupported" ref="gitOpener" data-git-opener class="quiet" :disabled="!ready||!current||pending||modal!==null||managementOpen" @click="openGit">Git</button><button v-if="filesSupported" data-files-opener class="quiet" :disabled="pending||modal!==null||managementOpen" @click="filesOpen=true">ファイル</button><button class="quiet" @click="logout" :disabled="!remote && !ready">ログアウト</button></header>
    <PastSessions v-if="historyOpen && !remote" :client="client" :can-resume="!!canResumeHistory" :resume="resumeHistory" @close="closeHistory()" />
    <ScheduleManager v-if="scheduleOpen && !remote" :client="client" :phase="phase" @close="closeSchedule" />
    <LocalGraph v-if="graphOpen" ref="graphDialog" :workspaces="graphRows" :arrangement="graphPlacement" :loading="graphLoading" :checking="graphChecking"
      :error="graphError" :moving="graphMoving" :recovering="graphRecovering" :passive-loading="graphPassiveLoading"
      :revision-unavailable="graphRevisionUnavailable"
      :fork-origins="liveGraphForkOrigins" :fork-origins-unavailable="graphForkOriginsUnavailable"
      :link-connection="graphLinkConnection" :limit-notices="graphLimitNotices"
      :pane-workspaces="workspaces" :pane-initial-workspace="current?.workspace.id ?? null" :pane-initial-tab="current?.tab.id ?? null"
      :pane-operation="paneOperation" :pane-options="paneOptions" :pane-add="addGraphPane" :pane-refresh="refreshGraphPane" :pane-continue="continueGraphPane"
      @refresh="refreshGraphManually" @close="closeGraph()" @select="selectGraphPane"
      @move="moveGraph" @draft="active => graphDraftActive = active" @settings-revision="graphSettingsRevision" />
    <GraphLimitNotices v-else :rows="graphLimitNotices" />

    <div v-if="(notice || forkRetirementNotice || localForkNoticeResult) && !modal" class="notice" role="alert">
      <span><template v-if="localForkNoticeResult">このPCで{{forkNoticeMessage(localForkNoticeResult)}} </template>{{forkRetirementNotice}} {{notice}}</span>
      <button aria-label="メッセージを閉じる" @click="dismissWorkspaceNotice">×</button>
    </div>
    <p v-if="displayProblem" class="notice" role="status">拡張の表示を更新できませんでした。再接続してください。</p>
    <div class="workspace-body">
      <aside class="sidebar"><div class="section-label">ワークスペース</div><button ref="createButton" class="create-workspace" :disabled="!ready||pending" @click="openModal('create')">＋ 新規作成</button>
        <div class="workspace-list"><div v-for="w in workspaces" :key="w.id" class="workspace-group"><h2>{{w.label||w.cwd}}</h2><template v-for="tab in w.tabs" :key="tab.id"><button v-for="pane in tab.panes" :key="pane.id" :aria-current="selected===pane.id?'true':undefined" :disabled="!ready" @click="chooseListedPane(pane.id)"><span>{{pane.label||tab.label||paneCaption(pane)}}</span><small>{{pane.id.slice(0,8)}}</small></button></template></div></div>
      </aside>
      <main class="workspace-main">
        <div class="mobile-picker"><label for="pane-select">ワークスペース・端末</label><select id="pane-select" :value="selected??''" :disabled="!ready" @change="chooseMobilePane"><option value="" disabled>端末を選択</option><option v-for="item in items" :key="item.pane.id" :value="item.pane.id">{{item.workspace.label||item.workspace.cwd}} · {{paneCaption(item.pane)}}</option></select><button :disabled="!ready||pending" @click="openModal('create')">＋ 新規</button></div>
        <WorkspaceTabs v-if="current" :tabs="current.workspace.tabs" :active="current.tab.id" :disabled="!ready" @select="chooseTab" />
        <section :id="current?`panel-${current.tab.id}`:undefined" :role="current?'tabpanel':undefined" :aria-labelledby="current?`tab-${current.tab.id}`:undefined" class="tab-panel">
        <NotificationToasts :rows="notificationToasts" :label="notificationLabel" :headline="notificationHeadline" :blocked="deliveryBlocked"
          @open-pane="row => delivery.openToast(row)" @close="row => delivery.closeToast(row)" />
        <div v-if="current" class="workspace-actions" role="group" aria-label="タブとペインの操作">
          <button :disabled="!ready||pending" @click="openModal('add_tab')">＋ タブ追加</button><button class="quiet" :disabled="!ready||pending" @click="openModal('split_right')">右に分割</button><button class="quiet" :disabled="!ready||pending" @click="openModal('split_down')">下に分割</button>
          <button class="quiet" :disabled="!ready||pending" @click="openModal('rename_tab')">タブ名を変更</button><button class="quiet" :disabled="!ready||pending" @click="openModal('rename_pane')">ペイン名を変更</button>
          <button class="quiet" :disabled="!ready||pending||tabIndex<1" @click="moveTab(-1)">タブを前へ</button><button class="quiet" :disabled="!ready||pending||tabIndex===current.workspace.tabs.length-1" @click="moveTab(1)">タブを後へ</button>
          <button class="danger quiet" :disabled="!ready||pending||closeNeedsAppOwner" @click="openModal('close_pane')">ペインを閉じる</button><button class="danger quiet" :disabled="!ready||pending||closeNeedsAppOwner" @click="openModal('close_tab')">タブを閉じる</button>
          <div class="pane-picker"><label for="tab-pane-select">このタブの入力先</label><select id="tab-pane-select" :value="selected" :disabled="!ready" @change="choose(($event.target as HTMLSelectElement).value,false)"><option v-for="(pane,index) in current.tab.panes" :key="pane.id" :value="pane.id">{{pane.label||`端末 ${index+1}`}} · {{pane.id.slice(0,8)}}</option></select></div>
          <p v-if="closeNeedsAppOwner" class="workspace-action-reason">アプリや追加ビューを含むため、閉じる操作は接続先の操舵室で行ってください。</p>
        </div>
        <div v-if="current" class="terminal-toolbar"><div class="terminal-heading"><strong>{{title||paneCaption(current.pane)}}</strong><small>{{current.pane.content.kind==='terminal'?current.pane.content.cwd:current.workspace.cwd}} · {{statusLabel}}</small></div><template v-if="current.pane.content.kind==='terminal'"><button v-if="status?.status!=='running'" :disabled="!ready||pending||!status" @click="start">起動</button><button v-else :disabled="!ready||pending" @click="openModal('stop')">停止</button></template><button v-if="!remote && current.pane.content.kind==='terminal'" ref="transferOpener" type="button" class="quiet" data-transfer-opener :disabled="!ready||pending||modal!==null||managementOpen" @click="openTransfer">{{transferRecord && ['sending','unknown'].includes(transferRecord.stage)?'移動の状況':'別のタブへ移す…'}}</button><button v-if="!remote && current.pane.content.kind==='terminal'" ref="arrangementOpener" type="button" class="quiet" data-arrangement-opener :disabled="!ready||pending||modal!==null||managementOpen" @click="openArrangement">{{arrangementRecord && ['sending','unknown'].includes(arrangementRecord.stage)?'配置の状況':'配置を変える…'}}</button><button class="quiet" :disabled="!ready||pending" @click="zoom">{{current.tab.zoomed_pane_id?'分割表示に戻す':'拡大'}}</button><button ref="previewOpener" class="quiet" :disabled="!canOpenPreview||pending||modal!==null||managementOpen||(selected!==null&&previews.has(selected))" @click="openPreview">Webプレビュー</button><button :disabled="!running" @click="terminal?.fit()">サイズ調整</button><button :disabled="!status?.run_id||!terminal?.ready" @click="terminal?.selectAll()">全選択</button><button class="danger quiet" :disabled="!ready||pending||protectedWorkspace" :title="protectedWorkspace?(remote?'削除は接続先の操舵室で行ってください':'アプリと追加ビューを先に閉じてください'):undefined" @click="openModal('delete')">削除</button></div>
        <PreviewViewer v-for="owner in previews.values()" v-show="selected === owner.target.pane_id"
          :key="owner.target.view_id" :client="client" :connection="owner.connection" :target="owner.target"
          :capture-controller="view => previewController(owner, view)" :machine="previewMachine"
          :visible="selected === owner.target.pane_id" :current="() => currentPreview(owner)"
          @close="closePreview(owner)" />
        <div v-if="displayLayout" class="pane-layout-scroll app-regions tab-app-regions"><div class="app-region-center"><PaneLayout :layout="displayLayout" :disabled="!ready||pending||modal!==null||managementOpen" @resize-split="resizeSplit"><template #pane="{id}"><PaneView v-if="paneOf(id)" :key="id" :ref="view=>registerView(id,view)" :pane="paneOf(id)!" :app-catalog="appCatalog" :workspace-id="current!.workspace.id" :tab-id="current!.tab.id" :app-views="remote?[]:current!.tab.views" :status="statuses.get(id)??null" :retained-run="retainedRuns.get(id)" :displays="displayRows.filter(entry=>entry.metadata.pane_id===id)" :layout-preferences="layoutPreferences??undefined" :layout-revision="layoutRevision" :display-manager="displays??undefined" :display-operations="displayOperations" :active="selected===id" :blocked="!ready||modal!==null||pending||managementOpen" clipboard-images :dropped-files="!remote || capabilities?.includes('dropped-file-upload-v1')" :file-unsupported="remote && !capabilities?.includes('dropped-file-upload-v1')" :file-owner="fileOwner" :terminal-files="(pane,run)=>client.terminalFiles(pane,run)" @clipboard-image="clipboardImage" @dropped-file="droppedFile" @close-app="pane=>openModal('close_pane',pane)" @close-view="closeView" @activate="activate" @input="input" @resize="(pane,run,observation)=>resizeQueue.resize(pane,run,observation)" @notice="show" @escape-u-i="focusUI" /></template></PaneLayout></div><template v-if="displays"><div v-for="placement in placements" :key="placement" class="app-region" :data-placement="placement"><AppViewHost v-for="view in tabViews.filter(v=>v.placement===placement)" :key="view.id" :face="viewFace(appCatalog,current!.workspace.id,current!.tab.id,view,displayRows,exactJSONSupported())" :placement="placement" :manager="displays" :operations="displayOperations" :blocked="!ready||modal!==null||pending||managementOpen" @close="closeView(view.id)" /></div></template></div>
        <div v-else-if="workspaceUnavailable" class="empty" role="alert">選択したワークスペースを利用できません。一覧から選び直してください。</div>
        <div v-else class="empty"><span aria-hidden="true" class="empty-mark">⌘</span><h1>{{current?'端末は停止しています':'作業を始める'}}</h1><p>{{current?'起動ボタンで新しい実行を開始できます。':'ワークスペースを作成して、エージェントやシェルを起動できます。'}}</p><button v-if="!current" :disabled="!ready||pending" @click="openModal('create')">ワークスペースを作成</button></div>
        <footer class="terminal-footer"><span>{{pending?'操作の結果を確認中…':current?.pane.id.slice(0,8)??'端末未選択'}}</span><span>Ctrl + Shift + M：画面の操作へ</span></footer>
        </section>
      </main>
    </div>
    <div v-if="notificationProvisional" aria-hidden="true" inert style="position:fixed;left:-10000px;top:0;width:800px;height:600px;overflow:hidden">
      <TerminalPane ref="notificationStage" :enabled="false" :blocked="true" :resizable="false" />
    </div>
    <WorkspaceNotifications :open="notificationOpen" :view="notificationView" :history="notificationHistoryRows" :label="notificationLabel" :headline="notificationHeadline"
      :settings="notificationSettings" :permission="desktopPermission" :permission-pending="permissionPending"
      @setting="setNotificationSetting" @request-permission="requestNotificationPermission"
      @close="notificationOpen=false" @open-pane="openNotificationPane" @decide="(row, status) => notifications.decide(row, status)" />
    <PaneQuestions v-if="questions" :view="questionView" :open="questionDialogOpen" :load-media="loadQuestionMedia" @select="chooseQuestion"
      @respond="answerQuestion" @close="questions.close()" @focus-fallback="focusUI" />
    <AgentObservation v-if="agents" :open="agentOpen" :phase="phase" :revision="agentRevision" :owner="agents" @close="agents.close()" />
    <SessionTools v-if="toolsOwner" ref="toolsView" :client="client" :pane="toolsOwner.pane" :mode="toolsOwner.mode" :current="() => !!toolsOwner && currentTools(toolsOwner)" :reconnect="reconnectTools" @close="closeTools" />
    <ConversationSummary v-if="summaryOwner" ref="summaryView" :client="client" :pane="summaryOwner.pane"
      :machine="previewMachine" :current="() => !!summaryOwner && currentSummary(summaryOwner)" @close="closeSummary" />
    <PaneArrangementDialog v-if="arrangementOpen && arrangementRecord" ref="arrangementDialog" :stage="arrangementRecord.stage" :message="arrangementRecord.message" :source="arrangementRecord.source" :peers="arrangementRecord.peers" :selected="arrangementRecord.selected" :kind="arrangementRecord.kind" :edge="arrangementRecord.edge" :verifying="arrangementRecord.verifying===true" :plan="arrangementRecord.plan" @close="closeArrangement" @select="value=>arrangementChoice({selected:value})" @kind="value=>arrangementChoice({kind:value as ArrangementRecord['kind']})" @edge="value=>arrangementChoice({edge:value as ArrangementRecord['edge']})" @prepare="prepareArrangement" @back="backArrangement" @apply="applyArrangement" @verify="verifyArrangement" />
    <PaneTransferDialog v-if="transferOpen && transferRecord" ref="transferDialog" :stage="transferRecord.stage" :message="transferRecord.message" :targets="transferRecord.targets" :selected="transferRecord.selected" :plan="transferRecord.plan" :source="transferRecord.sourceLabel" @close="closeTransfer" @select="transferSelect" @prepare="prepareTransfer" @back="backTransfer" @apply="applyTransfer" @verify="verifyTransfer" />
    <AgentForkDialog v-if="forkOwner && forkDisplay" ref="forkDialog" :source="forkOwner.label"
      :session="forkMode === 'same' ? (forkPreview?.status === 'available' ? forkPreview.session_head : undefined) : checkedWorktree?.session_head"
      :stage="forkDisplay.stage" :message="forkDisplay.message" :error="!!forkDisplay.error" :child="forkDisplay.child"
      :can-start="forkCanStart" :can-choose-worktree="forkCanChooseWorktree" :mode="forkMode" :branch="forkBranch" :locked="!!forkAttempt"
      :first-notice="forkFirstNotice" :notice="forkNoticeLabel"
      :planned-path="checkedWorktree?.checkout?.target_path" :dirty-count="checkedWorktree?.dirty_count" :path="forkDisplay.path"
      :can-open-child="!!forkDisplay.child && forkChildPresent(forkDisplay.child) && !forkNavigation"
      @close="closeFork()" @start="confirmFork" @child="openForkChild" @mode="changeForkMode" @branch="editForkBranch"
      @first-notice="selectForkFirstNotice" />
    <WorkInspection v-if="work" :open="workOpen" :phase="phase" :revision="workRevision" :owner="work" :workspace="current?.workspace??null" :remote="remote" @close="workOpen=false" />
    <WorkspaceGit v-if="gitOwner" :client="client" :workspace="gitOwner.workspace" :project="gitOwner.project" :valid="gitValid" :verify="verifyGit" @close="closeGit" />
    <WorkspaceFiles v-if="files && fileOps" :open="filesOpen" :phase="phase" :revision="filesRevision" :explorer="files" :owner="fileOps" :workspace="current?.workspace??null" @close="filesOpen=false" @choose-machine="chooseMachineFromFiles" />
    <AppManager v-if="apps && appOps" ref="appManager" :open="appOpen" :phase="phase" :revision="appRevision" :client="client" :catalog-owner="apps" :owner="appOps" :operations="appRecords" :workspace="current?.workspace??null" :tab-id="current?.tab.id??null" :pane-id="selected" @close="appOpen=false" />
    <ExtensionManager v-if="!remote" :client="client" :phase="phase" :open="extensionOpen" @close="extensionOpen=false" />
    <DisplaySettings v-if="displays" :client="client" :phase="phase" :open="displaySettingsOpen" :owner="displays.operations" :operations="displayOperations" :layout-preferences="layoutPreferences!" :layout-revision="layoutRevision" @close="displaySettingsOpen=false" />
    <RegistrationEditor v-if="!remote" :client="client" :phase="phase" :open="registrationOpen" :workspaces="workspaces" @close="registrationOpen=false" />
    <dialog ref="dialog" aria-labelledby="operation-title" @cancel.prevent="closeModal()" @close="dialogClosed">
      <form @submit.prevent="confirm">
        <h2 id="operation-title">{{modalTitle}}</h2>
        <p v-if="notice" class="error" role="alert">{{notice}}</p>
        <template v-if="launching">
          <p v-if="target&&modal!=='create'">対象: {{target.name}} · {{(modal==='add_tab'?target.workspace:target.pane).slice(0,8)}}</p>
          <label for="cwd">作業フォルダ（絶対パス）</label><input id="cwd" ref="cwdInput" v-model="cwd" placeholder="/home/user/project" required :disabled="pending">
          <label for="shell">起動するプログラム</label><input id="shell" v-model="shell" required :disabled="pending"><p class="muted">サーバが動作しているマシン上のパスを指定してください。</p>
        </template>
        <template v-else-if="renaming"><p>対象: {{target?.name}} · {{(modal==='rename_tab'?target?.tab:target?.pane)?.slice(0,8)}}</p><label for="operation-name">新しい名前</label><input id="operation-name" ref="nameInput" v-model="label" :disabled="pending"><p class="muted">空にすると既定の名前を表示します。</p></template>
        <template v-else>
          <p v-if="modal==='delete'">このワークスペースの端末を終了して、一覧から削除します。</p>
          <p v-else-if="modal==='stop'">動作中のプログラムを終了します。再度起動すると新しい実行になります。</p>
          <template v-else><p>対象: {{target?.name}} · {{(modal==='close_tab'?target?.tab:target?.pane)?.slice(0,8)}}</p><p>{{modal==='close_tab'?`このタブの${target?.count}端末を終了し、一覧から削除します。`:'このペインを終了し、一覧から削除します。'}}<span v-if="target?.lastTab&&(modal==='close_tab'||target.count===1)">最後のタブのためワークスペースも閉じます。</span></p></template>
        </template>
        <div class="dialog-actions"><button ref="cancelButton" type="button" class="quiet" @click="closeModal()">{{pending?'閉じる':'取り消し'}}</button><button :class="!launching&&!renaming?'danger':''" type="submit" :disabled="pending||!ready">{{pending?(launching?'作成中…':'処理中…'):launching?'作成して起動':renaming?'名前を保存':modal==='delete'?'削除する':modal==='stop'?'停止する':'終了して閉じる'}}</button></div>
      </form>
    </dialog>
  </div>
</template>

<style scoped>
.tab-panel { position: relative; }
</style>
