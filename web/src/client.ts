import {graphRemoteCatalog,graphRemoteObservations,type GraphRemoteObservation,type GraphRemoteCatalog} from './graph-remote-catalog';
import {desktopSettings,isValidDesktopPolicy,type DesktopSettings,type DesktopPolicy} from './desktop-settings';
import type { MachineTransport } from './machine-scope';
import { packageCandidates, packageReceipt, type PackageCandidate, type PackageReceipt, type PackageTarget } from './extension-packages';
import { usageReportParams, usageReportReply, type NativeReportRequest } from './usage-report';
import type { UsageReport } from '@sodashitsu/protocol';
import { insightParams, usageInsights } from './usage-insights';
import type { UsageInsights, UsageInsightsParams } from '@sodashitsu/protocol';
import { decodeIntegrationStatus, decodeMutation, type NativeIntegrationStatus } from './native-statusline';
import { childControl, childSend, type ChildControl, type ChildSend } from './child-control';
import { accountSnapshot, accountCost, accountCostKey, type AccountSnapshot, type AccountCost } from './agent-usage-accounts';
import { codexChildren, codexHistory, type CodexChildren } from './codex-children';
import { childUsage, type ChildUsageResult } from './child-usage';
import { childId, childPage, childSelection, type ChildPage } from './child-transcript';
import { agentSubagents, subagentTarget, type SubagentSnapshot } from './agent-subagents';
import { resourceMonitor, systemResources } from './resource-monitor';
import { agentUsage, usageTarget, type UsageReading, type UsageTarget } from './agent-usage';
import { displayRows, displayTarget as agentDisplayTarget, type DisplayRow, type DisplayTarget as AgentDisplayTarget } from './agent-display';
import { conversationCursor, conversationIdentity, conversationPage, conversationRequest, type ConversationCursor, type ConversationPage, type ConversationSource as PageSource } from './agent-conversation';
import { organizationBody, organizationRejection, organizationSuccess, type OrganizationRequest } from './workspace-organization';
import { startParams,startReceipt,startNameStatus,type StartReceipt,type NameStatus } from './native-agent-start';
import { commandCatalog, commandResult, type CommandCatalog, type CommandResult } from './custom-commands';
import { organizationItems, type OrganizationItems } from './organization-items';
import { worktreeBody, worktreeReply, worktreeRejection, worktreeUnknown, type WorktreeRequest, type WorktreeReply } from './worktree-management';
import { launchBody, launchReply, type LaunchIntent, type LaunchCwd, type LaunchReply } from './terminal-launch';
import { isWebField, webPreferences, type WebPatch, type WebPreferences } from './web-preferences';
import { rejected as arrangementRejected, result as arrangementResult } from './pane-arrangement';
import { rejected as transferRejected, result as transferResult } from './pane-transfer';
import { notes as parseNotes, todos as parseTodos, toolsSubscription, reportRef, type ReportRef, type NoteFields, type Notes, type Todos } from './session-tools';
import { parseInfo, parseResolve, parsePrepared, parseAction, parseTerminalError, validateCandidates, TerminalFileError, type TerminalFilePort, type Candidate as TerminalCandidate, type ResolveResult, type Locality, type Purpose, type ActionResult, type OpenResult } from './terminal-file-api';
import {GIT_REPLY_BYTES,gitJSON,gitRequest,gitHistory,gitGraph,gitChanges,gitDiff,gitErrorCode,type GitHistory,type GitGraph,type GitChanges,type GitDiff,type GitMode} from './git';
import { historyCatalogue, historyChild, historyQuery, historyResumeParams, type HistoryCatalogue, type HistoryChild, type HistoryQuery, type HistorySession } from './agent-history';
import { conversationSource, conversationSummary, summaryCatalog, summaryEngine, summaryPane, summarySettings,
  summarySourceChanged, summarySubscription, summarySettingsSnapshot, summarySettingsChanged, savedSummarySettings, type SavedSummarySettings, type SummarySettingsSnapshot, type ConversationSource, type ConversationSummary, type SummaryCatalog,
  type SummaryEngine, type SummaryPane, type SummarySettings } from './agent-summary';
import { forkLaunch, forkNotice, forkPane, forkPreview, forkProgress, forkWorktreeLaunch, forkWorktreePreview, worktreeBranch, worktreeRevision,
  type ForkCheckout, type ForkLaunch, type ForkNotice, type ForkOperation, type ForkPane, type ForkPreview, type ForkProgress,
  type ForkWorktreeLaunch, type ForkWorktreePreview } from './agent-fork';
import { previewAccepted, previewApps, previewBinding, previewEndpoint, previewFlag, previewHelperProbe,
  previewHelperProof, previewName, previewOffers, previewRegistered, previewRemoteView, previewTarget,
  previewView, type PreviewApp, type PreviewEndpoint, type PreviewHelperMethod, type PreviewHelperProbe,
  type PreviewHelperProof, type PreviewMethod, type PreviewOffer, type PreviewRemoteView,
  type PreviewTarget, type PreviewView } from './preview';
import {WORK_SMALL_BYTES,WORK_LARGE_BYTES,workBody,workCatalogue,workErrorCode,workJSON,verifiedWorkRead,workKind,workResource,type WorkCatalogue,type WorkRead,type WorkKind} from './work-inspection';
import {AGENT_REPLY_BYTES,AGENT_ERROR_BYTES,agentBody,agentJSON,agentErrorCode,agentTarget,agentName,correlatedAgent,type AgentTarget,type AgentSnapshot} from './agent-observation';
import {FILE_SMALL_BYTES,FILE_LARGE_BYTES,fileBody,fileErrorCode,fileJSON,fileList,fileScope,fileSearch,fileWriteStatus,verifiedFileRead,
  type FileRequest,type FileScope,type FileList,type FileRead,type FileSearch,type FileSearchMode,type FileWriteStatus} from './files';
import { appCatalog,appJSON,appKey,appMutationBody,appOperation,publicOperations,APP_CATALOG_BYTES,APP_RESPONSE_BYTES,type AppCatalog,type AppDomain,type AppIntent,type AppOperation,type PublicOperations } from './apps';
import { workspaceOutcome, type WorkspaceEdit, type WorkspaceOutcome } from './workspace';
import { machineJSON, machinePacket, type MachinePacket } from './machine-model';
import { OPERATOR_LAUNCH, OPERATOR_LIST, OPERATOR_PAGE_BYTES, OPERATOR_RECEIPT_BYTES,
  operatorJSON, operatorPage, operatorReceipt, operatorReference, operatorSelection,
  type OperatorPage, type OperatorReceipt, type OperatorReference, type OperatorSelection } from './machine-operator';
import { approvalHistory, catalog, candidate, change, digest, extensionKey, extensionLog, operationRecord,
  type ApprovalHistory, type Catalog, type Candidate, type Change, type ExtensionLog, type OperationRecord } from './extensions';
import { document, exitReport, integer, object, packetValue, paneStatus, parseJSON, ProtocolError, TerminalModel, text, uuid,
  type Document, type PaneStatus, type Snapshot, type UUID } from './protocol';
import { registrationBody, registrationEdit, registrationRecord, registrationSource, registrationTarget, sameRegistrationTarget, matchesRegistration,
  type RegistrationTarget, type RegistrationEdit, type RegistrationSource, type RegistrationRecord } from './registrations';
import { displayAck, displayCapabilities, displayFrame, displayFrameReply, displayIntent, displayMutationBody, displayOperation,
  displayPacket, displayPanes, displayPreferences, displaySubscribe, displayTarget,
  type DisplayCapabilities, type DisplayIntent, type DisplayOperation, type DisplayOperationKind, type DisplayPacket,
  type DisplayPreferences, type DisplayTarget } from './displays';

export interface TerminalTheme {
  appearance: 'dark' | 'light';
  foreground: readonly [number, number, number];
  background: readonly [number, number, number];
  cursor: readonly [number, number, number];
  ansi: readonly (readonly [number, number, number])[];
  fit_suppressed: boolean;
}

import {
  questionAccepted, questionChanged, questionList, questionMediaChunk, questionMediaRequest, questionRead, questionResponse,
  type PendingQuestion, type QuestionSubmission, type QuestionSummary,
} from './pane-questions';
import type { QuestionRequestScope } from './question-screen';
import {
  clipboardChunkBytes, clipboardChunkData, clipboardImageBytes, clipboardImagePath, clipboardPathReply,
  clipboardReplyBytes, type ClipboardImageInput,
} from './clipboard-image';
import {
  droppedFileError, droppedFileHold, droppedFileLimit, droppedFileName, droppedFilePaste,
  droppedFilePath, droppedFileReplyBytes, validateDroppedFiles, type DroppedFileInput,
} from './dropped-file';
import { graphArrangement, localGraph, type GraphArrangement, type GraphMove, type GraphWorkspace } from './agent-graph';
import { graphLinks, type GraphLinkPatch, type GraphLinks } from './graph-links';
import { graphForkOrigins, type GraphForkOrigins } from './graph-fork-origins';
import { graphHistory, graphHistoryAll, graphRunPacket, type GraphRun, type GraphRunUpdate } from './graph-history';
import { graphLimitPacket, graphLimitSubscription, type GraphLimitNotice, type GraphLimitPacket } from './graph-limit-notice';
import { graphRevisionPacket, graphRevisionSubscription, type GraphRevisionUpdate } from './graph-revision';
import { paneAdd, paneOptions, paneReceipt, type PaneAdd, type PaneOptions, type PaneReceipt } from './graph-pane';
import { GraphPaneRejected } from './graph-pane-operation';
import { desktopAgentPane, type DesktopAgentTarget } from './desktop-agent-target';
import { pasteInput } from './keyboard';
import {
  currentNoticeMatches, inboxNotices, liveNotices, notificationPacket, notificationReceipt, sharedDecisions,
  type Decision, type DecisionReceipt, type InboxNotices, type LiveNotices, type Notice, type NotificationPacket, type SharedDecisions,
} from './notifications';

export type Phase = 'auth_required' | 'connecting' | 'ready' | 'reconnecting' | 'protocol_error' | 'offline';
export interface BrowserContext {
  server_version: string;
  host: { os: 'linux' | 'windows' | 'darwin' | 'other'; hostname: string | null };
  terminal: { default_scrollback_lines: number };
}
export class OperationError extends Error {
  constructor(readonly code: string) { super(code); }
}
export class LoginHttpError extends OperationError {
  constructor(readonly status: number, readonly retryAfter: string | null) { super('login_http_error'); }
}
export interface Socket {
  readyState: number;
  bufferedAmount?: number;
  onmessage: ((event: MessageEvent) => void) | null;
  onclose: ((event: CloseEvent) => void) | null;
  onerror: ((event: Event) => void) | null;
  send(data: string): void;
  close(): void;
}
export interface Environment {
  fetch: typeof fetch;
  socket: () => Socket;
  binding?: () => object | null;
  sleep: (ms: number) => Promise<void>;
  terminalFileDownloadUrl?: (binding: object | undefined, id: UUID) => string;
  terminalFileSupported?: (binding: object) => boolean;
}
export interface PreviewConnection {
  readonly client: Client;
  readonly epoch: number;
  readonly binding: object | undefined;
}
export interface PreviewViewerTarget extends PreviewTarget {
  view_id: UUID;
}
export interface PreviewController {
  readonly connection: PreviewConnection;
  readonly remote?: PreviewRemoteView;
  readonly current: () => boolean;
}
export interface Hooks {
  phase: (phase: Phase) => void;
  state: (state: Document) => void;
  status: (pane: UUID, status: PaneStatus | null) => void;
  render: (snapshot: Snapshot, current: () => boolean) => Promise<boolean>;
  notice: (code: string) => void;
  agentDisplayChanged?: (subscription: UUID, rows: DisplayRow[]) => void;
  graphLimit?: (connection: UUID, notice: GraphLimitNotice) => void;
  graphLimitRetired?: (connection: UUID) => void;
  questionsChanged?: () => void;
  summarySourceChanged?: (subscription: UUID) => void;
  summarySettingsChanged?: (snapshot: SummarySettingsSnapshot) => void;
  notifications?: (packet: NotificationPacket) => void;
  displays?: (packet: DisplayPacket) => boolean;
  displayReset?: () => void;
  machines?: (packet: MachinePacket) => void;
  machinesReset?: () => void;
  machinesUnavailable?: () => void;
  machineMonitor?: boolean;
  inlineImages?: boolean;
  webPreferencesChanged?: () => void;
  customCommandsChanged?: (catalog: CommandCatalog) => void;
  customPopupClosed?: (launch: UUID, exit: number | null) => void;
}
interface Pending {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
  timer: ReturnType<typeof setTimeout>;
  apply?: (result: unknown) => void;
  current?: () => boolean;
  maxBytes?: number;
  graphPane?: boolean;
}
interface EmbeddedSink {
  current: () => boolean; render: (snapshot: Snapshot, current: () => boolean) => Promise<boolean>; lost: () => void;
  painted: boolean; closed: boolean; task: Promise<void> | null; latest: Snapshot | null; last: Snapshot | null; cancelled: Promise<void>; cancel: () => void;
}
interface Entry {
  model: TerminalModel; status: PaneStatus | null; subscribed: boolean;
  draining: boolean; painted: boolean; failed: boolean; ready: Promise<void>; settle: () => void;
  cancelled: Promise<void>; cancel: () => void;
  provisional?: { readonly token: object; readonly render: (snapshot: Snapshot, current: () => boolean) => Promise<boolean>; readonly current: () => boolean };
  embedded?: Set<EmbeddedSink>;
  handover?: { readonly render: (snapshot: Snapshot, current: () => boolean) => Promise<boolean>; readonly current: () => boolean };
}
interface GraphLimitWatch {
  readonly epoch: number;
  readonly connection: UUID;
  subscription: UUID | null;
}
interface GraphConnectionScope {
  epoch: number;
  sameConnection: () => boolean;
  current: () => boolean;
}
interface GraphWatch extends GraphConnectionScope {
  subscription: UUID | null;
  deliver: (update: GraphRunUpdate) => void;
  last: bigint | null;
}
interface GraphRevisionWatch extends GraphConnectionScope {
  deliver: (update: GraphRevisionUpdate, source?: 'event') => void;
  unavailable: boolean;
}
interface InstalledGraphRevisionWatch {
  watch: GraphRevisionWatch;
  subscription: UUID;
}
interface InputJob {
  bytes: Uint8Array; epoch: number; pane: UUID; run: UUID;
  popup?: object; embedded?: EmbeddedSink;
  image?: ImageInput; file?: FileInput; guard?: () => boolean;
}
interface FileInput {
  request: DroppedFileInput; controller: AbortController; connection: UUID;
  deadline: number; stopTimer: () => void; remote?: ClipboardTarget; sent: boolean; pending: Set<number>; partial: boolean;
}
interface ClipboardTarget {
  binding: object;
  connection: UUID;
  workspace: UUID;
}
interface ImageInput {
  request: ClipboardImageInput; read: Promise<Blob | {kind:'text'; text:string} | null>;
  controller: AbortController; cancelled: Promise<void>;
  remote?: ClipboardTarget;
}
function inputTransfer(job: InputJob | null): ImageInput | FileInput | undefined {
  return job?.image ?? job?.file;
}
const defaultEnvironment = (): Environment => ({
  fetch: (...args) => fetch(...args),
  socket: () => new WebSocket(`${location.protocol === 'https:' ? 'wss:' : 'ws:'}//${location.host}/api/v1/ws`, 'soda.v1'),
  sleep: ms => new Promise(resolve => setTimeout(resolve, ms)),
});
function httpError(status: number, mutation: boolean): OperationError {
  return new OperationError(({400:'invalid_input',401:'unauthorized',403:'forbidden',404:'not_found',409:'conflict',413:'observation_limit',429:'busy'} as Record<number,string>)[status] ?? (mutation ? 'outcome_unknown' : 'unavailable'));
}
const RELAY_ERROR_BYTES = 512;
type ObservationBusy = 'agent_busy' | 'file_busy' | 'work_busy';
const relayErrors: Record<number, readonly [wire: string, code: string]> = {
  400: ['machine_invalid', 'invalid_input'],
  404: ['machine_not_found', 'not_found'],
  409: ['machine_changed', 'conflict'],
  429: ['machine_busy', 'busy'],
  502: ['machine_outcome_unknown', 'outcome_unknown'],
  503: ['machine_unavailable', 'unavailable'],
};
// Fixed HTTP errors shared by A's middleware and B's current handlers.
const serviceErrors: Record<number, string> = {
  400: 'invalid_request',
  401: 'authentication_required',
  403: 'origin_or_host_rejected',
  404: 'not_found',
  409: 'invalid_request',
  413: 'input_limit',
  429: 'rate_limit',
};

function relayError(status: number, raw: string, busyCode: ObservationBusy | undefined): OperationError | null {
  let code: unknown;
  try {
    code = object(object(machineJSON(raw, RELAY_ERROR_BYTES), ['error']).error, ['code']).code;
  } catch {
    return null;
  }
  if (status === 429 && code === 'rate_limit' && busyCode) return new OperationError(busyCode);
  if (!busyCode && serviceErrors[status] === code && typeof code === 'string') return httpError(status, false);
  const fixed = relayErrors[status];
  if (!fixed || code !== fixed[0]) return null;
  if (busyCode) {
    if (status === 429) return new OperationError(busyCode);
    if (status === 404 || status === 409) return new OperationError('stale_connection');
    if (status === 502) return new OperationError('unavailable');
  }
  return new OperationError(fixed[1]);
}
/** One connection, a bounded visible set and a separate local input owner. Never replays mutations. */
export interface CheckedPromptTarget {workspace_id:string;pane_id:string;run_id:string;agent_id:string;source:ReportRef;tab_id:string;project_dir:string;name:string}
export type CheckedPromptOutcome = 'written'|'partial'|'unwritten'|'unknown';
export function checkedPromptText(value:string):string {
  text(value,8192);
  const bytes=new TextEncoder().encode(value).length;
  if(!value.trim()||bytes>8192||/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f]/u.test(value))throw new ProtocolError();
  return value;
}
export function checkedPromptReceipt(value:unknown,target:CheckedPromptTarget,input:string):CheckedPromptOutcome {
  const row=object(value,['target','expected_bytes','write']);
  const found=object(row.target,['workspace_id','pane_id','run_id','agent_id']);
  for(const key of ['workspace_id','pane_id','run_id','agent_id'] as const)if(uuid(found[key])!==target[key])throw new ProtocolError();
  const length=new TextEncoder().encode(checkedPromptText(input)).length;
  const expected=row.expected_bytes===null?null:integer(row.expected_bytes,1,8205);
  if(expected!==null&&expected!==length+1&&expected!==length+13)throw new ProtocolError();
  const raw=row.write as Record<string,unknown>|null, outcome=raw?.outcome;
  if(outcome==='unwritten'||outcome==='unknown'){object(raw,['outcome']);return outcome;}
  if(outcome!=='written'&&outcome!=='partial')throw new ProtocolError();
  const write=object(raw,['outcome','bytes']),bytes=integer(write.bytes,1,8205);
  if(expected===null||(outcome==='written'?bytes!==expected:bytes>=expected))throw new ProtocolError();
  return outcome;
}

export class Client {
  phase: Phase = 'offline';
  state: Document | null = null;
  readonly statuses = new Map<UUID, PaneStatus>();
  get status(): PaneStatus | null { return this.active ? this.statuses.get(this.active) ?? null : null; }
  private connection: UUID | null = null;
  /** Server-issued identity of this live socket, or null once it is retired. */
  get connectionId(): UUID | null { return this.connection; }
  private socket: Socket | null = null;
  private renderConnection: () => boolean = () => false;
  private epoch = 0;
  private stopped = true;
  private attempt = 0;
  private id = 0;
  private fileId = 0x80000000;
  private pending = new Map<number, Pending>();
  private expiredRequests = new Set<number>();
  private entries = new Map<UUID, Entry>();
  private visible = new Set<UUID>();
  private active: UUID | null = null;
  private viewRevision = 0;
  private displayPane: UUID | null = null;
  private reconciliation: Promise<void> | null = null;
  private controls: Promise<unknown> = Promise.resolve();
  private graphRequests: Promise<void> = Promise.resolve();
  private graphRequestCount = 0;
  private graphRemoteReads:Partial<Record<'catalog'|'observations',{epoch:number}>> = {};
  private preferencesPending: object | null = null;
  private graphLimitEnabled = false;
  private graphLimitWatch: GraphLimitWatch | undefined;
  private graphWatch: GraphWatch | undefined;
  private graphRevisionWatch: GraphRevisionWatch | undefined;
  private installedGraphRevisionWatch: InstalledGraphRevisionWatch | undefined;
  private graphRevisionTransition: { timedOut: boolean } | undefined;
  private scheduleWatch: { current: () => boolean; connection: () => boolean; changed: (revision: number) => void } | undefined;
  private scheduleRetire = new Set<() => void>();
  private graphWatchQueue: Promise<void> = Promise.resolve();
  private inputs: InputJob[] = [];
  private inputBytes = 0;
  private pumping = false;
  private activeInput: InputJob | null = null;
  private controlCount = 0;
  private heartbeat: ReturnType<typeof setInterval> | null = null;
  private welcomeTimer: ReturnType<typeof setTimeout> | null = null;
  private displayReads = new Set<AbortController>();
  private machineOverview = false;
  private machineSubscribed = false;
  private machinePending = false;
  private machineRetry: ReturnType<typeof setTimeout> | null = null;
  private machineRetries = 0;
  private env: Environment;
  private readonly rootEnvironment: Environment;
  private targetTransport: MachineTransport | null = null;
  private realmGeneration = 0;
  private retiring: object | null = null;
  private localLoggedOut = false;
  constructor(private readonly hooks: Hooks, env?: Environment, private readonly terminalTarget?: DesktopAgentTarget) {
    this.env = env ?? defaultEnvironment();
    this.rootEnvironment = this.env;
  }
  /** Synchronously retire the visible realm before any reactive selection changes. */
  retireTarget(): object {
    if (this.hooks.machineMonitor || this.terminalTarget || this.rootEnvironment.binding || this.retiring)
      throw new OperationError('invalid_request');
    const token = {}; this.retiring = token; this.realmGeneration++;
    this.stopped = true; this.clear('outcome_unknown');
    this.visible.clear(); this.active = null; this.viewRevision++; this.statuses.clear();
    this.state = null; this.targetTransport?.dispose(); this.targetTransport = null;
    this.phaseTo('offline');
    return token;
  }
  /** Install only the destination authorized by the matching retirement commit. */
  installTarget(token: object, target: {kind:'local'} | {kind:'machine'; transport:MachineTransport}): void {
    if (this.retiring !== token) throw new OperationError('stale_connection');
    this.env = target.kind === 'local' ? this.rootEnvironment : target.transport.environment;
    this.targetTransport = target.kind === 'machine' ? target.transport : null;
    this.retiring = null;
  }
  private phaseTo(value: Phase): void { this.phase = value; this.hooks.phase(value); }
  async terminalTheme(theme: TerminalTheme): Promise<void> {
    const epoch = this.epoch, connection = this.connection;
    const current = () => epoch === this.epoch && connection !== null && this.connection === connection && this.phase === 'ready';
    if (!current()) throw new OperationError('stale_connection');
    await this.control('terminal_theme', theme, value => { object(value, []); },
      () => { if (!current()) throw new OperationError('stale_connection'); }, current);
  }
  private setStatus(pane: UUID, value: PaneStatus | null): void {
    if (value) this.statuses.set(pane, value); else this.statuses.delete(pane);
    const lostTransferRun = (job: InputJob | null) => {
      const transfer = inputTransfer(job);
      return job && transfer && !transfer.controller.signal.aborted &&
        job.epoch === this.epoch && job.pane === pane && (value?.status !== 'running' || value.run_id !== job.run);
    };
    if (lostTransferRun(this.activeInput) || this.inputs.some(lostTransferRun)) this.discardInput();
    this.hooks.status(pane, value);
  }
  private release(pane: UUID, entry: Entry): void {
    entry.draining = true; entry.cancel(); entry.model.clear(); entry.settle();
    if (this.entries.get(pane) === entry) this.entries.delete(pane);
    this.setStatus(pane, null);
  }
  discardInput(): void {
    const active = inputTransfer(this.activeInput);
    if (this.inputs.length || active && !active.controller.signal.aborted) this.hooks.notice('input_discarded');
    for (const job of this.inputs) inputTransfer(job)?.controller.abort();
    active?.controller.abort();
    this.inputs = [];
    this.inputBytes = this.activeInput?.epoch === this.epoch ? this.activeInput.bytes.length : 0;
  }
  private clear(code: string): void {
    this.epoch++;
    for (const retire of this.scheduleRetire) retire();
    this.scheduleRetire.clear();
    for (const read of this.displayReads) read.abort(); // Keep permits until real read/cancel settles.
    if (this.heartbeat) clearInterval(this.heartbeat);
    if (this.welcomeTimer) clearTimeout(this.welcomeTimer);
    this.heartbeat = null; this.welcomeTimer = null;
    const socket = this.socket, connection = this.connection;
    this.socket = null; this.connection = null;
    if (socket) { socket.onmessage = null; socket.onclose = null; socket.onerror = null; socket.close(); }
    for (const value of this.pending.values()) { clearTimeout(value.timer); value.reject(new OperationError(code)); }
    this.pending.clear(); this.expiredRequests.clear(); this.fileId = 0x80000000; this.controls = Promise.resolve(); this.controlCount = 0;
    this.graphLimitWatch = undefined;
    if (this.graphLimitEnabled && connection !== null) this.hooks.graphLimitRetired?.(connection);
    this.graphWatch = undefined;
    this.graphRevisionWatch = undefined;
    this.installedGraphRevisionWatch = undefined;
    this.graphRevisionTransition = undefined;
    this.scheduleWatch = undefined;
    this.graphWatchQueue = Promise.resolve();
    for (const [pane, entry] of this.entries) this.release(pane, entry);
    this.reconciliation = null; this.displayPane = null;
    this.discardInput();
    this.hooks.displayReset?.();
    const hadMachineSubscription = this.machineSubscribed || this.hooks.machineMonitor && this.machinePending;
    this.machineSubscribed = false;
    this.machinePending = false;
    this.clearMachineRetry();
    if (hadMachineSubscription) this.hooks.machinesReset?.();
  }
  dispose(): void { this.stopped = true; this.realmGeneration++; this.retiring = null; this.clear('outcome_unknown'); this.targetTransport?.dispose(); this.targetTransport = null; this.phaseTo('offline'); }
  async start(): Promise<void> {
    if (this.retiring) throw new OperationError('stale_connection');
    this.stopped = false; this.attempt = 0; this.clear('outcome_unknown');
    this.phaseTo('connecting'); await this.open(this.epoch);
  }
  async login(token: string): Promise<void> {
    const realm = this.realmGeneration, env = this.env;
    await this.authenticate(token);
    if (realm !== this.realmGeneration || env !== this.env) throw new OperationError('outcome_unknown');
    await this.start();
  }
  /** Authenticate without opening a socket, for callers that own the connect step. */
  async authenticate(token: string, method: 'token' | 'otp' | 'totp' = 'token'): Promise<void> {
    const realm = this.realmGeneration, env = this.env;
    const raw = await this.http('/api/v1/login', { method: 'POST', body: JSON.stringify(method === 'token' ? { token } : { token, method }), headers: { 'Content-Type': 'application/json' } }, undefined, { loginStatus: true });
    if (realm !== this.realmGeneration || env !== this.env) throw new OperationError('outcome_unknown');
    const result = object(raw, ['authenticated']);
    if (result.authenticated !== true) throw new ProtocolError();
    this.localLoggedOut = false;
  }
  async browserContext(): Promise<BrowserContext> {
    this.requireReady();
    const epoch = this.epoch, connection = this.connection;
    const value = object(await this.http('/api/v1/browser-context'), ['server_version', 'host', 'terminal']);
    if (epoch !== this.epoch || !connection || connection !== this.connection || this.phase !== 'ready') throw new OperationError('stale_connection');
    const host = object(value.host, ['os', 'hostname']), terminal = object(value.terminal, ['default_scrollback_lines']);
    if (host.os !== 'linux' && host.os !== 'windows' && host.os !== 'darwin' && host.os !== 'other') throw new ProtocolError();
    const hostname = host.hostname === null ? null : text(host.hostname, 4096);
    return { server_version: text(value.server_version, 4096), host: { os: host.os, hostname },
      terminal: { default_scrollback_lines: integer(terminal.default_scrollback_lines, 0, 100_000) } };
  }
  async getDesktopSettings():Promise<DesktopSettings> {
    const generation=this.machineOperatorGeneration;
    if(generation===null)throw new OperationError('stale_connection');
    const raw=await this.http('/api/v1/desktop-settings',{},undefined,{maximum:4096,expectedStatus:200});
    if(this.machineOperatorGeneration!==generation)throw new OperationError('stale_connection');
    return desktopSettings(raw);
  }
  async setDesktopSettings(revision:UUID|null,policy:DesktopPolicy):Promise<DesktopSettings> {
    const generation=this.machineOperatorGeneration;
    if(generation===null)throw new OperationError('stale_connection');
    if(revision!==null)uuid(revision);
    if(!isValidDesktopPolicy(policy))throw new OperationError('invalid_input');
    let raw:unknown;
    try {raw=await this.http('/api/v1/desktop-settings',{method:'POST',redirect:'error',headers:{'Content-Type':'application/json'},body:JSON.stringify({expected_revision:revision,policy})},undefined,{maximum:4096,expectedStatus:200});}
    catch(error){if(error instanceof ProtocolError)throw new OperationError('outcome_unknown');throw error;}
    if(this.machineOperatorGeneration!==generation)throw new OperationError('outcome_unknown');
    try{return desktopSettings(raw);}catch{throw new OperationError('outcome_unknown');}
  }
  async getAssistantSettings(): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http('/api/v1/assistant/settings', {}, undefined, { maximum: 8192, expectedStatus: 200 });
    if (this.machineOperatorGeneration !== generation) throw new OperationError('stale_connection');
    return raw;
  }
  async setAssistantSettings(enabled: boolean): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    let raw: unknown;
    try {
      raw = await this.http(
        '/api/v1/assistant/settings',
        { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ enabled }) },
        undefined,
        { maximum: 8192, expectedStatus: 200 },
      );
    } catch (error) {
      if (error instanceof ProtocolError) throw new OperationError('outcome_unknown');
      throw error;
    }
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async getVscodeSettings(): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http('/api/v1/vscode/settings', {}, undefined, { maximum: 8192, expectedStatus: 200 });
    if (this.machineOperatorGeneration !== generation) throw new OperationError('stale_connection');
    return raw;
  }
  async setVscodeSettings(permissions: { enabled: boolean; allowInput: boolean; allowFit: boolean }): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http(
      '/api/v1/vscode/settings',
      { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(permissions) },
      undefined,
      { maximum: 8192, expectedStatus: 200 },
    );
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async setAutoResume(enabled: boolean): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http(
      '/api/v1/agents/integrations/auto-resume',
      { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ enabled }) },
      undefined,
      { maximum: 4096, expectedStatus: 200 },
    );
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async getServerSessions(): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http('/api/v1/server/sessions', {}, undefined, { maximum: 65536, expectedStatus: 200 });
    if (this.machineOperatorGeneration !== generation) throw new OperationError('stale_connection');
    return raw;
  }
  async stopServer(): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    return await this.http(
      '/api/v1/server/stop',
      { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: '{}' },
      undefined,
      { maximum: 4096, expectedStatus: 200 },
    );
  }
  async removeWorktree(path: string, force = false): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http(
      '/api/v1/worktrees/remove',
      { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ path, force }) },
      undefined,
      { maximum: 8192, expectedStatus: 200 },
    );
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async desktopEndpoint(action: 'status' | 'initialize' | 'required' | 'trust' | 'revoke', body?: unknown): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const init: RequestInit = action === 'status'
      ? {}
      : { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body ?? {}) };
    const raw = await this.http(`/api/v1/desktop/endpoint/${action}`, init, undefined, { maximum: 65536, expectedStatus: 200 });
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async desktopNativeHelper(action: 'start' | 'stop', viewerId: string): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http(
      `/api/v1/desktop/native-helper/${action}`,
      { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ viewerId }) },
      undefined,
      { maximum: 8192, expectedStatus: 200 },
    );
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async getMachinePairingRequests(): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http('/api/v1/machines/pairing-requests', {}, undefined, { maximum: 65536, expectedStatus: 200 });
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async rejectMachinePairingRequest(requestId: string): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http(
      '/api/v1/machines/pairing-requests/reject',
      { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ requestId }) },
      undefined,
      { maximum: 4096, expectedStatus: 200 },
    );
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async listMachines(): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http('/api/v1/machines', {}, undefined, { maximum: 131072, expectedStatus: 200 });
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async assistantReminders(action: 'list' | 'save' | 'ack' | 'remove', body?: unknown): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const path = action === 'list' || action === 'save'
      ? '/api/v1/assistant/reminders'
      : `/api/v1/assistant/reminders/${action}`;
    const init: RequestInit = action === 'list'
      ? {}
      : { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body ?? {}) };
    const raw = await this.http(path, init, undefined, { maximum: 65536, expectedStatus: 200 });
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async workAgentRequests(action: 'list' | 'launch' | 'reject', body?: unknown): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const path = action === 'list'
      ? '/api/v1/work/agent-requests'
      : `/api/v1/work/agent-${action}`;
    const init: RequestInit = action === 'list'
      ? {}
      : { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body ?? {}) };
    const raw = await this.http(path, init, undefined, { maximum: 65536, expectedStatus: 200 });
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async editPaneScrollback(paneId: string): Promise<{ ok: boolean; paneId: string; filePath?: string; editor?: string }> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http(
      `/api/v1/panes/${encodeURIComponent(paneId)}/scrollback-edit`,
      { method: 'POST', redirect: 'error' },
      undefined,
      { maximum: 8192, expectedStatus: 200 },
    );
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw as { ok: boolean; paneId: string; filePath?: string; editor?: string };
  }
  async fileApi(action: 'resolve' | 'info' | 'read', path: string, base?: string): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http(
      `/api/v1/fs/${action}`,
      { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(base ? { path, base } : { path }) },
      undefined,
      { maximum: 512 * 1024, expectedStatus: 200 },
    );
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async viewerTabsApi(action: 'list' | 'create' | 'update' | 'remove', body?: unknown): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = action === 'list'
      ? await this.http('/api/v1/viewer-tabs', {}, undefined, { maximum: 65536, expectedStatus: 200 })
      : action === 'remove'
        ? await this.http(`/api/v1/viewer-tabs/${encodeURIComponent(String((body as { id?: unknown })?.id ?? ''))}`, { method: 'DELETE', redirect: 'error' }, undefined, { maximum: 65536, expectedStatus: 200 })
        : await this.http('/api/v1/viewer-tabs', { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body ?? {}) }, undefined, { maximum: 65536, expectedStatus: 200 });
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async desktopAgentApi(action: string, body?: unknown): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http(
      `/api/v1/desktop/agent/${encodeURIComponent(action)}`,
      { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body ?? {}) },
      undefined,
      { maximum: 65536, expectedStatus: 200 },
    );
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async assistantChatSend(text: string, paneId?: string): Promise<unknown> {
    const generation = this.machineOperatorGeneration;
    if (generation === null) throw new OperationError('stale_connection');
    const raw = await this.http(
      '/api/v1/assistant/chat',
      { method: 'POST', redirect: 'error', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(paneId ? { text, paneId } : { text }) },
      undefined,
      { maximum: 16384, expectedStatus: 200 },
    );
    if (this.machineOperatorGeneration !== generation) throw new OperationError('outcome_unknown');
    return raw;
  }
  async getWebPreferences(): Promise<WebPreferences> {
    const current = this.localManagementConnection();
    if (!current()) throw new OperationError('stale_connection');
    const value = await this.control('web_preferences_get', {}, undefined, () => {
      if (!current()) throw new OperationError('stale_connection');
    }, current);
    if (!current()) throw new OperationError('stale_connection');
    return webPreferences(value);
  }
  async patchWebPreferences(patch: WebPatch): Promise<WebPreferences> {
    const current = this.localManagementConnection();
    if (!current()) throw new OperationError('stale_connection');
    if (this.preferencesPending) throw new OperationError('busy');
    if (patch.expected_revision !== null) uuid(patch.expected_revision);
    const keys = Object.keys(patch.set);
    if ((!keys.length && !patch.reset.length) || keys.some(k => !isWebField(k) || patch.set[k as keyof typeof patch.set] == null) ||
        patch.reset.some(k => !isWebField(k) || keys.includes(k)) || new Set(patch.reset).size !== patch.reset.length ||
        new TextEncoder().encode(JSON.stringify({ id: 2147483647, method: 'web_preferences_patch', params: patch })).length > 256 * 1024)
      throw new OperationError('invalid_input');
    const pending = {}; this.preferencesPending = pending;
    try {
      const value = await this.control('web_preferences_patch', patch, undefined, () => {
        if (!current()) throw new OperationError('stale_connection');
      });
      if (!current()) throw new OperationError('outcome_unknown');
      try { return webPreferences(value); } catch { throw new OperationError('outcome_unknown'); }
    } finally { if (this.preferencesPending === pending) this.preferencesPending = null; }
  }
  async logout(): Promise<void> {
    // A failed logout must not claim that the server revoked its cookie.
    const realm = this.realmGeneration, env = this.env;
    const raw = await this.http('/api/v1/logout', { method: 'POST' });
    if (realm !== this.realmGeneration || env !== this.env) throw new OperationError('outcome_unknown');
    const result = object(raw, ['authenticated']);
    if (result.authenticated !== false) throw new ProtocolError();
    this.localLoggedOut = true;
    this.stopped = true; this.clear('outcome_unknown'); this.state = null; this.phaseTo('auth_required');
  }
  private async http(path: string, init: RequestInit = {}, cancelled?: Promise<void>, observation: { maximum?:number; readOnly?:boolean; parse?:(raw:string,maximum:number)=>unknown; expectedStatus?:number; error?:(status:number,raw:string)=>OperationError; errorMaximum?:number; busyCode?:ObservationBusy; timeout?:number; loginStatus?:boolean } = {}): Promise<unknown> {
    const controller = new AbortController(), timer = setTimeout(() => controller.abort(), observation.timeout ?? 12000);
    const mutating=Boolean(init.method)&&!observation.readOnly;
    const uncertain = mutating ? 'outcome_unknown' : 'unavailable';
    const env = this.env, realm = this.realmGeneration, binding = env.binding?.(), epoch = this.epoch;
    const checkBinding = () => {
      if (realm !== this.realmGeneration || env !== this.env || (env.binding && (epoch !== this.epoch || binding !== env.binding()))) {
        throw new OperationError(mutating ? 'outcome_unknown' : 'stale_connection');
      }
    };
    let finished = false;
    void cancelled?.then(() => { if (!finished) controller.abort(); });
    try {
      const response = await env.fetch(path, { ...init, credentials: 'same-origin', cache: 'no-store', signal: controller.signal });
      if (!response.ok && observation.loginStatus) { await response.body?.cancel().catch(() => {}); checkBinding(); throw new LoginHttpError(response.status, response.headers.get('retry-after')); }
      if (observation.expectedStatus === 204 && response.status === 204) { checkBinding(); return undefined; }
      const scopedFailure = !response.ok && env.binding !== undefined;
      const jsonResponse = response.headers.get('content-type')?.split(';')[0] === 'application/json';
      if (!response.ok && !observation.error && (!scopedFailure || !jsonResponse)) {
        await response.body?.cancel().catch(() => {});
        checkBinding();
        throw scopedFailure ? new OperationError(uncertain) : httpError(response.status, mutating);
      }
      const maximum=response.ok?(observation.maximum??65536):(observation.errorMaximum??(scopedFailure?RELAY_ERROR_BYTES:65536));
      if (observation.expectedStatus!==undefined && (response.ok&&response.status!==observation.expectedStatus || !jsonResponse)) {
        await response.body?.cancel().catch(()=>{});throw new ProtocolError();
      }
      const declared=response.headers.get('content-length');
      if(observation.parse&&declared!==null&&(!/^[0-9]+$/.test(declared)||!Number.isSafeInteger(Number(declared))||Number(declared)>maximum)) {
        await response.body?.cancel().catch(()=>{});throw new ProtocolError();
      }
      const reader = response.body?.getReader(); if (!reader) throw new ProtocolError();
      const decoder = new TextDecoder('utf-8', { fatal: true }); let raw = '', size = 0;
      try {
        for (;;) {
          const { done, value } = await reader.read(); if (done) break;
          size += value.byteLength; if (size > maximum) throw new ProtocolError();
          raw += decoder.decode(value, { stream: true });
        }
        raw += decoder.decode();
      } finally { await reader.cancel(); }
      checkBinding();
      if (!response.ok) {
        const error = scopedFailure ? relayError(response.status, raw, observation.busyCode) : null;
        throw error ?? observation.error?.(response.status, raw) ?? (scopedFailure ? new OperationError(uncertain) : httpError(response.status, mutating));
      }
      return observation.parse ? observation.parse(raw,maximum) : parseJSON(raw, maximum);
    } catch (error) {
      checkBinding();
      if (mutating && env.binding && error instanceof ProtocolError) throw new OperationError('outcome_unknown');
      if (error instanceof OperationError || error instanceof ProtocolError) throw error;
      throw new OperationError(uncertain);
    } finally { finished = true; clearTimeout(timer); }
  }
  private shouldAttemptLocalLogin(): boolean {
    if (this.localLoggedOut || this.env.binding || this.hooks.machineMonitor) return false;
    if (typeof window === 'undefined' || !window.location) return false;
    const host = window.location.hostname.toLowerCase();
    return host === 'localhost' || host === '127.0.0.1' || host === '::1' || host === '[::1]';
  }
  private async open(epoch: number): Promise<void> {
    const env = this.env, realm = this.realmGeneration;
    try {
      let auth: Record<string, unknown>;
      try {
        auth = object(await this.http('/api/v1/session'), ['authenticated']);
      } catch (error) {
        if (error instanceof OperationError && error.code === 'unauthorized' && this.shouldAttemptLocalLogin()) {
          try {
            auth = object(await this.http('/api/v1/local-login', { method: 'POST' }), ['authenticated']);
          } catch (localError) {
            if (localError instanceof OperationError && (localError.code === 'unauthorized' || localError.code === 'forbidden')) {
              throw error;
            }
            throw localError;
          }
        } else {
          throw error;
        }
      }
      if (auth.authenticated !== true) throw new ProtocolError();
      if (epoch !== this.epoch || realm !== this.realmGeneration || env !== this.env || this.stopped) return;
      const binding = env.binding?.();
      if (binding === null) throw new OperationError('stale_connection');
      const socket = env.socket(); this.socket = socket;
      const connection = () => epoch === this.epoch && realm === this.realmGeneration && env === this.env && this.socket === socket && binding !== null && binding === env.binding?.();
      this.renderConnection = connection;
      let chain = Promise.resolve(), queuedBytes = 0, queuedFrames = 0;
      this.welcomeTimer = setTimeout(() => this.lost(epoch), 5000);
      socket.onmessage = event => {
        if (typeof event.data !== 'string') { this.protocol(new ProtocolError()); return; }
        const size = new TextEncoder().encode(event.data).length;
        queuedBytes += size; queuedFrames++;
        if (queuedBytes > 20 * 1024 * 1024 || queuedFrames > 128) { this.protocol(new ProtocolError()); return; }
        chain = chain.then(async () => {
          if (epoch !== this.epoch) return;
          if (typeof event.data !== 'string') throw new ProtocolError();
          await this.receive(event.data, epoch, size, connection);
        }).catch(error => { if (epoch === this.epoch) this.protocol(error); }).finally(() => { queuedBytes -= size; queuedFrames--; });
      };
      socket.onclose = () => this.lost(epoch);
      socket.onerror = () => this.lost(epoch);
    } catch (error) {
      if (epoch !== this.epoch) return;
      if (error instanceof ProtocolError) this.protocol(error);
      else if (error instanceof OperationError && error.code === 'unauthorized') {
        this.stopped = true; this.clear('outcome_unknown'); this.state = null; this.phaseTo('auth_required');
      } else this.lost(epoch);
    }
  }
  private protocol(error: unknown): void {
    if (this.hooks.machineMonitor) {
      this.lost(this.epoch);
      return;
    }
    this.stopped = true; this.clear('outcome_unknown'); this.phaseTo('protocol_error');
    this.hooks.notice(error instanceof OperationError && error.code === 'observation_limit' ? 'observation_limit' : 'protocol_error');
  }
  private lost(epoch: number): void {
    if (epoch !== this.epoch || this.stopped) return;
    this.clear('outcome_unknown');
    if (++this.attempt > 6) { this.phaseTo('offline'); return; }
    this.phaseTo('reconnecting');
    const next = this.epoch;
    void this.env.sleep(Math.min(250 * 2 ** (this.attempt - 1), 5000)).then(() => {
      if (next === this.epoch && !this.stopped) void this.open(next);
    });
  }
  setMachineOverview(enabled: boolean): void {
    if (!this.hooks.machines || this.machineOverview === enabled) return;
    this.machineOverview = enabled;
    this.clearMachineRetry();
    this.syncMachineOverview();
  }
  retryMachineOverview(): void {
    if (!this.machineOverview) return;
    this.clearMachineRetry();
    this.syncMachineOverview();
  }
  private clearMachineRetry(): void {
    if (this.machineRetry !== null) clearTimeout(this.machineRetry);
    this.machineRetry = null;
    this.machineRetries = 0;
  }
  private syncMachineOverview(): void {
    if (this.phase !== 'ready' || this.machinePending || this.machineRetry !== null ||
      this.machineOverview === this.machineSubscribed) return;
    const enabled = this.machineOverview, epoch = this.epoch;
    this.machinePending = true;
    const method = enabled ? 'machines_subscribe' : 'machines_unsubscribe';
    const field = enabled ? 'subscribed' : 'unsubscribed';
    void this.control(method, undefined, value => {
      if (object(value, [field])[field] !== true) throw new ProtocolError();
      this.machineSubscribed = enabled;
    }).then(() => {
      if (epoch !== this.epoch) return;
      this.machinePending = false;
      this.clearMachineRetry();
      this.syncMachineOverview();
    }).catch(error => {
      if (epoch !== this.epoch) return;
      if (this.hooks.machineMonitor && enabled) {
        this.lost(epoch);
        return;
      }
      this.machinePending = false;
      if (!enabled || !this.machineOverview) { this.report(error); return; }
      this.hooks.machinesUnavailable?.();
      if (++this.machineRetries <= 6) {
        this.machineRetry = setTimeout(() => {
          this.machineRetry = null;
          if (epoch === this.epoch && this.machineOverview) this.syncMachineOverview();
        }, Math.min(250 * 2 ** (this.machineRetries - 1), 5000));
      }
    });
  }
  private displayScope: { id: UUID; targets: AgentDisplayTarget[]; current: () => boolean } | undefined;
  private gridListeners = new Set<(pane:UUID,run:UUID,generation:bigint)=>void>();
  onPaneGridChanged(listener:(pane:UUID,run:UUID,generation:bigint)=>void):()=>void {this.gridListeners.add(listener);return ()=>this.gridListeners.delete(listener);}
  private gridGeneration(value:unknown):bigint {
    if(typeof value!=='string'||!/^(0|[1-9][0-9]{0,19})$/.test(value))throw new ProtocolError();
    const n=BigInt(value);if(n>18446744073709551615n)throw new ProtocolError();return n;
  }
  private async receive(raw: string, epoch: number, wireBytes: number, connection: () => boolean): Promise<void> {
    const parsed = parseJSON(raw);
    if (parsed && typeof parsed==='object' && !Array.isArray(parsed) && (parsed as Record<string,unknown>).event==='pane_grid_changed') {
      if(!connection())return;const event=object(parsed,['event','pane_id','run_id','generation']);
      const pane=uuid(event.pane_id),run=uuid(event.run_id),generation=this.gridGeneration(event.generation);
      if(!this.entries.has(pane))return;
      for(const listener of this.gridListeners)listener(pane,run,generation);return;
    }
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed) && (parsed as Record<string, unknown>).event === 'custom_commands_changed') {
      const event = object(parsed, ['event', 'catalog']);
      if (!this.connection || this.env.binding) throw new ProtocolError();
      this.hooks.customCommandsChanged?.(commandCatalog(event.catalog)); return;
    }
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed) && (parsed as Record<string, unknown>).event === 'custom_command_popup_closed') {
      const event = object(parsed, ['event','launch_id','pane_id','run_id','exit_code']);
      if (!this.connection || this.env.binding) throw new ProtocolError();
      const launch = uuid(event.launch_id); uuid(event.pane_id); uuid(event.run_id);
      const exit = event.exit_code === null ? null : integer(event.exit_code, -2147483648, 2147483647);
      this.hooks.customPopupClosed?.(launch, exit); return;
    }
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed) && (parsed as Record<string, unknown>).event === 'web_preferences_changed') {
      const hasValues = Object.hasOwn(parsed, 'values');
      const hasByClient = Object.hasOwn(parsed, 'by_client_id');
      const keys = ['event', 'revision'];
      if (hasValues) keys.push('values');
      if (hasByClient) keys.push('by_client_id');
      const event = object(parsed, keys);
      if (event.revision !== null) uuid(event.revision);
      if (!this.connection || this.env.binding) throw new ProtocolError();
      this.hooks.webPreferencesChanged?.();
      return;
    }
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed) && (parsed as Record<string, unknown>).event === 'schedules_changed') {
      const event = object(parsed, ['event', 'revision']);
      const revision = integer(event.revision, 0, Number.MAX_SAFE_INTEGER);
      if (!this.connection || this.env.binding) throw new ProtocolError();
      if (this.scheduleWatch?.current()) this.scheduleWatch.changed(revision);
      return;
    }
    const graphLimit = graphLimitPacket(parsed, wireBytes);
    if (graphLimit !== null) {
      if (graphLimit !== 'ignored') this.receiveGraphLimit(graphLimit);
      return;
    }
    const graphRun = graphRunPacket(parsed, wireBytes);
    if (graphRun) {
      if (!this.connection || this.env.binding) throw new ProtocolError();
      this.receiveGraphRun(graphRun);
      return;
    }
    if ((parsed as {event?:unknown}|null)?.event === 'graph_remote_catalog_changed') {
      if(wireBytes>4096 || !this.connection || this.env.binding)throw new ProtocolError();
      const event=object(parsed,['event','subscription_id','scope']);const id=uuid(event.subscription_id);
      if(event.scope!=='catalog'&&event.scope!=='catalog_refresh'&&event.scope!=='observations')throw new ProtocolError();
      const installed=this.installedGraphRevisionWatch;
      if(installed?.subscription===id && this.currentGraphRevisionWatch(installed.watch))installed.watch.deliver({kind:'catalog_changed',scope:event.scope},'event');
      return;
    }
    const graphRevision = graphRevisionPacket(parsed, wireBytes);
    if (graphRevision) {
      if (!this.connection || this.env.binding) throw new ProtocolError();
      const installed = this.installedGraphRevisionWatch;
      if (installed?.subscription === graphRevision.subscription && this.currentGraphRevisionWatch(installed.watch))
        installed.watch.deliver(graphRevision.state, 'event');
      return;
    }
    const notification = notificationPacket(parsed, wireBytes);
    if (notification) {
      if (!this.connection || !this.hooks.notifications) throw new ProtocolError();
      if (this.env.binding?.() !== null) this.hooks.notifications(notification);
      return;
    }
    if (questionChanged(parsed)) {
      if (!this.connection || !this.hooks.questionsChanged) throw new ProtocolError();
      if (this.env.binding?.() !== null) this.hooks.questionsChanged();
      return;
    }
    const machines = machinePacket(parsed, raw);
    if (machines) {
      if (!this.connection || !this.hooks.machines) throw new ProtocolError();
      if (this.machineOverview && this.machineSubscribed) this.hooks.machines(machines);
      return;
    }
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed) && (parsed as Record<string, unknown>).event === 'agent_display_changed') {
      if (wireBytes > 1024 * 1024) throw new ProtocolError();
      const event = object(parsed, ['event','subscription_id','rows']); const id=uuid(event.subscription_id), scope=this.displayScope;
      if (scope?.id === id && scope.current()) this.hooks.agentDisplayChanged?.(id, displayRows(event.rows,scope.targets));
      return;
    }
    const settingsChange = summarySettingsChanged(parsed);
    if (settingsChange) {
      if (!this.connection || this.env.binding) throw new ProtocolError();
      this.hooks.summarySettingsChanged?.(settingsChange);
      return;
    }
    const summarySource = summarySourceChanged(parsed);
    if (summarySource) {
      if (!this.connection || !this.hooks.summarySourceChanged) throw new ProtocolError();
      if (this.env.binding?.() !== null) this.hooks.summarySourceChanged(summarySource);
      return;
    }
    const value = displayPacket(parsed, wireBytes) ?? packetValue(parsed, wireBytes);
    if ('event' in value && (value.event === 'displays_changed' || value.event === 'display_message')) {
      if (!this.connection || !this.hooks.displays) throw new ProtocolError();
      // Synchronous metadata application / current port handoff, never HTTP, RPC or author execution.
      if (this.hooks.displays(value) !== true) throw new ProtocolError();
      if (epoch === this.epoch && this.connection) this.send({ id: 0, method: 'display_ack', params: displayAck(value.subscription, value.message_id) });
      return;
    }
    if ('id' in value) {
      const pending = this.pending.get(value.id);
      if (!pending) {
        if (value.id > 0x80000000 && value.id <= this.fileId) return;
        if (this.expiredRequests.delete(value.id)) return;
        throw new ProtocolError();
      }
      this.pending.delete(value.id); clearTimeout(pending.timer);
      if (pending.maxBytes !== undefined && wireBytes > pending.maxBytes) {
        const error = new ProtocolError(); pending.reject(error); throw error;
      }
      if (pending.current && !pending.current()) pending.reject(new OperationError('stale_connection'));
      else if ('error' in value) pending.reject(pending.graphPane ? new GraphPaneRejected(value.error.code) : new OperationError(value.error.code));
      else {
        try { pending.apply?.(value.result); pending.resolve(value.result); }
        catch (error) { pending.reject(error instanceof Error ? error : new ProtocolError()); throw error; }
      }
      return;
    }
    if (value.event === 'welcome') {
      if (this.connection) throw new ProtocolError();
      this.connection = value.connection_id;
      if (this.welcomeTimer) clearTimeout(this.welcomeTimer); this.welcomeTimer = null;
      const ready = () => {
        this.phaseTo('ready');
        this.startGraphLimitWatch();
        this.heartbeat = setInterval(() => {
          void this.control('ping').then(() => { if (epoch === this.epoch) this.attempt = 0; }).catch(() => this.lost(epoch));
        }, 20000);
        this.syncMachineOverview();
      };
      if (this.hooks.machineMonitor) {
        ready();
      } else {
        // Do not await a reply from within the ordered message consumer.
        void this.control('state_read').then(result => {
          if (epoch !== this.epoch) return;
          this.publish(document(result)); ready();
          void this.view([...this.visible], this.active).catch(error => this.report(error));
        }).catch(error => { if (epoch === this.epoch) error instanceof ProtocolError ? this.protocol(error) : this.lost(epoch); });
      }
      return;
    }
    if (!this.connection) throw new ProtocolError();
    if (value.event === 'state_changed') {
      if (!this.hooks.machineMonitor) this.publish(value.state);
      return;
    }
    const entry = this.entries.get(value.pane_id);
    if (!entry) throw new ProtocolError();
    if (value.event === 'terminal_begin') this.displayPane = value.pane_id;
    if (entry.draining) return;
    let terminalEvent = value;
    if (value.event === 'terminal_commit' && value.graphics && !this.hooks.inlineImages) {
      const { graphics: _graphics, ...text } = value;
      terminalEvent = text;
    }
    const snapshot = entry.model.apply(terminalEvent, new TextEncoder().encode(raw).length);
    // A logical retained-payload budget; not a claim about the JS engine's heap.
    let retained = 0; for (const item of this.entries.values()) retained += item.model.retainedBytes;
    if (retained > 64 * 1024 * 1024) {
      throw new OperationError('observation_limit');
    }
    if (snapshot) {
      let timer: ReturnType<typeof setTimeout> | undefined, painted: boolean, finished = false;
      const deadline = performance.now() + 2500;
      let handover = entry.handover;
      let provisional = !handover && !this.visible.has(value.pane_id) ? entry.provisional : undefined;
      const embedded = !handover && !provisional && !this.visible.has(value.pane_id) ? [...entry.embedded ?? []].find(s => !s.closed && s.current()) : undefined;
      if (!handover && !provisional && !embedded && !this.visible.has(value.pane_id)) {
        entry.draining=true;entry.cancel();entry.settle();
        this.send({id:0,method:'pane_ack',params:{pane_id:value.pane_id,run_id:value.run_id,sequence:value.sequence}});
        void this.reconcile().catch(()=>{});return;
      }
      let ordinaryPaint = !embedded;
      for (const sink of entry.embedded ?? []) if (sink !== embedded) this.paintEmbedded(entry, sink, snapshot);
      const current = () => !finished && performance.now() < deadline && connection() &&
        this.entries.get(value.pane_id) === entry && !entry.draining && !entry.failed &&
        entry.status?.run_id === value.run_id && entry.model.current === snapshot &&
        (handover ? entry.handover === handover && handover.current() : provisional
          ? entry.provisional === provisional && provisional.current() : embedded ? !!entry.embedded?.has(embedded) && !embedded.closed && embedded.current() : this.visible.has(value.pane_id));
      try { painted = await Promise.race([handover ? handover.render(snapshot, current)
        : provisional ? provisional.render(snapshot, current)
        : embedded ? Promise.race([this.paintEmbedded(entry, embedded, snapshot).then(() => embedded.last === snapshot && current()), embedded.cancelled.then(() => false)])
        : this.hooks.render(snapshot, current), entry.cancelled.then(() => false), new Promise<never>((_, reject) => {
        timer = setTimeout(() => reject(new ProtocolError()), 2500);
      })]); } finally { finished = true; if (timer) clearTimeout(timer); }
      if (!connection() || epoch !== this.epoch || entry.draining || this.entries.get(value.pane_id) !== entry) return;
      // A destroyed component is not a successful paint. Visible failures close
      // the connection rather than leaving an unacknowledged pane accepting keys.
      if (!painted && (entry.provisional && !entry.provisional.current() || entry.handover && !entry.handover.current())) {
        entry.provisional = undefined; entry.handover = undefined; handover=undefined; provisional=undefined; entry.painted=false;
        if (!entry.embedded?.size && !this.visible.has(value.pane_id)) {
          entry.draining = true; entry.cancel(); entry.settle();
          this.send({ id: 0, method: 'pane_ack', params: { pane_id: value.pane_id, run_id: value.run_id, sequence: value.sequence } });
          void this.reconcile().catch(() => {}); return;
        }
      }
      if (!painted && !provisional && !handover) {
        const replacement = !this.visible.has(value.pane_id) ? [...entry.embedded ?? []].find(s => s !== embedded && !s.closed && s.current()) : undefined;
        if (replacement) {
          const valid = () => connection() && this.entries.get(value.pane_id) === entry && !entry.draining &&
            entry.model.current === snapshot && !!entry.embedded?.has(replacement) && !replacement.closed && replacement.current();
          let retryTimer: ReturnType<typeof setTimeout> | undefined;
          try { await Promise.race([this.paintEmbedded(entry, replacement, snapshot), replacement.cancelled,
            new Promise<void>(resolve => {retryTimer=setTimeout(resolve,Math.max(0,deadline-performance.now()));})]); }
          finally {if(retryTimer)clearTimeout(retryTimer);}
          painted = performance.now()<deadline && replacement.last === snapshot && valid();ordinaryPaint=false;
          if (painted) replacement.painted = true;
        } else if (this.visible.has(value.pane_id)) {
          let retryFinished=false, retryTimer:ReturnType<typeof setTimeout>|undefined;
          const valid = () => !retryFinished && performance.now()<deadline && connection() && this.entries.get(value.pane_id) === entry && !entry.draining &&
            entry.model.current === snapshot && this.visible.has(value.pane_id);
          try {
            painted = await Promise.race([this.hooks.render({...snapshot, reset:true}, valid), entry.cancelled.then(()=>false),
              new Promise<boolean>(resolve=>{retryTimer=setTimeout(()=>resolve(false),Math.max(0,deadline-performance.now()));})]);
            painted = painted && valid();
          } finally {retryFinished=true;if(retryTimer)clearTimeout(retryTimer);}
          if(!connection() || epoch!==this.epoch || entry.draining || this.entries.get(value.pane_id)!==entry)return;
          ordinaryPaint=true;
          if (painted) entry.painted = true;
        } else {
          entry.draining = true; entry.cancel(); entry.settle();
          this.send({ id: 0, method: 'pane_ack', params: { pane_id: value.pane_id, run_id: value.run_id, sequence: value.sequence } });
          void this.reconcile().catch(() => {}); return;
        }
      }
      if (!painted) throw new ProtocolError();
      if (embedded && embedded.last === snapshot) embedded.painted = !embedded.closed && embedded.current();
      if (!entry.handover && ordinaryPaint) entry.painted = true;
      entry.settle();
      this.send({ id: 0, method: 'pane_ack', params: { pane_id: value.pane_id, run_id: value.run_id, sequence: value.sequence } });
      if (this.displayPane === value.pane_id) this.displayPane = null;
      this.attempt = 0;
      if ((snapshot.exit || snapshot.error) && entry.status) {
        entry.status = { ...entry.status, status: snapshot.error ? 'failed' : 'exited', exit: snapshot.exit, error: snapshot.error };
        this.setStatus(value.pane_id, entry.status);
      }
    }
  }
  private publish(value: Document): void {
    this.state = value; this.hooks.state(value);
    if (this.terminalTarget && !desktopAgentPane(value, this.terminalTarget)) {
      void this.view([], null).catch(error => this.report(error));
      return;
    }
    const existing = new Set(value.snapshot.workspaces.flatMap(w => w.tabs.flatMap(t => t.panes.filter(p => p.content.kind === 'terminal').map(p => p.id))));
    for (const [pane, entry] of this.entries) if (!existing.has(pane)) {
      entry.draining = true; entry.painted = false; entry.cancel(); entry.settle();
      if (pane === this.active) this.discardInput();
    }
  }
  private send(value: unknown, attempted?: () => void): void {
    if (!this.socket || this.socket.readyState !== 1 || !this.connection) throw new OperationError('unavailable');
    const raw = JSON.stringify(value);
    attempted?.();
    try { this.socket.send(raw); } catch { throw new OperationError('outcome_unknown'); }
  }
  private request(
    method: string, params?: unknown, apply?: (result: unknown) => void, current?: () => boolean,
    timeoutMs = 5000, afterSend?: (id: number) => void, onSlowReply?: () => void, attempted?: () => void,
  ): Promise<unknown> {
    if (this.pending.size >= 32) return Promise.reject(new OperationError('busy'));
    if (this.id === 0x7fffffff) return Promise.reject(new OperationError('request_limit'));
    const id = ++this.id;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        if (onSlowReply) {
          onSlowReply();
          return;
        }
        this.pending.delete(id);
        const stale = current !== undefined && !current();
        if (stale || method === 'graph_remote_catalog_get' || method === 'graph_limit_watch' || method === 'graph_fork_origins_get'
          || method === 'agent_fork_status' || method === 'agent_fork_notice_status') {
          // Monotonic request IDs let retired requests ignore their late replies.
          if (this.expiredRequests.size >= 64) {
            const oldest = this.expiredRequests.values().next().value;
            if (oldest !== undefined) this.expiredRequests.delete(oldest);
          }
          this.expiredRequests.add(id);
          reject(new OperationError(stale ? 'stale_connection' : 'unavailable'));
          return;
        }
        reject(new OperationError('outcome_unknown'));
        // A late reply cannot be paired safely. Renew the epoch without replay.
        this.lost(this.epoch);
      }, timeoutMs);
      const maxBytes = method.startsWith('web_preferences_') ? 256 * 1024 + 1024 : method.startsWith('graph_pane_') ? 8192 : method === 'system_resources' || method === 'resource_monitor' || method === 'agent_usage_accounts' ? 256 * 1024 : method === 'agent_usage_analysis_generate' ? 1024 * 1024 : method === 'agent_usage_insights' ? 1024 * 1024 : method === 'agent_usage_account_cost' ? 65536 : method === 'agent_usage' ? 8192 : method === 'agent_prompt_checked' ? 1024 : method === 'child_control' || method === 'child_send' ? 2048 : method === 'child_usage_read' ? 65536 : method === 'codex_subagents' ? 128 * 1024 : method === 'child_history' ? 1024 * 1024 : method === 'agent_session_todos' ? 512 * 1024 : method === 'agent_session_notes' || method === 'agent_session_note_save' || method === 'agent_session_note_delete' ? 784 * 1024 : method === 'agent_sessions' || method === 'agent_conversation' || method === 'child_transcript_read' || method === 'agent_display_watch' ? 1024 * 1024 : method === 'agent_resume' ? 2048 : undefined;
      this.pending.set(id, { resolve, reject, timer, apply, current, maxBytes, graphPane: method.startsWith('graph_pane_') });
      try {
        const frame = { id, method, ...(params === undefined ? {} : { params }) };
        if (method.startsWith('graph_pane_') && new TextEncoder().encode(JSON.stringify(frame)).length > 8192) throw new OperationError('input_limit');
        this.send(frame, attempted);
        afterSend?.(id);
      } catch (error) { this.pending.delete(id); clearTimeout(timer); reject(error); }
    });
  }
  async readIntegrations(current: () => boolean): Promise<NativeIntegrationStatus> {
    if (!current()) throw new OperationError('stale_connection');
    const raw = await this.request('agent_integrations_status', {}, undefined, current);
    if (!current()) throw new OperationError('stale_connection');
    return decodeIntegrationStatus(raw);
  }
  async changeStatusline(action: 'install' | 'uninstall', current: () => boolean) {
    if (!current()) throw new OperationError('stale_connection');
    let sent = false;
    try {
      const raw = await this.request(action === 'install' ? 'agent_statusline_install' : 'agent_statusline_uninstall',
        {}, undefined, current, 30_000, undefined, undefined, () => { sent = true; });
      if (!current()) throw new OperationError('outcome_unknown');
      try { return decodeMutation(raw); } catch { throw new OperationError('outcome_unknown'); }
    } catch (error) {
      if (sent && (!current() || error instanceof ProtocolError || error instanceof OperationError &&
          ['outcome_unknown', 'stale_connection', 'unavailable'].includes(error.code)))
        throw new OperationError('outcome_unknown');
      throw error;
    }
  }
  async changeAgentHook(kind: 'claude' | 'codex' | 'copilot' | 'agy' | 'muse' | 'grok' | 'cursor', action: 'install' | 'uninstall', current: () => boolean) {
    if (!current()) throw new OperationError('stale_connection');
    let sent = false;
    try {
      const raw = await this.request('agent_hook_change',
        {kind,action}, undefined, current, 30_000, undefined, undefined, () => { sent = true; });
      if (!current()) throw new OperationError('outcome_unknown');
      try { return decodeMutation(raw); } catch { throw new OperationError('outcome_unknown'); }
    } catch (error) {
      if (sent && (!current() || error instanceof ProtocolError || error instanceof OperationError &&
          ['outcome_unknown', 'stale_connection', 'unavailable'].includes(error.code)))
        throw new OperationError('outcome_unknown');
      throw error;
    }
  }
  private control(
    method: string, params?: unknown, apply?: (result: unknown) => void, beforeSend?: () => void,
    current?: () => boolean, afterSend?: (id: number) => void, onSlowReply?: () => void, attempted?: () => void,
  ): Promise<unknown> {
    if (this.controlCount >= 32) return Promise.reject(new OperationError('busy'));
    this.controlCount++; const epoch = this.epoch;
    const helperOperation = method.startsWith('preview_helper_');
    const releaseAfterSend = helperOperation || method === 'agent_start' || method === 'custom_command_run' || method.startsWith('graph_pane_') || method === 'display_subscribe' || method === 'display_frame'
      || method === 'notification_live_subscribe' || method === 'notification_inbox_subscribe' || method === 'notification_inbox_unsubscribe' || method === 'notification_subscribe'
      || method === 'notification_summary' || method === 'notification_update' || method === 'notification_current' || method === 'notification_confirm_open' || method === 'agent_summary' || method === 'agent_summary_cached'
      || method === 'agent_summary_models' || method === 'agent_summary_model_options' || method === 'agent_summary_cancel'
      || method === 'graph_read' || method === 'graph_remote_catalog_get' || method === 'graph_links_get' || method === 'graph_links_update'
      || method === 'graph_history' || method === 'graph_history_watch' || method === 'graph_history_unwatch'
      || method === 'graph_settings_watch' || method === 'graph_settings_unwatch'
      || method === 'graph_arrangement_get' || method === 'graph_arrangement_move' || method === 'graph_fork_origins_get'
      || method === 'graph_limit_watch'
      || method === 'agent_sessions' || method === 'agent_resume'
      || method === 'agent_fork_preview' || method === 'agent_fork_start' || method === 'agent_fork_status'
      || method === 'agent_fork_notice_status'
      || method === 'agent_fork_worktree_preview' || method === 'agent_fork_worktree_start'
      || method === 'agent_usage_accounts' || method === 'agent_usage_analysis_generate' || method === 'agent_usage_analysis_cancel' || method === 'agent_usage_insights' || method === 'agent_usage_account_cost' || method === 'agent_prompt_checked' || method === 'child_control' || method === 'child_send' || method === 'codex_subagents' || method === 'child_history'
      || method === 'child_history_transcript_open' || method === 'child_history_usage_open'
      || method === 'child_transcript_open' || method === 'child_transcript_read' || method === 'child_transcript_close' || method === 'child_usage_open' || method === 'child_usage_read'
      || (method === 'state_read' && current !== undefined)
      || method === 'system_resources' || method === 'resource_monitor' || method === 'agent_usage' || method === 'agent_display_watch' || method === 'agent_display_seen' || method === 'agent_conversation' || method === 'agent_conversation_source_watch' || method === 'agent_conversation_source_unwatch' || method.startsWith('agent_session_');
    let sent: (() => void) | undefined;
    const dispatched = releaseAfterSend ? new Promise<void>(resolve => { sent = resolve; }) : null;
    const result = this.controls.then(async () => {
      if (epoch !== this.epoch) throw new OperationError('stale_connection');
      await this.env.sleep(80);
      if (epoch !== this.epoch) throw new OperationError('stale_connection');
      beforeSend?.();
      const timeout = method.startsWith('graph_pane_') ? 12_000 : method === 'agent_summary' || method === 'agent_usage_analysis_generate' ? 156_000
        : method === 'agent_usage_insights' ? 15_000
        : method === 'child_send' ? 12_500
        : method === 'agent_start' ? 10_000
        : method === 'agent_resume' ? 25_000
        : method === 'agent_fork_start' ? 25_000
        : method === 'agent_fork_worktree_start' ? 38_000
        : method === 'graph_remote_catalog_get' || method === 'graph_links_update' || method === 'graph_arrangement_get' || method === 'graph_arrangement_move' ? 11_000
        : helperOperation || (method === 'agent_summary_models' || method === 'agent_summary_model_options') ? 15_000 : undefined;
      const reply = this.request(method, params, apply, current, timeout, afterSend, onSlowReply, attempted);
      sent?.();
      const value = await reply;
      const field = ({ ping: 'pong', pane_subscribe: 'subscribed', pane_unsubscribe: 'unsubscribed' } as Record<string,string>)[method];
      if (field && object(value, [field])[field] !== true) throw new ProtocolError();
      return value;
    });
    // Keep one paced send lane and bounded pending replies. Display completion
    // must not hold a terminal unsubscribe behind an already blocked receiver.
    if (dispatched) { this.controls = dispatched; void result.catch(() => sent?.()); }
    else this.controls = result.catch(() => undefined);
    return result.catch(error => {
      if (epoch === this.epoch && error instanceof ProtocolError) this.protocol(error);
      throw error;
    }).finally(() => { if (epoch === this.epoch) this.controlCount--; });
  }
  summaryConnection(): () => boolean {
    const epoch = this.epoch, realm = this.realmGeneration, connection = this.connection, binding = this.env.binding?.();
    return () => epoch === this.epoch && this.realmGeneration === realm && connection !== null &&
      this.connection === connection && this.phase === 'ready' && binding !== null &&
      binding === this.env.binding?.();
  }

  scheduleConnection(): () => boolean {
    const epoch = this.epoch;
    return () => !this.env.binding && !this.terminalTarget && epoch === this.epoch && this.phase === 'ready' && !!this.connection;
  }

  async watchSchedules(current: () => boolean, changed: (revision: number) => void): Promise<number> {
    if (!current() || this.scheduleWatch) throw new OperationError('stale_connection');
    const watch = { current, connection: this.scheduleConnection(), changed };
    this.scheduleWatch = watch;
    try {
      let revision = 0;
      await this.control('schedules_subscribe', undefined, value => {
        revision = integer(object(value, ['revision']).revision, 0, Number.MAX_SAFE_INTEGER);
      }, () => { if (!current()) throw new OperationError('stale_connection'); }, current);
      return revision;
    } catch (error) {
      if (this.scheduleWatch === watch) this.scheduleWatch = undefined;
      throw error;
    }
  }

  async unwatchSchedules(current: () => boolean): Promise<void> {
    const watch = this.scheduleWatch;
    if (!watch || watch.current !== current) return;
    this.scheduleWatch = undefined;
    if (!watch.connection()) return;
    await this.control('schedules_unsubscribe', undefined, value => {
      if (object(value, ['unsubscribed']).unsubscribed !== true) throw new ProtocolError();
    }, () => { if (!watch.connection()) throw new OperationError('stale_connection'); }, watch.connection);
  }

  async scheduleHttp(path: string, init: RequestInit, current: () => boolean, maximum: number, status: number,
    disposed?: Promise<void>): Promise<unknown> {
    const realm = this.realmGeneration, env = this.env, isCurrent = () => realm === this.realmGeneration && env === this.env && current();
    if (!isCurrent()) throw new OperationError('stale_connection');
    const mutating = init.method !== undefined && init.method !== 'GET';
    let retire!: () => void;
    const retired = new Promise<void>(resolve => { retire = resolve; });
    this.scheduleRetire.add(retire);
    const cancellation = disposed ? Promise.race([retired, disposed]) : retired;
    try {
      const value = await Promise.race([
        this.http(path, init, cancellation, {
          maximum, expectedStatus: status, errorMaximum: 8192,
          error: (httpStatus, raw) => {
            try {
              const code = object(object(parseJSON(raw, 8192), ['error']).error, ['code']).code;
              if (serviceErrors[httpStatus] === code) return httpError(httpStatus, mutating);
            } catch { /* A malformed error cannot prove rejection. */ }
            return new OperationError(mutating ? 'outcome_unknown' : 'unavailable');
          },
        }),
        cancellation.then(() => { throw new OperationError(mutating ? 'outcome_unknown' : 'stale_connection'); }),
      ]);
      if (!isCurrent()) throw new OperationError(mutating ? 'outcome_unknown' : 'stale_connection');
      return value;
    } catch (error) {
      if (!isCurrent() || mutating && error instanceof ProtocolError) throw new OperationError(mutating ? 'outcome_unknown' : 'stale_connection');
      throw error;
    } finally {
      this.scheduleRetire.delete(retire);
    }
  }

  private async summaryControl<T>(
    method: string, params: unknown, parse: (reply: unknown) => T, current?: () => boolean,
  ): Promise<T> {
    const connection = this.summaryConnection();
    const valid = () => connection() && (current?.() ?? true);
    let result!: T;
    const deadline = performance.now() + 5000;
    let attempts = 0;
    for (;;) {
      try {
        await this.control(method, params, reply => { result = parse(reply); },
          () => { if (!valid()) throw new OperationError('stale_connection'); }, valid);
        return result;
      } catch (error) {
        if (!(error instanceof OperationError) || error.code !== 'capacity' || !valid() || performance.now() >= deadline || ++attempts >= 20) throw error;
        await this.env.sleep(150);
      }
    }
  }

  async readNotificationSummary(notice: Notice, current: () => boolean): Promise<{ status: string; revision: UUID | null; headline?: string }> {
    const connection = this.localManagementConnection();
    const valid = () => connection() && current();
    let result!: { status: string; revision: UUID | null; headline?: string };
    const { workspace_id, pane_id, run_id, notice_id } = notice;
    await this.control('notification_summary', { workspace_id, pane_id, run_id, notice_id }, reply => {
      if (!reply || typeof reply !== 'object' || Array.isArray(reply)) throw new ProtocolError();
      const row = reply as Record<string, unknown>;
      if (row.workspace_id !== workspace_id || row.pane_id !== pane_id || row.run_id !== run_id || row.notice_id !== notice_id || row.kind !== notice.kind || row.occurred_at !== notice.occurred_at) throw new ProtocolError();
      uuid(row.agent_id); if (row.revision !== null) uuid(row.revision);
      if (!['disabled', 'waiting', 'summarizing', 'ready', 'error'].includes(row.status as string)) throw new ProtocolError();
      if (row.status === 'ready' && (typeof row.headline !== 'string' || !row.headline || [...row.headline].length > 40 || /[\x00-\x1f\x7f]/.test(row.headline))) throw new ProtocolError();
      result = { status: row.status as string, revision: row.revision as UUID | null, ...(row.status === 'ready' ? { headline: row.headline as string } : {}) };
    }, () => { if (!valid()) throw new OperationError('stale_connection'); }, valid);
    return result;
  }

  async readSummarySettings(current: () => boolean): Promise<SummarySettingsSnapshot> {
    const connection = this.localManagementConnection();
    const valid = () => connection() && current();
    let result!: SummarySettingsSnapshot;
    await this.control('agent_summary_settings_get', {}, reply => { result = summarySettingsSnapshot(reply); },
      () => { if (!valid()) throw new OperationError('stale_connection'); }, valid);
    return result;
  }

  async saveSummarySettings(revision: UUID | null, settings: SavedSummarySettings | null,
    current: () => boolean, afterSend?: () => void): Promise<SummarySettingsSnapshot> {
    const connection = this.localManagementConnection();
    const valid = () => connection() && current();
    let result!: SummarySettingsSnapshot;
    await this.control('agent_summary_settings_set', { expected_revision: revision === null ? null : uuid(revision),
      settings: settings === null ? null : savedSummarySettings(settings) }, reply => { result = summarySettingsSnapshot(reply); },
      () => { if (!valid()) throw new OperationError('stale_connection'); }, valid, afterSend);
    return result;
  }

  private async toolsControl<T>(method: string, params: unknown, parse: (v: unknown) => T, current: () => boolean, afterSend?: () => void): Promise<T> {
    const connection = this.localManagementConnection(); const valid = () => connection() && current(); let result!: T;
    const retryRead = method === 'agent_session_tools_watch' || method === 'agent_session_notes' || method === 'agent_session_todos';
    const deadline = performance.now() + 5000;
    let attempts = 0;
    for (;;) {
      try {
        await this.control(method, params, value => { result = parse(value); }, () => { if (!valid()) throw new OperationError('stale_connection'); }, valid, afterSend);
        return result;
      } catch (error) {
        if (!retryRead || !(error instanceof OperationError) || error.code !== 'capacity' || !valid() || performance.now() >= deadline || ++attempts >= 20) throw error;
        await this.env.sleep(150);
      }
    }
  }
  watchToolsSource(pane: SummaryPane, subscription: UUID, current: () => boolean): Promise<ReportRef | null> {
    const id=uuid(subscription); return this.toolsControl('agent_session_tools_watch', {...summaryPane(pane),subscription_id:id}, v=>toolsSubscription(v,id),current);
  }
  readSessionNotes(pane: SummaryPane, source: ReportRef, current: () => boolean): Promise<Notes> {
    return this.toolsControl('agent_session_notes',{...summaryPane(pane),source},v=>parseNotes(v,source),current);
  }
  readSessionTodos(pane: SummaryPane, source: ReportRef, current: () => boolean): Promise<Todos> {
    return this.toolsControl('agent_session_todos',{...summaryPane(pane),source},v=>parseTodos(v,source),current);
  }
  saveSessionNote(pane: SummaryPane, source: ReportRef, fields: NoteFields, previous: {id:UUID;revision:number}|undefined, current: () => boolean, afterSend?: () => void): Promise<Notes & {saved_id?:UUID}> {
    return this.toolsControl('agent_session_note_save',{...summaryPane(pane),source,fields,...(previous?{previous}:{})},v=>parseNotes(v,source,true),current,afterSend);
  }
  deleteSessionNote(pane: SummaryPane, source: ReportRef, previous: {id:UUID;revision:number}, current: () => boolean, afterSend?: () => void): Promise<Notes> {
    return this.toolsControl('agent_session_note_delete',{...summaryPane(pane),source,previous},v=>parseNotes(v,source),current,afterSend);
  }

  private resourceFlight: Promise<unknown> | undefined;
  private async resourceRead<T>(method: 'system_resources' | 'resource_monitor', decode: (value: unknown) => T, current: () => boolean): Promise<T> {
    const connection=this.localManagementConnection(), valid=()=>connection()&&current();
    while(this.resourceFlight) { const prior=this.resourceFlight; try { await prior; } catch { /* prior reader owns its result */ } if(!valid())throw new OperationError('stale_connection'); }
    if(!valid())throw new OperationError('stale_connection');
    let result!:T;
    const flight=this.control(method,{},reply=>{result=decode(reply);},()=>{if(!valid())throw new OperationError('stale_connection');},valid);
    this.resourceFlight=flight;
    try {await flight;return result;} finally {if(this.resourceFlight===flight)this.resourceFlight=undefined;}
  }
  readSystemResources(current: () => boolean) { return this.resourceRead('system_resources',systemResources,current); }
  readResourceMonitor(current: () => boolean) { return this.resourceRead('resource_monitor',resourceMonitor,current); }

  async readUsageAccounts(current:()=>boolean):Promise<AccountSnapshot> {
    const connection=this.localManagementConnection(),valid=()=>connection()&&current();let snapshot!:AccountSnapshot;
    await this.control('agent_usage_accounts',{},value=>{snapshot=accountSnapshot(value);},()=>{if(!valid())throw new OperationError('stale_connection');},valid);
    return snapshot;
  }

  async readUsageInsights(input: UsageInsightsParams, current: () => boolean): Promise<UsageInsights> {
    const params=insightParams(input), connection=this.localManagementConnection(), valid=()=>connection()&&current();
    if(new TextEncoder().encode(JSON.stringify(params)).length>2048)throw new ProtocolError();
    if(!valid())throw new OperationError('stale_connection');
    let result!:UsageInsights;
    await this.control('agent_usage_insights',params,value=>{result=usageInsights(value,params);},()=>{if(!valid())throw new OperationError('stale_connection');},valid);
    if(!valid())throw new OperationError('stale_connection');
    return result;
  }

  async readUsageAccountCost(key: string, current: () => boolean): Promise<AccountCost> {
    accountCostKey(key);
    const connection=this.localManagementConnection(), valid=()=>connection()&&current();
    if(!valid())throw new OperationError('stale_connection');
    let result!:AccountCost;
    await this.control('agent_usage_account_cost',{account_key:key},value=>{result=accountCost(value,key);},()=>{if(!valid())throw new OperationError('stale_connection');},valid);
    if(!valid())throw new OperationError('stale_connection');
    return result;
  }

  async readAgentUsage(input: UsageTarget, current: () => boolean): Promise<UsageReading> {
    const target=usageTarget(input), connection=this.localManagementConnection(), valid=()=>connection()&&current();
    let result!:UsageReading;
    await this.control('agent_usage',target,value=>{result=agentUsage(value,target);},()=>{if(!valid())throw new OperationError('stale_connection');},valid);
    return result;
  }

  async watchAgentDisplay(subscription: UUID, panes: readonly AgentDisplayTarget[], current: () => boolean): Promise<DisplayRow[]> {
    const id=uuid(subscription), targets=panes.map(agentDisplayTarget), connection=this.localManagementConnection();
    if(targets.length>64 || new Set(targets.map(p=>p.pane_id)).size!==targets.length) throw new ProtocolError();
    const valid=()=>connection()&&current(); if(!valid())throw new OperationError('stale_connection');
    const scope={id,targets,current:valid}; this.displayScope=scope;
    let rows!:DisplayRow[];
    try {
      await this.control('agent_display_watch',{subscription_id:id,panes:targets},reply=>{const value=object(reply,['subscription_id','rows']);if(uuid(value.subscription_id)!==id)throw new ProtocolError();rows=displayRows(value.rows,targets);},()=>{if(!valid())throw new OperationError('stale_connection');},valid);
      return rows;
    } catch(error) {if(this.displayScope===scope)this.displayScope=undefined;throw error;}
  }
  async seenAgentDisplay(target: AgentDisplayTarget, instance: UUID, sequence: number, current: () => boolean): Promise<void> {
    const pane=agentDisplayTarget(target), instance_id=uuid(instance), completion_seq=integer(sequence,0,Number.MAX_SAFE_INTEGER), connection=this.localManagementConnection();
    if(Object.values(pane).includes(instance_id))throw new ProtocolError();
    const valid=()=>connection()&&current();
    await this.control('agent_display_seen',{...pane,instance_id,completion_seq},reply=>{if(object(reply,['seen']).seen!==true)throw new ProtocolError();},()=>{if(!valid())throw new OperationError('stale_connection');},valid);
  }

  readConversationPage(pane: SummaryPane, source: PageSource, cursor: ConversationCursor | undefined, current: () => boolean): Promise<ConversationPage> {
    const params = conversationRequest(pane, source, cursor);
    return this.summaryControl('agent_conversation', params, reply => conversationPage(reply, source, cursor), current);
  }

  private childReadFlight: Promise<unknown> | undefined;
  async openChildTranscript(pane: AgentDisplayTarget, agent: string, revision: string, before: () => boolean, current: () => boolean): Promise<string> {
    const connection=this.localManagementConnection(), valid=()=>connection()&&current(); let selection='';
    await this.control('child_transcript_open',{...agentDisplayTarget(pane),agent_id:childId(agent),report_revision:uuid(revision)},value=>{selection=childSelection(value);},()=>{if(!valid()||!before())throw new OperationError('stale_connection');},valid);
    return selection;
  }
  async openChildHistory(purpose:'transcript'|'usage', pane:AgentDisplayTarget, agent:string, revision:string, entry:string, before:()=>boolean, current:()=>boolean):Promise<string> {
    const connection=this.localManagementConnection(), valid=()=>connection()&&current();let selection='';
    await this.control(purpose==='transcript'?'child_history_transcript_open':'child_history_usage_open',
      {...agentDisplayTarget(pane),agent_id:childId(agent),report_revision:uuid(revision),entry_id:uuid(entry)},
      value=>{selection=childSelection(value);},()=>{if(!valid()||!before())throw new OperationError('stale_connection');},valid);
    return selection;
  }
  async readChildTranscript(selection: string, agent: string, cursor: import('./agent-conversation').ConversationCursor | null, current: () => boolean): Promise<ChildPage> {
    const connection=this.localManagementConnection(), valid=()=>connection()&&current();
    while(this.childReadFlight) {const previous=this.childReadFlight;try {await previous;} catch {} if(!valid())throw new OperationError('stale_connection');}
    if(!valid())throw new OperationError('stale_connection');
    const id=uuid(selection); let result!:ChildPage;
    const flight=this.control('child_transcript_read',{selection_id:id,...(cursor?{cursor:conversationCursor(cursor)}:{})},value=>{result=childPage(value,id,childId(agent));},()=>{if(!valid())throw new OperationError('stale_connection');},valid);
    this.childReadFlight=flight;
    try {await flight;return result;} finally {if(this.childReadFlight===flight)this.childReadFlight=undefined;}
  }
  async openChildUsage(pane: AgentDisplayTarget, agent: string, revision: string, before: () => boolean, current: () => boolean, birthWitness?: string): Promise<string> {
    const connection=this.localManagementConnection(),valid=()=>connection()&&current(); let selection='';
    if (birthWitness !== undefined && !/^[a-f0-9]{64}$/.test(birthWitness)) throw new ProtocolError();
    await this.control('child_usage_open',{...agentDisplayTarget(pane),agent_id:childId(agent),report_revision:uuid(revision),...(birthWitness === undefined ? {} : {birth_witness:birthWitness})},value=>{selection=childSelection(value);},()=>{if(!valid()||!before())throw new OperationError('stale_connection');},valid);
    return selection;
  }
  async readChildUsage(selection:string, agent:string, current:()=>boolean):Promise<ChildUsageResult> {
    const connection=this.localManagementConnection(),valid=()=>connection()&&current();
    while(this.childReadFlight){const previous=this.childReadFlight;try {await previous;} catch {} if(!valid())throw new OperationError('stale_connection');}
    if(!valid())throw new OperationError('stale_connection');
    const id=uuid(selection);let result!:ChildUsageResult;
    const flight=this.control('child_usage_read',{selection_id:id},value=>{result=childUsage(value,id,childId(agent));},()=>{if(!valid())throw new OperationError('stale_connection');},valid);
    this.childReadFlight=flight;
    try {await flight;return result;} finally {if(this.childReadFlight===flight)this.childReadFlight=undefined;}
  }
  async closeChildTranscript(selection: string, current: () => boolean): Promise<void> {
    const connection=this.localManagementConnection(),valid=()=>connection()&&current(),id=uuid(selection);
    await this.control('child_transcript_close',{selection_id:id},value=>{if(childSelection(value)!==id)throw new ProtocolError();},()=>{if(!valid())throw new OperationError('stale_connection');},valid);
  }

  async previewChildControl(pane:AgentDisplayTarget, agent:string, revision:string, before:()=>boolean):Promise<ChildControl> {
    const connection=this.localManagementConnection(); let result!:ChildControl;
    await this.control('child_control',{...agentDisplayTarget(pane),agent_id:uuid(agent),report_revision:uuid(revision)},
      value=>{result=childControl(value);},()=>{if(!connection()||!before())throw new OperationError('stale_connection');},connection);
    return result;
  }
  async sendChildControl(pane:AgentDisplayTarget, agent:string, revision:string, lease:string, request:string, input:string, before:()=>boolean):Promise<ChildSend> {
    const connection=this.localManagementConnection();
    if(!input.trim()||input.includes('\0')||input.length>16384 || [...input].some(c=>{const n=c.codePointAt(0)!;return n>=0xd800&&n<=0xdfff;}))throw new ProtocolError();
    const params={...agentDisplayTarget(pane),agent_id:uuid(agent),report_revision:uuid(revision),lease_id:uuid(lease),request_id:uuid(request),text:input};
    let result!:ChildSend, dispatched=false;
    try {
      await this.control('child_send',params,value=>{result=childSend(value);},
        ()=>{if(!connection()||!before())throw new OperationError('stale_connection');},connection,()=>{dispatched=true;});
      return result;
    } catch(error) {
      if(dispatched && (error instanceof ProtocolError || error instanceof OperationError && ['outcome_unknown','stale_connection','unavailable'].includes(error.code)))throw new OperationError('outcome_unknown');
      throw error;
    }
  }

  async checkedParentPrompt(target:CheckedPromptTarget,input:string,before:()=>boolean,sent:()=>void):Promise<CheckedPromptOutcome> {
    const connection=this.localManagementConnection(),pane=agentTarget({workspace_id:target.workspace_id,pane_id:target.pane_id,run_id:target.run_id}),agent_id=uuid(target.agent_id),source=reportRef(target.source);
    if(Object.values(pane).includes(agent_id))throw new ProtocolError();
    const tab_id=uuid(target.tab_id),project_dir=text(target.project_dir,4096),name=agentName(target.name),body=checkedPromptText(input);
    if(!/^(?:\/|[A-Za-z]:[\\/]|\\\\)/u.test(project_dir)||/[\u0000-\u001f\u007f-\u009f]/u.test(project_dir))throw new ProtocolError();
    const params={...pane,agent_id,text:body,source,tab_id,project_dir,name};
    if(new TextEncoder().encode(JSON.stringify({id:1,method:'agent_prompt_checked',params})).length>24576)throw new ProtocolError();
    let result!:CheckedPromptOutcome, dispatched=false;
    try {
      await this.control('agent_prompt_checked',params,value=>{result=checkedPromptReceipt(value,target,body);},
        ()=>{if(!connection()||!before())throw new OperationError('stale_connection');},connection,()=>{dispatched=true;sent();});
      return result;
    } catch(error) {
      if(dispatched && (error instanceof ProtocolError || error instanceof OperationError && ['outcome_unknown','stale_connection','unavailable'].includes(error.code)))throw new OperationError('outcome_unknown');
      throw error;
    }
  }

  async readCodexSubagents(input:AgentDisplayTarget, source:Pick<ReportRef,'kind'|'session_id'>, current:()=>boolean):Promise<CodexChildren> {
    const target=agentDisplayTarget(input),connection=this.localManagementConnection(),valid=()=>connection()&&current();let result!:CodexChildren;
    await this.control('codex_subagents',target,value=>{result=codexChildren(value,target,source);},()=>{if(!valid())throw new OperationError('stale_connection');},valid);
    return result;
  }
  async readChildHistory(input:AgentDisplayTarget, source:ReportRef, offset:number, limit:number, revision:string|undefined, current:()=>boolean):Promise<import('@sodashitsu/protocol').AgentSubagentHistoryResult> {
    const target=agentDisplayTarget(input),connection=this.localManagementConnection(),valid=()=>connection()&&current();let result!:import('@sodashitsu/protocol').AgentSubagentHistoryResult;
    const params={...target,report_revision:uuid(source.report_revision),offset:integer(offset,0,256),limit:integer(limit,1,64),...(revision?{revision:uuid(revision)}:{})};
    await this.control('child_history',params,value=>{result=codexHistory(value,target,source);},()=>{if(!valid())throw new OperationError('stale_connection');},valid);
    return result;
  }

  async readAgentSubagents(input: AgentDisplayTarget, current: () => boolean, cancelled?: Promise<void>): Promise<SubagentSnapshot> {
    const target = subagentTarget(input), connection = this.localManagementConnection();
    if (!connection() || !current()) throw new OperationError('stale_connection');
    const result = await this.http('/api/v1/agents/subagents', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(target) }, cancelled, { maximum: 24576, readOnly: true });
    if (!connection() || !current()) throw new OperationError('stale_connection');
    return agentSubagents(result, target);
  }

  async reportedSession(pane: SummaryPane, current: () => boolean): Promise<PageSource | null> {
    const target = summaryPane(pane), connection = this.localManagementConnection();
    const result = await this.http('/api/v1/agents/reported', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(target) }, undefined,
      { maximum: 4096, readOnly: true });
    if (!connection() || !current()) throw new OperationError('stale_connection');
    const row = object(result, ['version', 'workspace_id', 'pane_id', 'run_id', 'status', 'agent']);
    if (row.version !== 1 || row.workspace_id !== target.workspace_id || row.pane_id !== target.pane_id || row.run_id !== target.run_id) throw new ProtocolError();
    if (row.status === 'unreported' || row.status === 'ended') { if (row.agent !== null) throw new ProtocolError(); return null; }
    if (row.status !== 'reported') throw new ProtocolError();
    const agent = object(row.agent, ['engine', 'session_id', 'source']);
    if (!['startup', 'resume', 'clear', 'compact', 'fork'].includes(agent.source as string)) throw new ProtocolError();
    return conversationIdentity({kind:agent.engine,session_id:agent.session_id});
  }

  watchSummarySource(pane: SummaryPane, subscription: UUID, current: () => boolean): Promise<ConversationSource | null> {
    const id = uuid(subscription);
    return this.summaryControl('agent_conversation_source_watch', { ...summaryPane(pane), subscription_id: id },
      reply => summarySubscription(reply, id), current);
  }

  unwatchSummarySource(subscription: UUID, originalSocket: () => boolean): Promise<void> {
    return this.summaryControl('agent_conversation_source_unwatch', { subscription_id: uuid(subscription) }, reply => {
      if (typeof object(reply, ['removed']).removed !== 'boolean') throw new ProtocolError();
    }, originalSocket);
  }

  readConversationSummary(pane: SummaryPane, source: ConversationSource,
    current: () => boolean): Promise<ConversationSummary | null> {
    const origin = conversationSource(source);
    return this.summaryControl('agent_summary_cached', { ...summaryPane(pane), ...origin }, reply => {
      const { summary } = object(reply, ['summary']);
      return summary === null ? null : conversationSummary(summary, origin);
    }, current);
  }

  readSummaryModelOptions(engine: SummaryEngine, refresh: boolean, current: () => boolean): Promise<SummaryCatalog> {
    const kind = summaryEngine(engine);
    return this.summaryControl('agent_summary_model_options', {kind, refresh}, reply => summaryCatalog(reply, kind), current);
  }

  readSummaryModels(pane: SummaryPane, engine: SummaryEngine, current: () => boolean): Promise<SummaryCatalog> {
    const kind = summaryEngine(engine);
    return this.summaryControl('agent_summary_models', { ...summaryPane(pane), kind },
      reply => summaryCatalog(reply, kind), current);
  }

  async generateConversationSummary(
    pane: SummaryPane, source: ConversationSource, settings: SummarySettings, mode: 'update' | 'rebuild',
    current: () => boolean, signal: AbortSignal, onTimeout: () => void,
  ): Promise<ConversationSummary> {
    const origin = conversationSource(source);
    const selection = summarySettings(settings);
    const params = { ...summaryPane(pane), ...origin, settings: selection, mode };
    const connection = this.summaryConnection(), epoch = this.epoch;
    let id: number | undefined, result!: ConversationSummary;
    let cancelled = false, timedOut = false, deadline: ReturnType<typeof setTimeout> | undefined;
    let expiresAt = Infinity, closeAt = Infinity;
    const expire = () => {
      if (timedOut || signal.aborted) return;
      timedOut = true;
      if (connection() && current()) onTimeout();
    };
    const valid = () => {
      const now = performance.now();
      if (now >= expiresAt) expire();
      if (now >= closeAt && connection()) this.lost(epoch);
      return connection() && current() && !signal.aborted && !timedOut;
    };
    const cancel = () => {
      if (cancelled || id === undefined || !connection()) return;
      const task = id, pending = this.pending.get(task);
      if (!pending) return;
      cancelled = true;
      closeAt = Math.min(closeAt, performance.now() + 5000);
      clearTimeout(pending.timer);
      pending.timer = setTimeout(() => {
        if (epoch === this.epoch && this.pending.get(task) === pending) this.lost(epoch);
      }, Math.max(0, closeAt - performance.now()));
      const pendingOnThisSocket = () => connection() && this.pending.get(task) === pending;
      void this.control('agent_summary_cancel', { request_id: task }, reply => {
        if (typeof object(reply, ['cancelled']).cancelled !== 'boolean') throw new ProtocolError();
      }, () => { if (!pendingOnThisSocket()) throw new OperationError('stale_connection'); },
      pendingOnThisSocket).catch(() => {});
    };
    signal.addEventListener('abort', cancel, { once: true });
    try {
      await this.control('agent_summary', params, reply => { result = conversationSummary(reply, origin); },
        () => { if (!valid()) throw new OperationError('stale_connection'); }, valid, request => {
          id = request;
          expiresAt = performance.now() + 150_000;
          closeAt = expiresAt + 5000;
          deadline = setTimeout(() => {
            expire();
            cancel();
          }, 150_000);
          if (signal.aborted) cancel();
        });
      return result;
    } catch (error) {
      if (timedOut) throw new OperationError('summary_timeout');
      if (signal.aborted) throw new OperationError('agent_cancelled');
      throw error;
    } finally {
      clearTimeout(deadline);
      signal.removeEventListener('abort', cancel);
    }
  }

  async generateUsageReport(input: NativeReportRequest, current: () => boolean, signal: AbortSignal): Promise<UsageReport> {
    const params=usageReportParams(input), connection=this.localManagementConnection(), epoch=this.epoch;
    let id:number|undefined, result!:UsageReport, cancelled=false, timedOut=false;
    let deadline:ReturnType<typeof setTimeout>|undefined;
    const valid=()=>connection() && current() && !signal.aborted && !timedOut;
    const cancel=()=>{
      if(cancelled||id===undefined||!connection())return;
      const task=id,pending=this.pending.get(task);if(!pending)return;
      cancelled=true;clearTimeout(pending.timer);
      pending.timer=setTimeout(()=>{if(epoch===this.epoch&&this.pending.get(task)===pending)this.lost(epoch);},5000);
      const pendingOnSocket=()=>connection()&&this.pending.get(task)===pending;
      void this.control('agent_usage_analysis_cancel',{request_id:task},reply=>{
        if(typeof object(reply,['cancelled']).cancelled!=='boolean')throw new ProtocolError();
      },()=>{if(!pendingOnSocket())throw new OperationError('stale_connection');},pendingOnSocket).catch(()=>{});
    };
    signal.addEventListener('abort',cancel,{once:true});
    try {
      await this.control('agent_usage_analysis_generate',params,reply=>{result=usageReportReply(reply,params.settings.kind);},
        ()=>{if(!valid())throw new OperationError('stale_connection');},valid,request=>{
          id=request;deadline=setTimeout(()=>{timedOut=true;cancel();},150_000);if(signal.aborted)cancel();
        });
      if(!valid())throw new OperationError('outcome_unknown');
      return result;
    } catch(error) {
      if(timedOut)throw new OperationError('outcome_unknown');
      if(signal.aborted)throw new OperationError('agent_cancelled');
      if(id!==undefined&&(!connection()||error instanceof ProtocolError||error instanceof OperationError&&['unavailable','stale_connection','outcome_unknown'].includes(error.code)))throw new OperationError('outcome_unknown');
      throw error;
    } finally {clearTimeout(deadline);signal.removeEventListener('abort',cancel);}
  }

  async subscribeLive(workspace: UUID, watch: UUID, current: () => boolean): Promise<LiveNotices> {
    let snapshot!: LiveNotices;
    await this.control('notification_live_subscribe', { workspace_id: workspace, watch_id: watch }, result => {
      snapshot = liveNotices(result);
      if (snapshot.workspace_id !== workspace || snapshot.watch_id !== watch) throw new ProtocolError();
    }, () => this.checkNotificationScope(current), current);
    return snapshot;
  }
  async subscribeInbox(watch: UUID, current: () => boolean): Promise<InboxNotices> {
    uuid(watch);
    const sameConnection = this.localManagementConnection();
    const valid = () => sameConnection() && current();
    let snapshot!: InboxNotices;
    await this.control('notification_inbox_subscribe', { watch_id: watch }, result => {
      snapshot = inboxNotices(result);
      if (snapshot.watch_id !== watch) throw new ProtocolError();
    }, () => this.checkNotificationScope(valid), valid);
    return snapshot;
  }
  async unsubscribeInbox(watch: UUID, current: () => boolean): Promise<void> {
    uuid(watch);
    const sameConnection = this.localManagementConnection();
    const valid = () => sameConnection() && current();
    await this.control('notification_inbox_unsubscribe', { watch_id: watch }, result => {
      if (uuid(object(result, ['watch_id']).watch_id) !== watch) throw new ProtocolError();
    }, () => this.checkNotificationScope(valid), valid);
  }
  async subscribeDecisions(current: () => boolean): Promise<SharedDecisions> {
    let snapshot!: SharedDecisions;
    await this.control('notification_subscribe', {}, result => {
      snapshot = sharedDecisions(result);
    }, () => this.checkNotificationScope(current), current);
    return snapshot;
  }
  async currentNotification(notice: Notice, current: () => boolean): Promise<boolean> {
    const { workspace_id, pane_id, run_id } = notice;
    let matches = false;
    await this.control('notification_current', { workspace_id, pane_id, run_id }, result => {
      matches = currentNoticeMatches(result, notice);
    }, () => this.checkNotificationScope(current), current);
    return matches;
  }
  async confirmNotification(notice: Notice, current: () => boolean): Promise<boolean> {
    const { workspace_id, pane_id, run_id, notice_id } = notice;
    let matches = false;
    await this.control('notification_confirm_open', { workspace_id, pane_id, run_id, notice_id }, result => {
      matches = currentNoticeMatches(result, notice);
    }, () => this.checkNotificationScope(current), current);
    return matches && current();
  }

  async customCatalog(reload = false): Promise<CommandCatalog> {
    const current = this.localManagementConnection(); let catalog!: CommandCatalog;
    await this.control(reload ? 'custom_commands_reload' : 'custom_commands_list', {}, value => { catalog = commandCatalog(value); },
      () => { if (!current()) throw new OperationError('stale_connection'); }, current);
    return catalog;
  }
  async runCustom(id: string, revision: UUID, pane: UUID, popup?: { launch_id: UUID; cols: number; rows: number }): Promise<CommandResult> {
    const current = this.localManagementConnection(), status = this.statuses.get(pane);
    if (!current() || !status) throw new OperationError('stale_connection');
    const source = { pane_id: pane, run_id: status.run_id, running: status.status === 'running' };
    let result!: CommandResult, sent = false;
    try {
      await this.control('custom_command_run', { id, revision, source, ...(popup ? { popup } : {}) }, value => { result = commandResult(value); },
        () => { const now = this.statuses.get(pane); if (!current() || !now || now.run_id !== source.run_id || (now.status === 'running') !== source.running) throw new OperationError('stale_connection'); }, current,
        () => { sent = true; });
      if (!current()) throw new OperationError('outcome_unknown');
      return result;
    } catch (error) { if (sent && !current()) throw new OperationError('outcome_unknown'); throw error; }
  }
  async closeCustomPopup(launch: UUID): Promise<void> {
    const current = this.localManagementConnection();
    await this.control('custom_command_popup_close', { launch_id: launch }, value => {
      if (object(value, ['closed']).closed !== true) throw new ProtocolError();
    }, () => { if (!current()) throw new OperationError('stale_connection'); }, current);
  }

  async attachCustomPopup(pane: UUID, run: UUID, current: () => boolean,
    render: (snapshot: Snapshot, current: () => boolean) => Promise<boolean>): Promise<{ input: (bytes: Uint8Array) => void; release: () => void }> {
    const connection = this.localManagementConnection(), valid = () => connection() && current();
    if (!valid() || this.entries.has(pane) || this.entries.size >= 64) throw new OperationError('stale_connection');
    const token = {}; let settle!: () => void, cancel!: () => void;
    const ready = new Promise<void>(resolve => { settle = resolve; });
    const cancelled = new Promise<void>(resolve => { cancel = resolve; });
    const status: PaneStatus = { pane_id:pane,run_id:run,status:'running',pid:null,terminal:null,error:null,exit:null };
    const entry: Entry = { model:new TerminalModel(),status,subscribed:false,draining:false,painted:false,failed:false,ready,settle,cancelled,cancel,
      provisional:{token,render,current:valid} };
    entry.model.expect(pane,run); this.entries.set(pane,entry);
    const owns = () => valid() && this.entries.get(pane) === entry && entry.provisional?.token === token && !entry.draining;
    const release = () => {
      if (this.entries.get(pane) !== entry) return;
      entry.provisional = undefined;
      if (entry.embedded?.size) {
        entry.painted=false;
        if (this.visible.has(pane) && connection()) void this.view([...this.visible],this.active).catch(()=>{});
        return;
      }
      entry.draining = true; entry.cancel(); entry.settle();
      if (connection()) void this.reconcile().catch(() => {});
    };
    try {
      await this.control('pane_subscribe', {pane_id:pane,run_id:run}, undefined,
        () => { if (!owns()) throw new OperationError('stale_connection'); entry.subscribed = true; }, owns);
      await Promise.race([entry.ready, new Promise<never>((_, reject) => setTimeout(() => reject(new OperationError('unavailable')), 5000))]);
      if (!owns() || !entry.painted) throw new OperationError('stale_connection');
      return { input: bytes => this.enqueueInput(pane, bytes, owns, token), release };
    } catch (error) { release(); throw error; }
  }

  private failEmbedded(entry:Entry, sink:EmbeddedSink):void {
    if(sink.closed)return;
    sink.closed=true;sink.cancel();sink.latest=null;sink.painted=false;entry.embedded?.delete(sink);
    const pane=entry.status?.pane_id;
    if(pane && this.entries.get(pane)===entry && !entry.embedded?.size && !this.visible.has(pane) && !entry.provisional && !entry.handover){
      entry.draining=true;entry.cancel();entry.settle();void this.reconcile().catch(()=>{});
    }
    queueMicrotask(()=>sink.lost());
  }

  /** A bounded, non-ACK secondary paint. Each new snapshot supersedes the pending one. */
  private paintEmbedded(entry: Entry, sink: EmbeddedSink, snapshot: Snapshot): Promise<void> {
    if (sink.closed || !sink.current()) return Promise.resolve();
    sink.latest = snapshot;
    if (sink.task) return sink.task;
    const task = (async () => {
      try {
        while (sink.latest && !sink.closed && sink.current()) {
          const next = sink.latest; sink.latest = null;
          const valid = () => !sink.closed && sink.current() && !!entry.embedded?.has(sink) &&
            !entry.draining && entry.status?.status === 'running' && entry.status.run_id === next.header.run_id && entry.model.current === next;
          const painted = await sink.render(next, valid);
          if (painted && valid()) { sink.painted = true; sink.last = next; }
          else if (valid()) { this.failEmbedded(entry,sink); break; }
        }
      } catch {
        sink.painted=false; sink.last=null;
        if(!sink.closed && sink.current())this.failEmbedded(entry,sink);
      }
    })();
    sink.task = task;
    void task.finally(() => { if (sink.task === task) sink.task = null; });
    return task;
  }

  /** Share the pane's model and ACK owner; the caller supplies the current display/focus fence. */
  async observeEmbeddedTerminal(pane: UUID, run: UUID, current: () => boolean,
    render: (snapshot: Snapshot, current: () => boolean) => Promise<boolean>, lost: () => void = () => {}): Promise<{ input: (bytes: Uint8Array, focused: () => boolean) => void; release: () => void }> {
    const connection = this.localManagementConnection(), valid = () => connection() && current();
    if (!valid()) throw new OperationError('stale_connection');
    let entry = this.entries.get(pane);
    if (entry?.draining) { await this.reconcile(); entry = this.entries.get(pane); }
    if (!valid()) throw new OperationError('stale_connection');
    const created = !entry;
    if (!entry) {
      const reserved = [...this.visible].filter(id => !this.entries.has(id)).length;
      if (this.entries.size + reserved >= 64) throw new OperationError('observation_limit');
      let settle!: () => void, cancel!: () => void;
      const ready = new Promise<void>(resolve => { settle = resolve; });
      const cancelled = new Promise<void>(resolve => { cancel = resolve; });
      entry = {model:new TerminalModel(),status:null,subscribed:false,draining:false,painted:false,failed:false,ready,settle,cancelled,cancel};
      this.entries.set(pane, entry);
    }
    const owned = entry; let cancelSink!: () => void;
    const cancelledSink = new Promise<void>(resolve => { cancelSink=resolve; });
    const sink: EmbeddedSink = {current:valid,render,lost,painted:false,closed:false,task:null,latest:null,last:null,cancelled:cancelledSink,cancel:cancelSink};
    (owned.embedded ??= new Set()).add(sink);
    const release = () => {
      if (sink.closed) return; sink.closed=true; sink.cancel(); sink.latest=null; sink.painted=false; owned.embedded?.delete(sink);
      if (this.entries.get(pane)===owned && !owned.embedded?.size && !this.visible.has(pane) && !owned.provisional && !owned.handover) {
        owned.draining=true; owned.cancel(); owned.settle(); if (connection()) void this.reconcile().catch(() => {});
      }
    };
    const demand = () => connection() && this.entries.get(pane) === owned && !owned.draining && [...owned.embedded ?? []].some(s => !s.closed && s.current());
    try {
      if (created) {
        const status = paneStatus(await this.http(`/api/v1/panes/${pane}/status`, {}, owned.cancelled, {readOnly:true}));
        if (!demand() || status.pane_id!==pane || status.status!=='running' || status.run_id!==run) throw new OperationError('stale_connection');
        owned.status=status; this.setStatus(pane,status); owned.model.expect(pane,run);
        await this.control('pane_subscribe', {pane_id:pane,run_id:run,...(this.hooks.inlineImages ? {inline_images:true} : {})}, undefined,
          () => {if (!demand()) throw new OperationError('stale_connection'); owned.subscribed=true;}, demand);
      } else {
        const status = paneStatus(await this.http(`/api/v1/panes/${pane}/status`, {}, owned.cancelled, {readOnly:true}));
        // Another holder may have created the entry but still be reading status or subscribing.
        if (!owned.status) {
          let timer:ReturnType<typeof setTimeout>|undefined;
          try { await Promise.race([owned.ready, owned.cancelled,
            new Promise<void>(resolve=>{timer=setTimeout(resolve,5000);})]); }
          finally { if(timer)clearTimeout(timer); }
        }
        if (!valid() || sink.closed || this.entries.get(pane)!==owned || status.pane_id!==pane || status.status!=='running' || status.run_id!==run || owned.status?.run_id!==run) throw new OperationError('stale_connection');
        owned.status=status; this.setStatus(pane,status);
      }
      await Promise.race([owned.ready, new Promise<never>((_,reject)=>setTimeout(()=>reject(new OperationError('unavailable')),5000))]);
      if (!valid() || sink.closed || this.entries.get(pane)!==owned || owned.status?.status!=='running' || owned.status.run_id!==run || !owned.model.current) throw new OperationError('stale_connection');
      if (!sink.painted) {
        let timer:ReturnType<typeof setTimeout>|undefined;
        try {await Promise.race([this.paintEmbedded(owned,sink,owned.model.current), sink.cancelled,
          new Promise<void>(resolve=>{timer=setTimeout(resolve,2500);})]);} finally {if(timer)clearTimeout(timer);}
      }
      if(!sink.painted || !valid() || sink.closed)throw new OperationError('stale_connection');
      return {input:(bytes,focused)=>this.enqueueInput(pane,bytes,focused,undefined,sink),release};
    } catch (error) {
      release();
      if (created && this.entries.get(pane) === owned && !owned.subscribed) {
        owned.failed=true; owned.draining=true; owned.cancel(); owned.settle();
        if (connection()) void this.reconcile().catch(() => {});
      }
      throw error;
    }
  }

  /** One isolated subscription and paint, without changing active input ownership. */
  async prepareNotification(notice: Notice, current: () => boolean,
    render: (snapshot: Snapshot, current: () => boolean) => Promise<boolean>): Promise<{ promote: () => boolean; release: () => void }> {
    const connection = this.env.binding ? this.summaryConnection() : this.localManagementConnection();
    const valid = () => connection() && current();
    if (!valid()) throw new OperationError('stale_connection');
    const pane = notice.pane_id, token = {};
    let existing = this.entries.get(pane);
    if (existing?.draining) {
      await this.reconcile();
      if (!valid()) throw new OperationError('stale_connection');
      existing = this.entries.get(pane);
    }
    if (existing) {
      if (!existing.painted || existing.draining || existing.status?.status !== 'running' || existing.status.run_id !== notice.run_id) throw new OperationError('stale_connection');
      return { promote: () => valid() && this.entries.get(pane) === existing && existing.painted && existing.status?.run_id === notice.run_id,
        release: () => {} };
    }
    if (this.entries.size >= 64) throw new OperationError('observation_limit');
    let settle!: () => void, cancel!: () => void;
    const ready = new Promise<void>(resolve => { settle = resolve; });
    const cancelled = new Promise<void>(resolve => { cancel = resolve; });
    const entry: Entry = { model: new TerminalModel(), status: null, subscribed: false, draining: false, painted: false,
      failed: false, ready, settle, cancelled, cancel, provisional: { token, render, current: valid } };
    this.entries.set(pane, entry);
    const owns = () => valid() && this.entries.get(pane) === entry && entry.provisional?.token === token && !entry.draining;
    const release = () => {
      if (this.entries.get(pane) !== entry || entry.provisional?.token !== token && !(entry.handover && !this.visible.has(pane))) return;
      entry.provisional = undefined; entry.handover = undefined;
      if (entry.embedded?.size) {
        entry.painted=false;
        if (this.visible.has(pane) && connection()) void this.view([...this.visible],this.active).catch(()=>{});
        return;
      }
      entry.draining = true; entry.cancel(); entry.settle();
      if (connection()) void this.reconcile().catch(() => {});
    };
    try {
      const status = paneStatus(await this.http(`/api/v1/panes/${pane}/status`, {}, entry.cancelled, { readOnly: true }));
      if (!owns() || status.pane_id !== pane || status.status !== 'running' || status.run_id !== notice.run_id) throw new OperationError('stale_connection');
      entry.status = status; entry.model.expect(pane, notice.run_id);
      await this.control('pane_subscribe', { pane_id: pane, run_id: notice.run_id,
        ...(this.hooks.inlineImages ? { inline_images: true } : {}) }, undefined,
        () => { if (!owns()) throw new OperationError('stale_connection'); entry.subscribed = true; }, owns);
      await Promise.race([entry.ready, new Promise<never>((_, reject) => setTimeout(() => reject(new OperationError('unavailable')), 5000))]);
      if (!owns() || !entry.painted || !entry.model.current) throw new OperationError('stale_connection');
      return { promote: () => {
        if (!owns() || !entry.painted || !entry.model.current) return false;
        entry.handover = { render, current: valid }; entry.painted = false; entry.provisional = undefined;
        return true;
      }, release };
    } catch (error) { release(); throw error; }
  }

  async updateDecision(decision: Decision, current: () => boolean): Promise<DecisionReceipt> {
    const connection = this.summaryConnection(), socket = this.connection;
    const physical = () => connection() && socket !== null && this.connection === socket;
    let receipt!: DecisionReceipt;
    await this.control('notification_update', decision, result => {
      receipt = notificationReceipt(result, decision);
    }, () => this.checkNotificationScope(() => physical() && current()), physical);
    return receipt;
  }
  private checkNotificationScope(current: () => boolean): void {
    if (!current() || this.phase !== 'ready' || this.env.binding?.() === null) {
      throw new OperationError('stale_connection');
    }
  }
  /** Mount visible components first. Completion includes the requested active pane's first paint. */
  async view(panes: UUID[], active: UUID | null): Promise<void> {
    if (this.retiring) throw new OperationError('stale_connection');
    if (panes.length > 64 || new Set(panes).size !== panes.length) throw new OperationError('observation_limit');
    for (const pane of panes) uuid(pane);
    if (active !== null && !panes.includes(uuid(active))) throw new OperationError('invalid_input');
    const target = this.terminalTarget;
    if (target) {
      if (panes.some(pane => pane !== target.pane_id)) throw new OperationError('invalid_input');
      if (!desktopAgentPane(this.state, target)) { panes = []; active = null; }
    }
    const apps = new Set(this.state?.snapshot.workspaces.flatMap(w => w.tabs.flatMap(t => t.panes.filter(p => p.content.kind === 'app').map(p => p.id))) ?? []);
    if (panes.some(pane => apps.has(pane))) throw new OperationError('invalid_input');
    const previous = this.active;
    const previousVisible = this.visible;
    this.visible = new Set(panes); this.active = active;
    for (const [pane, entry] of this.entries) if (previousVisible.has(pane) && !this.visible.has(pane) && entry.embedded?.size && !entry.provisional) entry.painted = false;
    const revision = ++this.viewRevision, epoch = this.epoch;
    if (previous !== active) this.discardInput();
    // Visible pane demand has priority over background-only mounts at the shared cap.
    let excess = [...this.entries].filter(([pane,entry]) => !entry.draining &&
      (this.visible.has(pane) || !!entry.provisional || !!entry.handover || !!entry.embedded?.size)).length +
      [...this.visible].filter(pane => !this.entries.has(pane) || this.entries.get(pane)?.draining).length - 64;
    for (const [pane, entry] of this.entries) {
      if (excess <= 0) break;
      if (this.visible.has(pane) || entry.provisional || entry.handover || !entry.embedded?.size) continue;
      for (const sink of entry.embedded) { sink.closed=true; sink.cancel(); sink.latest=null; sink.painted=false; queueMicrotask(() => sink.lost()); }
      entry.embedded.clear(); entry.draining=true; entry.cancel(); entry.settle(); excess--;
    }
    if (excess > 0) throw new OperationError('observation_limit');
    for (const [pane, entry] of this.entries) if ((!this.visible.has(pane) && !entry.provisional && !entry.embedded?.size) || entry.failed) {
      entry.draining = true; entry.painted = false; entry.cancel(); entry.settle();
    }
    if (this.phase !== 'ready') return;
    try {
      do { await this.reconcile(); }
      while (revision === this.viewRevision && epoch === this.epoch && this.needsReconcile());
      for (const pane of this.visible) {
        const candidate = this.entries.get(pane);
        if (candidate?.embedded?.size && !candidate.painted && !candidate.handover && candidate.model.current)
          await this.paintGraphPane(pane, () => revision === this.viewRevision && epoch === this.epoch);
      }
      const entry = active ? this.entries.get(active) : undefined;
      if (revision === this.viewRevision && epoch === this.epoch && entry?.status?.run_id) {
        await entry.ready;
        if (!entry.painted && entry.embedded?.size && !entry.handover) {
          await this.paintGraphPane(active!, () => revision === this.viewRevision && epoch === this.epoch);
        }
        const handover = entry.handover;
        if (handover) {
          this.setStatus(active!, entry.status);
          const deadline = performance.now() + 2500;
          for (let attempts = 0; ; attempts++) {
            const snapshot = entry.model.current, remaining = deadline - performance.now();
            if (!snapshot || !handover.current() || remaining <= 0 || attempts >= 32) throw new OperationError('stale_connection');
            let timer: ReturnType<typeof setTimeout> | undefined;
            let painted: boolean;
            let finished = false;
            const connection = this.renderConnection;
            const owner = () => !finished && performance.now() < deadline && connection() && handover.current() &&
              epoch === this.epoch && revision === this.viewRevision && this.visible.has(active!) &&
              this.entries.get(active!) === entry && !entry.draining && !entry.failed && entry.handover === handover;
            const current = () => owner() && entry.model.current === snapshot;
            let owned = false;
            try { painted = await Promise.race([this.hooks.render({ ...snapshot, reset: true }, current),
              new Promise<boolean>(resolve => { timer = setTimeout(() => resolve(false), remaining); })]); }
            finally { owned = owner(); finished = true; if (timer) clearTimeout(timer); }
            if (!owned) throw new OperationError('stale_connection');
            if (entry.model.current !== snapshot) continue;
            if (!painted) throw new OperationError('stale_connection');
            entry.handover = undefined; entry.painted = true;
            break;
          }
        }
      }
    } catch (error) {
      if (error instanceof ProtocolError && epoch === this.epoch) this.protocol(error);
      throw error;
    }
  }
  /** Confirm the current view pane after its terminal element moved to a graph window. */
  async paintGraphPane(pane: UUID, current: () => boolean): Promise<UUID> {
    const epoch = this.epoch, connection = this.connection, deadline = performance.now() + 2500;
    const entry = this.entries.get(pane);
    const valid = () => current() && connection !== null && this.connection === connection && this.epoch === epoch &&
      this.visible.has(pane) && this.entries.get(pane) === entry && !!entry && !entry.draining && !entry.failed;
    if (!entry || !valid()) throw new OperationError('stale_connection');
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      const ready = await Promise.race([entry.ready.then(() => true), entry.cancelled.then(() => false),
        new Promise<boolean>(resolve => { timer = setTimeout(() => resolve(false), Math.max(0, deadline - performance.now())); })]);
      if (!ready || !valid() || entry.status?.status !== 'running' || !entry.status.run_id || !entry.model.current) throw new OperationError('stale_connection');
      const run = entry.status.run_id;
      // The existing entry may have been painted in a different DOM host.
      entry.painted = false;
      for (let attempt = 0; attempt < 32; attempt++) {
        const snapshot: Snapshot | null = entry.model.current;
        const remaining = deadline - performance.now();
        if (!snapshot || remaining <= 0 || !valid() || entry.status?.run_id !== run) throw new OperationError('stale_connection');
        let finished = false, paintTimer: ReturnType<typeof setTimeout> | undefined;
        const still = () => !finished && performance.now() < deadline && valid() && entry.status?.run_id === run && entry.model.current === snapshot;
        let painted: boolean;
        try {
          painted = await Promise.race([this.hooks.render({ ...snapshot, reset: true }, still), entry.cancelled.then(() => false),
            new Promise<boolean>(resolve => { paintTimer = setTimeout(() => resolve(false), remaining); })]);
        } finally { finished = true; if (paintTimer) clearTimeout(paintTimer); }
        if (!valid() || entry.status?.run_id !== run || performance.now() >= deadline) throw new OperationError('stale_connection');
        if (entry.model.current !== snapshot) continue;
        if (!painted) throw new OperationError('stale_connection');
        entry.painted = true;
        return run;
      }
      throw new OperationError('stale_connection');
    } finally { if (timer) clearTimeout(timer); }
  }
  /** Complete a notification handover in a visible but non-active pane, without acquiring input. */
  async completeNotificationHandover(notice: Notice, current: () => boolean): Promise<boolean> {
    const pane = notice.pane_id, entry = this.entries.get(pane), handover = entry?.handover;
    if (!current() || !entry || !handover || !this.visible.has(pane) || this.active === pane) return false;
    const connection = this.connection, epoch = this.epoch;
    const valid = () => current() && connection !== null && this.connection === connection && this.epoch === epoch &&
      this.visible.has(pane) && this.active !== pane && this.entries.get(pane) === entry &&
      !entry.draining && !entry.failed && entry.handover === handover && handover.current() &&
      entry.status?.status === 'running' && entry.status.run_id === notice.run_id;
    if (!valid()) throw new OperationError('stale_connection');
    const run = await this.paintGraphPane(pane, valid);
    if (!valid() || run !== notice.run_id) throw new OperationError('stale_connection');
    entry.handover = undefined;
    return true;
  }
  private needsReconcile(): boolean {
    return this.phase === 'ready' && ([...this.entries].some(([pane, entry]) => entry.draining || !this.visible.has(pane) && !entry.provisional && !entry.embedded?.size) || [...this.visible].some(pane => !this.entries.has(pane)));
  }
  private reconcile(): Promise<void> {
    if (this.reconciliation) return this.reconciliation;
    const epoch = this.epoch;
    const task = (async () => {
      while (epoch === this.epoch && this.phase === 'ready') {
        const removals = [...this.entries].filter(([pane, entry]) => entry.draining || !this.visible.has(pane) && !entry.provisional && !entry.embedded?.size);
        // Unsubscribe the actual transaction owner first: 64 paced removals
        // take longer than its 3s ACK deadline, even though all are draining.
        const obsolete = removals.find(([pane]) => pane === this.displayPane) ?? removals[0];
        if (obsolete) {
          const [pane, entry] = obsolete;
          if (entry.subscribed) await this.control('pane_unsubscribe', { pane_id: pane });
          if (epoch !== this.epoch) return;
          if (this.displayPane === pane) this.displayPane = null;
          this.release(pane, entry); continue;
        }
        const missing = [...this.visible].filter(pane => !this.entries.has(pane));
        const pane = this.active && missing.includes(this.active) ? this.active : missing[0];
        if (!pane) return;
        let settle!: () => void, cancel!: () => void;
        const ready = new Promise<void>(resolve => { settle = resolve; });
        const cancelled = new Promise<void>(resolve => { cancel = resolve; });
        const entry: Entry = { model: new TerminalModel(), status: null, subscribed: false, draining: false, painted: false, failed: false, ready, settle, cancelled, cancel };
        this.entries.set(pane, entry);
        try {
          const reading = await Promise.race([
            this.http(`/api/v1/panes/${pane}/status`, {}, entry.cancelled).then(value => ({ value })),
            entry.cancelled.then(() => null),
          ]);
          if (reading === null || epoch !== this.epoch || entry.draining) continue;
          const status = paneStatus(reading.value);
          if (status.pane_id !== pane) throw new ProtocolError();
          if (epoch !== this.epoch) return;
          if (entry.draining || !this.visible.has(pane)) continue;
          entry.status = status; this.setStatus(pane, status);
          const target = this.terminalTarget;
          if (!status.run_id || target && (entry.draining || status.run_id !== target.run_id || status.status !== 'running')) {
            entry.settle(); continue;
          }
          entry.model.expect(pane, status.run_id);
          await this.control('pane_subscribe', {
            pane_id: pane, run_id: status.run_id,
            ...(this.hooks.inlineImages ? { inline_images: true } : {}),
          }, undefined, () => {
            if (target && (entry.draining || !desktopAgentPane(this.state, target))) {
              throw new OperationError('stale_connection');
            }
            entry.subscribed = true;
          });
        } catch (error) {
          if (error instanceof ProtocolError) throw error;
          if (epoch !== this.epoch || entry.draining) continue;
          if (epoch === this.epoch && this.entries.get(pane) === entry) {
            entry.model.clear(); entry.painted = false; entry.failed = true; entry.cancel(); entry.settle();
            this.setStatus(pane, null);
          }
          throw error;
        }
      }
    })().finally(() => { if (this.reconciliation === task) this.reconciliation = null; });
    this.reconciliation = task; return task;
  }
  private async refreshPane(pane: UUID): Promise<void> {
    const entry = this.entries.get(pane);
    if (entry) { entry.draining = true; entry.painted = false; entry.cancel(); entry.settle(); }
    if (this.visible.has(pane)) await this.view([...this.visible], this.active);
  }
  async refreshGraphPaneStatus(pane: UUID, current: () => boolean): Promise<void> {
    const epoch=this.epoch, connection=this.connection;
    const valid=()=>current() && this.phase==='ready' && this.epoch===epoch && connection!==null && this.connection===connection;
    if(!valid()) throw new OperationError('stale_connection');
    await this.refreshPane(pane);
    if(!valid()) throw new OperationError('stale_connection');
  }
  /** Copy caller bytes now. A rejection discards the whole unsent batch, never silently truncates a paste. */
  input(pane: UUID, bytes: Uint8Array, guard?: () => boolean): void {
    this.enqueueInput(pane, bytes, guard);
  }
  private enqueueInput(pane: UUID, bytes: Uint8Array, guard?: () => boolean, popup?: object, embedded?: EmbeddedSink): void {
    const entry = this.entries.get(pane), status = entry?.status;
    if ((embedded ? !entry?.embedded?.has(embedded) || embedded.closed || !embedded.painted || !embedded.current() || !guard?.() : popup ? entry?.provisional?.token !== popup || !entry.provisional.current() : pane !== this.active) || this.phase !== 'ready' || entry?.draining || (!embedded && !entry?.painted) || status?.status !== 'running' || !status.run_id) throw new OperationError('not_running');
    if (!bytes.length) return;
    const tail = this.inputs.at(-1);
    const space = tail && tail.guard === guard && tail.popup === popup && tail.embedded === embedded && !inputTransfer(tail) && tail.epoch === this.epoch && tail.pane === status.pane_id && tail.run === status.run_id ? 8192 - tail.bytes.length : 0;
    const jobs = Math.ceil(Math.max(0, bytes.length - space) / 8192);
    if (bytes.length + this.inputBytes > 65536 || jobs + this.inputs.length + (this.activeInput?.epoch === this.epoch ? 1 : 0) > 32) throw new OperationError('input_limit');
    const joined = Math.min(space, bytes.length);
    if (tail && joined) { const combined = new Uint8Array(tail.bytes.length + joined); combined.set(tail.bytes); combined.set(bytes.subarray(0, joined), tail.bytes.length); tail.bytes = combined; }
    for (let i = joined; i < bytes.length; i += 8192) this.inputs.push({ bytes: bytes.slice(i, i + 8192), epoch: this.epoch, pane: status.pane_id, run: status.run_id, guard, popup, embedded });
    this.inputBytes += bytes.length;
    if (!this.pumping) void this.pump();
  }

  inputClipboardImage(pane: UUID, request: ClipboardImageInput): void {
    const entry = this.entries.get(pane), status = entry?.status;
    const binding = this.env.binding?.();
    if (binding === null || !this.connection || pane !== this.active || this.phase !== 'ready' ||
        entry?.draining || !entry?.painted || status?.status !== 'running' || !status.run_id ||
        request.scope?.aborted || !request.modes()) {
      throw new OperationError('not_running');
    }
    let remote: ClipboardTarget | undefined;
    if (binding) {
      const workspace = this.clipboardWorkspace(pane);
      if (!workspace) throw new OperationError('not_running');
      remote = { binding, workspace, connection: this.connection };
    }
    const active = this.activeInput?.epoch === this.epoch ? this.activeInput : null;
    if (inputTransfer(active) || this.inputs.some(inputTransfer)) throw new OperationError('clipboard_image_busy');
    if (this.inputs.length + Number(active !== null) >= 32) throw new OperationError('input_limit');
    const controller = new AbortController();
    controller.signal.addEventListener('abort', () => { try { request.onFinished?.(); } catch { /* Cleanup must not stop the input pump. */ } }, { once: true });
    const cancelled = new Promise<void>(resolve => controller.signal.addEventListener('abort', () => resolve(), { once: true }));
    // Initiate the read while handling the clipboard gesture, even when a key
    // sent before it is still awaiting its acknowledgement.
    const reading = new AbortController();
    let finishRead!: () => void;
    const cutoff = new Promise<null>(resolve => { finishRead = () => { reading.abort(); resolve(null); }; });
    const timer = request.waitForPermission ? undefined : setTimeout(finishRead, 2000);
    void cancelled.then(finishRead);
    let clipboard: Promise<Blob | {kind:'text'; text:string} | null>;
    try { clipboard = request.read(reading.signal); }
    catch { clipboard = Promise.resolve(null); }
    const read = Promise.race([clipboard.catch(() => null), cutoff])
      .finally(() => { if (timer !== undefined) clearTimeout(timer); });
    const job: InputJob = { bytes: new Uint8Array(), epoch: this.epoch, pane, run: status.run_id,
      image: { request, read, controller, cancelled, remote } };
    this.inputs.push(job);
    const scopeLost = () => {
      if (job.epoch === this.epoch && (this.activeInput === job || this.inputs.includes(job))) this.discardInput();
      else controller.abort();
    };
    if (request.scope?.aborted) { scopeLost(); return; }
    request.scope?.addEventListener('abort', scopeLost, { once: true, signal: controller.signal });
    if (!this.pumping) void this.pump();
  }

  /** Capture the picker target before opening native UI; reconnects and reattachments invalidate it. */
  terminalFiles(pane: UUID, run: UUID): TerminalFilePort | null {
    const entry = this.entries.get(pane), connection = this.connection, epoch = this.epoch;
    const env = this.env, realm = this.realmGeneration, binding = env.binding?.(), workspace = this.clipboardWorkspace(pane);
    if (!connection || binding === null || !workspace || this.phase !== 'ready' || this.active !== pane ||
        !entry?.painted || entry.draining || entry.status?.status !== 'running' || entry.status.run_id !== run) return null;
    const remote = binding !== undefined;
    const sameConnection = () => this.epoch === epoch && this.realmGeneration === realm && this.env === env && this.connection === connection && this.phase === 'ready' &&
      env.binding?.() === binding;
    const current = () => sameConnection() && this.active === pane && this.entries.get(pane) === entry && entry.painted &&
      !entry.draining && entry.status?.status === 'running' && entry.status.run_id === run && this.clipboardWorkspace(pane) === workspace;
    const supported = () => !remote || !!binding && env.terminalFileSupported?.(binding) === true;
    const target = { workspace_id: workspace, pane_id: pane, run_id: run };
    const request = async <T>(action: string, body: unknown, expected: number, decode: (raw: string) => T,
      options: { signal?: AbortSignal; oldOwner?: boolean; latePrepare?: boolean } = {}): Promise<T> => {
      if (!supported()) throw new TerminalFileError('unsupported');
      if (!(options.oldOwner ? sameConnection() : current())) throw new TerminalFileError('stale_connection');
      const encoded = JSON.stringify(body);
      if (new TextEncoder().encode(encoded).length > 32768) throw new TerminalFileError('size_limit');
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 10000);
      const abort = () => controller.abort();
      options.signal?.addEventListener('abort', abort, { once: true });
      if (options.signal?.aborted) controller.abort();
      try {
        const response = await env.fetch(`/api/v1/terminal-files/${action}`, { method:'POST', credentials:'same-origin', cache:'no-store', redirect:'error',
          headers: { 'content-type':'application/json', 'soda-connection-id':connection }, body:encoded, signal:controller.signal });
        if (!sameConnection()) { await response.body?.cancel().catch(() => {}); throw new TerminalFileError('outcome_unknown'); }
        if (!response.headers.get('content-type')?.startsWith('application/json')) throw new ProtocolError();
        const max = response.ok ? 32768 : 1024, declared = response.headers.get('content-length');
        if (declared !== null && (!/^(0|[1-9][0-9]*)$/.test(declared) || Number(declared) > max)) throw new ProtocolError();
        const reader = response.body?.getReader(); if (!reader) throw new ProtocolError();
        let raw = '', size = 0; const decoder = new TextDecoder('utf-8',{ fatal:true });
        try { for (;;) { const item = await reader.read(); if (item.done) break; size += item.value.byteLength; if (size > max) throw new ProtocolError(); raw += decoder.decode(item.value,{stream:true}); } raw += decoder.decode(); }
        finally { await reader.cancel().catch(() => {}); }
        if (!sameConnection()) throw new TerminalFileError('outcome_unknown');
        if (!response.ok) {
          const machine = remote ? relayError(response.status,raw,undefined) : null;
          if (machine && raw.includes('machine_')) throw new TerminalFileError(machine.code);
          throw parseTerminalError(response.status,raw) ?? new TerminalFileError('outcome_unknown');
        }
        if (response.status !== expected) throw new ProtocolError();
        const result = decode(raw);
        if (!options.oldOwner && !options.latePrepare && !current()) throw new TerminalFileError('stale_connection');
        return result;
      } catch (error) {
        if (error instanceof TerminalFileError) throw error;
        if (error instanceof ProtocolError) throw new TerminalFileError('outcome_unknown');
        throw new TerminalFileError(controller.signal.aborted ? 'cancelled' : 'outcome_unknown');
      } finally { clearTimeout(timer); options.signal?.removeEventListener('abort',abort); }
    };
    return {
      remote, current,
      info: () => remote ? Promise.resolve({auto:'remote',opener:false,download:supported()}) : request('info',{},200,parseInfo),
      resolve: (candidates, files = null, signal) => { validateCandidates(candidates); return request('resolve',{target,candidates,files},200, raw => parseResolve(raw,candidates.length),{signal}); },
      prepare: (candidate: TerminalCandidate, resolved: Exclude<ResolveResult,{kind:'unavailable'}>, purpose: Purpose, locality: Locality) => {
        validateCandidates([candidate]); return request('prepare',{target,candidate,path:resolved.path,revision:resolved.revision,purpose,locality:remote?'remote':locality},201,raw => parsePrepared(raw,resolved.kind),{latePrepare:true});
      },
      open: (id, locality) => { if (remote) return Promise.reject(new TerminalFileError('unsupported')); uuid(id); return request('open',{target,action_id:id,locality},202,raw => parseAction(raw,id,true) as OpenResult); },
      status: id => { uuid(id); return request('status',{target,action_id:id},200,raw => parseAction(raw,id,false,remote) as ActionResult); },
      cancel: id => { uuid(id); return request('cancel',{target,action_id:id},200,raw => parseAction(raw,id,false,remote) as ActionResult,{oldOwner:true}); },
      downloadUrl: id => { uuid(id); if (!current()) throw new TerminalFileError('stale_connection'); if (!supported()) throw new TerminalFileError('unsupported'); return remote ? env.terminalFileDownloadUrl!(binding,id) : `/api/v1/terminal-files/download/${id}`; },
    };
  }

  droppedFileOwner(pane: UUID, run: UUID): (() => boolean) | null {
    const entry = this.entries.get(pane), connection = this.connection, epoch = this.epoch;
    const binding = this.env.binding?.(), workspace = this.clipboardWorkspace(pane);
    if (!connection || binding === null || !workspace || this.phase !== 'ready' || this.active !== pane ||
        !entry?.painted || entry.draining || entry.status?.status !== 'running' || entry.status.run_id !== run) return null;
    return () => this.epoch === epoch && this.connection === connection && this.env.binding?.() === binding &&
      this.phase === 'ready' && this.active === pane && this.entries.get(pane) === entry && entry.painted &&
      !entry.draining && entry.status?.status === 'running' && entry.status.run_id === run && this.clipboardWorkspace(pane) === workspace;
  }

  inputDroppedFile(pane: UUID, request: DroppedFileInput): void {
    const files = request.files ?? [], uris = request.fileUris ?? [];
    if ((!files.length && !uris.length) || files.length > 8 || uris.length > 8) throw new OperationError('dropped_file_limit');
    if (!uris.length && files.reduce((n, file) => n + file.size, 0) > droppedFileLimit) throw new OperationError('dropped_file_limit');
    const deadline = request.beganAt + droppedFileHold;
    if (performance.now() >= deadline) throw new OperationError('dropped_file_timeout');
    const entry = this.entries.get(pane);
    const binding = this.env.binding?.();
    if (binding === null || !this.connection || pane !== this.active || this.phase !== 'ready' ||
        entry?.draining || !entry?.painted || entry.status?.status !== 'running' ||
        entry.status.run_id !== request.run || request.scope.aborted || !request.selected && !request.modes()) {
      throw new OperationError('not_running');
    }
    const active = this.activeInput?.epoch === this.epoch ? this.activeInput : null;
    if (inputTransfer(active) || this.inputs.some(inputTransfer)) throw new OperationError('dropped_file_busy');
    if (this.inputs.length + Number(active !== null) >= 32) throw new OperationError('input_limit');
    const workspace = binding ? this.clipboardWorkspace(pane) : undefined;
    if (binding && !workspace) throw new OperationError('not_running');
    const remote = binding && workspace ? { binding, workspace, connection: this.connection } : undefined;
    const controller = new AbortController();
    controller.signal.addEventListener('abort', () => { try { request.onFinished?.(); } catch { /* Cleanup must not stop the input pump. */ } }, { once: true });
    let timer: ReturnType<typeof setTimeout>;
    const stopTimer = () => clearTimeout(timer);
    const job: InputJob = { bytes: new Uint8Array(), epoch: this.epoch, pane, run: request.run,
      file: { request, controller, connection: this.connection, deadline, stopTimer, remote, sent: false, pending: new Set(), partial: false } };
    this.inputs.push(job);
    timer = setTimeout(() => this.expireDroppedFile(job), Math.max(0, deadline - performance.now()));
    controller.signal.addEventListener('abort', stopTimer, { once: true });
    request.scope.addEventListener('abort', () => {
      request.progress?.('invalidated');
      if (job.epoch === this.epoch && (this.activeInput === job || this.inputs.includes(job))) this.discardInput();
      else controller.abort();
    }, { once: true, signal: controller.signal });
    request.cancel?.addEventListener('abort', () => {
      if (!job.file?.sent) { const queued = this.inputs.indexOf(job); if (queued >= 0) this.inputs.splice(queued, 1); this.hooks.notice('dropped_file_cancelled'); request.progress?.('cancelled'); controller.abort(); }
    }, { once: true, signal: controller.signal });
    request.progress?.('sending');
    if (!this.pumping) void this.pump();
  }

  private clipboardWorkspace(pane: UUID): UUID | undefined {
    return this.state?.snapshot.workspaces
      .find(workspace => workspace.tabs.some(tab => tab.panes.some(item => item.id === pane)))?.id;
  }

  private clipboardConnection(job: InputJob, remote: ClipboardTarget): boolean {
    return this.epoch === job.epoch && this.phase === 'ready' &&
      this.connection === remote.connection && this.env.binding?.() === remote.binding;
  }

  private inputEntry(job: InputJob): Entry | undefined {
    const entry = this.entries.get(job.pane);
    if (job.epoch !== this.epoch || (job.embedded ? !entry?.embedded?.has(job.embedded) || job.embedded.closed || !job.embedded.painted || !job.embedded.current() || !job.guard?.() : job.popup ? entry?.provisional?.token !== job.popup || !entry.provisional.current() : job.pane !== this.active) || entry?.status?.run_id !== job.run || entry.draining || (!job.embedded && !entry.painted)) return;
    if (inputTransfer(job)?.controller.signal.aborted ||
        job.file && (this.phase !== 'ready' || this.connection !== job.file.connection)) return;
    const remote = job.image?.remote ?? job.file?.remote;
    if (remote && (!this.clipboardConnection(job, remote) || this.clipboardWorkspace(job.pane) !== remote.workspace)) return;
    return entry;
  }

  private async uploadRemoteClipboard(job: InputJob, image: ImageInput, remote: ClipboardTarget, blob: Blob): Promise<string> {
    const connected = () => this.clipboardConnection(job, remote);
    const current = () => Boolean(this.inputEntry(job)?.status?.status === 'running' && image.request.modes());
    const check = () => {
      if (!current()) throw new OperationError('input_discarded');
    };
    let transfer: UUID | undefined;
    const cancel = () => {
      if (!transfer || !connected()) return;
      const transfer_id = transfer;
      transfer = undefined;
      void this.request('clipboard_image_cancel', { transfer_id }, undefined, connected).catch(() => {});
    };
    image.controller.signal.addEventListener('abort', cancel, { once: true });
    try {
      check();
      const began = await this.request('clipboard_image_begin', {
        workspace_id: remote.workspace, pane_id: job.pane, run_id: job.run, mime: blob.type, size: blob.size,
      }, undefined, connected);
      const transfer_id = uuid(object(began, ['transfer_id']).transfer_id);
      transfer = transfer_id;
      check();
      for (let offset = 0; offset < blob.size;) {
        const end = Math.min(offset + clipboardChunkBytes, blob.size);
        const bytes = new Uint8Array(await blob.slice(offset, end).arrayBuffer());
        check();
        const part = await this.request('clipboard_image_chunk', {
          transfer_id, offset, data: clipboardChunkData(bytes),
        }, undefined, current);
        if (integer(object(part, ['next_offset']).next_offset, 1, blob.size) !== end) throw new ProtocolError();
        offset = end;
      }
      check();
      const saved = await this.request('clipboard_image_commit', { transfer_id }, undefined, current);
      const path = clipboardPathReply(saved);
      check();
      transfer = undefined;
      return path;
    } finally {
      image.controller.signal.removeEventListener('abort', cancel);
      cancel();
    }
  }

  private async prepareImage(job: InputJob, image: ImageInput): Promise<Uint8Array> {
    const check = () => {
      const modes = image.request.modes();
      if (image.controller.signal.aborted || this.inputEntry(job)?.status?.status !== 'running' || !modes) {
        throw new OperationError('input_discarded');
      }
      return modes;
    };
    check();
    const blob = await image.read;
    check();
    const encoder = new TextEncoder();
    if (!blob) {
      image.request.onFallback?.();
      return encoder.encode(image.request.fallback ?? '');
    }
    if (!(blob instanceof Blob)) return encoder.encode(pasteInput(blob.text.replaceAll('\x1b',''), check()));
    if (blob.size > clipboardImageBytes) throw new OperationError('clipboard_image_limit');
    if (!blob.size) throw new OperationError('clipboard_image_invalid');
    let path;
    try {
      path = await Promise.race([
        image.remote ? this.uploadRemoteClipboard(job, image, image.remote, blob) : this.http(`/api/v1/panes/${job.pane}/clipboard-image`, {
          method: 'POST', body: blob,
          headers: { 'Content-Type': blob.type, 'Soda-Connection-Id': this.connection!, 'Soda-Run-Id': job.run },
        }, image.cancelled, { expectedStatus: 201, maximum: clipboardReplyBytes, parse: clipboardImagePath, timeout: 30000 }),
        image.cancelled.then(() => null),
      ]);
    } catch (error) {
      check();
      const code = error instanceof OperationError ? error.code : '';
      throw new OperationError(({ observation_limit:'clipboard_image_limit', invalid_input:'clipboard_image_invalid',
        clipboard_image_limit:'clipboard_image_limit', capacity:'clipboard_image_busy', busy:'clipboard_image_busy',
        conflict:'input_discarded', unauthorized:'input_discarded', authentication_required:'input_discarded',
        run_changed:'input_discarded', stale_connection:'input_discarded' } as Record<string,string>)[code] ?? 'clipboard_image_failed');
    }
    const modes = check();
    if (typeof path !== 'string') throw new OperationError('clipboard_image_failed');
    return encoder.encode(pasteInput(path, modes));
  }

  private expireDroppedFile(job: InputJob): void {
    const file = job.file;
    if (!file || file.controller.signal.aborted) return;
    const queued = this.inputs.indexOf(job);
    if (queued >= 0) this.inputs.splice(queued, 1);
    if (job.epoch === this.epoch && (queued >= 0 || this.activeInput === job)) { this.hooks.notice('dropped_file_timeout'); file.request.progress?.('timeout'); }
    file.controller.abort();
  }

  private fileRequest(method: string, params: unknown, file: FileInput, current: () => boolean): Promise<unknown> {
    if (file.controller.signal.aborted || !current()) return Promise.reject(new OperationError('input_discarded'));
    if (this.pending.size >= 32) return Promise.reject(new OperationError('busy'));
    if (this.fileId === 0xffffffff) return Promise.reject(new OperationError('request_limit'));
    const id = ++this.fileId;
    return new Promise((resolve, reject) => {
      const finish = (error: Error) => { file.pending.delete(id); this.pending.delete(id); clearTimeout(timer); file.controller.signal.removeEventListener('abort', abort); reject(error); };
      const abort = () => finish(new OperationError('dropped_file_cancelled'));
      const timer = setTimeout(() => finish(new OperationError('outcome_unknown')), Math.max(1, Math.min(5000, file.deadline - performance.now())));
      file.pending.add(id);
      this.pending.set(id, { resolve: value => { file.pending.delete(id); file.controller.signal.removeEventListener('abort', abort); resolve(value); }, reject: error => { file.pending.delete(id); file.controller.signal.removeEventListener('abort', abort); reject(error); }, timer, current });
      file.controller.signal.addEventListener('abort', abort, { once: true });
      try { this.send({ id, method, params }); } catch (error) { finish(error instanceof Error ? error : new OperationError('outcome_unknown')); }
    });
  }
  private async remoteFile(job: InputJob, file: FileInput, item: File): Promise<string> {
    const remote = file.remote!;
    const transfer_id = crypto.randomUUID();
    const current = () => Boolean(this.inputEntry(job) && file.request.modes());
    let complete = false;
    try {
      const begin = object(await this.fileRequest('dropped_file_begin', { transfer_id, workspace_id: remote.workspace,
        pane_id: job.pane, run_id: job.run, name_base64: droppedFileName(item.name), size: item.size,
        hold_ms: Math.max(1, Math.floor(file.deadline - performance.now())) }, file, current), ['transfer_id']);
      if (begin.transfer_id !== transfer_id) throw new ProtocolError();
      const outstanding: Promise<void>[] = [];
      let last = 0;
      for (let offset = 0; offset < item.size; offset += 256 * 1024) {
        if (!current() || file.controller.signal.aborted) throw new OperationError('input_discarded');
        if (outstanding.length === 4) await outstanding.shift();
        const bytes = new Uint8Array(await item.slice(offset, offset + 256 * 1024).arrayBuffer());
        let binary = ''; for (const byte of bytes) binary += String.fromCharCode(byte);
        const params = { transfer_id, offset, data: btoa(binary) };
        const size = JSON.stringify({ id: 4294967295, method: 'dropped_file_chunk', params }).length;
        while ((this.socket?.bufferedAmount ?? 0) + size > 1.5 * 1024 * 1024 || performance.now() - last < 1000 / 112) {
          if (!current() || file.controller.signal.aborted) throw new OperationError('input_discarded');
          await this.env.sleep(5);
        }
        last = performance.now();
        const end = offset + bytes.length;
        const task = this.fileRequest('dropped_file_chunk', params, file, current).then(result => {
          if (integer(object(result, ['next_offset']).next_offset, 0, droppedFileLimit) !== end) throw new ProtocolError();
        });
        // Observe early rejections while other chunks are in flight.
        void task.catch(() => {}); outstanding.push(task);
      }
      await Promise.all(outstanding);
      const result = await this.fileRequest('dropped_file_commit', { transfer_id }, file, current);
      const path = droppedFilePath(JSON.stringify(result), droppedFileReplyBytes);
      complete = true; return path;
    } finally {
      if (!complete) { for (const id of file.pending) { const pending = this.pending.get(id); if (pending) { this.pending.delete(id); clearTimeout(pending.timer); pending.reject(new OperationError('outcome_unknown')); } } file.pending.clear(); }
      if (!complete && this.clipboardConnection(job, remote) && this.fileId < 0xffffffff) {
        const id = ++this.fileId;
        try { this.send({ id, method: 'dropped_file_cancel', params: { transfer_id } }); } catch { /* best effort */ }
      }
    }
  }
  private async prepareFile(job: InputJob, file: FileInput): Promise<Uint8Array> {
    let stop!: () => void;
    const cancelled = new Promise<null>(resolve => { stop = () => resolve(null); });
    const signal = file.controller.signal;
    signal.addEventListener('abort', stop, { once: true });
    const check = () => {
      if (performance.now() >= file.deadline) this.expireDroppedFile(job);
      if (signal.aborted) throw new OperationError('input_discarded');
      const modes = file.request.modes();
      if (this.inputEntry(job)?.status?.status !== 'running' || !modes) throw new OperationError('input_discarded');
      return modes;
    };
    try {
      if (file.request.selected && !await Promise.race([file.request.selected, cancelled])) throw new OperationError('input_discarded');
      const items = file.request.files ?? [], uris = file.request.fileUris ?? [];
      const port = this.terminalFiles(job.pane,job.run);
      const locality = file.request.locality ?? 'auto';
      let matchedPaths: string[] | null = null;
      if (uris.length && port && !port.remote && locality !== 'remote') {
        try {
          const info = locality === 'auto' ? await Promise.race([port.info(), cancelled]) : null;
          check();
          const local = locality === 'local' || locality === 'auto' && info?.auto === 'local';
          if (local) {
            const metadata = items.length ? items.map(item => ({name:item.name,size:item.size})) : null;
            const matches = await Promise.race([port.resolve(uris.map(value => ({kind:'file_uri' as const,value})),metadata,signal), cancelled]);
            check();
            if (matches && matches.length === uris.length && matches.every(item => item.kind !== 'unavailable')) {
              matchedPaths = matches.map(item => item.path);
            }
          }
        } catch (error) {
          if (signal.aborted || performance.now() >= file.deadline || !port.current() || error instanceof TerminalFileError && ['cancelled','stale_connection','timeout','authentication_required'].includes(error.code)) throw new OperationError('input_discarded');
        }
      }
      if (matchedPaths) {
        try { return droppedFilePaste(matchedPaths, check()); }
        catch (error) { if (error instanceof ProtocolError) throw new OperationError('input_limit'); throw error; }
      }
      if (!items.length) { file.request.progress?.('failed'); throw new OperationError('dropped_file_path'); }
      const checked = validateDroppedFiles(Array.from(items));
      if ('code' in checked) throw new OperationError(checked.code);
      const paths: string[] = [];
      for (const item of items) {
        check();
        try {
          const path = await Promise.race([file.remote ? this.remoteFile(job, file, item) : this.http(`/api/v1/panes/${job.pane}/dropped-file`, {
            method: 'POST', body: item, redirect: 'error', headers: { 'Soda-Connection-Id': file.connection, 'Soda-Run-Id': job.run,
              'Soda-File-Name': droppedFileName(item.name), 'Soda-File-Length': String(item.size) },
          }, cancelled.then(() => undefined), { expectedStatus: 201, maximum: droppedFileReplyBytes,
            parse: droppedFilePath, error: (status, raw) => new OperationError(droppedFileError(status, raw)), errorMaximum: 1024, timeout: droppedFileHold }), cancelled]);
          const modes = check();
          if (typeof path !== 'string') throw new OperationError('outcome_unknown');
          try { droppedFilePaste([...paths, path], { ...modes, bracketed_paste: true }); }
          catch { file.partial = true; file.request.progress?.('partial'); break; }
          paths.push(path);
        } catch (error) {
          if (performance.now() >= file.deadline) this.expireDroppedFile(job);
          if (signal.aborted || error instanceof OperationError && ['input_discarded','stale_connection','run_changed','authentication_required'].includes(error.code)) throw new OperationError('input_discarded');
          this.report(error instanceof ProtocolError ? new OperationError('outcome_unknown') : error);
          file.partial = true; file.request.progress?.('partial'); break;
        }
      }
      if (!paths.length) { file.request.progress?.('failed'); return new Uint8Array(); }
      return droppedFilePaste(paths, check());
    } finally { signal.removeEventListener('abort', stop); stop(); }
  }

  private async pump(): Promise<void> {
    this.pumping = true;
    try {
      while (this.inputs.length) {
        const job = this.inputs.shift()!; this.activeInput = job;
        try {
          if (job.guard && !job.guard()) continue;
          if (!this.inputEntry(job)) throw new OperationError('input_discarded');
          let bytes = job.bytes;
          const transfer = inputTransfer(job);
          if (transfer) {
            try {
              if (job.file) bytes = await this.prepareFile(job, job.file);
              else if (job.image) bytes = await this.prepareImage(job, job.image);
            } catch (error) {
              if (transfer.controller.signal.aborted || job.epoch !== this.epoch) continue;
              if (error instanceof OperationError && error.code === 'input_discarded') throw error;
              this.report(error);
              continue;
            }
          }
          if (!bytes.length) continue;
          if (transfer) {
            if (bytes.length + this.inputBytes > 65536) throw new OperationError('input_limit');
            job.bytes = bytes; this.inputBytes += bytes.length;
          }
          if (job.file && performance.now() >= job.file.deadline) {
            this.expireDroppedFile(job);
            continue;
          }
          if (!this.inputEntry(job) || job.file && !job.file.request.modes()) throw new OperationError('input_discarded');
          for (let offset=0; offset<bytes.length; offset+=8192) {
            if (!this.inputEntry(job)) throw new OperationError('input_discarded');
            const chunk=bytes.subarray(offset,offset+8192);
            let binary = ''; for (const byte of chunk) binary += String.fromCharCode(byte);
            const data_base64 = btoa(binary).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
            const reply = object(await this.request('pane_input', { pane_id: job.pane, run_id: job.run, data_base64 }, undefined, undefined, 5000, () => { if (job.file) { job.file.sent = true; job.file.stopTimer(); job.file.request.progress?.('sent'); } }), ['accepted_bytes']);
            if (integer(reply.accepted_bytes, 1, 8192) !== chunk.length) throw new ProtocolError();
          }
          job.file?.request.progress?.(job.file.partial ? 'partial_complete' : 'complete');
          // 240/s native allowance; avoid consuming it with key repeat plus small IME chunks.
          await this.env.sleep(5);
        } catch (error) {
          if (job.epoch === this.epoch) this.report(error);
          if (job.epoch === this.epoch) {
            for (const queued of this.inputs) inputTransfer(queued)?.controller.abort();
            this.inputs = []; this.inputBytes = job.bytes.length;
          }
          if (job.epoch === this.epoch && error instanceof ProtocolError) this.protocol(error);
          break;
        } finally {
          inputTransfer(job)?.controller.abort();
          if (job.epoch === this.epoch) this.inputBytes -= job.bytes.length;
          this.activeInput = null;
        }
      }
    } finally { this.pumping = false; if (this.inputs.length) void this.pump(); }
  }
  report(error: unknown): void { this.hooks.notice(error instanceof OperationError ? error.code : 'protocol_error'); }
  private requireReady(): void { if (this.phase !== 'ready' || !this.connection) throw new OperationError('unavailable'); }
  get displayGeneration(): number { return this.epoch; }

  get machineOperatorGeneration(): number | null {
    return this.phase === 'ready' && this.connection && !this.env.binding ? this.epoch : null;
  }

  private async machineOperatorRequest(generation: number, path: string, fields: object,
    maximum: number, expectedStatus: 200 | 202, cancelled?: Promise<void>): Promise<unknown> {
    if (this.machineOperatorGeneration !== generation) throw new OperationError('stale_connection');
    const approving = expectedStatus === 202;
    const result = await this.http(path, { method: 'POST', redirect: 'error', headers: {
      'Content-Type': 'application/json', 'Soda-Connection-Id': this.connection!,
    }, body: JSON.stringify(fields) }, cancelled, {
      maximum, expectedStatus, readOnly: !approving, parse: operatorJSON, errorMaximum: 1024,
      error: (status, raw) => new OperationError(approving && status >= 500 ? 'outcome_unknown' : workErrorCode(status, raw)),
    });
    if (this.machineOperatorGeneration !== generation) {
      throw new OperationError(approving ? 'outcome_unknown' : 'stale_connection');
    }
    return result;
  }

  async listMachineOperatorRequests(generation: number, selection: OperatorSelection, cursor?: UUID,
    cancelled?: Promise<void>): Promise<OperatorPage> {
    const selected = operatorSelection(selection);
    const after = cursor === undefined ? undefined : uuid(cursor);
    const body = { ...selected, ...(after === undefined ? {} : { after_request_id: after }) };
    const result = await this.machineOperatorRequest(generation, OPERATOR_LIST, body, OPERATOR_PAGE_BYTES, 200, cancelled);
    return operatorPage(result, selected.workspace_id, after);
  }

  async launchMachineOperator(generation: number, selection: OperatorSelection, reference: OperatorReference,
    cancelled?: Promise<void>): Promise<OperatorReceipt> {
    const body = { action: 'launch', ...operatorSelection(selection), ...operatorReference(reference) };
    try {
      const result = await this.machineOperatorRequest(generation, OPERATOR_LAUNCH, body, OPERATOR_RECEIPT_BYTES, 202, cancelled);
      return operatorReceipt(result, body);
    } catch (error) {
      if (error instanceof ProtocolError) throw new OperationError('outcome_unknown');
      throw error;
    }
  }

  async machineOperatorStatus(generation: number, reference: OperatorReference, cancelled?: Promise<void>): Promise<OperatorReceipt> {
    const ref = operatorReference(reference);
    const result = await this.machineOperatorRequest(generation, OPERATOR_LAUNCH,
      { action: 'status', operation_id: ref.operation_id }, OPERATOR_RECEIPT_BYTES, 200, cancelled);
    return operatorReceipt(result, ref);
  }

  private async questionControl(method: string, params?: unknown, scope?: QuestionRequestScope, mutation = false): Promise<unknown> {
    const epoch = this.epoch;
    const binding = this.env.binding?.();
    const connection = this.connection;
    if (this.phase !== 'ready' || !this.hooks.questionsChanged || binding === null) {
      throw new OperationError('unavailable');
    }
    const base = () => epoch === this.epoch && binding === this.env.binding?.() && connection !== null && connection === this.connection && this.phase === 'ready';
    const check = () => { if (!base() || scope?.current?.() === false) throw new OperationError('stale_connection'); };
    check();
    const attempted = () => { check(); scope?.sent?.(); };
    const result = await this.control(method, params, undefined, check, base, undefined, undefined, attempted);
    if (!base()) throw new OperationError('stale_connection');
    if (!mutation && scope?.current?.() === false) throw new OperationError('stale_connection');
    return result;
  }

  async subscribeQuestions(scope?: QuestionRequestScope): Promise<QuestionSummary[]> {
    return questionList(await this.questionControl('question_subscribe', undefined, scope));
  }

  async listQuestions(scope?: QuestionRequestScope): Promise<QuestionSummary[]> {
    return questionList(await this.questionControl('question_list', undefined, scope));
  }

  async readQuestion(entry: QuestionSummary, scope?: QuestionRequestScope): Promise<PendingQuestion> {
    return questionRead(await this.questionControl('question_read', { id: entry.id }, scope), entry);
  }

  async readQuestionMedia(entry: PendingQuestion, media: number, offset: number, scope?: QuestionRequestScope): Promise<Uint8Array> {
    const medium = entry.presentation?.media[media];
    if (!medium) throw new ProtocolError();
    const result = await this.questionControl('question_media_read', questionMediaRequest(entry, medium, offset), scope);
    return questionMediaChunk(result, entry, medium, offset);
  }

  async respondQuestion(entry: PendingQuestion, answers?: QuestionSubmission, scope?: QuestionRequestScope): Promise<void> {
    questionAccepted(await this.questionControl('question_respond', questionResponse(entry, answers), scope, true));
  }

  private async previewViewerControl(
    epoch: number, method: 'preview_watch' | 'preview_unwatch',
    target: PreviewViewerTarget, viewer?: UUID, canRenew?: () => boolean, owner?: PreviewConnection,
    binding?: string,
  ): Promise<unknown> {
    const connection = owner ?? this.previewConnection(epoch);
    this.assertPreviewConnection(connection);
    const result = await this.control(method, {
      workspace_id: uuid(target.workspace_id), pane_id: uuid(target.pane_id),
      run_id: uuid(target.run_id), view_id: uuid(target.view_id),
      ...(viewer === undefined ? {} : { expected_viewer: uuid(viewer) }),
      ...(binding === undefined ? {} : { binding: previewBinding(binding) }),
    }, undefined, () => {
      this.assertPreviewConnection(connection);
      if (canRenew && !canRenew()) throw new OperationError('stale_view');
    });
    this.assertPreviewConnection(connection);
    return result;
  }

  async watchPreviewViewer(
    epoch: number, target: PreviewViewerTarget, viewer?: UUID, canRenew?: () => boolean, owner?: PreviewConnection,
    binding?: string,
  ): Promise<{ id: UUID; helperConnected: boolean }> {
    if (binding !== undefined && (viewer !== undefined || !this.env.binding)) throw new OperationError('invalid_request');
    const result = await this.previewViewerControl(epoch, 'preview_watch', target, viewer, canRenew, owner, binding);
    try {
      const reply = object(result, ['viewer_id', 'helper_connected']);
      const id = uuid(reply.viewer_id);
      if (typeof reply.helper_connected !== 'boolean' || (viewer !== undefined && viewer !== id)) throw new ProtocolError();
      return { id, helperConnected: reply.helper_connected };
    } catch (error) {
      this.lost(epoch);
      throw error;
    }
  }

  async unwatchPreviewViewer(epoch: number, target: PreviewViewerTarget, owner?: PreviewConnection, viewer?: UUID): Promise<void> {
    try {
      const result = await this.previewViewerControl(epoch, 'preview_unwatch', target, viewer, undefined, owner);
      if (typeof object(result, ['removed']).removed !== 'boolean') throw new ProtocolError();
    } catch (error) {
      if (error instanceof OperationError) {
        if (error.code === 'preview_not_found' || (owner && error.code === 'stale_connection')) return;
        const status = this.statuses.get(target.pane_id);
        if (error.code === 'preview_changed' && status &&
          (status.run_id !== target.run_id || status.status !== 'running')) return;
      }
      // An uncertain release is resolved by closing the original connection.
      this.lost(epoch);
      throw error;
    }
  }

  previewConnection(epoch: number): PreviewConnection {
    this.requireReady();
    const binding = this.env.binding?.();
    if (epoch !== this.epoch || binding === null) throw new OperationError('stale_connection');
    return { client: this, epoch, binding };
  }

  /** A preview may outlive terminal subscriptions, so read its real run directly. */
  async previewPaneStatus(connection:PreviewConnection,pane:UUID,current:()=>boolean):Promise<PaneStatus> {
    this.assertPreviewConnection(connection);
    if(!current())throw new OperationError('stale_view');
    const status=paneStatus(await this.http(`/api/v1/panes/${uuid(pane)}/status`,{},undefined,{readOnly:true}));
    this.assertPreviewConnection(connection);
    if(!current())throw new OperationError('stale_view');
    if(status.pane_id!==pane)throw new ProtocolError();
    return status;
  }

  private assertPreviewConnection(connection: PreviewConnection): void {
    if (connection.client !== this || connection.epoch !== this.epoch || connection.binding !== this.env.binding?.()) {
      throw new OperationError('stale_connection');
    }
    this.requireReady();
  }

  private async previewControl<T>(connection: PreviewConnection, method: PreviewMethod | PreviewHelperMethod, params: object,
    parse: (reply: unknown) => T, current?: () => boolean,
    options?: { retainReplyForRelease?: boolean; beforeDispatch?: () => void }): Promise<T> {
    const beforeSend = () => {
      this.assertPreviewConnection(connection);
      if (current && !current()) throw new OperationError('stale_view');
      options?.beforeDispatch?.();
    };
    beforeSend();
    const reply = await this.control(method, params, undefined, beforeSend,
      method.startsWith('preview_helper_') ? current : undefined);
    this.assertPreviewConnection(connection);
    if (!options?.retainReplyForRelease && current && !current()) throw new OperationError('stale_view');
    try {
      return parse(reply);
    } catch (error) {
      if (error instanceof ProtocolError) this.protocol(error);
      throw error;
    }
  }

  private async previewHelperControl<T>(
    controller: PreviewController, method: PreviewHelperMethod, viewer: UUID | undefined,
    parse: (reply: unknown) => T, current?: () => boolean, proof?: PreviewHelperProof,
  ): Promise<T> {
    if (controller.connection.binding !== undefined) throw new OperationError('stale_connection');
    return this.previewControl(controller.connection, method, {
      ...(viewer === undefined ? {} : { viewer_id: uuid(viewer) }),
      ...(controller.remote === undefined ? {} : { remote: previewRemoteView(controller.remote) }),
      ...(proof === undefined ? {} : { proof: previewHelperProof(proof) }),
    }, parse, current && (() => controller.current() && current()));
  }

  async bindPreviewHelper(controller: PreviewController, current: () => boolean): Promise<string> {
    if (controller.remote === undefined) throw new OperationError('invalid_request');
    return this.previewHelperControl(controller, 'preview_helper_bind', undefined,
      reply => previewBinding(object(reply, ['binding']).binding), current);
  }

  probePreviewHelper(controller: PreviewController, viewer: UUID, current: () => boolean): Promise<PreviewHelperProbe> {
    return this.previewHelperControl(controller, 'preview_helper_probe', viewer, previewHelperProbe, current);
  }

  startPreviewHelper(controller: PreviewController, viewer: UUID, current: () => boolean, proof?: PreviewHelperProof): Promise<void> {
    return this.previewHelperControl(controller, 'preview_helper_start', viewer, reply => { object(reply, []); }, current, proof);
  }

  stopPreviewHelper(controller: PreviewController, viewer: UUID): Promise<void> {
    return this.previewHelperControl(controller, 'preview_helper_stop', viewer, reply => { object(reply, []); });
  }

  listPreviewApps(connection: PreviewConnection, target: PreviewTarget, current: () => boolean): Promise<PreviewApp[]> {
    const scope = previewTarget(target);
    return this.previewControl(connection, 'preview_list', scope, value => previewApps(value, scope), current);
  }

  registerPreviewApp(connection: PreviewConnection, target: PreviewTarget, input: string,
    port: number, current: () => boolean, replace = false): Promise<PreviewApp> {
    const scope = previewTarget(target), name = previewName(input.trim());
    const portNumber = integer(port, 1, 65535);
    return this.previewControl(connection, 'preview_register', { ...scope, name, port: portNumber, ...(replace ? {replace:true} : {}) },
      value => {
        const app = previewRegistered(value, scope);
        if (app.name !== name || app.port !== portNumber) throw new ProtocolError();
        return app;
      }, current);
  }

  preparePreview(connection: PreviewConnection, target: PreviewTarget, app: PreviewApp, viewer: UUID,
    current: () => boolean): Promise<UUID> {
    const scope = previewTarget(target);
    if (app.workspace_id !== scope.workspace_id || app.pane_id !== scope.pane_id || app.run_id !== scope.run_id ||
        app.state !== 'registered') throw new OperationError('stale_view');
    return this.previewControl(connection, 'preview_prepare', {
      ...scope, id: uuid(app.id), expected_generation: uuid(app.generation), viewer_id: uuid(viewer),
    }, value => uuid(object(value, ['request_id']).request_id), current, { retainReplyForRelease: true });
  }

  listPreviewOffers(connection: PreviewConnection, target: PreviewTarget, viewer: UUID,
    current: () => boolean): Promise<PreviewOffer[]> {
    const scope = previewTarget(target);
    return this.previewControl(connection, 'preview_offer_list', { viewer_id: uuid(viewer) },
      value => previewOffers(value, scope), current);
  }

  async getPreviewEndpoint(connection: PreviewConnection, input: PreviewView, current: () => boolean): Promise<PreviewEndpoint> {
    const view = previewView(input);
    const endpoint = await this.previewControl(connection, 'preview_offer_get', view,
      value => previewEndpoint(value, view.request_id), current);
    if (endpoint.expires_at_ms <= Date.now()) throw new OperationError('preview_expired');
    return endpoint;
  }

  readPreviewNavigation(connection: PreviewConnection, input: PreviewView, navigation: UUID,
    current: () => boolean): Promise<boolean> {
    const view = previewView(input);
    return this.previewControl(connection, 'preview_view_readiness', { ...view, navigation_id: uuid(navigation) },
      value => previewFlag(value, 'read'), current);
  }

  async acceptPreview(connection: PreviewConnection, input: PreviewView, current: () => boolean,
    visible: () => boolean): Promise<boolean> {
    const view = previewView(input);
    const deferred = new Error('preview is hidden before dispatch');
    try {
      await this.previewControl(connection, 'preview_view_accept', view,
        value => previewAccepted(value, view.request_id), current, {
          beforeDispatch: () => { if (!visible()) throw deferred; },
        });
      return true;
    } catch (error) {
      if (error === deferred) return false;
      throw error;
    }
  }

  private async releasePreview(connection: PreviewConnection, method: 'preview_cancel_prepare' | 'preview_view_close',
    params: object): Promise<void> {
    try {
      await this.previewControl(connection, method, params, value => previewFlag(value, 'removed'));
    } catch (error) {
      if (error instanceof OperationError && ['preview_not_found', 'stale_connection'].includes(error.code)) return;
      // A release with no definitive reply is settled by retiring its management socket.
      if (connection.binding === this.env.binding?.()) this.lost(connection.epoch);
      throw error;
    }
  }

  cancelPreview(connection: PreviewConnection, request: UUID): Promise<void> {
    return this.releasePreview(connection, 'preview_cancel_prepare', { request_id: uuid(request) });
  }

  closePreview(connection: PreviewConnection, input: PreviewView): Promise<void> {
    return this.releasePreview(connection, 'preview_view_close', previewView(input));
  }

  async displaySubscribe(panes: UUID[], capabilities: DisplayCapabilities, bound?: (subscription: UUID) => void): Promise<UUID> {
    this.requireReady(); const epoch = this.epoch;
    let subscription: UUID | null = null;
    await this.control('display_subscribe', { pane_ids: displayPanes(panes), capabilities: displayCapabilities(capabilities) }, value => {
      if (epoch !== this.epoch || this.phase !== 'ready') throw new OperationError('stale_connection');
      subscription = displaySubscribe(value); bound?.(subscription);
    });
    if (epoch !== this.epoch || this.phase !== 'ready') throw new OperationError('stale_connection');
    if (subscription === null) throw new ProtocolError(); return subscription;
  }
  async displayFrame(subscription: UUID, target: DisplayTarget, state: 'ready' | 'closed', applied?: (registered: boolean) => void): Promise<boolean> {
    this.requireReady(); const epoch = this.epoch;
    let registered: boolean | undefined;
    await this.control('display_frame', displayFrame(subscription, target, state), value => {
      if (epoch !== this.epoch || this.phase !== 'ready') throw new OperationError('stale_connection');
      registered = displayFrameReply(value); applied?.(registered);
    });
    if (epoch !== this.epoch || this.phase !== 'ready') throw new OperationError('stale_connection');
    if (registered === undefined) throw new ProtocolError(); return registered;
  }
  /** Exactly two actual read/cancel owners, shared across all panes and connection generations. */
  async displayContent(input: DisplayTarget, cancelled?: Promise<void>): Promise<string> {
    this.requireReady();
    const target = displayTarget(input), epoch = this.epoch, realm = this.realmGeneration, env = this.env, connection = this.connection!;
    if (this.displayReads.size >= 2) throw new OperationError('busy');
    const controller = new AbortController(); this.displayReads.add(controller);
    const timer = setTimeout(() => controller.abort(), 12000);
    let finished = false, reader: ReadableStreamDefaultReader<Uint8Array> | undefined;
    void cancelled?.then(() => { if (!finished) controller.abort(); });
    try {
      const response = await env.fetch('/api/v1/displays/content', {
        method: 'POST', headers: { 'Content-Type': 'application/json', 'Soda-Connection-Id': connection },
        body: JSON.stringify(target), credentials: 'same-origin', cache: 'no-store', signal: controller.signal,
      });
      reader = response.body?.getReader();
      if (!response.ok) throw httpError(response.status, false);
      if (epoch !== this.epoch || realm !== this.realmGeneration || env !== this.env || this.phase !== 'ready' || controller.signal.aborted) throw new OperationError('stale_connection');
      const h = response.headers, bytes = h.get('Soda-Display-Bytes');
      if (!reader || h.get('Content-Type') !== 'text/plain; charset=utf-8' || h.get('X-Content-Type-Options') !== 'nosniff'
        || h.get('Cache-Control') !== 'no-store' || uuid(h.get('Soda-Display-Id')) !== target.id
        || uuid(h.get('Soda-Display-Version')) !== target.version || bytes === null || !/^(?:0|[1-9][0-9]*)$/.test(bytes)
        || h.get('Content-Length') !== bytes) throw new ProtocolError();
      const expected = integer(Number(bytes), 0, 2 * 1024 * 1024);
      const decoder = new TextDecoder('utf-8', { fatal: true }); let raw = '', size = 0;
      for (;;) {
        const { done, value } = await reader.read();
        if (epoch !== this.epoch || realm !== this.realmGeneration || env !== this.env || this.phase !== 'ready' || controller.signal.aborted) throw new OperationError('stale_connection');
        if (done) break;
        size += value.byteLength;
        if (size > expected || size > 2 * 1024 * 1024) throw new ProtocolError();
        try { raw += decoder.decode(value, { stream: true }); } catch { throw new ProtocolError(); }
      }
      try { raw += decoder.decode(); } catch { throw new ProtocolError(); }
      if (size !== expected) throw new ProtocolError();
      return raw;
    } catch (error) {
      if (epoch !== this.epoch || realm !== this.realmGeneration || env !== this.env) throw new OperationError('stale_connection');
      if (error instanceof OperationError || error instanceof ProtocolError) throw error;
      throw new OperationError('unavailable');
    } finally {
      finished = true; controller.abort();
      try { await reader?.cancel(); } catch { /* An aborted/errored reader is already settled. */ }
      clearTimeout(timer); this.displayReads.delete(controller);
    }
  }
  private async displayRead(path: string, body: unknown, cancelled?: Promise<void>): Promise<unknown> {
    this.requireReady(); const epoch = this.epoch, connection = this.connection!;
    const result = await this.http(path, { method: 'POST', headers: { 'Content-Type': 'application/json', 'Soda-Connection-Id': connection }, body: JSON.stringify(body) }, cancelled, { maximum: 8192, readOnly: true });
    if (epoch !== this.epoch || this.phase !== 'ready') throw new OperationError('stale_connection');
    return result;
  }
  async displayPreferences(cancelled?: Promise<void>): Promise<DisplayPreferences> {
    return displayPreferences(await this.displayRead('/api/v1/display-settings/read', {}, cancelled));
  }
  async displayOperation(id: UUID, kind: DisplayOperationKind, cancelled?: Promise<void>): Promise<DisplayOperation> {
    const key = uuid(id), domain = kind === 'settings' ? 'display-settings' : 'displays';
    const record = displayOperation(await this.displayRead(`/api/v1/${domain}/operation`, { operation_id: key }, cancelled), kind);
    if (record.operation_id !== key) throw new ProtocolError(); return record;
  }
  async displayMutate(id: UUID, input: DisplayIntent): Promise<DisplayOperation> {
    this.requireReady(); const epoch = this.epoch, connection = this.connection!, key = uuid(id), intent = displayIntent(input);
    const path = intent.kind === 'settings' ? '/api/v1/display-settings/change' : `/api/v1/displays/${intent.kind}`;
    const result = await this.http(path, { method: 'POST', headers: { 'Content-Type': 'application/json', 'Soda-Connection-Id': connection }, body: displayMutationBody(key, intent) }, undefined, { maximum: 8192 });
    if (epoch !== this.epoch || this.phase !== 'ready') throw new OperationError('outcome_unknown');
    const record = displayOperation(result, intent.kind);
    if (record.operation_id !== key) throw new ProtocolError(); return record;
  }
  get workGeneration(): number { return this.epoch; }
  get agentGeneration(): number { return this.epoch; }
  async agentObserve(input: AgentTarget, cancelled?: Promise<void>): Promise<AgentSnapshot> {
    this.requireReady(); const epoch = this.epoch, target = agentTarget(input);
    let aborted = false; void cancelled?.then(() => { aborted = true; });
    const value = await this.http('/api/v1/agents/observe', {method:'POST',headers:{'Content-Type':'application/json'},body:agentBody(target)}, cancelled,
      {maximum:AGENT_REPLY_BYTES,readOnly:true,parse:agentJSON,expectedStatus:200,errorMaximum:AGENT_ERROR_BYTES,busyCode:'agent_busy',error:(status,raw)=>new OperationError(agentErrorCode(status,raw))});
    if (epoch !== this.epoch || this.phase !== 'ready') throw new OperationError('stale_connection');
    if (aborted) throw new OperationError('agent_cancelled');
    return correlatedAgent(value, target);
  }
  async startAgent(target:AgentTarget,engine:string,name:string,current:()=>boolean,args:readonly string[]=[]):Promise<StartReceipt> {
    const params=startParams(target,engine,name,args),connection=this.localManagementConnection(),valid=()=>connection()&&current();
    if(!valid())throw new OperationError('stale_connection');
    let sent=false,result!:StartReceipt;
    try {
      await this.control('agent_start',params,value=>{result=startReceipt(value,target,params.engine);},()=>{if(!valid())throw new OperationError('stale_connection');},valid,()=>{sent=true;});
      if(!valid())throw new OperationError('outcome_unknown');return result;
    }catch(error){
      if(sent && (!(error instanceof OperationError)||['outcome_unknown','stale_connection','unavailable'].includes(error.code)))throw new OperationError('outcome_unknown');
      if(error instanceof OperationError && error.code==='capacity')throw new OperationError('agent_pane_busy');
      throw error;
    }
  }
  async agentStartNameStatus(target:AgentTarget,operation:UUID,current:()=>boolean):Promise<NameStatus> {
    const connection=this.localManagementConnection(),valid=()=>connection()&&current();let status!:NameStatus;
    await this.control('agent_start_name_status',{operation_id:uuid(operation)},value=>{status=startNameStatus(value,target,operation);},
      ()=>{if(!valid())throw new OperationError('stale_connection');},valid);
    return status;
  }
  async workInspect(workspace: UUID, kind: WorkKind, cancelled?: Promise<void>): Promise<WorkCatalogue> {
    this.requireReady(); const epoch = this.epoch, id = uuid(workspace), agent = workKind(kind);
    const value = await this.http('/api/v1/work/inspect', {method:'POST', headers:{'Content-Type':'application/json'}, body:workBody({kind:'inspect', workspace_id:id, agent})}, cancelled,
      {maximum:WORK_LARGE_BYTES, readOnly:true, parse:workJSON, expectedStatus:200, errorMaximum:WORK_SMALL_BYTES, busyCode:'work_busy', error:(status,raw)=>new OperationError(workErrorCode(status,raw))});
    const result = workCatalogue(value);
    if (epoch !== this.epoch || this.phase !== 'ready') throw new OperationError('stale_connection');
    if (result.workspace_id !== id || result.kind !== agent) throw new ProtocolError(); return result;
  }
  async workRead(catalogue: UUID, item: UUID, path: string | null, cancelled?: Promise<void>): Promise<WorkRead> {
    this.requireReady(); const epoch = this.epoch, catalogue_id = uuid(catalogue), item_id = uuid(item), resource = workResource(path);
    const value = await this.http('/api/v1/work/read', {method:'POST', headers:{'Content-Type':'application/json'}, body:workBody({kind:'read',catalogue_id,item_id,path:resource})}, cancelled,
      {maximum:WORK_LARGE_BYTES, readOnly:true, parse:workJSON, expectedStatus:200, errorMaximum:WORK_SMALL_BYTES, busyCode:'work_busy', error:(status,raw)=>new OperationError(workErrorCode(status,raw))});
    const result = await verifiedWorkRead(value);
    if (epoch !== this.epoch || this.phase !== 'ready') throw new OperationError('stale_connection');
    if (result.catalogue_id !== catalogue_id || result.item_id !== item_id || result.path !== resource) throw new ProtocolError(); return result;
  }
  get filesGeneration():number {return this.epoch;}
  private fileError(status:number,raw:string,mutation:boolean):OperationError {
    const code=fileErrorCode(status,raw);return new OperationError(mutation&&status>=500?'outcome_unknown':code);
  }
  private async fileObservation<T>(request:Exclude<FileRequest,{kind:'save'}>,decode:(value:unknown)=>T|Promise<T>,cancelled?:Promise<void>):Promise<T> {
    this.requireReady();const epoch=this.epoch,body=fileBody(request);
    const maximum=request.kind==='scope'||request.kind==='status'?FILE_SMALL_BYTES:FILE_LARGE_BYTES;
    const raw=await this.http(`/api/v1/files/${request.kind}`,{method:'POST',headers:{'Content-Type':'application/json'},body},cancelled,{maximum,readOnly:true,parse:fileJSON,expectedStatus:200,errorMaximum:FILE_SMALL_BYTES,busyCode:'file_busy',error:(status,raw)=>this.fileError(status,raw,false)});
    const result=await decode(raw);
    if(epoch!==this.epoch||this.phase!=='ready')throw new OperationError('stale_connection');return result;
  }
  private async gitRead(kind:'history'|'graph'|'status'|'commit-diff'|'worktree-diff',body:string,cancelled?:Promise<void>):Promise<unknown> {
    this.requireReady();const epoch=this.epoch;
    const result=await this.http(`/api/v1/files/git-${kind}`,{method:'POST',headers:{'Content-Type':'application/json'},body},cancelled,{maximum:GIT_REPLY_BYTES,readOnly:true,parse:gitJSON,expectedStatus:200,errorMaximum:FILE_SMALL_BYTES,busyCode:'file_busy',error:(status,raw)=>new OperationError(gitErrorCode(status,raw))});
    if(epoch!==this.epoch||this.phase!=='ready')throw new OperationError('stale_connection');return result;
  }
  async gitGraph(workspace:UUID,cancelled?:Promise<void>):Promise<GitGraph> {const id=uuid(workspace);return gitGraph(await this.gitRead('graph',gitRequest(id,null),cancelled),id);}
  async gitHistory(workspace:UUID,cancelled?:Promise<void>):Promise<GitHistory> {const id=uuid(workspace);return gitHistory(await this.gitRead('history',gitRequest(id,null),cancelled),id);}
  async gitChanges(workspace:UUID,cancelled?:Promise<void>):Promise<GitChanges> {const id=uuid(workspace);return gitChanges(await this.gitRead('status',gitRequest(id,null),cancelled),id);}
  async gitCommitDiff(workspace:UUID,commit:string,path:string|null,cancelled?:Promise<void>):Promise<GitDiff> {const id=uuid(workspace);return gitDiff(await this.gitRead('commit-diff',gitRequest(id,path,commit),cancelled),id,'commit',commit,path);}
  async gitWorktreeDiff(workspace:UUID,mode:GitMode,path:string|null,cancelled?:Promise<void>):Promise<GitDiff> {const id=uuid(workspace);return gitDiff(await this.gitRead('worktree-diff',gitRequest(id,path,undefined,mode),cancelled),id,'worktree',mode,path);}
  async fileScope(workspace:UUID,cancelled?:Promise<void>):Promise<FileScope> {
    const id=uuid(workspace),result=await this.fileObservation({kind:'scope',workspace_id:id},fileScope,cancelled);
    if(result.workspace_id!==id)throw new ProtocolError();return result;
  }
  async fileList(scope:UUID,path:string,cancelled?:Promise<void>):Promise<FileList> {
    const result=await this.fileObservation({kind:'list',scope_id:scope,path},fileList,cancelled);
    if(result.path!==path)throw new ProtocolError();return result;
  }
  async fileRead(scope:UUID,path:string,cancelled?:Promise<void>):Promise<FileRead> {
    const result=await this.fileObservation({kind:'read',scope_id:scope,path},verifiedFileRead,cancelled);
    if(result.path!==path)throw new ProtocolError();return result;
  }
  async fileSearch(scope:UUID,path:string,query:string,mode:FileSearchMode,caseSensitive:boolean,cancelled?:Promise<void>):Promise<FileSearch> {
    const result=await this.fileObservation({kind:'search',scope_id:scope,path,query,mode,case_sensitive:caseSensitive},fileSearch,cancelled);
    if(result.matches.some(m=>(path!==''&&!m.path.startsWith(path+'/'))||(mode==='name')!==(m.line===null)))throw new ProtocolError();return result;
  }
  async fileStatus(document:UUID,cancelled?:Promise<void>):Promise<FileWriteStatus> {
    const id=uuid(document),result=await this.fileObservation({kind:'status',document_id:id},fileWriteStatus,cancelled);
    if(result.document_id!==id)throw new ProtocolError();return result;
  }
  async fileSave(document:UUID,text:string):Promise<FileWriteStatus> {
    this.requireReady();const id=uuid(document),epoch=this.epoch,body=fileBody({kind:'save',document_id:id,text});
    try {
      const raw=await this.http('/api/v1/files/save',{method:'POST',headers:{'Content-Type':'application/json'},body},undefined,{maximum:FILE_SMALL_BYTES,parse:fileJSON,expectedStatus:200,errorMaximum:FILE_SMALL_BYTES,error:(status,raw)=>this.fileError(status,raw,true)});
      if(epoch!==this.epoch||this.phase!=='ready')throw new OperationError('outcome_unknown');
      const result=fileWriteStatus(raw);if(result.document_id!==id)throw new ProtocolError();return result;
    }catch(error){if(error instanceof ProtocolError)throw new OperationError('outcome_unknown');throw error;}
  }
  get appGeneration():number { return this.epoch; }
  get activePaneId():UUID|null { return this.active; }
  private async appRead(path:string,body:unknown,maximum:number,connectionRequired:boolean,cancelled?:Promise<void>):Promise<unknown> {
    this.requireReady();const epoch=this.epoch,connection=this.connection!;
    const result=await this.http(path,{method:'POST',headers:{'Content-Type':'application/json',...(connectionRequired?{'Soda-Connection-Id':connection}:{})},body:JSON.stringify(body)},cancelled,{maximum,readOnly:true,parse:appJSON,expectedStatus:200});
    if(epoch!==this.epoch||this.phase!=='ready')throw new OperationError('stale_connection');return result;
  }
  async appCatalog(input:UUID,cancelled?:Promise<void>):Promise<AppCatalog> {
    const workspace=uuid(input),result=appCatalog(await this.appRead('/api/v1/apps/catalog',{workspace_id:workspace},APP_CATALOG_BYTES,true,cancelled));
    if(result.workspace_id!==workspace)throw new ProtocolError();return result;
  }
  async appOperation(input:UUID,domain:AppDomain,cancelled?:Promise<void>):Promise<AppOperation> {
    const id=uuid(input);if(domain!=='config'&&domain!=='call')throw new ProtocolError();
    const result=appOperation(await this.appRead(domain==='config'?'/api/v1/apps/operation':'/api/v1/plugin-operations/operation',{operation_id:id},APP_RESPONSE_BYTES,domain==='config',cancelled),domain);
    if(result.operation_id!==id)throw new ProtocolError();return result;
  }
  async appPublicOperations(inputKey:string,inputInstance:UUID,cancelled?:Promise<void>):Promise<PublicOperations> {
    const key=appKey(inputKey),instance=uuid(inputInstance);
    const result=publicOperations(await this.appRead('/api/v1/plugin-operations/list',{extension_key:key,target:{kind:'instance',id:instance,instance_id:null}},APP_RESPONSE_BYTES,false,cancelled));
    if(result.target.extension_key!==key||result.target.instance_id!==instance)throw new ProtocolError();return result;
  }
  async appMutate(inputId:UUID,input:AppIntent):Promise<AppOperation> {
    this.requireReady();const id=uuid(inputId),epoch=this.epoch,connection=this.connection!,body=appMutationBody(id,input),domain:AppDomain=input.kind==='config'?'config':'call';
    const path=domain==='config'?'/api/v1/apps/change':'/api/v1/plugin-operations/call';
    const result=await this.http(path,{method:'POST',headers:{'Content-Type':'application/json',...(domain==='config'?{'Soda-Connection-Id':connection}:{})},body},undefined,{maximum:APP_RESPONSE_BYTES,parse:appJSON,expectedStatus:202});
    if(epoch!==this.epoch||this.phase!=='ready')throw new OperationError('outcome_unknown');
    const record=appOperation(result,domain);if(record.operation_id!==id)throw new ProtocolError();return record;
  }
  private async registrationRead(action:string,body:unknown,maximum:number,cancelled?:Promise<void>):Promise<unknown> {
    this.requireReady();const epoch=this.epoch;
    const result=await this.http(`/api/v1/extension-registrations/${action}`,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)},cancelled,{maximum,readOnly:true});
    if(epoch!==this.epoch||this.phase!=='ready')throw new OperationError('unavailable');
    return result;
  }
  async registrationSource(input:RegistrationTarget,cancelled?:Promise<void>):Promise<RegistrationSource> {
    const target=registrationTarget(input),result=registrationSource(await this.registrationRead('read',{target},128*1024,cancelled));
    if(!sameRegistrationTarget(result.target,target))throw new ProtocolError();return result;
  }
  async registrationOperation(input:UUID,cancelled?:Promise<void>):Promise<RegistrationRecord> {
    const id=uuid(input),result=registrationRecord(await this.registrationRead('operation',{operation_id:id},16*1024,cancelled));
    if(result.operation_id!==id)throw new ProtocolError();return result;
  }
  async editRegistration(inputId:UUID,inputTarget:RegistrationTarget,version:string,inputEdit:RegistrationEdit):Promise<RegistrationRecord> {
    this.requireReady();const epoch=this.epoch,connection=this.connection!,id=uuid(inputId),target=registrationTarget(inputTarget),edit=registrationEdit(inputEdit);
    const body=registrationBody(id,target,version,edit);
    const value=await this.http('/api/v1/extension-registrations/edit',{method:'POST',headers:{'Content-Type':'application/json','Soda-Connection-Id':connection},body},undefined,{maximum:16*1024});
    if(epoch!==this.epoch||this.phase!=='ready')throw new OperationError('outcome_unknown');
    const result=registrationRecord(value);
    if(result.operation_id!==id||!matchesRegistration(result,target,version,edit))throw new ProtocolError();return result;
  }
  private async extensionRead(action:string, body:unknown, maximum:number, cancelled?:Promise<void>):Promise<unknown> {
    this.requireReady(); const epoch=this.epoch;
    const init:RequestInit=body===undefined?{}:{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)};
    const result=await this.http(`/api/v1/extensions${action}`,init,cancelled,{maximum,readOnly:true});
    if(epoch!==this.epoch||this.phase!=='ready')throw new OperationError('unavailable');
    return result;
  }
  async extensions(cancelled?:Promise<void>):Promise<Catalog> {
    return catalog(await this.extensionRead('',undefined,2*1024*1024,cancelled));
  }
  async extensionCandidate(key:string,cancelled?:Promise<void>):Promise<Candidate> {
    const result=candidate(await this.extensionRead('/candidate',{key:extensionKey(key)},160*1024,cancelled));
    if(result.key!==key)throw new ProtocolError();return result;
  }
  async extensionLog(key:string,cancelled?:Promise<void>):Promise<ExtensionLog> {
    const result=extensionLog(await this.extensionRead('/log',{key:extensionKey(key)},2*1024*1024,cancelled));
    if(result.key!==key)throw new ProtocolError();return result;
  }
  async extensionApprovals(cancelled?:Promise<void>):Promise<ApprovalHistory> {
    return approvalHistory(await this.extensionRead('/approvals',undefined,640*1024,cancelled));
  }
  async packageCandidates():Promise<{candidates:PackageCandidate[];limited:boolean}> {
    return packageCandidates(await this.extensionRead('/package-candidates',undefined,1024*1024));
  }
  async packageOperation(id:UUID):Promise<PackageReceipt> {
    const record=packageReceipt(await this.extensionRead('/operation',{operation_id:uuid(id)},16*1024));
    if(record.operation_id!==id)throw new ProtocolError();
    return record;
  }
  async changePackage(id:UUID,key:string,expectedDigest:string,kind:'package_install'|'package_enable',target:PackageTarget | {scope:'project'},current:()=>boolean,sent:()=>void):Promise<PackageReceipt> {
    this.requireReady();const epoch=this.epoch,connection=this.connection!,owner=this.localManagementConnection();
    if(!owner()||!current())throw new OperationError('stale_connection');
    const body={operation_id:uuid(id),key:kind==='package_install'?uuid(key):extensionKey(key),digest:digest(expectedDigest)};
    if(!owner()||!current())throw new OperationError('stale_connection');
    sent();
    const raw=await this.http(`/api/v1/extensions/${kind==='package_install'?'package-install':'package-enable'}`,{method:'POST',headers:{'Content-Type':'application/json','Soda-Connection-Id':connection},body:JSON.stringify(body)},undefined,{maximum:16*1024});
    if(epoch!==this.epoch||this.phase!=='ready')throw new OperationError('outcome_unknown');
    const record=packageReceipt(raw);
    if(record.operation_id!==id||record.key!==key||record.digest!==expectedDigest||record.change.kind!==kind||record.change.target.scope!==target.scope||(kind==='package_install'&&JSON.stringify(record.change.target)!==JSON.stringify(target)))throw new ProtocolError();
    return record;
  }
  async extensionOperation(id:UUID,cancelled?:Promise<void>):Promise<OperationRecord> {
    const result=operationRecord(await this.extensionRead('/operation',{operation_id:uuid(id)},16*1024,cancelled));
    if(result.operation_id!==id)throw new ProtocolError();return result;
  }
  async changeExtension(id:UUID,target:Pick<Candidate,'key'|'digest'>,intent:Change,current:()=>boolean=()=>true,sent:()=>void=()=>{}):Promise<OperationRecord> {
    this.requireReady();const epoch=this.epoch,connection=this.connection!;
    const owner=this.localManagementConnection();if(!owner()||!current())throw new OperationError('stale_connection');
    const body={operation_id:uuid(id),key:extensionKey(target.key),digest:digest(target.digest),change:change(intent)};
    if(!owner()||!current())throw new OperationError('stale_connection');
    sent();
    const result=await this.http('/api/v1/extensions/change',{method:'POST',headers:{'Content-Type':'application/json','Soda-Connection-Id':connection},body:JSON.stringify(body)},undefined,{maximum:16*1024});
    if(epoch!==this.epoch||this.phase!=='ready')throw new OperationError('outcome_unknown');
    const record=operationRecord(result);
    if(record.operation_id!==id||record.key!==body.key||record.digest!==body.digest||JSON.stringify(record.change)!==JSON.stringify(body.change))throw new ProtocolError();
    return record;
  }
  async reloadExtensions(current:()=>boolean=()=>true):Promise<void> { await this.extensionAction('/reload',undefined,current); }
  async restartExtension(key:string,current:()=>boolean=()=>true):Promise<void> { await this.extensionAction('/restart',{key:extensionKey(key)},current); }
  private async extensionAction(action:string,body?:unknown,current:()=>boolean=()=>true):Promise<void> {
    this.requireReady();const epoch=this.epoch, owner=this.localManagementConnection();
    if(!owner()||!current())throw new OperationError('stale_connection');
    const result=object(await this.http(`/api/v1/extensions${action}`,{method:'POST',...(body===undefined?{}:{headers:{'Content-Type':'application/json'},body:JSON.stringify(body)})}),['completed']);
    if(epoch!==this.epoch||this.phase!=='ready')throw new OperationError('outcome_unknown');
    if(result.completed!==true)throw new ProtocolError();
  }
  async graphLocal(current: () => boolean): Promise<GraphWorkspace[]> {
    const epoch = this.epoch, connection = this.connection;
    const valid = () => !this.env.binding && connection !== null && this.connection === connection &&
      this.epoch === epoch && this.phase === 'ready' && current();
    if (!valid()) throw new OperationError('stale_connection');
    let result: GraphWorkspace[] = [];
    const started = performance.now();
    await this.control('graph_read', undefined, value => { result = localGraph(value, started); },
      () => { if (!valid()) throw new OperationError('stale_connection'); }, valid);
    if (!valid()) throw new OperationError('stale_connection');
    return result;
  }

  transferConnection(): { id: UUID; current: () => boolean } {
    const current = this.localManagementConnection(), id = this.connection;
    if (!id || !current()) throw new OperationError('stale_connection');
    return { id, current };
  }

  async worktree(request:WorktreeRequest, connection:{id:UUID;current:()=>boolean}, current:()=>boolean):Promise<WorktreeReply> {
    const body=worktreeBody(request), mutating=request.op==='create'||request.op==='remove', valid=()=>connection.current()&&current();
    const unknown = request.op === 'remove' ? 'worktree_remove_outcome_unknown' : 'worktree_outcome_unknown';
    if(!valid())throw new OperationError('stale_connection');
    try {
      const result=await this.http('/api/v1/worktree-management',{method:'POST',headers:{'Content-Type':'application/json','Soda-Connection-Id':connection.id},body},undefined,
        {maximum:4*1024*1024,errorMaximum:8192,expectedStatus:200,readOnly:!mutating,error:(status,raw)=>{
          let code:string|null=null;try{const value=parseJSON(raw,8192);code=worktreeRejection(status,value) ?? worktreeUnknown(status,value,request);if(!code&&status===403&&object(object(value,['error']).error,['code']).code===serviceErrors[403])code='forbidden';}catch{}
          if (request.op === 'remove' && code === 'dirty') code = 'worktree_dirty';
          if (request.op === 'remove' && code === 'locked') code = 'worktree_locked';
          return new OperationError(code??(mutating?unknown:'unavailable'));
        }});
      if(!(mutating?connection.current():valid()))throw new OperationError(mutating?unknown:'stale_connection');
      return worktreeReply(result,request);
    } catch(error) {
      if(mutating&&(!connection.current()||error instanceof ProtocolError||error instanceof OperationError&&error.code==='outcome_unknown'))throw new OperationError(unknown);
      throw error;
    }
  }

  async transferHttp(path: 'screen' | 'move' | 'arrange', body: unknown, connection: { id: UUID; current: () => boolean }, current: () => boolean, apply = false): Promise<unknown> {
    const valid = () => connection.current() && current();
    if (!valid()) throw new OperationError('stale_connection');
    const encoded = JSON.stringify(body);
    if (new TextEncoder().encode(encoded).length > (path === 'screen' ? 1024 : 128 * 1024)) throw new OperationError('invalid_input');
    try {
      const value = await this.http(path === 'screen' ? '/api/v1/terminal/move-pane/screen' : path === 'arrange' ? '/api/v1/terminal/arrange-pane' : '/api/v1/terminal/move-pane', {
        method: 'POST', headers: {'Content-Type':'application/json','soda-connection-id':connection.id}, body: encoded,
      }, undefined, { maximum: 128 * 1024, errorMaximum: 8192, expectedStatus: 200, readOnly: path === 'screen',
        error: (status, raw) => { let code: string | null = null; try { code = (path === 'arrange' ? arrangementRejected : transferRejected)(status, parseJSON(raw,8192)); } catch {} return new OperationError(code ?? (apply ? 'outcome_unknown' : 'unavailable')); } });
      if (!valid()) throw new OperationError(apply ? 'outcome_unknown' : 'stale_connection');
      return path === 'screen' ? value : path === 'arrange' ? arrangementResult(value) : transferResult(value);
    } catch (error) {
      if (apply && (!valid() || error instanceof ProtocolError)) throw new OperationError('outcome_unknown');
      throw error;
    }
  }

  async managementHttp(kind: 'pane' | 'tab' | 'workspace', body: unknown,
    connection: { id: UUID; current: () => boolean }, current: () => boolean, apply = false): Promise<unknown> {
    const valid = () => connection.current() && current();
    if (!valid()) throw new OperationError('stale_connection');
    const encoded = JSON.stringify(body);
    if (new TextEncoder().encode(encoded).length > 128 * 1024) throw new OperationError('invalid_input');
    try {
      const value = await this.http(`/api/v1/${kind}-management`, { method: 'POST',
        headers: { 'Content-Type': 'application/json', 'soda-connection-id': connection.id }, body: encoded }, undefined,
        { maximum: 128 * 1024, errorMaximum: 8192, expectedStatus: 200, readOnly: !apply,
          error: (status, raw) => {
            try {
              const rejected = object(parseJSON(raw, 8192), ['status', 'code']);
              const codes: Record<number, string> = { 400: 'invalid_input', 401: 'unauthorized', 409: 'target_changed', 429: 'busy' };
              if (rejected.status === 'rejected' && rejected.code === codes[status]) return new OperationError(codes[status]!);
            } catch { /* A malformed or unknown acknowledgement cannot prove the result. */ }
            return new OperationError(apply ? 'outcome_unknown' : 'unavailable');
          } });
      if (!(apply ? connection.current() : valid())) throw new OperationError(apply ? 'outcome_unknown' : 'stale_connection');
      const reply = object(value, ['status', 'result']);
      if (reply.status !== 'ok') throw new ProtocolError();
      return reply.result;
    } catch (error) {
      if (apply && (!connection.current() || error instanceof ProtocolError)) throw new OperationError('outcome_unknown');
      throw error;
    }
  }

  localManagementConnection(): () => boolean {
    const epoch = this.epoch, connection = this.connection;
    return () => !this.env.binding && connection !== null && this.connection === connection &&
      this.epoch === epoch && this.phase === 'ready';
  }

  agentSessions(query: HistoryQuery, current: () => boolean): Promise<HistoryCatalogue> {
    return this.forkControl('agent_sessions', historyQuery(query), historyCatalogue, current, current);
  }

  async agentResume(source: ForkPane, session: HistorySession, beforeSend: () => boolean,
    current: () => boolean, sent: () => void): Promise<HistoryChild> {
    const params = historyResumeParams(source, session);
    let dispatched = false;
    try {
      return await this.forkControl('agent_resume', params, value => historyChild(value, source), beforeSend, current,
        () => { dispatched = true; sent(); });
    } catch (error) {
      if (dispatched && (error instanceof ProtocolError || error instanceof OperationError &&
          (error.code === 'stale_connection' || error.code === 'outcome_unknown'))) {
        throw new OperationError('outcome_unknown');
      }
      throw error;
    }
  }

  async previewFork(pane: ForkPane, current: () => boolean): Promise<ForkPreview> {
    return this.readForkPreview('agent_fork_preview', forkPane(pane), forkPreview, current);
  }

  async previewForkWorktree(pane: ForkPane, branch: string | undefined, current: () => boolean): Promise<ForkWorktreePreview> {
    const target = forkPane(pane);
    const params = branch === undefined ? target : { ...target, branch: worktreeBranch(branch) };
    return this.readForkPreview('agent_fork_worktree_preview', params, value => forkWorktreePreview(value, branch), current);
  }

  private async readForkPreview<T>(method: string, params: unknown, decode: (reply: unknown) => T,
    current: () => boolean): Promise<T> {
    const sameConnection = this.summaryConnection();
    const valid = () => sameConnection() && current();
    for (let retries = 2; ; retries--) {
      try {
        return await this.forkControl(method, params, decode, valid, valid);
      } catch (error) {
        if (!(error instanceof OperationError) || error.code !== 'capacity' || !retries || !valid()) throw error;
        // The read-only preview shares the server's per-run observation interval.
        await this.env.sleep(300);
      }
    }
  }

  startFork(pane: ForkPane, previewId: UUID, beforeSend: () => boolean, current: () => boolean, sent: () => void): Promise<ForkLaunch> {
    const origin = forkPane(pane);
    return this.forkControl('agent_fork_start', { ...origin, preview_id: uuid(previewId) },
      reply => forkLaunch(reply, origin), beforeSend, current, sent);
  }

  async startForkWorktree(pane: ForkPane, previewId: UUID, checkout: ForkCheckout, beforeSend: () => boolean,
    current: () => boolean, sent: () => void, firstNotice = false): Promise<ForkWorktreeLaunch> {
    if (checkout.branch_exists || checkout.target_occupied) throw new OperationError('stale_connection');
    const origin = forkPane(pane), path = checkout.target_path;
    const params = { ...origin, preview_id: uuid(previewId), branch: worktreeBranch(checkout.branch),
      checkout_revision: worktreeRevision(checkout.checkout_revision), ...(firstNotice ? { first_notice: true } : {}) };
    return this.forkControl('agent_fork_worktree_start', params, reply => forkWorktreeLaunch(reply, origin, path),
      beforeSend, current, sent);
  }

  forkStatus(operation: ForkOperation, current: () => boolean): Promise<ForkProgress> {
    return this.readForkOperation('agent_fork_status', operation, forkProgress, current);
  }

  forkNoticeStatus(operation: ForkOperation, current: () => boolean): Promise<ForkNotice> {
    return this.readForkOperation('agent_fork_notice_status', operation, forkNotice, current);
  }

  private async readForkOperation<T>(method: string, operation: ForkOperation,
    decode: (value: unknown, expected: ForkOperation) => T, current: () => boolean): Promise<T> {
    const expected = { operation_id: uuid(operation.operation_id), child: forkPane(operation.child) };
    const reply = await this.forkControl(method, { operation_id: expected.operation_id, ...expected.child },
      value => value, current, current);
    return decode(reply, expected);
  }

  async observeArrangementPaneStatus(pane: UUID, current: () => boolean): Promise<PaneStatus> {
    this.requireReady();
    const epoch = this.epoch, realm = this.realmGeneration, conn = this.connection;
    const same = () => this.phase === 'ready' && this.epoch === epoch && this.realmGeneration === realm && this.connection === conn;
    if (!same() || !current()) throw new OperationError('stale_connection');
    const scoped = this.env.binding !== undefined;
    const status = paneStatus(await this.http(`/api/v1/panes/${uuid(pane)}/status`, {}, undefined, {readOnly: true, ...(scoped ? {parse: machineJSON} : {})}));
    if (!same() || !current()) throw new OperationError('stale_connection');
    if (status.pane_id !== pane) throw new ProtocolError();
    return status;
  }

  async currentPaneStatus(pane: UUID, run: UUID | null, kind: PaneStatus['status'] | null,
    current: () => boolean, cancelled?: Promise<void>, sameConnection = this.localManagementConnection()): Promise<boolean> {
    if (!sameConnection() || !current()) return false;
    const observed = paneStatus(await this.http(`/api/v1/panes/${uuid(pane)}/status`, {}, cancelled, {readOnly: true}));
    if (observed.pane_id !== pane) throw new ProtocolError();
    return sameConnection() && current() && observed.run_id === run && observed.status === kind;
  }

  async currentForkChild(child: ForkPane, current: () => boolean, cancelled?: Promise<void>): Promise<boolean> {
    const sameConnection = this.summaryConnection();
    const target = forkPane(child);
    if (!sameConnection() || !current()) return false;
    const scoped = this.env.binding !== undefined;
    const status = paneStatus(await this.http(`/api/v1/panes/${target.pane_id}/status`, {}, cancelled, {readOnly: true, ...(scoped ? {parse: machineJSON} : {})}));
    if (status.pane_id !== target.pane_id) throw new ProtocolError();
    return sameConnection() && current() && status.status === 'running' && status.run_id === target.run_id;
  }

  private async forkControl<T>(
    method: string, params: unknown, decode: (reply: unknown) => T,
    beforeSend: () => boolean, current: () => boolean, sent?: () => void,
  ): Promise<T> {
    const sameConnection = this.summaryConnection();
    const valid = () => sameConnection() && current();
    const check = () => {
      if (!valid() || !beforeSend()) throw new OperationError('stale_connection');
    };
    check();
    let result!: T;
    await this.control(method, params, reply => { result = decode(reply); }, check, valid, sent);
    if (!valid()) throw new OperationError('stale_connection');
    return result;
  }

  graphRemoteObservations(current:()=>boolean):Promise<GraphRemoteObservation[]> {
    return this.graphRemoteRead('observations',{observations_only:true},current,graphRemoteObservations);
  }
  graphRemoteCatalog(current:()=>boolean):Promise<GraphRemoteCatalog> {
    return this.graphRemoteRead('catalog',undefined,current,graphRemoteCatalog);
  }

  /** Independent bounded read-only slots; neither holds the settings mutation queue. */
  private async graphRemoteRead<T>(lane:'catalog'|'observations',params:unknown,current:()=>boolean,decode:(value:unknown)=>T):Promise<T> {
    const epoch=this.epoch, connection=this.connection, existing=this.graphRemoteReads[lane];
    const valid=()=>!this.env.binding && connection!==null && connection===this.connection && this.epoch===epoch && this.phase==='ready' && current();
    if(!valid())throw new OperationError('stale_connection');
    if(existing?.epoch===epoch || this.graphRequestCount>=32)throw new OperationError('busy');
    const owner={epoch};this.graphRemoteReads[lane]=owner;this.graphRequestCount++;
    try {
      let result:T|undefined;
      const check=()=>{if(!valid())throw new OperationError('stale_connection');};
      await this.control('graph_remote_catalog_get',params,value=>{result=decode(value);},check,valid);
      check();if(result===undefined)throw new ProtocolError();return result;
    } finally {
      this.graphRequestCount--;if(this.graphRemoteReads[lane]===owner)delete this.graphRemoteReads[lane];
    }
  }

  graphLinkSettings(current: () => boolean, patch?: GraphLinkPatch, sent?: () => void): Promise<GraphLinks> {
    return this.graphRequest(patch ? 'graph_links_update' : 'graph_links_get', patch, current, graphLinks, sent);
  }

  localGraphArrangement(current: () => boolean, move?: GraphMove): Promise<GraphArrangement> {
    const started = performance.now();
    return this.graphRequest(move ? 'graph_arrangement_move' : 'graph_arrangement_get', move, current, value => graphArrangement(value, started));
  }

  async localGraphForkOrigins(current: () => boolean): Promise<GraphForkOrigins> {
    const value = await this.graphRequest('graph_fork_origins_get', undefined, current, value => value);
    // An invalid annotation must not retire the terminal and delivery subscriptions.
    return graphForkOrigins(value);
  }

  graphLinkHistory(link: UUID, current: () => boolean): Promise<GraphRun[]> {
    return this.graphRequest('graph_history', { link_id: link }, current, value => graphHistory(value, link));
  }
  graphAllHistory(current: () => boolean): Promise<{link: UUID; run: GraphRun}[]> {
    return this.graphRequest('graph_history', { limit:6400 }, current, graphHistoryAll);
  }

  graphPaneOptions(workspace_id:UUID, tab_id:UUID, current:()=>boolean):Promise<PaneOptions> {
    return this.graphRequest('graph_pane_options', {workspace_id,tab_id}, current, paneOptions);
  }
  graphPaneAdd(request:PaneAdd, current:()=>boolean, attempted:()=>void):Promise<PaneReceipt> {
    const frozen=paneAdd(request);
    return this.graphRequest('graph_pane_add', frozen, current, value=>paneReceipt(value,frozen), undefined, attempted);
  }
  graphPaneReceipt(request:PaneAdd, current:()=>boolean):Promise<PaneReceipt> {
    return this.graphRequest('graph_pane_receipt', {boot_id:request.boot_id,operation_id:request.operation_id}, current, value=>paneReceipt(value,request));
  }
  graphPaneContinue(request:PaneAdd, expected_attempt:number, current:()=>boolean, attempted:()=>void):Promise<PaneReceipt> {
    return this.graphRequest('graph_pane_continue', {boot_id:request.boot_id,operation_id:request.operation_id,expected_attempt}, current, value=>paneReceipt(value,request), undefined, attempted);
  }

  private graphRequest<T>(
    method: string, params: unknown, current: () => boolean, decode: (value: unknown) => T, sent?: () => void, attempted?: () => void,
  ): Promise<T> {
    if (this.graphRequestCount >= 32) return Promise.reject(new OperationError('busy'));
    const epoch = this.epoch, connection = this.connection;
    const valid = () => !this.env.binding && connection !== null && connection === this.connection &&
      this.epoch === epoch && this.phase === 'ready' && current();
    const check = () => {
      if (!valid()) throw new OperationError('stale_connection');
    };
    this.graphRequestCount++;
    const queued = this.graphRequests.then(async () => {
      check();
      let result: T | undefined;
      await this.control(method, params, value => { result = decode(value); }, check, valid, sent, undefined, attempted);
      check();
      if (result === undefined) throw new ProtocolError();
      return result;
    }).finally(() => { this.graphRequestCount--; });
    this.graphRequests = queued.then(() => {}, () => {});
    return queued;
  }

  enableGraphLimitNotices(): void {
    if (this.graphLimitEnabled || !this.hooks.graphLimit || this.env.binding) return;
    this.graphLimitEnabled = true;
    this.startGraphLimitWatch();
  }

  private graphLimitCurrent(watch: GraphLimitWatch): boolean {
    return this.graphLimitWatch === watch && this.phase === 'ready' &&
      this.epoch === watch.epoch && this.connection === watch.connection;
  }

  private startGraphLimitWatch(): void {
    const connection = this.connection;
    if (!this.graphLimitEnabled || this.graphLimitWatch || !connection || this.phase !== 'ready') return;
    const watch: GraphLimitWatch = { epoch: this.epoch, connection, subscription: null };
    this.graphLimitWatch = watch;
    const current = () => this.graphLimitCurrent(watch);
    void this.control('graph_limit_watch', undefined, reply => {
      watch.subscription = graphLimitSubscription(reply);
    }, () => {
      if (!current()) throw new OperationError('stale_connection');
    }, current).catch(() => {});
  }

  private receiveGraphLimit(packet: GraphLimitPacket): void {
    const watch = this.graphLimitWatch;
    if (!watch || !this.graphLimitCurrent(watch) || watch.subscription !== packet.subscription) return;
    if (packet.kind === 'gap') {
      this.graphLimitWatch = undefined;
      this.startGraphLimitWatch();
    } else {
      this.hooks.graphLimit?.(watch.connection, packet.notice);
    }
  }

  private graphConnectionScope(current: () => boolean): GraphConnectionScope {
    return { epoch: this.epoch, sameConnection: this.localManagementConnection(), current };
  }

  watchGraphRuns(current: () => boolean, deliver: (update: GraphRunUpdate) => void): () => void {
    const scope = this.graphConnectionScope(current);
    if (!scope.sameConnection() || !current()) {
      deliver({ kind: 'unavailable' });
      return () => {};
    }
    if (this.graphWatch) this.stopGraphWatch(this.graphWatch);
    const watch: GraphWatch = { ...scope, deliver, subscription: null, last: null };
    this.graphWatch = watch;
    this.queueGraphWatch(() => this.startGraphWatch(watch));
    return () => this.stopGraphWatch(watch);
  }

  private queueGraphWatch(operation: () => Promise<void>): void {
    this.graphWatchQueue = this.graphWatchQueue.then(operation).catch(() => {});
  }

  private currentGraphWatch(watch: GraphWatch): boolean {
    return this.graphWatch === watch && watch.sameConnection() && watch.current();
  }

  private async startGraphWatch(watch: GraphWatch): Promise<void> {
    if (!this.currentGraphWatch(watch)) return;
    try {
      await this.control('graph_history_watch', undefined, result => {
        watch.subscription = uuid(object(result, ['subscription_id']).subscription_id);
        watch.last = null;
        if (this.currentGraphWatch(watch)) watch.deliver({ kind: 'ready' });
      }, () => {
        if (!this.currentGraphWatch(watch)) throw new OperationError('stale_connection');
      }, watch.sameConnection);
    } catch (error) {
      if (watch.sameConnection() && error instanceof OperationError &&
          (error.code === 'outcome_unknown' || error.code === 'capacity')) {
        this.lost(watch.epoch);
      } else if (this.currentGraphWatch(watch)) {
        watch.deliver({
          kind: error instanceof OperationError && error.code === 'authentication_required'
            ? 'authentication_required' : 'unavailable',
        });
      }
    }
  }

  private stopGraphWatch(watch: GraphWatch): void {
    if (this.graphWatch !== watch) return;
    this.graphWatch = undefined;
    this.queueGraphWatch(async () => {
      if (watch.subscription === null || !watch.sameConnection()) return;
      try {
        await this.control('graph_history_unwatch', { subscription_id: watch.subscription }, result => {
          if (object(result, ['completed']).completed !== true) throw new ProtocolError();
        }, undefined, watch.sameConnection);
      } catch (error) {
        if (watch.sameConnection() && !(error instanceof OperationError && error.code === 'not_found')) {
          this.lost(watch.epoch);
        }
      }
    });
  }

  watchGraphRevision(current: () => boolean, deliver: GraphRevisionWatch['deliver']): () => void {
    const scope = this.graphConnectionScope(current);
    if (!scope.sameConnection() || !current()) {
      deliver({ kind: 'unavailable' });
      return () => {};
    }
    const watch: GraphRevisionWatch = { ...scope, deliver, unavailable: false };
    this.graphRevisionWatch = watch;
    this.syncGraphRevisionWatch();
    return () => {
      if (this.graphRevisionWatch !== watch) return;
      this.graphRevisionWatch = undefined;
      this.syncGraphRevisionWatch();
    };
  }

  private currentGraphRevisionWatch(watch: GraphRevisionWatch): boolean {
    return this.graphRevisionWatch === watch && watch.sameConnection() && watch.current();
  }

  private reportGraphRevisionUnavailable(error?: unknown): void {
    const watch = this.graphRevisionWatch;
    if (!watch || !this.currentGraphRevisionWatch(watch)) return;
    if (error instanceof OperationError && error.code === 'authentication_required') {
      watch.deliver({ kind: 'authentication_required' });
    } else if (!watch.unavailable) {
      watch.unavailable = true;
      watch.deliver({ kind: 'unavailable' });
    }
  }

  private syncGraphRevisionWatch(): void {
    const active = this.graphRevisionTransition;
    if (active) {
      if (active.timedOut) this.reportGraphRevisionUnavailable();
      return;
    }
    const candidate = this.graphRevisionWatch;
    const desired = candidate && this.currentGraphRevisionWatch(candidate) ? candidate : undefined;
    const installed = this.installedGraphRevisionWatch;
    const watch = installed?.watch ?? desired;
    if (!watch || !watch.sameConnection() || installed?.watch === desired) return;

    // Keep the single reply pending after the UI deadline. A late registration
    // supplies the UUID needed to retire it before another watch can be sent.
    const transition = { timedOut: false };
    this.graphRevisionTransition = transition;
    const onSlowReply = () => {
      transition.timedOut = true;
      this.reportGraphRevisionUnavailable();
    };
    const request = installed
      ? this.control('graph_settings_unwatch', { subscription_id: installed.subscription }, result => {
        if (object(result, ['completed']).completed !== true) throw new ProtocolError();
      }, undefined, watch.sameConnection, undefined, onSlowReply)
      : this.control('graph_settings_watch', undefined, result => {
        const packet = graphRevisionSubscription(result);
        this.installedGraphRevisionWatch = { watch, subscription: packet.subscription };
        if (this.currentGraphRevisionWatch(watch)) {
          watch.unavailable = false;
          watch.deliver(packet.state);
        }
      }, () => {
        if (!this.currentGraphRevisionWatch(watch)) throw new OperationError('stale_connection');
      }, watch.sameConnection, undefined, onSlowReply);

    void request.catch(error => {
      if (!installed || !(error instanceof OperationError && error.code === 'not_found')) throw error;
    }).then(() => {
      if (this.graphRevisionTransition !== transition) return;
      this.graphRevisionTransition = undefined;
      if (installed) this.installedGraphRevisionWatch = undefined;
      this.syncGraphRevisionWatch();
    }, error => {
      if (this.graphRevisionTransition !== transition) return;
      this.graphRevisionTransition = undefined;
      if (!installed && this.graphRevisionWatch !== watch) this.syncGraphRevisionWatch();
      else this.reportGraphRevisionUnavailable(error);
    });
  }

  private receiveGraphRun(event: NonNullable<ReturnType<typeof graphRunPacket>>): void {
    const watch = this.graphWatch;
    if (!watch || !this.currentGraphWatch(watch) || watch.subscription !== event.subscription) return;
    if (event.kind === 'gap') {
      watch.subscription = null;
      watch.last = null;
      watch.deliver({ kind: 'gap' });
      this.queueGraphWatch(() => this.startGraphWatch(watch));
      return;
    }
    if (watch.last !== null && watch.last >= event.sequence) return;
    watch.last = event.sequence;
    watch.deliver({ kind: 'fired', link: event.link, run: event.run });
  }

  async organizationAvailable(current: () => boolean): Promise<boolean> {
    const realm = this.realmGeneration, env = this.env;
    if (!current()) return false;
    try { await this.http('/api/v1/workspace-organization', {}, undefined, {expectedStatus:204,readOnly:true}); return realm === this.realmGeneration && env === this.env && current(); }
    catch { return false; }
  }
  async organizationItems(document: Document, current: () => boolean): Promise<OrganizationItems> {
    const connection = this.connection, realm = this.realmGeneration, env = this.env;
    if (!connection || !current()) throw new OperationError('stale_connection');
    const value = await this.http('/api/v1/workspace-organization/items', { headers: { 'Soda-Connection-Id': connection } }, undefined,
      { expectedStatus: 200, maximum: 4 * 1024 * 1024, readOnly: true });
    if (!current() || realm !== this.realmGeneration || env !== this.env || connection !== this.connection) throw new OperationError('stale_connection');
    return organizationItems(value, document);
  }
  async organize(request: OrganizationRequest, current: () => boolean): Promise<'changed'|'unchanged'> {
    const body = organizationBody(request), realm = this.realmGeneration, env = this.env;
    const isCurrent = () => realm === this.realmGeneration && env === this.env && current();
    if (!isCurrent()) throw new OperationError('stale_connection');
    try {
      const value = await this.http('/api/v1/workspace-organization', {method:'POST',headers:{'Content-Type':'application/json',...(this.connection ? {'Soda-Connection-Id':this.connection} : {})},body}, undefined,
        {expectedStatus:200,maximum:4096,errorMaximum:4096,error:(status,raw)=>{let code:string|null=null;try{const value=parseJSON(raw,4096);code=organizationRejection(status,value);if(!code && [401,403,413,429].includes(status)){const e=object(object(value,['error']).error,['code']);if(e.code===serviceErrors[status])code=httpError(status,true).code;}}catch{}return new OperationError(code??'outcome_unknown');}});
      if (!isCurrent()) throw new OperationError('outcome_unknown');
      return organizationSuccess(value,request);
    } catch(error) {
      if (!isCurrent() || error instanceof ProtocolError) throw new OperationError('outcome_unknown');
      throw error;
    }
  }
  async refreshState(current?: () => boolean): Promise<void> {
    this.requireReady(); const epoch = this.epoch;
    const beforeSend = current ? () => { if (!current()) throw new OperationError('stale_connection'); } : undefined;
    const result = await this.control('state_read', undefined, undefined, beforeSend, current);
    if (epoch !== this.epoch || this.phase !== 'ready') throw new OperationError('outcome_unknown');
    beforeSend?.();
    this.publish(document(result));
  }
  async edit(edit: WorkspaceEdit): Promise<WorkspaceOutcome> {
    this.requireReady();
    const body = JSON.stringify(edit);
    if (new TextEncoder().encode(body).length > 8192) throw new OperationError('invalid_input');
    return this.workspaceMutation('/api/v1/workspace-operations', {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body,
    }, 200, result => workspaceOutcome(edit, result), true);
  }
  async create(cwd: string, shell: string): Promise<{ workspace_id: UUID; tab_id: UUID; pane_id: UUID }> {
    this.requireReady();
    return this.workspaceMutation('/api/v1/workspaces', {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ cwd, shell }),
    }, 201, value => {
      const result = object(value, ['workspace_id', 'tab_id', 'pane_id']);
      return { workspace_id: uuid(result.workspace_id), tab_id: uuid(result.tab_id), pane_id: uuid(result.pane_id) };
    });
  }
  async launch(intent: LaunchIntent, cwd: LaunchCwd): Promise<LaunchReply> {
    this.requireReady();
    const connection = this.connection!, epoch = this.epoch, realm = this.realmGeneration, scoped = this.env.binding !== undefined, body = launchBody(intent, cwd);
    try {
      const result = await this.http('/api/v1/terminal-launch', { method: 'POST',
        headers: { 'Content-Type': 'application/json', 'Soda-Connection-Id': connection }, body }, undefined,
        { expectedStatus: 201, maximum: 8192, ...(scoped ? { parse: machineJSON } : {}) });
      if (this.epoch !== epoch || this.realmGeneration !== realm || this.connection !== connection || this.phase !== 'ready') throw new OperationError('outcome_unknown');
      return launchReply(result, intent);
    } catch (error) {
      if (error instanceof ProtocolError || this.epoch !== epoch || this.realmGeneration !== realm || this.connection !== connection || this.phase !== 'ready')
        throw new OperationError('outcome_unknown');
      throw error;
    }
  }
  private async workspaceMutation<T>(
    path: string, init: RequestInit, expectedStatus: number, decode: (value: unknown) => T,
    checkLocal = false,
  ): Promise<T> {
    const epoch = this.epoch, realm = this.realmGeneration, env = this.env;
    const scoped = env.binding !== undefined;
    const result = await this.http(path, init, undefined, scoped ? { expectedStatus, parse: machineJSON } : {});
    // A result from a previous view or unusable acknowledgement cannot prove
    // whether the current connection's mutation was applied.
    if (realm !== this.realmGeneration || env !== this.env || ((scoped || checkLocal) && (epoch !== this.epoch || this.phase !== 'ready'))) {
      throw new OperationError('outcome_unknown');
    }
    try {
      return decode(result);
    } catch (error) {
      if (scoped && error instanceof ProtocolError) throw new OperationError('outcome_unknown');
      throw error;
    }
  }
  async remove(workspace: UUID): Promise<void> {
    this.requireReady(); uuid(workspace);
    await this.workspaceMutation(`/api/v1/workspaces/${workspace}`, { method: 'DELETE' }, 200, value => {
      if (object(value, ['removed']).removed !== true) throw new ProtocolError();
    });
  }
  async startPane(pane: UUID): Promise<void> {
    this.requireReady(); uuid(pane);
    const realm = this.realmGeneration, env = this.env;
    await this.workspaceMutation(`/api/v1/panes/${pane}/start`, { method: 'POST' }, 200, value => {
      if (object(value, ['started']).started !== true) throw new ProtocolError();
    });
    if (realm !== this.realmGeneration || env !== this.env) throw new OperationError('outcome_unknown');
    await this.refreshPane(pane);
  }
  private fence(pane: UUID, run?: UUID): { path: string; headers: Record<string,string>; epoch: number } {
    this.requireReady(); const entry = this.entries.get(uuid(pane)), status = entry?.status;
    if (entry?.draining || !this.visible.has(pane) || run !== undefined && status?.run_id !== run || !status?.run_id || status.status !== 'running' || !this.connection) throw new OperationError('not_running');
    return { path: `/api/v1/panes/${status.pane_id}`, headers: { 'Soda-Connection-Id': this.connection, 'Soda-Run-Id': status.run_id }, epoch: this.epoch };
  }
  /** Whether this connection has a painted live run that can accept a resize. */
  canResize(pane: UUID, run: UUID): boolean {
    const entry = this.entries.get(pane);
    return this.phase === 'ready' && this.connection !== null && this.visible.has(pane) &&
      !!entry && !entry.draining && entry.painted && entry.status?.status === 'running' && entry.status.run_id === run;
  }
  async stopPane(pane: UUID): Promise<void> {
    const fence = this.fence(pane), scoped = this.env.binding !== undefined;
    await this.workspaceMutation(`${fence.path}/stop`, { method: 'POST', headers: fence.headers }, 200, value => {
      const result = object(value, ['stopped', 'exit']);
      if (result.stopped !== true) throw new ProtocolError();
      if (scoped) {
        const exit = exitReport(result.exit);
        if (!exit.leader_reaped || !exit.io_drained || exit.timed_out || exit.group_signal_error) throw new ProtocolError();
      }
    });
    if (fence.epoch === this.epoch) await this.refreshPane(pane);
  }
  async resize(pane: UUID, run: UUID, cols: number, rows: number, pixel_width: number, pixel_height: number): Promise<'resized' | 'deferred'> {
    const fence = this.fence(pane, run);
    for (const value of [cols,rows,pixel_width,pixel_height]) integer(value, 0, 65535);
    let result: 'resized' | 'deferred' = 'resized';
    await this.workspaceMutation(`${fence.path}/resize`, {
      method: 'POST', headers: { ...fence.headers, 'Content-Type': 'application/json' },
      body: JSON.stringify({ cols, rows, pixel_width, pixel_height }),
    }, 200, value => {
      const reply = object(value, ['resized', 'deferred']);
      if (reply.resized === true && reply.deferred === false) result = 'resized';
      else if (reply.resized === false && reply.deferred === true) result = 'deferred';
      else throw new ProtocolError();
    });
    return result;
  }
  async apiJson(method: 'GET' | 'POST' | 'PUT' | 'DELETE', path: string, body?: unknown): Promise<unknown> {
    const res = await this.env.fetch(path, {
      method,
      credentials: 'same-origin',
      cache: 'no-store',
      redirect: 'error',
      headers: body !== undefined ? { 'Content-Type': 'application/json' } : undefined,
      body: body !== undefined ? JSON.stringify(body) : undefined,
    });
    if (!res.ok) throw new OperationError('unavailable');
    const text = await res.text();
    return text ? JSON.parse(text) : {};
  }
  async paneGrid(pane: UUID, run: UUID, lease: UUID, operation: 'acquire' | 'update' | 'release',
    geometry: {cols:number;rows:number;pixel_width:number;pixel_height:number} | undefined, current: () => boolean): Promise<{status:'acquired'|'updated'|'released'|'busy'|'stale';generation:bigint}> {
    uuid(pane); uuid(run); uuid(lease);
    if ((operation === 'release') !== (geometry === undefined)) throw new OperationError('invalid_input');
    if (geometry) for (const value of [geometry.cols,geometry.rows,geometry.pixel_width,geometry.pixel_height]) integer(value, 0, 65535);
    const connection = this.localManagementConnection();
    const valid = () => connection() && (operation === 'release' || current());
    let status: 'acquired'|'updated'|'released'|'busy'|'stale' = 'stale', generation=0n;
    await this.control('pane_grid', {pane_id:pane,run_id:run,lease_id:lease,operation,...(geometry ? {geometry} : {})}, value => {
      const reply = object(value,['status','generation']), result=reply.status;generation=this.gridGeneration(reply.generation);
      if (result !== 'acquired' && result !== 'updated' && result !== 'released' && result !== 'busy' && result !== 'stale') throw new ProtocolError();
      if (result !== 'busy' && result !== 'stale' && result !== ({acquire:'acquired',update:'updated',release:'released'} as const)[operation]) throw new ProtocolError();
      status = result;
    }, () => { if (!valid()) throw new OperationError('stale_connection'); }, connection);
    return {status,generation};
  }
}
